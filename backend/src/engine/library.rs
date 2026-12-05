//! L1 图书馆 — 全局共享知识资产存储(独立于个人tetra空间)
//! 设计: docs/2026-09-05-L1-library-permissions-design.md
//! 特性: 独立SQLite(library.db) / 共享一份HNSW(图快照持久化, 启动O(n)装回) / 批量嵌入复用VectorLayer /
//!       content_hash全局幂等 / 集合ACL + 可见性(私|entitled|public)
//! 权限v1: 写=集合owner; 读=owner或ACL授权或public(entitled的套餐门控由handler层注入plan判断)

use parking_lot::{Mutex, RwLock};
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::hnsw::HnswIndex;
use super::vector::{VectorLayer, EMBEDDING_DIM};

/// library_meta 里存 HNSW 图快照的键
const HNSW_META_KEY: &str = "hnsw_graph";
/// 快照落盘节流: 累计新增达到这个数才写 (全量快照 24k 块约 6MB, 每次灌装都写是白费 IO);
/// 快照落后的块下次启动逐个补插
const HNSW_SAVE_EVERY: usize = 128;

/// L1全局访问器: cloud.rs main()注入一次, engine层MCP工具经此检索
static GLOBAL_LIBRARY: std::sync::OnceLock<std::sync::Arc<LibraryStore>> =
    std::sync::OnceLock::new();

pub fn set_global_library(lib: std::sync::Arc<LibraryStore>) {
    let _ = GLOBAL_LIBRARY.set(lib);
}

pub fn global_library() -> Option<&'static std::sync::Arc<LibraryStore>> {
    GLOBAL_LIBRARY.get()
}

/// MCP层检索结果(简化, 不含ACL细节)
#[derive(Clone, Debug)]
pub struct LibraryHitPublic {
    pub content: String,
    pub title: String,
    pub chunk_no: i64,
    pub client_ref: String,
    pub score: f64,
}

pub struct LibraryStore {
    conn: Mutex<Connection>,
    hnsw: RwLock<HnswIndex>,
    vector: Option<Arc<VectorLayer>>,
    /// 上次落盘之后新增的节点数
    unsaved: AtomicUsize,
    restore: HnswRestore,
}

/// 启动时 HNSW 是怎么回来的
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HnswRestore {
    /// true = 从图快照装载; false = 整图重建 (没有快照, 或快照不可用)
    pub from_snapshot: bool,
    /// 快照里装回的节点数
    pub base: usize,
    /// 快照之后新增、启动时逐个补插的块数
    pub replayed: usize,
}

/// 落盘时机: 累计新增达到 HNSW_SAVE_EVERY 才写快照
fn snapshot_due(unsaved: &AtomicUsize, added: usize) -> bool {
    unsaved.fetch_add(added, Ordering::Relaxed) + added >= HNSW_SAVE_EVERY
}

/// 整图重建 — 按 id 升序插入 (与按行读出的顺序一致). O(n·ef·dim): 24k 块约 160s,
/// 只在没有可用快照时走
fn rebuild_hnsw(by_id: HashMap<u64, Vec<f64>>) -> HnswIndex {
    let mut rows: Vec<(u64, Vec<f64>)> = by_id.into_iter().collect();
    rows.sort_unstable_by_key(|(id, _)| *id);
    let mut idx = HnswIndex::new(EMBEDDING_DIM, 16, 100);
    for (id, emb) in rows {
        idx.insert(id, emb);
    }
    idx
}

#[derive(serde::Deserialize)]
pub struct LibraryChunkIn {
    pub chunk_no: i64,
    pub content: String,
}

#[derive(serde::Deserialize)]
pub struct LibraryItemIn {
    pub client_ref: Option<String>,
    pub title: String,
    #[serde(default)]
    pub source_meta: Option<String>,
    pub chunks: Vec<LibraryChunkIn>,
}

#[derive(serde::Serialize)]
pub struct LibraryHit {
    pub chunk_id: i64,
    pub chunk_no: i64,
    pub content: String,
    pub score: f64,
    pub item_id: i64,
    pub title: String,
    pub client_ref: Option<String>,
    pub source_meta: Option<String>,
    pub collection_id: i64,
}

/// 旧库迁移: client_ref 从全局 UNIQUE 改为 (collection_id, client_ref) 复合唯一.
/// 检测方式: 读 sqlite_master 的建表 SQL, 若含 "client_ref TEXT UNIQUE"(旧形)
/// 则整表重建. 旧库中跨 collection 重复的 ref 保留先到者, 后到者置 NULL
/// (数据不丢, 幂等去重回到 collection 内语义).
fn migrate_items_unique_scope(conn: &Connection) -> Result<(), String> {
    let sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='library_items'",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !sql.to_uppercase().contains("CLIENT_REF TEXT UNIQUE") {
        return Ok(()); // 已是新 schema(复合唯一)或未来形态
    }
    tracing::warn!("[Library] migrating library_items: client_ref UNIQUE(global) -> UNIQUE(collection_id, client_ref)");
    conn.execute_batch(
        "BEGIN;
         CREATE TABLE library_items_new (
            id INTEGER PRIMARY KEY, client_ref TEXT,
            collection_id INTEGER NOT NULL REFERENCES library_collections(id),
            title TEXT NOT NULL, source_meta TEXT,
            added_by TEXT NOT NULL, created_at INTEGER,
            UNIQUE(collection_id, client_ref));
         INSERT INTO library_items_new(id, client_ref, collection_id, title, source_meta, added_by, created_at)
           SELECT id,
                  CASE WHEN ROW_NUMBER() OVER (
                         PARTITION BY collection_id, client_ref ORDER BY id) = 1
                       THEN client_ref ELSE NULL END,
                  collection_id, title, source_meta, added_by, created_at
           FROM library_items;
         DROP TABLE library_items;
         ALTER TABLE library_items_new RENAME TO library_items;
         CREATE INDEX IF NOT EXISTS idx_litems_coll ON library_items(collection_id);
         COMMIT;",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

impl LibraryStore {
    pub fn open_in_data_dir(
        data_dir: &std::path::Path,
        vector: Option<Arc<VectorLayer>>,
    ) -> Result<Self, String> {
        std::fs::create_dir_all(data_dir).map_err(|e| {
            format!(
                "create library data directory {}: {}",
                data_dir.display(),
                e
            )
        })?;
        Self::open(&data_dir.join("library.db"), vector)
    }

    pub fn open(
        db_path: &std::path::Path,
        vector: Option<Arc<VectorLayer>>,
    ) -> Result<Self, String> {
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=5000;
             CREATE TABLE IF NOT EXISTS library_collections (
                id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, owner TEXT NOT NULL,
                visibility TEXT NOT NULL DEFAULT 'private', plan_gate TEXT,
                created_at INTEGER);
             CREATE TABLE IF NOT EXISTS library_items (
                id INTEGER PRIMARY KEY, client_ref TEXT,
                collection_id INTEGER NOT NULL REFERENCES library_collections(id),
                title TEXT NOT NULL, source_meta TEXT,
                added_by TEXT NOT NULL, created_at INTEGER,
                UNIQUE(collection_id, client_ref));
             CREATE TABLE IF NOT EXISTS library_chunks (
                id INTEGER PRIMARY KEY,
                item_id INTEGER NOT NULL REFERENCES library_items(id),
                chunk_no INTEGER NOT NULL, content TEXT NOT NULL,
                content_hash TEXT NOT NULL, embedding BLOB,
                UNIQUE(item_id, chunk_no));
             CREATE INDEX IF NOT EXISTS idx_lchunks_hash ON library_chunks(content_hash);
             CREATE INDEX IF NOT EXISTS idx_litems_coll ON library_items(collection_id);
             CREATE TABLE IF NOT EXISTS library_acls (
                collection_id INTEGER NOT NULL, principal TEXT NOT NULL, level TEXT NOT NULL,
                PRIMARY KEY(collection_id, principal));
             CREATE TABLE IF NOT EXISTS library_requests (
                id INTEGER PRIMARY KEY,
                user_id TEXT NOT NULL,
                title TEXT NOT NULL,
                url TEXT,
                note TEXT,
                status TEXT NOT NULL DEFAULT 'pending',
                created_at INTEGER,
                handled_at INTEGER,
                handler_note TEXT);
             CREATE TABLE IF NOT EXISTS library_meta (
                key TEXT PRIMARY KEY, value BLOB NOT NULL, updated_at INTEGER NOT NULL);",
        )
        .map_err(|e| e.to_string())?;

        // 旧库迁移: client_ref 曾为全局 UNIQUE — 已知其他 collection 的 ref 可把
        // chunks 挂到别人的 item 上(跨租户污染).  重建为 (collection_id, client_ref)
        // 复合唯一 (审计 2026-09 高优 #1). CREATE TABLE IF NOT EXISTS 不会触碰旧表.
        migrate_items_unique_scope(&conn)?;

        // 索引恢复: 优先装上次的图快照 (O(n)), 只对快照之后新增的块逐个 insert; 没有快照
        // 或快照不可用才整图重建. 2026-12-05 查实: 此前每次启动都从头重建 (24k 块约 160s,
        // 随库线性增长), 三次部署的首次启动都被健康监控当成冻结杀掉.
        let by_id: HashMap<u64, Vec<f64>> = {
            match conn
                .prepare("SELECT id, embedding FROM library_chunks WHERE embedding IS NOT NULL")
            {
                Ok(mut s) => s
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))
                    .map(|it| {
                        it.filter_map(|x| x.ok())
                            .filter_map(|(id, blob)| {
                                let emb = VectorLayer::blob_to_embedding(&blob);
                                if emb.len() == EMBEDDING_DIM {
                                    Some((id as u64, emb))
                                } else {
                                    None
                                }
                            })
                            .collect()
                    })
                    .map_err(|e| format!("library restore read: {}", e))?,
                Err(e) => return Err(format!("library restore prepare: {}", e)),
            }
        };
        let snapshot: Option<Vec<u8>> = conn
            .query_row(
                "SELECT value FROM library_meta WHERE key=?1",
                params![HNSW_META_KEY],
                |r| r.get(0),
            )
            .ok();
        let started = std::time::Instant::now();
        let (hnsw, restore) = match snapshot {
            Some(bytes) => match HnswIndex::import_graph(&bytes, &by_id) {
                Ok(mut idx) => {
                    let base = idx.len();
                    for (id, emb) in by_id {
                        if !idx.contains(id) {
                            idx.insert(id, emb);
                        }
                    }
                    let replayed = idx.len() - base;
                    (
                        idx,
                        HnswRestore {
                            from_snapshot: true,
                            base,
                            replayed,
                        },
                    )
                }
                Err(e) => {
                    tracing::warn!(
                        "[Library] HNSW snapshot unusable ({}), rebuilding from {} chunks",
                        e,
                        by_id.len()
                    );
                    (rebuild_hnsw(by_id), HnswRestore::default())
                }
            },
            None => (rebuild_hnsw(by_id), HnswRestore::default()),
        };
        if !hnsw.is_empty() {
            if restore.from_snapshot {
                tracing::info!(
                    "[Library] HNSW restored from {} chunks ({} from snapshot + {} replayed) in {}ms",
                    hnsw.len(),
                    restore.base,
                    restore.replayed,
                    started.elapsed().as_millis()
                );
            } else {
                tracing::info!(
                    "[Library] HNSW restored from {} chunks (full rebuild) in {}ms",
                    hnsw.len(),
                    started.elapsed().as_millis()
                );
            }
        }
        // 重建得到的图立刻落盘, 下次启动走快照
        if !restore.from_snapshot && !hnsw.is_empty() {
            if let Err(e) = Self::write_hnsw_snapshot(&conn, &hnsw.export_graph()) {
                tracing::warn!("[Library] HNSW snapshot not saved: {}", e);
            }
        }
        Ok(Self {
            conn: Mutex::new(conn),
            hnsw: RwLock::new(hnsw),
            vector,
            unsaved: AtomicUsize::new(restore.replayed),
            restore,
        })
    }

    /// 启动时 HNSW 是怎么回来的 (快照装载 / 整图重建, 各多少节点)
    pub fn hnsw_restore(&self) -> HnswRestore {
        self.restore
    }

    /// 把当前 HNSW 图写进 library_meta — 向量不入快照, 只存连接关系, 启动时 O(n) 装回
    pub fn save_hnsw_snapshot(&self) -> Result<(), String> {
        let bytes = self.hnsw.read().export_graph();
        let conn = self.conn.lock();
        Self::write_hnsw_snapshot(&conn, &bytes)
    }

    fn write_hnsw_snapshot(conn: &Connection, bytes: &[u8]) -> Result<(), String> {
        conn.execute(
            "INSERT OR REPLACE INTO library_meta(key, value, updated_at) VALUES(?1, ?2, ?3)",
            params![HNSW_META_KEY, bytes, chrono::Utc::now().timestamp()],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn create_collection(
        &self,
        owner: &str,
        name: &str,
        visibility: &str,
        plan_gate: Option<&str>,
    ) -> Result<i64, String> {
        if !matches!(visibility, "private" | "entitled" | "public") {
            return Err("visibility must be private|entitled|public".into());
        }
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO library_collections(name, owner, visibility, plan_gate, created_at) VALUES(?,?,?,?,?)",
            params![name, owner, visibility, plan_gate, chrono::Utc::now().timestamp()],
        )
        .map_err(|e| e.to_string())?;
        Ok(conn.last_insert_rowid())
    }

    pub fn set_acl(&self, collection_id: i64, principal: &str, level: &str) -> Result<(), String> {
        if !matches!(level, "viewer" | "curator") {
            return Err("level must be viewer|curator".into());
        }
        let conn = self.conn.lock();
        conn.execute(
            "INSERT OR REPLACE INTO library_acls(collection_id, principal, level) VALUES(?,?,?)",
            params![collection_id, principal, level],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn collection_owner(&self, collection_id: i64) -> Option<String> {
        self.conn
            .lock()
            .query_row(
                "SELECT owner FROM library_collections WHERE id=?1",
                params![collection_id],
                |r| r.get(0),
            )
            .ok()
    }

    /// P3-3 dream 皮层化辅助: 按 owner+name 查找既有 collection, 不存在则创建。
    /// 系统内部通道(如 dream 摘要)的幂等入口。
    pub fn find_or_create_collection(
        &self,
        owner: &str,
        name: &str,
        visibility: &str,
    ) -> Result<i64, String> {
        {
            let conn = self.conn.lock();
            if let Ok(id) = conn.query_row(
                "SELECT id FROM library_collections WHERE owner=?1 AND name=?2",
                params![owner, name],
                |x| x.get::<_, i64>(0),
            ) {
                return Ok(id);
            }
        }
        self.create_collection(owner, name, visibility, None)
    }

    /// 批量灌装: owner-only; client_ref幂等(item级) + content_hash全局幂等(chunk级);
    /// 嵌入走 embed_batch 预热 + embed_passage 取向量(缓存命中) — 复用单条路径全部基建。
    pub fn ingest(
        &self,
        caller: &str,
        collection_id: i64,
        items: &[LibraryItemIn],
    ) -> Result<(usize, usize, usize), String> {
        let owner = self
            .collection_owner(collection_id)
            .ok_or("collection not found")?;
        if owner != caller {
            return Err("only collection owner can ingest".into());
        }
        let vl = self
            .vector
            .as_ref()
            .ok_or("embedding layer unavailable")?
            .clone();

        // 计划阶段: 确定item映射与待嵌chunk
        struct PlanChunk {
            item_id: i64,
            chunk_no: i64,
            content: String,
            hash: i64,
        }
        let mut plan: Vec<PlanChunk> = Vec::new();
        let mut items_new = 0usize;
        let mut skipped_plan = 0usize;
        {
            let conn = self.conn.lock();
            for it in items {
                let item_id = if let Some(r) = &it.client_ref {
                    // 幂等查重必须同时限定 collection — 全局查重会让已知其他
                    // collection 的 client_ref 把 chunks 挂到别人的 item 上
                    // (跨租户污染, 审计 2026-09 高优 #1)
                    match conn.query_row(
                        "SELECT id FROM library_items WHERE client_ref=?1 AND collection_id=?2",
                        params![r, collection_id],
                        |x| x.get::<_, i64>(0),
                    ) {
                        Ok(id) => id,
                        Err(_) => {
                            conn.execute(
                                "INSERT INTO library_items(client_ref, collection_id, title, source_meta, added_by, created_at) VALUES(?,?,?,?,?,?)",
                                params![r, collection_id, it.title, it.source_meta, caller, chrono::Utc::now().timestamp()],
                            )
                            .map_err(|e| e.to_string())?;
                            items_new += 1;
                            conn.last_insert_rowid()
                        }
                    }
                } else {
                    conn.execute(
                        "INSERT INTO library_items(client_ref, collection_id, title, source_meta, added_by, created_at) VALUES(?,?,?,?,?,?)",
                        params![rusqlite::types::Null, collection_id, it.title, it.source_meta, caller, chrono::Utc::now().timestamp()],
                    )
                    .map_err(|e| e.to_string())?;
                    items_new += 1;
                    conn.last_insert_rowid()
                };
                for ch in &it.chunks {
                    if ch.content.trim().is_empty() {
                        continue;
                    }
                    let h = super::search_engine::hash_content(&ch.content) as i64;
                    let exists: bool = conn
                        .query_row(
                            "SELECT 1 FROM library_chunks WHERE content_hash=?1",
                            params![h],
                            |_| Ok(true),
                        )
                        .unwrap_or(false);
                    let exists_at_slot: bool = conn
                        .query_row(
                            "SELECT 1 FROM library_chunks WHERE item_id=?1 AND chunk_no=?2",
                            params![item_id, ch.chunk_no],
                            |_| Ok(true),
                        )
                        .unwrap_or(false);
                    if exists || exists_at_slot {
                        skipped_plan += 1;
                    } else {
                        plan.push(PlanChunk {
                            item_id,
                            chunk_no: ch.chunk_no,
                            content: ch.content.clone(),
                            hash: h,
                        });
                    }
                }
            }
        }
        if plan.is_empty() {
            return Ok((items_new, 0, skipped_plan));
        }

        // L1fix: 批量嵌入直取向量 — 不再走"预热+逐条缓存取回"
        let texts: Vec<String> = plan.iter().map(|p| p.content.clone()).collect();
        let vecs = vl.embed_batch_vecs(&texts)?;
        let mut embedded: Vec<(usize, Vec<f64>)> = Vec::with_capacity(plan.len());
        for (i, e) in vecs.into_iter().enumerate() {
            if e.len() == EMBEDDING_DIM {
                embedded.push((i, e));
            }
        }
        // 9/12修复: 批量路径的空向量(长文本批超60s/内存门延迟)退回单条embed_passage(30s内,
        // 慢但完整) — 此前"一空拒整批"在长文本夜=重试死锁零进展; 单条也空才是真死, 走下方契约
        if embedded.len() < plan.len() {
            let mut got = vec![false; plan.len()];
            for (i, _) in &embedded {
                got[*i] = true;
            }
            for i in 0..plan.len() {
                if !got[i] {
                    let e = vl.embed_passage(&texts[i]).unwrap_or_default();
                    if e.len() == EMBEDDING_DIM {
                        embedded.push((i, e));
                    }
                }
            }
            embedded.sort_by_key(|(i, _)| *i);
        }
        // L1迁移教训(00:14事故): ONNX熔断窗口会产生空向量 — 空嵌入=批次整体拒绝,
        // 不写入不记账(此前空向量被误计为deduped, 1231篇假完成)。幂等设计让整批重试零成本。
        if embedded.len() < plan.len() {
            return Err(format!(
                "embedding degraded: {}/{} chunks got empty vectors (ONNX disabled/busy) — nothing written, retry the batch later",
                plan.len() - embedded.len(), plan.len()
            ));
        }

        // 单事务写入 + HNSW
        let inserted = {
            let mut conn = self.conn.lock();
            let tx = conn.transaction().map_err(|e| e.to_string())?;
            let mut n = 0usize;
            for (i, emb) in &embedded {
                let p = &plan[*i];
                tx.execute(
                    "INSERT OR REPLACE INTO library_chunks(item_id, chunk_no, content, content_hash, embedding) VALUES(?,?,?,?,?)",
                    params![p.item_id, p.chunk_no, p.content, p.hash, VectorLayer::embedding_to_blob(emb)],
                )
                .map_err(|e| e.to_string())?;
                n += 1;
            }
            tx.commit().map_err(|e| e.to_string())?;
            n
        };
        let added = {
            let mut idx = self.hnsw.write();
            let mut added = 0usize;
            for (i, emb) in &embedded {
                let p = &plan[*i];
                let cid: Option<i64> = self
                    .conn
                    .lock()
                    .query_row(
                        "SELECT id FROM library_chunks WHERE item_id=?1 AND chunk_no=?2",
                        params![p.item_id, p.chunk_no],
                        |r| r.get(0),
                    )
                    .ok();
                if let Some(id) = cid {
                    idx.insert(id as u64, emb.clone());
                    added += 1;
                }
            }
            added
        };
        // 图快照按新增量节流落盘; 没赶上落盘的块下次启动逐个补插
        if snapshot_due(&self.unsaved, added) {
            self.unsaved.store(0, Ordering::Relaxed);
            if let Err(e) = self.save_hnsw_snapshot() {
                tracing::warn!("[Library] HNSW snapshot not saved: {}", e);
            }
        }
        // deduped=计划阶段已存在被跳过的数(真实去重); inserted必然==plan.len()(空嵌入已整批拒绝)
        Ok((items_new, inserted, skipped_plan))
    }

    /// 检索: 向量knn(多取)→权限过滤→topK, 带provenance
    pub fn search(
        &self,
        user_id: &str,
        plan_level: &str,
        query: &str,
        k: usize,
    ) -> Result<Vec<LibraryHit>, String> {
        let vl = self.vector.as_ref().ok_or("embedding layer unavailable")?;
        let q = vl.embed_passage(query).unwrap_or_default();
        if q.len() != EMBEDDING_DIM {
            return self.search_keyword(user_id, plan_level, query, k);
        }
        let knn = { self.hnsw.read().search_knn(&q, (k * 3).max(20), 64) };

        let conn = self.conn.lock();
        // 权限集合: owner / ACL / public / entitled且套餐满足
        let mut allowed: HashSet<i64> = HashSet::new();
        let mut stmt = conn
            .prepare("SELECT id, visibility, plan_gate FROM library_collections")
            .map_err(|e| e.to_string())?;
        let cols: Vec<(i64, String, Option<String>)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|it| it.filter_map(|x| x.ok()).collect())
            .unwrap_or_default();
        drop(stmt);
        let mut acl_stmt = conn
            .prepare("SELECT collection_id FROM library_acls WHERE principal=?1")
            .map_err(|e| e.to_string())?;
        let acl_cols: Vec<i64> = acl_stmt
            .query_map(params![user_id], |r| r.get(0))
            .map(|it| it.filter_map(|x| x.ok()).collect())
            .unwrap_or_default();
        drop(acl_stmt);
        for c in &acl_cols {
            allowed.insert(*c);
        }
        for (id, vis, gate) in &cols {
            match vis.as_str() {
                "public" => {
                    allowed.insert(*id);
                }
                "entitled" => {
                    let g = gate.as_deref().unwrap_or("");
                    if g.is_empty() || plan_level == "enterprise" || plan_level == g {
                        allowed.insert(*id);
                    }
                }
                _ => {}
            }
        }
        let owner_cols: Vec<i64> = {
            let mut s = conn
                .prepare("SELECT id FROM library_collections WHERE owner=?1")
                .map_err(|e| e.to_string())?;
            s.query_map(params![user_id], |r| r.get(0))
                .map(|it| it.filter_map(|x| x.ok()).collect())
                .unwrap_or_default()
        };
        for c in &owner_cols {
            allowed.insert(*c);
        }

        let mut out: Vec<LibraryHit> = Vec::new();
        for (cid_u, score) in knn {
            if out.len() >= k {
                break;
            }
            let cid = cid_u as i64;
            let hit = conn.query_row(
                "SELECT c.id, c.chunk_no, c.content, c.item_id, i.title, i.client_ref, i.source_meta, i.collection_id
                 FROM library_chunks c JOIN library_items i ON c.item_id=i.id WHERE c.id=?1",
                params![cid],
                |r| {
                    Ok(LibraryHit {
                        chunk_id: r.get(0)?, chunk_no: r.get(1)?, content: r.get(2)?,
                        item_id: r.get(3)?, title: r.get(4)?, client_ref: r.get(5)?,
                        source_meta: r.get(6)?, collection_id: r.get(7)?,
                        score: (score * 10000.0).round() / 10000.0,
                    })
                },
            );
            if let Ok(h) = hit {
                if allowed.contains(&h.collection_id) {
                    out.push(h);
                }
            }
        }
        Ok(out)
    }

    /// L1权限v2: 收集请求 — 全体用户可提, owner处理(accept/reject)
    pub fn create_request(
        &self,
        user_id: &str,
        title: &str,
        url: Option<&str>,
        note: Option<&str>,
    ) -> Result<i64, String> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO library_requests(user_id, title, url, note, status, created_at) VALUES(?,?,?,?,'pending',?)",
            params![user_id, title, url, note, chrono::Utc::now().timestamp()],
        ).map_err(|e| e.to_string())?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_requests(&self, status: Option<&str>) -> Vec<serde_json::Value> {
        let conn = self.conn.lock();
        let sql = match status {
            Some(_s) => "SELECT id, user_id, title, url, note, status, created_at, handled_at, handler_note FROM library_requests WHERE status=?1 ORDER BY id DESC LIMIT 100",
            None => "SELECT id, user_id, title, url, note, status, created_at, handled_at, handler_note FROM library_requests ORDER BY id DESC LIMIT 100",
        };
        let mut stmt = match conn.prepare(sql) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let map_row = |r: &rusqlite::Row| -> rusqlite::Result<serde_json::Value> {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?, "user_id": r.get::<_, String>(1)?,
                "title": r.get::<_, String>(2)?, "url": r.get::<_, Option<String>>(3)?,
                "note": r.get::<_, Option<String>>(4)?, "status": r.get::<_, String>(5)?,
                "created_at": r.get::<_, i64>(6)?, "handled_at": r.get::<_, Option<i64>>(7)?,
                "handler_note": r.get::<_, Option<String>>(8)?,
            }))
        };
        match &status {
            Some(s) => stmt
                .query_map(params![s], map_row)
                .map(|it| it.filter_map(|x| x.ok()).collect())
                .unwrap_or_default(),
            None => stmt
                .query_map([], map_row)
                .map(|it| it.filter_map(|x| x.ok()).collect())
                .unwrap_or_default(),
        }
    }

    /// 处理请求: only_owner校验在handler层; accept时可选直接灌装一条(item入库)
    pub fn handle_request(
        &self,
        request_id: i64,
        action: &str,
        handler_note: Option<&str>,
    ) -> Result<(), String> {
        if !matches!(action, "accepted" | "rejected") {
            return Err("action must be accepted|rejected".into());
        }
        let conn = self.conn.lock();
        let n = conn.execute(
            "UPDATE library_requests SET status=?1, handled_at=?2, handler_note=?3 WHERE id=?4 AND status='pending'",
            params![action, chrono::Utc::now().timestamp(), handler_note, request_id],
        ).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("request not found or already handled".into());
        }
        Ok(())
    }

    pub fn pending_request_count(&self) -> i64 {
        self.conn
            .lock()
            .query_row(
                "SELECT COUNT(*) FROM library_requests WHERE status='pending'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    pub fn set_collection_visibility(
        &self,
        collection_id: i64,
        visibility: &str,
    ) -> Result<(), String> {
        if !matches!(visibility, "private" | "entitled" | "public") {
            return Err("visibility must be private|entitled|public".into());
        }
        let conn = self.conn.lock();
        let n = conn
            .execute(
                "UPDATE library_collections SET visibility=?1 WHERE id=?2",
                params![visibility, collection_id],
            )
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("collection not found".into());
        }
        Ok(())
    }

    /// L1fix: 词面回退检索 — ONNX降级时不瘫
    fn search_keyword(
        &self,
        user_id: &str,
        plan_level: &str,
        query: &str,
        k: usize,
    ) -> Result<Vec<LibraryHit>, String> {
        let conn = self.conn.lock();
        let allowed = Self::allowed_collections(&conn, user_id, plan_level);
        let words: Vec<&str> = query
            .split_whitespace()
            .filter(|w| w.chars().count() >= 2)
            .collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let like = format!("%{}%", words[0]);
        let mut stmt = conn.prepare(
            "SELECT c.id, c.chunk_no, c.content, c.item_id, i.title, i.client_ref, i.source_meta, i.collection_id
             FROM library_chunks c JOIN library_items i ON c.item_id=i.id
             WHERE c.content LIKE ?1 LIMIT ?2",
        ).map_err(|e| e.to_string())?;
        let rows: Vec<LibraryHit> = stmt
            .query_map(params![like, (k * 3) as i64], |r| {
                Ok(LibraryHit {
                    chunk_id: r.get(0)?,
                    chunk_no: r.get(1)?,
                    content: r.get(2)?,
                    item_id: r.get(3)?,
                    title: r.get(4)?,
                    client_ref: r.get(5)?,
                    source_meta: r.get(6)?,
                    collection_id: r.get(7)?,
                    score: 0.0,
                })
            })
            .map(|it| it.filter_map(|x| x.ok()).collect())
            .unwrap_or_default();
        drop(stmt);
        Ok(rows
            .into_iter()
            .filter(|h| allowed.contains(&h.collection_id))
            .take(k)
            .collect())
    }

    fn allowed_collections(
        conn: &Connection,
        user_id: &str,
        plan_level: &str,
    ) -> std::collections::HashSet<i64> {
        use std::collections::HashSet;
        let mut allowed: HashSet<i64> = HashSet::new();
        let cols: Vec<(i64, String, Option<String>)> = conn
            .prepare("SELECT id, visibility, plan_gate FROM library_collections")
            .and_then(|mut s| {
                s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .map(|it| it.filter_map(|x| x.ok()).collect())
            })
            .unwrap_or_default();
        for (id, vis, gate) in &cols {
            match vis.as_str() {
                "public" => {
                    allowed.insert(*id);
                }
                "entitled" => {
                    let g = gate.as_deref().unwrap_or("");
                    if g.is_empty() || plan_level == "enterprise" || plan_level == g {
                        allowed.insert(*id);
                    }
                }
                _ => {}
            }
        }
        if let Ok(mut s) = conn.prepare("SELECT collection_id FROM library_acls WHERE principal=?1")
        {
            if let Ok(it) = s.query_map(params![user_id], |r| r.get::<_, i64>(0)) {
                for id in it.filter_map(|x| x.ok()) {
                    allowed.insert(id);
                }
            }
        }
        if let Ok(mut s) = conn.prepare("SELECT id FROM library_collections WHERE owner=?1") {
            if let Ok(it) = s.query_map(params![user_id], |r| r.get::<_, i64>(0)) {
                for id in it.filter_map(|x| x.ok()) {
                    allowed.insert(id);
                }
            }
        }
        allowed
    }

    /// L1 MCP入口: 全局公共检索(仅public集合, 不过滤个人ACL — MCP层简化)
    pub fn search_public(&self, query: &str, k: usize) -> Result<Vec<LibraryHitPublic>, String> {
        let vl = self.vector.as_ref().ok_or("embedding layer unavailable")?;
        let q = vl.embed_passage(query)?;
        if q.len() != EMBEDDING_DIM {
            return Ok(Vec::new());
        }
        let knn = { self.hnsw.read().search_knn(&q, k, 64) };
        let conn = self.conn.lock();
        let mut out: Vec<LibraryHitPublic> = Vec::new();
        for (cid_u, score) in knn {
            if out.len() >= k {
                break;
            }
            let cid = cid_u as i64;
            // 只返回public集合的chunk
            let hit = conn.query_row(
                "SELECT c.content, c.chunk_no, i.title, COALESCE(i.client_ref,''), col.visibility
                 FROM library_chunks c
                 JOIN library_items i ON c.item_id=i.id
                 JOIN library_collections col ON i.collection_id=col.id
                 WHERE c.id=?1 AND col.visibility='public'",
                params![cid],
                |r| {
                    Ok(LibraryHitPublic {
                        content: r.get::<_, String>(0)?,
                        chunk_no: r.get(1)?,
                        title: r.get(2)?,
                        client_ref: r.get(3)?,
                        score: (score * 10000.0).round() / 10000.0,
                    })
                },
            );
            if let Ok(h) = hit {
                out.push(h);
            }
        }
        Ok(out)
    }

    pub fn chunk_count(&self) -> i64 {
        self.conn
            .lock()
            .query_row("SELECT COUNT(*) FROM library_chunks", [], |r| r.get(0))
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir() -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("epicode_library_{}_{}", std::process::id(), nonce))
    }

    #[test]
    fn data_directory_store_survives_reopen_and_restores_hnsw() {
        let root = temp_dir();
        let data_dir = root.join("data");
        let embedding = VectorLayer::embedding_to_blob(&vec![0.25; EMBEDDING_DIM]);

        let collection_id = {
            let library = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
            let collection_id = library
                .create_collection("owner", "shared", "private", None)
                .unwrap();
            let conn = library.conn.lock();
            conn.execute(
                "INSERT INTO library_items(client_ref, collection_id, title, source_meta, added_by, created_at)
                 VALUES(NULL, ?1, ?2, NULL, ?3, 1)",
                params![collection_id, "persisted item", "owner"],
            )
            .unwrap();
            let item_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO library_chunks(item_id, chunk_no, content, content_hash, embedding)
                 VALUES(?1, 0, ?2, 1, ?3)",
                params![item_id, "persisted chunk", embedding],
            )
            .unwrap();
            collection_id
        };

        assert!(data_dir.join("library.db").is_file());
        let reopened = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
        assert_eq!(
            reopened.collection_owner(collection_id).as_deref(),
            Some("owner")
        );
        assert_eq!(reopened.chunk_count(), 1);
        assert_eq!(reopened.hnsw.read().len(), 1);

        // 这次重开是整图重建, 重建结果已落盘 — 再开一次走快照, 不再重建
        drop(reopened);
        let again = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
        assert_eq!(
            again.hnsw_restore(),
            HnswRestore {
                from_snapshot: true,
                base: 1,
                replayed: 0,
            }
        );
        assert_eq!(again.hnsw.read().len(), 1);

        drop(again);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// 建库: 一个 collection + 一个 item, 返回 item_id
    fn seed(root: &std::path::Path) -> i64 {
        let library = LibraryStore::open_in_data_dir(&root.join("data"), None).unwrap();
        let collection_id = library
            .create_collection("owner", "shared", "private", None)
            .unwrap();
        let conn = library.conn.lock();
        conn.execute(
            "INSERT INTO library_items(client_ref, collection_id, title, source_meta, added_by, created_at)
             VALUES(NULL, ?1, 'item', NULL, 'owner', 1)",
            params![collection_id],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    /// 直接往 library_chunks 写带向量的块 — 绕过需要 ONNX 的 ingest, 走的是
    /// "快照之后库里多了行" 的路径
    fn add_chunks(library: &LibraryStore, item_id: i64, first_no: i64, n: i64) {
        let conn = library.conn.lock();
        for no in first_no..first_no + n {
            conn.execute(
                "INSERT INTO library_chunks(item_id, chunk_no, content, content_hash, embedding)
                 VALUES(?1, ?2, ?3, ?4, ?5)",
                params![
                    item_id,
                    no,
                    format!("chunk {}", no),
                    no,
                    VectorLayer::embedding_to_blob(&vec![0.25 + no as f64 * 0.01; EMBEDDING_DIM])
                ],
            )
            .unwrap();
        }
    }

    #[test]
    fn reopen_loads_the_graph_snapshot_and_replays_only_new_chunks() {
        let root = temp_dir();
        let data_dir = root.join("data");
        let item_id = seed(&root);
        {
            let library = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
            add_chunks(&library, item_id, 0, 3);
        }
        // 没有快照: 整图重建, 重建结果落盘
        {
            let library = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
            assert_eq!(library.hnsw_restore(), HnswRestore::default());
            assert_eq!(library.hnsw.read().len(), 3);
            add_chunks(&library, item_id, 3, 2);
        }
        // 再开: 3 个来自快照, 2 个补插
        let library = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
        assert_eq!(
            library.hnsw_restore(),
            HnswRestore {
                from_snapshot: true,
                base: 3,
                replayed: 2,
            }
        );
        assert_eq!(library.hnsw.read().len(), 5);
        assert_eq!(library.chunk_count(), 5);

        drop(library);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_damaged_snapshot_falls_back_to_a_rebuild_and_is_replaced() {
        let root = temp_dir();
        let data_dir = root.join("data");
        let item_id = seed(&root);
        {
            let library = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
            add_chunks(&library, item_id, 0, 3);
        }
        {
            let library = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
            assert!(!library.hnsw_restore().from_snapshot);
        }
        {
            let conn = Connection::open(data_dir.join("library.db")).unwrap();
            conn.execute(
                "UPDATE library_meta SET value=?1 WHERE key='hnsw_graph'",
                params![b"EPHNSW01garbage".to_vec()],
            )
            .unwrap();
        }
        let library = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
        assert_eq!(library.hnsw_restore(), HnswRestore::default());
        assert_eq!(library.hnsw.read().len(), 3);
        drop(library);

        // 坏快照已被重建结果覆盖
        let library = LibraryStore::open_in_data_dir(&data_dir, None).unwrap();
        assert_eq!(
            library.hnsw_restore(),
            HnswRestore {
                from_snapshot: true,
                base: 3,
                replayed: 0,
            }
        );
        drop(library);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn snapshot_is_written_only_after_enough_new_chunks() {
        let unsaved = AtomicUsize::new(0);
        assert!(!snapshot_due(&unsaved, HNSW_SAVE_EVERY - 1));
        assert!(!snapshot_due(&unsaved, 0));
        assert!(snapshot_due(&unsaved, 1));
        unsaved.store(0, Ordering::Relaxed);
        // 一次大灌装直接达标
        assert!(snapshot_due(&unsaved, HNSW_SAVE_EVERY));
    }

    #[test]
    fn data_directory_open_reports_unavailable_directory() {
        let root = temp_dir();
        std::fs::create_dir_all(&root).unwrap();
        let not_a_directory = root.join("not-a-directory");
        std::fs::write(&not_a_directory, b"file").unwrap();

        assert!(LibraryStore::open_in_data_dir(&not_a_directory, None).is_err());

        std::fs::remove_dir_all(root).unwrap();
    }
}
