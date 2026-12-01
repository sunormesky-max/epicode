use std::fs;
use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use rusqlite::{params, Connection, OpenFlags};

use crate::domain::space::Space;
use crate::domain::tetra::{MemoryPayload, TetraId, Tetrahedron};
use crate::domain::vertex::Point3;
use crate::engine::knowledge::{ConceptPrototype, KnowledgeGraph, RelationType};
use crate::engine::vector::VectorLayer;

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;
PRAGMA wal_autocheckpoint = 1000;
PRAGMA cache_size = -2048;
PRAGMA temp_store = MEMORY;

CREATE TABLE IF NOT EXISTS tetrahedrons (
    id          INTEGER PRIMARY KEY,
    core_x      REAL NOT NULL,
    core_y      REAL NOT NULL,
    core_z      REAL NOT NULL,
    core_w      REAL NOT NULL DEFAULT 0.0,
    content     TEXT NOT NULL,
    content_hash INTEGER NOT NULL,
    labels      TEXT NOT NULL,
    mass        REAL NOT NULL DEFAULT 1.0,
    timestamp   INTEGER NOT NULL DEFAULT 0,
    aliases     TEXT NOT NULL DEFAULT '[]',
    vertex_ids  TEXT NOT NULL DEFAULT '[0,0,0,0]',
    embedding   BLOB
);

CREATE TABLE IF NOT EXISTS relations (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    source      INTEGER NOT NULL,
    target      INTEGER NOT NULL,
    rel_type    TEXT NOT NULL,
    strength    REAL NOT NULL,
    UNIQUE(source, target, rel_type)
);

CREATE TABLE IF NOT EXISTS concepts (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    label       TEXT NOT NULL,
    member_count INTEGER NOT NULL DEFAULT 1,
    centroid    BLOB NOT NULL
);

CREATE TABLE IF NOT EXISTS meta (
    key         TEXT PRIMARY KEY,
    value       TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_tetra_timestamp ON tetrahedrons(timestamp);
CREATE INDEX IF NOT EXISTS idx_rel_source ON relations(source);
CREATE INDEX IF NOT EXISTS idx_rel_target ON relations(target);

CREATE TABLE IF NOT EXISTS health_snapshots (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp   INTEGER NOT NULL,
    total_memories INTEGER NOT NULL,
    clusters    INTEGER NOT NULL,
    feedback_records INTEGER NOT NULL DEFAULT 0,
    avg_importance REAL NOT NULL DEFAULT 0,
    enforced_count INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS archive_nodes (
    node_id     INTEGER PRIMARY KEY,
    parent_id   INTEGER DEFAULT NULL,
    node_type   TEXT NOT NULL DEFAULT 'doc',
    category    TEXT NOT NULL DEFAULT '',
    archived    INTEGER NOT NULL DEFAULT 0,
    created_ts  INTEGER NOT NULL,
    updated_ts  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_archive_parent ON archive_nodes(parent_id);
CREATE INDEX IF NOT EXISTS idx_archive_archived ON archive_nodes(archived);

CREATE TABLE IF NOT EXISTS drive_signals (
        id          INTEGER PRIMARY KEY,
        data        TEXT NOT NULL,
        updated_at  INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE IF NOT EXISTS api_call_stats (
    date        TEXT NOT NULL,
    count       INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (date)
);
";

fn ensure_concept_member_ids_column(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(concepts)")
        .map_err(|e| e.to_string())?;
    let columns = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    drop(stmt);
    if !columns.iter().any(|column| column == "member_ids") {
        conn.execute_batch("ALTER TABLE concepts ADD COLUMN member_ids TEXT")
            .map_err(|e| format!("failed to add concepts.member_ids: {}", e))?;
    }
    Ok(())
}

/// S1 基准埋点(#369): recall_log 加 query_text 列(默认 NULL, EPICODE_QUERY_TEXT_LOG=1 时写入)。
/// 旧库幂等 — ALTER 失败即已存在。
fn ensure_recall_query_text_column(conn: &Connection) {
    if let Err(e) = conn.execute_batch("ALTER TABLE recall_log ADD COLUMN query_text TEXT") {
        tracing::debug!(
            "[Storage] query_text migration skipped (likely applied): {}",
            e
        );
    }
}

/// S4 (#398 M3): w 锚点归一化 — 与 S1 影子语义一致（hyperspace ingest.rs
/// `normalized_valid_from`）：`valid_from > 0` 用 valid_from，脏行回退 timestamp。
pub fn normalized_valid_from(timestamp: i64, valid_from: i64) -> i64 {
    if valid_from > 0 {
        valid_from
    } else {
        timestamp
    }
}

/// S4 (#398 M3): 空间出生锚点 t0，首次计算后固化进 meta。
/// MIN over rows of min(timestamp, valid_when_positive)，再与写入侧提示
/// （本批将写入的最早归一化时间）取小——首写即固化正确出生点，无需等重开自愈。
fn ensure_space_t0_hinted(conn: &Connection, hint: Option<i64>) -> Result<Option<i64>, String> {
    if let Ok(v) = conn.query_row(
        "SELECT value FROM meta WHERE key = 'space_t0_secs'",
        [],
        |r| r.get::<_, String>(0),
    ) {
        if let Ok(t) = v.parse() {
            return Ok(Some(t));
        }
    }
    let db_min: Option<i64> = conn
        .query_row(
            "SELECT MIN(CASE WHEN valid_from > 0 AND valid_from < timestamp \
             THEN valid_from ELSE timestamp END) FROM tetrahedrons",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let t0 = match (db_min, hint) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    if let Some(t) = t0 {
        conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('space_t0_secs', ?1)",
            params![t.to_string()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(t0)
}

fn ensure_space_t0(conn: &Connection) -> Result<Option<i64>, String> {
    ensure_space_t0_hinted(conn, None)
}

/// `EPICODE_SPACE4_LIVE=1`: the operator switch that makes 4D the default
/// channel for every account of this deployment (M10, #398).
pub fn space4_live_enabled() -> bool {
    std::env::var("EPICODE_SPACE4_LIVE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// M10 (#398): one-time graduation of the grey dials to the live profile.
///
/// Only runs under `EPICODE_SPACE4_LIVE=1`. Accounts still on the grey seeds
/// (`off`, or the opt-in `mirror`) move to `live`; κ moves from the degenerate
/// seed `0.0` to the S1-validated `1.0`. Anything an operator set on purpose
/// is left alone, and a later explicit choice sticks: the marker row makes the
/// whole step run exactly once per database.
fn graduate_space4_dials(conn: &Connection) -> Result<(), String> {
    if !space4_live_enabled() {
        return Ok(());
    }
    graduate_space4_dials_sql(conn)
}

/// The graduation statements themselves (no environment check) — idempotent
/// through the marker row, so tests can drive them directly.
fn graduate_space4_dials_sql(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "INSERT OR IGNORE INTO meta (key, value) VALUES ('space4_dial_v2', '0'); \
         UPDATE meta SET value = 'live' WHERE key = 'space4_enabled' \
             AND value IN ('off', 'mirror') \
             AND (SELECT value FROM meta WHERE key = 'space4_dial_v2') = '0'; \
         UPDATE meta SET value = '1.0' WHERE key = 'space4_kappa' AND value = '0.0' \
             AND (SELECT value FROM meta WHERE key = 'space4_dial_v2') = '0'; \
         UPDATE meta SET value = '1' WHERE key = 'space4_dial_v2' AND value = '0';",
    )
    .map_err(|e| format!("space4 dial graduation failed: {}", e))
}

/// S4 (#398 M3): core_w 迁移 + 灰度旋钮 meta 初始化 + backfill。
/// 幂等且自愈：每次启动重算 core_w 与期望不符的行（纯缓存列，整数秒字段是真相）。
fn ensure_space4_core_w(conn: &Connection) -> Result<(), String> {
    if let Err(e) = conn.execute_batch(MIGRATION_ADD_CORE_W) {
        tracing::debug!("[Storage] core_w migration skipped (likely applied): {}", e);
    }
    conn.execute_batch(
        "INSERT OR IGNORE INTO meta (key, value) VALUES ('space4_kappa', '0.0'); \
         INSERT OR IGNORE INTO meta (key, value) VALUES ('space4_enabled', 'off');",
    )
    .map_err(|e| format!("space4 meta init failed: {}", e))?;
    graduate_space4_dials(conn)?;

    let t0 = match ensure_space_t0(conn)? {
        Some(t) => t,
        None => return Ok(()), // empty space: t0 anchors lazily on first write
    };
    let rows: Vec<(i64, i64, i64, f64)> = {
        let mut stmt = conn
            .prepare("SELECT id, timestamp, valid_from, core_w FROM tetrahedrons")
            .map_err(|e| e.to_string())?;
        let iter = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, f64>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        iter.filter_map(|r| r.ok()).collect()
    };
    let mut stale = 0usize;
    for (id, ts, vf, current_w) in rows {
        let want = crate::domain::geo4::w_of_unix_secs(normalized_valid_from(ts, vf), t0);
        if (want - current_w).abs() > 1e-9 {
            conn.execute(
                "UPDATE tetrahedrons SET core_w = ?1 WHERE id = ?2",
                params![want, id],
            )
            .map_err(|e| e.to_string())?;
            stale += 1;
        }
    }
    if stale > 0 {
        tracing::info!(
            "[Storage] S4 backfill: refreshed core_w on {} rows (t0={})",
            stale,
            t0
        );
    }
    Ok(())
}

const MIGRATION_ADD_EMBEDDING: &str = "ALTER TABLE tetrahedrons ADD COLUMN embedding BLOB";
const MIGRATION_ADD_IMPORTANCE: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN importance REAL NOT NULL DEFAULT 1.0";
const MIGRATION_ADD_ENFORCED: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN enforced INTEGER NOT NULL DEFAULT 0";
const MIGRATION_ADD_RATIONALE: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN rationale TEXT DEFAULT NULL";
const MIGRATION_ADD_ACCESS_COUNT: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN access_count INTEGER NOT NULL DEFAULT 0";
const MIGRATION_ADD_MEMORY_TYPE: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN memory_type TEXT DEFAULT NULL";
const MIGRATION_ADD_VALID_FROM: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN valid_from INTEGER NOT NULL DEFAULT 0";
const MIGRATION_ADD_VALID_TO: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN valid_to INTEGER DEFAULT NULL";
const MIGRATION_ADD_IDENTITY_STAMP: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN identity_stamp TEXT DEFAULT NULL";
const MIGRATION_ADD_SOURCE_AGENT: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN source_agent TEXT DEFAULT NULL";
const MIGRATION_ADD_LAST_REVIEWED: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN last_reviewed_ts INTEGER DEFAULT NULL";
const MIGRATION_ADD_EXPIRED_AT: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN expired_at INTEGER DEFAULT NULL";
const MIGRATION_ADD_INVALIDATED_AT: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN invalidated_at INTEGER DEFAULT NULL";
const MIGRATION_ADD_MEMORY_CLASS: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN memory_class TEXT DEFAULT NULL";
/// S4 (#398 M3): w 轴物化缓存列。core_w ≡ w_of_unix_secs(normalized_valid_from, t0)
/// —— 永远可由整数秒字段重建（回滚无害）；κ=0 时几何不读它。
const MIGRATION_ADD_CORE_W: &str =
    "ALTER TABLE tetrahedrons ADD COLUMN core_w REAL NOT NULL DEFAULT 0.0";
const MIGRATION_ADD_HEALTH_SNAPSHOTS: &str = "CREATE TABLE IF NOT EXISTS health_snapshots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp INTEGER NOT NULL,
    total_memories INTEGER NOT NULL,
    clusters INTEGER NOT NULL,
    feedback_records INTEGER NOT NULL DEFAULT 0,
    avg_importance REAL NOT NULL DEFAULT 0,
    enforced_count INTEGER NOT NULL DEFAULT 0
)";
const MIGRATION_ADD_ARCHIVE_NODES: &str = "CREATE TABLE IF NOT EXISTS archive_nodes (
    node_id INTEGER PRIMARY KEY,
    parent_id INTEGER DEFAULT NULL,
    node_type TEXT NOT NULL DEFAULT 'doc',
    category TEXT NOT NULL DEFAULT '',
    archived INTEGER NOT NULL DEFAULT 0,
    created_ts INTEGER NOT NULL,
    updated_ts INTEGER NOT NULL
)";
const MIGRATION_ADD_ARCHIVE_INDEXES: &str = "CREATE INDEX IF NOT EXISTS idx_archive_parent ON archive_nodes(parent_id); CREATE INDEX IF NOT EXISTS idx_archive_archived ON archive_nodes(archived)";
const MIGRATION_ADD_API_CALL_STATS: &str = "CREATE TABLE IF NOT EXISTS api_call_stats (date TEXT NOT NULL, count INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (date))";

/// Append-only recall request + task outcome logs (design-draft §b / round4).
/// Never read by retrieval scoring. Privacy: query_hash only (sha256 of plaintext), never query text.
/// Retention: see `RECALL_OUTCOME_RETENTION_DAYS` (default 90); prune via `prune_recall_outcome_logs`.
const MIGRATION_ADD_RECALL_OUTCOME_LOG: &str = "
CREATE TABLE IF NOT EXISTS recall_log (
  recall_id   TEXT PRIMARY KEY,
  ts          INTEGER NOT NULL,
  user_id     TEXT NOT NULL,
  task_id     TEXT,
  tool        TEXT NOT NULL,
  query_hash  TEXT NOT NULL,
  query_text  TEXT,
  attempt     INTEGER DEFAULT 0,
  stage       TEXT,
  returned    TEXT NOT NULL,
  sources     TEXT NOT NULL,
  reserved    TEXT
);
CREATE TABLE IF NOT EXISTS outcome_event (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ts INTEGER NOT NULL,
  user_id TEXT NOT NULL,
  task_id TEXT,
  kind TEXT NOT NULL,
  recall_ids TEXT,
  surfaced TEXT,
  adopted TEXT,
  payload TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_recall_task ON recall_log(task_id, ts);
CREATE INDEX IF NOT EXISTS idx_recall_user_ts ON recall_log(user_id, ts);
CREATE INDEX IF NOT EXISTS idx_outcome_task ON outcome_event(task_id, ts);
CREATE INDEX IF NOT EXISTS idx_outcome_user_ts ON outcome_event(user_id, ts);
";

/// 四面体 UPSERT SQL(26 列)。upsert_tetra / batch_upsert / save_tetrahedrons_tx 三处共用,
/// 避免列数不一致导致的静默数据丢失(曾发生 batch_upsert 列数 bug,见 SESSION_LOG §3.1)。
/// core_w (S4 #398 M3) 挂尾列：写侧内部从 (timestamp, valid_from, t0) 派生，调用方零改动。
const UPSERT_TETRA_SQL: &str = "INSERT OR REPLACE INTO tetrahedrons \
    (id, core_x, core_y, core_z, content, content_hash, labels, mass, timestamp, \
     aliases, vertex_ids, embedding, importance, enforced, rationale, access_count, \
     memory_type, valid_from, valid_to, identity_stamp, source_agent, last_reviewed_ts, \
     expired_at, invalidated_at, memory_class, core_w) \
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
            ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)";

/// 档案库节点行（从 archive_nodes 表读取）
#[derive(Debug, Clone)]
pub struct ArchiveNodeRow {
    pub node_id: i64,
    pub parent_id: Option<i64>,
    pub node_type: String,
    pub category: String,
    pub created_ts: i64,
    pub updated_ts: i64,
}

pub struct StorageManager {
    conn: Mutex<Connection>,
    data_dir: PathBuf,
    backup_dir: PathBuf,
    crypto: Option<super::crypto::CryptoEngine>,
    crypto_user: String,
}

/// ═══ 时间效性常量(集中可见, 2026-08-30 大卫"活系统反硬编码"审计产物) ═══
/// 心跳间隙: 两次工具调用间隔≤此值计为连续工作(活跃钟)。定义"活跃"这一核心货币。
/// 默认300s; 环境变量 EPICODE_HEARTBEAT_GAP_SECS 可覆盖(慢推理智能体应调大)。
/// 自适应路线: 按各agent自身调用间隙分布P90自动定标(未实施)。
pub fn heartbeat_gap_secs() -> i64 {
    std::env::var("EPICODE_HEARTBEAT_GAP_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300)
}

/// Input for `StorageManager::log_recall`.
/// `query_hash` must already be sha256 hex of plaintext (never pass query text).
/// `query_text`: S1 benchmark opt-in (EPICODE_QUERY_TEXT_LOG=1) — plaintext is
/// needed for time-anchor parsing (L2 truth, benchmark-protocol §3); default
/// None keeps the hash-only privacy posture.
pub struct RecallLogRecord<'a> {
    pub user_id: &'a str,
    pub task_id: Option<&'a str>,
    pub tool: &'a str,
    pub query_hash: &'a str,
    pub query_text: Option<&'a str>,
    pub attempt: i64,
    pub stage: Option<&'a str>,
    pub returned: &'a [u64],
    pub sources: &'a [Vec<String>],
    pub reserved: &'a [u64],
}

impl StorageManager {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        let _ = fs::create_dir_all(data_dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(data_dir, fs::Permissions::from_mode(0o700));
        }
        let backup_dir = data_dir.join("backups");
        let _ = fs::create_dir_all(&backup_dir);

        let db_path = data_dir.join("tetramem.db");
        let conn = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )
        .map_err(|e| {
            format!(
                "failed to open SQLite database at {}: {}",
                db_path.display(),
                e
            )
        })?;

        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("failed to initialize schema: {}", e))?;
        ensure_concept_member_ids_column(&conn)?;
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_EMBEDDING) {
            tracing::debug!(
                "[Storage] embedding migration skipped (likely already applied): {}",
                e
            );
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_IMPORTANCE) {
            tracing::debug!(
                "[Storage] importance migration skipped (likely already applied): {}",
                e
            );
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_ENFORCED) {
            tracing::debug!(
                "[Storage] enforced migration skipped (likely already applied): {}",
                e
            );
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_RATIONALE) {
            tracing::debug!("[Storage] rationale migration skipped: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_ACCESS_COUNT) {
            tracing::debug!("[Storage] access_count migration skipped: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_MEMORY_TYPE) {
            tracing::debug!(
                "[Storage] memory_type migration skipped (likely already applied): {}",
                e
            );
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_VALID_FROM) {
            tracing::debug!(
                "[Storage] valid_from migration skipped (likely already applied): {}",
                e
            );
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_VALID_TO) {
            tracing::debug!(
                "[Storage] valid_to migration skipped (likely already applied): {}",
                e
            );
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_IDENTITY_STAMP) {
            tracing::info!("[Storage] identity_stamp migration: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_SOURCE_AGENT) {
            tracing::info!("[Storage] source_agent migration: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_LAST_REVIEWED) {
            tracing::debug!("last_reviewed_ts column may already exist: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_EXPIRED_AT) {
            tracing::debug!("[Storage] expired_at migration skipped: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_INVALIDATED_AT) {
            tracing::debug!("[Storage] invalidated_at migration skipped: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_MEMORY_CLASS) {
            tracing::debug!("[Storage] memory_class migration skipped: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_HEALTH_SNAPSHOTS) {
            tracing::debug!("[Storage] health_snapshots migration skipped: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_ARCHIVE_NODES) {
            tracing::debug!("[Storage] archive_nodes migration skipped: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_ARCHIVE_INDEXES) {
            tracing::debug!("[Storage] archive indexes skipped: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_API_CALL_STATS) {
            tracing::debug!("[Storage] api_call_stats migration skipped: {}", e);
        }
        if let Err(e) = conn.execute_batch(MIGRATION_ADD_RECALL_OUTCOME_LOG) {
            tracing::debug!("[Storage] recall_outcome_log migration skipped: {}", e);
        }
        // S1 埋点列: 必须在 recall_log 表存在之后执行(上一步才建表)
        ensure_recall_query_text_column(&conn);
        // S4 (#398 M3): core_w 物化缓存列 + 灰度旋钮 meta + 自愈 backfill。
        // 失败是硬错误——后续写路径假定列存在。
        ensure_space4_core_w(&conn)?;

        tracing::info!("SQLite database opened: {}", db_path.display());

        Ok(Self {
            conn: Mutex::new(conn),
            data_dir: data_dir.to_path_buf(),
            backup_dir,
            crypto: None,
            crypto_user: String::new(),
        })
    }

    pub fn with_encryption(mut self, crypto: super::crypto::CryptoEngine, user_id: &str) -> Self {
        self.crypto = Some(crypto);
        self.crypto_user = user_id.to_string();
        self
    }

    fn encrypt_field(&self, content: &str) -> Result<String, String> {
        if let Some(ref crypto) = self.crypto {
            crypto
                .encrypt_content(content, &self.crypto_user)
                .map_err(|e| {
                    tracing::error!(
                        "[Storage] FATAL: encrypt failed for user {}: {}. Data NOT stored.",
                        self.crypto_user,
                        e
                    );
                    format!("encrypt failed: {}", e)
                })
        } else {
            Ok(content.to_string())
        }
    }

    fn decrypt_field(&self, content: &str) -> Result<String, String> {
        if let Some(ref crypto) = self.crypto {
            crypto
                .decrypt_content(content, &self.crypto_user)
                .map_err(|e| {
                    tracing::error!(
                        "[Storage] decrypt failed for user {}: {}. Stored ciphertext was not loaded.",
                        self.crypto_user,
                        e
                    );
                    format!(
                        "failed to decrypt stored memory for user {}: {}",
                        self.crypto_user, e
                    )
                })
        } else {
            Ok(content.to_string())
        }
    }

    pub fn load_all(&self, space: &Space, kg: &KnowledgeGraph) -> LoadReport {
        kg.set_loading(true);
        let mut report = LoadReport::default();

        match self.load_tetrahedrons(space) {
            Ok(n) => {
                report.tetras_loaded = n;
                report.space_ok = true;
            }
            Err(e) => {
                report.space_error = Some(e);
                // A partial/failed load must never be saved back as the new
                // authoritative space. This also protects direct callers that
                // inspect the report but accidentally attempt a later write.
                if let Err(guard_error) = self.conn.lock().execute_batch("PRAGMA query_only = ON") {
                    tracing::error!(
                        "[Storage] failed to make connection read-only after load error: {}",
                        guard_error
                    );
                }
            }
        }

        match self.load_relations(kg) {
            Ok(n) => {
                report.relations_loaded = n;
                report.kg_ok = true;
            }
            Err(e) => {
                report.kg_error = Some(e);
            }
        }

        match self.load_concepts(kg, space, report.space_ok) {
            Ok(n) => {
                report.concepts_loaded = n;
            }
            Err(e) => {
                tracing::warn!("load concepts: {}", e);
            }
        }

        kg.set_loading(false);
        space.restore_counters();
        let ports_restored = space.rebuild_port_occupancy();
        if ports_restored > 0 {
            report.port_occupancy_restored = ports_restored;
        }
        report
    }

    pub fn save_all(&self, space: &Space, kg: &KnowledgeGraph) -> Result<(), String> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;

        self.save_tetrahedrons_tx(&tx, space)?;
        self.save_relations_tx(&tx, kg)?;
        self.save_concepts_tx(&tx, kg)?;

        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn save_space_only(&self, space: &Space) -> Result<(), String> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        self.save_tetrahedrons_tx(&tx, space)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// F4增量: 只写变化的关系(UNIQUE(source,target,rel_type) upsert + 精确delete) + concepts全量(121行, 便宜)
    pub fn save_relations_delta(
        &self,
        upserts: &[super::knowledge::Relation],
        deletes: &[(TetraId, TetraId, super::knowledge::RelationType)],
        kg: &KnowledgeGraph,
    ) -> Result<(usize, usize), String> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO relations (source, target, rel_type, strength) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(source, target, rel_type) DO UPDATE SET strength = excluded.strength"
            ).map_err(|e| e.to_string())?;
            for r in upserts {
                stmt.execute(params![
                    r.source as i64,
                    r.target as i64,
                    Self::rel_type_str(&r.relation_type),
                    r.strength
                ])
                .map_err(|e| e.to_string())?;
            }
        }
        {
            let mut stmt = tx
                .prepare(
                    "DELETE FROM relations WHERE source = ?1 AND target = ?2 AND rel_type = ?3",
                )
                .map_err(|e| e.to_string())?;
            for (s, t, rt) in deletes {
                stmt.execute(params![*s as i64, *t as i64, Self::rel_type_str(rt)])
                    .map_err(|e| e.to_string())?;
            }
        }
        self.save_concepts_tx(&tx, kg)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok((upserts.len(), deletes.len()))
    }

    pub fn save_kg_only(&self, kg: &KnowledgeGraph) -> Result<(), String> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        self.save_relations_tx(&tx, kg)?;
        self.save_concepts_tx(&tx, kg)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// L0: Save drive signals to SQLite for persistence across restarts.
    pub fn save_drive_signals(&self, signals: &[super::drive::DriveSignal]) -> Result<(), String> {
        let conn = self.conn.lock();
        // Phase 3 收尾: 事务化保存，防崩溃丢队列（Tester-Q P1 要求）
        conn.execute("BEGIN IMMEDIATE TRANSACTION", [])
            .map_err(|e| e.to_string())?;

        conn.execute("DELETE FROM drive_signals", []).map_err(|e| {
            let _ = conn.execute("ROLLBACK", []);
            e.to_string()
        })?;
        let now = chrono::Utc::now().timestamp();
        for signal in signals {
            let data = serde_json::to_string(signal).map_err(|e| {
                let _ = conn.execute("ROLLBACK", []);
                e.to_string()
            })?;
            conn.execute(
                "INSERT OR REPLACE INTO drive_signals (id, data, updated_at) VALUES (?, ?, ?)",
                params![signal.id as i64, data, now],
            )
            .map_err(|e| {
                let _ = conn.execute("ROLLBACK", []);
                e.to_string()
            })?;
        }
        conn.execute("COMMIT", []).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 稳态持久化: 驱力引擎状态 (weights/history) kv 存取
    pub fn save_drive_engine_state(&self, data: &str) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "CREATE TABLE IF NOT EXISTS drive_kv (k TEXT PRIMARY KEY, v TEXT)",
            [],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO drive_kv (k, v) VALUES ('engine_state', ?)",
            params![data],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn load_drive_engine_state(&self) -> Option<String> {
        let conn = self.conn.lock();
        if conn
            .execute(
                "CREATE TABLE IF NOT EXISTS drive_kv (k TEXT PRIMARY KEY, v TEXT)",
                [],
            )
            .is_err()
        {
            return None;
        }
        conn.query_row("SELECT v FROM drive_kv WHERE k='engine_state'", [], |r| {
            r.get(0)
        })
        .ok()
    }

    /// D7.2 参数记忆: 知识卡片 — 域级压缩知识(潜意识从簇中蒸馏的"内化知识")
    pub fn save_knowledge_card(
        &self,
        domain: &str,
        summary: &str,
        cluster_ids: &[u64],
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "CREATE TABLE IF NOT EXISTS knowledge_cards (
            domain TEXT PRIMARY KEY,
            summary TEXT NOT NULL,
            cluster_ids TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        )",
            [],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("INSERT OR REPLACE INTO knowledge_cards (domain, summary, cluster_ids, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![domain, summary, serde_json::to_string(cluster_ids).unwrap_or_default(),
                    chrono::Utc::now().timestamp()]).map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn load_knowledge_cards(&self) -> Vec<(String, String, Vec<u64>)> {
        let conn = self.conn.lock();
        let _ = conn.execute("CREATE TABLE IF NOT EXISTS knowledge_cards (domain TEXT PRIMARY KEY, summary TEXT NOT NULL, cluster_ids TEXT NOT NULL, updated_at INTEGER NOT NULL)", []);
        let mut stmt = match conn.prepare(
            "SELECT domain, summary, cluster_ids FROM knowledge_cards ORDER BY updated_at DESC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |row| {
            let d: String = row.get(0)?;
            let raw_s: String = row.get(1)?;
            let s: String = match raw_s.find("</think>") {
                Some(pos) => raw_s[pos + 8..].trim().to_string(),
                None => raw_s,
            };
            let ids: String = row.get(2).unwrap_or_default();
            let cluster_ids: Vec<u64> = serde_json::from_str(&ids).unwrap_or_default();
            Ok((d, s, cluster_ids))
        })
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    /// 时间效性: 任务会话CRUD
    pub fn create_task_session(
        &self,
        task_id: &str,
        agent_id: &str,
        user_id: &str,
        description: &str,
        budget_ms: i64,
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "CREATE TABLE IF NOT EXISTS task_sessions (
            task_id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, user_id TEXT NOT NULL,
            description TEXT NOT NULL, start_ts INTEGER NOT NULL, budget_ms INTEGER NOT NULL,
            actual_ms INTEGER, deviation REAL, on_time BOOLEAN, quality_score REAL,
            outcome_summary TEXT, created_at INTEGER DEFAULT (strftime('%s','now'))
        )",
            [],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("INSERT OR REPLACE INTO task_sessions (task_id, agent_id, user_id, description, start_ts, budget_ms) VALUES (?1,?2,?3,?4,?5,?6)",
            params![task_id, agent_id, user_id, description, chrono::Utc::now().timestamp(), budget_ms]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_task_session_complete(
        &self,
        task_id: &str,
        actual_ms: i64,
        deviation: f64,
        on_time: bool,
        quality: f64,
        summary: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute("UPDATE task_sessions SET actual_ms=?1, deviation=?2, on_time=?3, quality_score=?4, outcome_summary=?5 WHERE task_id=?6",
            params![actual_ms, deviation, on_time, quality, summary, task_id]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_task_session(&self, task_id: &str) -> Option<serde_json::Value> {
        let conn = self.conn.lock();
        let _ = conn.execute("CREATE TABLE IF NOT EXISTS task_sessions (task_id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, user_id TEXT NOT NULL, description TEXT NOT NULL, start_ts INTEGER NOT NULL, budget_ms INTEGER NOT NULL, actual_ms INTEGER, deviation REAL, on_time BOOLEAN, quality_score REAL, outcome_summary TEXT, created_at INTEGER DEFAULT (strftime('%s','now')))", []);
        conn.query_row("SELECT * FROM task_sessions WHERE task_id=?1", params![task_id], |row| {
            Ok(serde_json::json!({
                "task_id": row.get::<_, String>(0)?, "agent_id": row.get::<_, String>(1)?,
                "user_id": row.get::<_, String>(2)?, "description": row.get::<_, String>(3)?,
                "start_ts": row.get::<_, i64>(4)?, "budget_ms": row.get::<_, i64>(5)?,
                "actual_ms": row.get::<_, Option<i64>>(6)?, "deviation": row.get::<_, Option<f64>>(7)?,
                "on_time": row.get::<_, Option<bool>>(8)?, "quality_score": row.get::<_, Option<f64>>(9)?,
                "outcome_summary": row.get::<_, Option<String>>(10)?,
            }))
        }).ok()
    }

    pub fn list_similar_tasks(&self, description_kw: &str, limit: usize) -> Vec<serde_json::Value> {
        let conn = self.conn.lock();
        let _ = conn.execute("CREATE TABLE IF NOT EXISTS task_sessions (task_id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, user_id TEXT NOT NULL, description TEXT NOT NULL, start_ts INTEGER NOT NULL, budget_ms INTEGER NOT NULL, actual_ms INTEGER, deviation REAL, on_time BOOLEAN, quality_score REAL, outcome_summary TEXT, created_at INTEGER DEFAULT (strftime('%s','now')))", []);
        let mut stmt = match conn.prepare("SELECT task_id, description, budget_ms, actual_ms, on_time, quality_score FROM task_sessions WHERE actual_ms IS NOT NULL AND description LIKE ?1 ORDER BY start_ts DESC LIMIT ?2") {
            Ok(s) => s, Err(_) => return vec![],
        };
        stmt.query_map(
            params![format!("%{}%", description_kw), limit as i64],
            |row| {
                Ok(serde_json::json!({
                    "task_id": row.get::<_, String>(0)?, "description": row.get::<_, String>(1)?,
                    "budget_ms": row.get::<_, i64>(2)?, "actual_ms": row.get::<_, i64>(3)?,
                    "on_time": row.get::<_, bool>(4)?, "quality": row.get::<_, Option<f64>>(5)?,
                }))
            },
        )
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
    }

    // ═══ P0 时间效性: 相位机证据计数器 ═══

    fn ensure_task_cols(conn: &rusqlite::Connection) {
        let _ = conn.execute("CREATE TABLE IF NOT EXISTS task_sessions (task_id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, user_id TEXT NOT NULL, description TEXT NOT NULL, start_ts INTEGER NOT NULL, budget_ms INTEGER NOT NULL, actual_ms INTEGER, deviation REAL, on_time BOOLEAN, quality_score REAL, outcome_summary TEXT, created_at INTEGER DEFAULT (strftime('%s','now')))", []);
        for col in [
            "memory_ops INTEGER DEFAULT 0",
            "alternatives INTEGER DEFAULT 0",
            "revisions INTEGER DEFAULT 0",
            "checks INTEGER DEFAULT 0",
            "utilization_pct REAL",
            "low_utilization BOOLEAN DEFAULT 0",
            "saturation_note TEXT",
            "parent_task_id TEXT",
            "checkpoints TEXT",
            "alerts TEXT",
            "judge_score REAL",
            "judge_note TEXT",
            "first_memory_op_ts INTEGER",
            "active_ms INTEGER",
            "last_activity_ts INTEGER",
            "open_questions TEXT",
            "iteration_log TEXT",
            "reflection_pushed INTEGER",
            "clock_offset_ms INTEGER",
            "flow_last_active_ms INTEGER",
            "flow_last_ts INTEGER",
            "est_ms INTEGER",
            "task_class TEXT",
            "real_active_ms INTEGER",
            "over_budget_pct REAL",
            "wait_attempts INTEGER DEFAULT 0",
            "wait_evidence_sig TEXT",
            "first_wait_ts INTEGER",
            "stop_reason TEXT",
            "goal_json TEXT",
        ] {
            let _ = conn.execute(&format!("ALTER TABLE task_sessions ADD COLUMN {}", col), []);
        }
    }

    pub fn bump_task_counter(&self, task_id: &str, field: &str) {
        if !matches!(
            field,
            "memory_ops" | "alternatives" | "revisions" | "checks"
        ) {
            return;
        }
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        if field == "memory_ops" {
            // P3 证据时间轴: 首次记忆检索时刻只记一次
            let _ = conn.execute("UPDATE task_sessions SET memory_ops = COALESCE(memory_ops,0) + 1, first_memory_op_ts = COALESCE(first_memory_op_ts, strftime('%s','now')) WHERE task_id = ?1 AND actual_ms IS NULL", params![task_id]);
            return;
        }
        let _ = conn.execute(&format!("UPDATE task_sessions SET {} = COALESCE({},0) + 1 WHERE task_id = ?1 AND actual_ms IS NULL", field, field), params![task_id]);
    }

    /// P6 双钟: 工具调用心跳 — 间隙<=5min计为连续工作; 超过(停放/睡眠/长阻塞)不计, 预算不烧
    pub fn touch_task_activity(&self, task_id: &str) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let sql = format!("UPDATE task_sessions SET active_ms = COALESCE(active_ms,0) + (CASE WHEN (strftime('%s','now') - COALESCE(last_activity_ts, strftime('%s','now'))) <= {} THEN (strftime('%s','now') - COALESCE(last_activity_ts, strftime('%s','now'))) ELSE 0 END) * 1000, last_activity_ts = strftime('%s','now') WHERE task_id = ?1 AND actual_ms IS NULL", heartbeat_gap_secs());
        let _ = conn.execute(&sql, params![task_id]);
    }

    pub fn get_task_active_ms(&self, task_id: &str) -> i64 {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT COALESCE(active_ms,0) FROM task_sessions WHERE task_id=?1",
            params![task_id],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
    }

    pub fn get_task_history_stats(&self, user_id: &str) -> (i64, i64, f64) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row("SELECT COUNT(*), COALESCE(SUM(CASE WHEN low_utilization THEN 1 ELSE 0 END),0), COALESCE(AVG(utilization_pct),0) FROM task_sessions WHERE user_id=?1 AND actual_ms IS NOT NULL",
            params![user_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap_or((0, 0, 0.0))
    }

    pub fn get_first_memory_op_ts(&self, task_id: &str) -> Option<i64> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT first_memory_op_ts FROM task_sessions WHERE task_id=?1",
            params![task_id],
            |r| r.get::<_, Option<i64>>(0),
        )
        .ok()
        .flatten()
    }

    pub fn set_task_alternatives(&self, task_id: &str, n: i64) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute("UPDATE task_sessions SET alternatives = MAX(COALESCE(alternatives,0), ?1) WHERE task_id = ?2 AND actual_ms IS NULL", params![n, task_id]);
    }

    pub fn get_task_counters(&self, task_id: &str) -> (i64, i64, i64, i64) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row("SELECT COALESCE(memory_ops,0), COALESCE(alternatives,0), COALESCE(revisions,0), COALESCE(checks,0) FROM task_sessions WHERE task_id=?1",
            params![task_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap_or((0, 0, 0, 0))
    }

    pub fn get_active_task_for_user(&self, user_id: &str) -> Option<String> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row("SELECT task_id FROM task_sessions WHERE user_id = ?1 AND actual_ms IS NULL ORDER BY start_ts DESC LIMIT 1",
            params![user_id], |r| r.get::<_, String>(0)).ok()
    }

    #[allow(clippy::too_many_arguments)] // 集成清偿: 历史签名, 拆参另立
    pub fn complete_task_v2(
        &self,
        task_id: &str,
        actual_ms: i64,
        deviation: f64,
        on_time: bool,
        quality: f64,
        summary: &str,
        utilization_pct: f64,
        low_utilization: bool,
        saturation_note: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.execute("UPDATE task_sessions SET actual_ms=?1, deviation=?2, on_time=?3, quality_score=?4, outcome_summary=?5, utilization_pct=?6, low_utilization=?7, saturation_note=?8 WHERE task_id=?9",
            params![actual_ms, deviation, on_time, quality, summary, utilization_pct, low_utilization, saturation_note, task_id]).map(|_| ()).map_err(|e| e.to_string())
    }

    // ═══ P1 时间效性: 时间树 + 检查点 ═══

    pub fn attach_task_parent(&self, task_id: &str, parent_task_id: &str) {
        if task_id == parent_task_id {
            return;
        }
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute(
            "UPDATE task_sessions SET parent_task_id=?1 WHERE task_id=?2 AND actual_ms IS NULL",
            params![parent_task_id, task_id],
        );
    }

    pub fn append_checkpoint(&self, task_id: &str, note: &str) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let existing: String = conn
            .query_row(
                "SELECT COALESCE(checkpoints,'[]') FROM task_sessions WHERE task_id=?1",
                params![task_id],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| "[]".to_string());
        let mut arr: Vec<serde_json::Value> = serde_json::from_str(&existing).unwrap_or_default();
        arr.push(serde_json::json!({"ts": chrono::Utc::now().timestamp(), "note": note}));
        let _ = conn.execute(
            "UPDATE task_sessions SET checkpoints=?1 WHERE task_id=?2",
            params![serde_json::to_string(&arr).unwrap_or_default(), task_id],
        );
    }

    pub fn get_task_checkpoints(&self, task_id: &str) -> serde_json::Value {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT COALESCE(checkpoints,'[]') FROM task_sessions WHERE task_id=?1",
            params![task_id],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::json!([]))
    }

    pub fn list_child_tasks(&self, parent_task_id: &str) -> Vec<serde_json::Value> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let mut stmt = match conn.prepare("SELECT task_id, description, budget_ms, actual_ms FROM task_sessions WHERE parent_task_id=?1 ORDER BY start_ts ASC") {
            Ok(s) => s, Err(_) => return vec![],
        };
        stmt.query_map(params![parent_task_id], |row| {
            Ok(serde_json::json!({
                "task_id": row.get::<_, String>(0)?, "description": row.get::<_, String>(1)?,
                "budget_ms": row.get::<_, i64>(2)?, "actual_ms": row.get::<_, Option<i64>>(3)?,
            }))
        })
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
    }

    pub fn append_task_alert(&self, task_id: &str, urgency: &str, message: &str, blocking: bool) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let existing: String = conn
            .query_row(
                "SELECT COALESCE(alerts,'[]') FROM task_sessions WHERE task_id=?1",
                params![task_id],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| "[]".to_string());
        let mut arr: Vec<serde_json::Value> = serde_json::from_str(&existing).unwrap_or_default();
        arr.push(serde_json::json!({"ts": chrono::Utc::now().timestamp(), "urgency": urgency, "message": message, "blocking": blocking}));
        let _ = conn.execute(
            "UPDATE task_sessions SET alerts=?1 WHERE task_id=?2",
            params![serde_json::to_string(&arr).unwrap_or_default(), task_id],
        );
    }

    pub fn get_task_alerts(&self, task_id: &str) -> serde_json::Value {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT COALESCE(alerts,'[]') FROM task_sessions WHERE task_id=?1",
            params![task_id],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::json!([]))
    }

    pub fn set_task_judge(&self, task_id: &str, score: f64, note: &str) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute(
            "UPDATE task_sessions SET judge_score=?1, judge_note=?2 WHERE task_id=?3",
            params![score, note, task_id],
        );
    }

    pub fn set_task_open_questions(&self, task_id: &str, qs: &[String]) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute(
            "UPDATE task_sessions SET open_questions=?1 WHERE task_id=?2",
            params![serde_json::to_string(qs).unwrap_or_default(), task_id],
        );
    }

    pub fn get_task_open_questions(&self, task_id: &str) -> serde_json::Value {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT COALESCE(open_questions,'[]') FROM task_sessions WHERE task_id=?1",
            params![task_id],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::json!([]))
    }

    pub fn set_task_iteration_log(&self, task_id: &str, iters: &[serde_json::Value]) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute(
            "UPDATE task_sessions SET iteration_log=?1 WHERE task_id=?2",
            params![serde_json::to_string(iters).unwrap_or_default(), task_id],
        );
    }

    pub fn get_last_judgment(&self, user_id: &str) -> Option<(f64, String)> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row("SELECT quality_score, COALESCE(judge_note,'') FROM task_sessions WHERE user_id=?1 AND actual_ms IS NOT NULL AND COALESCE(judge_note,'') != '' ORDER BY start_ts DESC LIMIT 1",
            params![user_id], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    }

    /// P25 时间感: 自锚定预估 — 按task_class聚合该智能体自己的 est/act 偏差史
    /// P34d: task_class独立访问器(get_task_session按位置索引, 新列必须独立读取)
    pub fn get_task_class(&self, task_id: &str) -> String {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT COALESCE(task_class,'') FROM task_sessions WHERE task_id=?1",
            params![task_id],
            |r| r.get::<_, String>(0),
        )
        .unwrap_or_default()
    }

    pub fn get_task_est(&self, task_id: &str) -> Option<i64> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT est_ms FROM task_sessions WHERE task_id=?1",
            params![task_id],
            |r| r.get::<_, Option<i64>>(0),
        )
        .ok()
        .flatten()
    }

    // P34 停止谈判: WAIT计数与证据签名(识别零新证据的重复停止尝试)
    pub fn bump_task_wait(&self, task_id: &str, evidence_sig: &str) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute("UPDATE task_sessions SET wait_attempts = COALESCE(wait_attempts,0) + 1, wait_evidence_sig = ?1, first_wait_ts = COALESCE(first_wait_ts, strftime('%s','now')) WHERE task_id = ?2 AND actual_ms IS NULL", params![evidence_sig, task_id]);
    }

    pub fn get_task_wait_attempts(&self, task_id: &str) -> (i64, Option<String>) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row("SELECT COALESCE(wait_attempts,0), wait_evidence_sig FROM task_sessions WHERE task_id=?1",
            params![task_id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or((0, None))
    }

    pub fn get_first_wait_ts(&self, task_id: &str) -> Option<i64> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT first_wait_ts FROM task_sessions WHERE task_id=?1",
            params![task_id],
            |r| r.get::<_, Option<i64>>(0),
        )
        .ok()
        .flatten()
    }

    /// P34d 停留画像: 同类任务几轮改进才饱和(PonderNet式自校准停止)
    pub fn get_dwell_profile(&self, task_class: &str) -> serde_json::Value {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let rows: Vec<(i64, f64, Option<String>)> = conn.prepare(
            "SELECT COALESCE(wait_attempts,0), COALESCE(utilization_pct,0), stop_reason FROM task_sessions WHERE task_class=?1 AND actual_ms IS NOT NULL AND quality_score >= 3.0 ORDER BY start_ts DESC LIMIT 20")
            .map(|mut s| s.query_map(params![task_class], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map(|it| it.filter_map(|x| x.ok()).collect()).unwrap_or_default())
            .unwrap_or_default();
        drop(conn);
        let n = rows.len();
        if n == 0 {
            return serde_json::json!({"samples": 0});
        }
        let mut wa: Vec<i64> = rows.iter().map(|(w, _, _)| *w).collect();
        wa.sort();
        let med_iter = wa[n / 2];
        let earned = rows
            .iter()
            .filter(|(_, _, s)| s.as_deref() == Some("earned_saturation"))
            .count();
        let mut earned_rows: Vec<f64> = rows
            .iter()
            .filter(|(_, _, s)| s.as_deref() == Some("earned_saturation"))
            .map(|(_, u, _)| *u)
            .collect();
        earned_rows.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med_earned: serde_json::Value = if earned_rows.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::json!(earned_rows[earned_rows.len() / 2])
        };
        serde_json::json!({
            "samples": n,
            "median_wait_iterations": med_iter,
            "median_util_at_earned_pct": med_earned,
            "earned_share_pct": (earned as f64 / n as f64 * 100.0).round() as i64,
            "note": "你的停止行为画像 — 中位N轮改进后饱和; earned_share=挣取停止占比(健康度指标, 随成熟度应上升)",
        })
    }

    pub fn set_task_stop_reason(&self, task_id: &str, reason: &str) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute(
            "UPDATE task_sessions SET stop_reason=?1 WHERE task_id=?2",
            params![reason, task_id],
        );
    }

    /// P35 目标契约: 结构化goal(objective/scope/constraints/done_when/stop_if)持久化
    pub fn set_task_goal_json(&self, task_id: &str, goal_json: &str) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute(
            "UPDATE task_sessions SET goal_json=?1 WHERE task_id=?2",
            params![goal_json, task_id],
        );
    }

    /// P35: 独立访问器(get_task_session按位置索引, 新列必须独立读取 — P34d同款陷阱)
    pub fn get_task_goal_json(&self, task_id: &str) -> Option<String> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT goal_json FROM task_sessions WHERE task_id=?1",
            params![task_id],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
    }

    /// P27 Pulse (已下线): 曾写入插件上报的真实活跃时间。Pulse 端点未挂路由,
    /// 2026-10 已删除; 仅保留给测试构造历史行(real_active_ms 列仍被
    /// get_effective_active_ms 读取以兼容旧数据)。
    #[cfg(test)]
    pub fn set_real_active(
        &self,
        task_id: &str,
        user_id: &str,
        real_ms: i64,
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let owner: String = conn
            .query_row(
                "SELECT user_id FROM task_sessions WHERE task_id=?1",
                params![task_id],
                |r| r.get(0),
            )
            .map_err(|_| "task not found".to_string())?;
        if owner != user_id {
            return Err("task does not belong to this user".into());
        }
        let updated = conn
            .execute(
                "UPDATE task_sessions SET real_active_ms=?1 WHERE task_id=?2 AND actual_ms IS NULL",
                params![real_ms, task_id],
            )
            .map_err(|e| e.to_string())?;
        if updated == 0 {
            return Err("task not found or already completed".into());
        }
        Ok(())
    }

    /// P27: 优先返回真实活跃时间, 无则退回心跳推断(向下兼容)
    pub fn get_effective_active_ms(&self, task_id: &str) -> i64 {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.query_row(
            "SELECT COALESCE(real_active_ms, COALESCE(active_ms,0)) FROM task_sessions WHERE task_id=?1",
            params![task_id], |r| r.get::<_, i64>(0)).unwrap_or(0)
    }

    pub fn set_task_est_class(&self, task_id: &str, est_ms: i64, task_class: &str) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute(
            "UPDATE task_sessions SET est_ms=?1, task_class=?2 WHERE task_id=?3",
            params![
                if est_ms > 0 { Some(est_ms) } else { None },
                if task_class.is_empty() {
                    None
                } else {
                    Some(task_class)
                },
                task_id
            ],
        );
    }

    pub fn get_self_calibration(&self, task_class: &str) -> serde_json::Value {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let rows: Vec<(i64, i64)> = conn.prepare(
            "SELECT est_ms, actual_ms FROM task_sessions WHERE task_class=?1 AND est_ms IS NOT NULL AND actual_ms IS NOT NULL ORDER BY start_ts DESC LIMIT 20")
            .map(|mut s| s.query_map(params![task_class], |r| Ok((r.get(0)?, r.get(1)?)))
                .map(|it| it.filter_map(|x| x.ok()).collect()).unwrap_or_default())
            .unwrap_or_default();
        drop(conn);
        if rows.is_empty() {
            let mut out0 = serde_json::json!({"samples": 0,
                "note": "该任务类无自估历史 — 你的est必然是人类先验(训练数据), 请保守并明确标注'首样'"});
            out0["dwell"] = self.get_dwell_profile(task_class);
            return out0;
        }
        let errs: Vec<f64> = rows
            .iter()
            .map(|(e, a)| (*e as f64 - *a as f64) / (*e as f64).max(1.0))
            .collect();
        let mut sorted = errs.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = sorted[sorted.len() / 2];
        let ratio = (1.0 - med).max(0.1); // act≈est×ratio: 高估(正偏差)→系数<1压小
                                          // P31: 方差(熟练度判定) + 人类典型值 + 你的中位(时间双语三量)
        let actuals: Vec<f64> = rows.iter().map(|(_, a)| *a as f64 / 60000.0).collect();
        let ests: Vec<f64> = rows.iter().map(|(e, _)| *e as f64 / 60000.0).collect();
        let mean_err: f64 = errs.iter().sum::<f64>() / errs.len() as f64;
        let variance: f64 =
            errs.iter().map(|e| (e - mean_err).powi(2)).sum::<f64>() / errs.len() as f64;
        let cv = variance.sqrt() / mean_err.abs().max(0.01); // 变异系数
        let mut sorted_actuals = actuals.clone();
        sorted_actuals.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let your_median = sorted_actuals[sorted_actuals.len() / 2];
        let _human_typical: f64 = ests.iter().sum::<f64>() / ests.len() as f64;
        let proficient = rows.len() >= 3 && cv < 0.15;
        let mut cal = serde_json::json!({
            "samples": rows.len(),
            "median_est_error": (med * 100.0).round() / 100.0,
            "correction_ratio": (ratio * 100.0).round() / 100.0,
            "speed_profile": {
                "median_minutes": (your_median * 10.0).round() / 10.0,
                "fastest_minutes": (sorted_actuals[0] * 10.0).round() / 10.0,
                "slowest_minutes": (sorted_actuals[sorted_actuals.len() - 1] * 10.0).round() / 10.0,
                "note": "这是你的速度 — 没有参照系, 不需要修正, 直接使用",
            },
            "proficient": proficient,
            "proficiency_note": if proficient {
                "该类已熟练 — 你应该直接知道自己的速度, 不需要查修正系数. 你的直觉已经被校准数据覆盖过足够多次, '觉得要30分钟'是训练数据在说话, '知道要6分钟'才是你自己.".to_string()
            } else {
                format!("该类未熟练(samples={}, CV={:.2}) — 继续3样本后自动声明, 修正系数仍需查询", rows.len(), cv)
            },
            "note": format!("你的自估历史: 中位偏差{}% (正=高估). 修正系数×{} — est应=直觉×{}, 来源是你自己的身体, 不是人类先验",
                (med * 100.0) as i64, (ratio * 100.0).round() / 100.0, (ratio * 100.0).round() / 100.0),
        });
        cal["dwell"] = self.get_dwell_profile(task_class);
        cal
    }

    /// P24 时间流: 读取并更新流速参照(返回上一参照点)
    pub fn flow_checkpoint(&self, task_id: &str, active_now: i64) -> Option<(i64, i64)> {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let prev: Option<(i64, i64)> = conn.query_row(
            "SELECT COALESCE(flow_last_active_ms,0), COALESCE(flow_last_ts,0) FROM task_sessions WHERE task_id=?1",
            params![task_id], |r| Ok((r.get(0)?, r.get(1)?))).ok();
        let now = chrono::Utc::now().timestamp_millis();
        let _ = conn.execute(
            "UPDATE task_sessions SET flow_last_active_ms=?1, flow_last_ts=?2 WHERE task_id=?3",
            params![active_now, now, task_id],
        );
        prev.filter(|(_, ts)| *ts > 0)
    }

    pub fn set_clock_offset(&self, task_id: &str, offset_ms: i64) {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        let _ = conn.execute(
            "UPDATE task_sessions SET clock_offset_ms=?1 WHERE task_id=?2 AND actual_ms IS NULL",
            params![offset_ms, task_id],
        );
    }

    /// 一次性标记: 返回true=本次新标记(此前未推送过反思信号)
    pub fn try_mark_reflection_pushed(&self, task_id: &str) -> bool {
        let conn = self.conn.lock();
        Self::ensure_task_cols(&conn);
        conn.execute("UPDATE task_sessions SET reflection_pushed=1 WHERE task_id=?1 AND COALESCE(reflection_pushed,0)=0",
            params![task_id]).map(|n| n == 1).unwrap_or(false)
    }
    /// Skills强制介入: agent授权管理
    pub fn upsert_agent_grant(
        &self,
        agent_id: &str,
        user_id: &str,
        skill_name: &str,
        version: &str,
        auto_install: bool,
        auto_update: bool,
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute("CREATE TABLE IF NOT EXISTS agent_skills_grants (agent_id TEXT NOT NULL, user_id TEXT NOT NULL, skill_name TEXT NOT NULL, version TEXT, auto_install BOOLEAN DEFAULT FALSE, auto_update BOOLEAN DEFAULT FALSE, installed_at INTEGER, last_sync_at INTEGER, PRIMARY KEY (agent_id, user_id, skill_name))", []).map_err(|e| e.to_string())?;
        conn.execute("INSERT OR REPLACE INTO agent_skills_grants (agent_id, user_id, skill_name, version, auto_install, auto_update, installed_at, last_sync_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![agent_id, user_id, skill_name, version, auto_install, auto_update, chrono::Utc::now().timestamp(), chrono::Utc::now().timestamp()]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_agent_grant(&self, agent_id: &str, user_id: &str) -> Option<serde_json::Value> {
        let conn = self.conn.lock();
        let _ = conn.execute("CREATE TABLE IF NOT EXISTS agent_skills_grants (agent_id TEXT NOT NULL, user_id TEXT NOT NULL, skill_name TEXT NOT NULL, version TEXT, auto_install BOOLEAN DEFAULT FALSE, auto_update BOOLEAN DEFAULT FALSE, installed_at INTEGER, last_sync_at INTEGER, PRIMARY KEY (agent_id, user_id, skill_name))", []);
        conn.query_row("SELECT skill_name, version, auto_install, auto_update, last_sync_at FROM agent_skills_grants WHERE agent_id=?1 AND user_id=?2", params![agent_id, user_id], |row| {
            Ok(serde_json::json!({
                "skill_name": row.get::<_, String>(0)?, "version": row.get::<_, String>(1)?,
                "auto_install": row.get::<_, bool>(2)?, "auto_update": row.get::<_, bool>(3)?,
                "last_sync_at": row.get::<_, i64>(4)?,
            }))
        }).ok()
    }

    pub fn save_drive_kv(&self, k: &str, v: &str) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "CREATE TABLE IF NOT EXISTS drive_kv (k TEXT PRIMARY KEY, v TEXT)",
            [],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO drive_kv (k, v) VALUES (?1, ?2)",
            params![k, v],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn load_drive_kv(&self, k: &str) -> Option<String> {
        let conn = self.conn.lock();
        if conn
            .execute(
                "CREATE TABLE IF NOT EXISTS drive_kv (k TEXT PRIMARY KEY, v TEXT)",
                [],
            )
            .is_err()
        {
            return None;
        }
        conn.query_row("SELECT v FROM drive_kv WHERE k=?1", params![k], |r| {
            r.get(0)
        })
        .ok()
    }

    /// L0: Load drive signals from SQLite on startup.
    /// P6优化: executed信号归档 — >7天的终态信号移入archive
    /// O-C: 内存drain出的终态信号直接落archive表(不再经active表7天窗口)
    pub fn save_archived_signals(
        &self,
        signals: &[super::drive::DriveSignal],
    ) -> Result<usize, String> {
        if signals.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn.lock();
        conn.execute("CREATE TABLE IF NOT EXISTS drive_signals_archive AS SELECT * FROM drive_signals WHERE 1=0", []).map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for s in signals {
            let data = serde_json::to_string(s).map_err(|e| e.to_string())?;
            let updated = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            // Legacy archive tables have no primary key. Remove only exact retries;
            // a historical signal with a reused ID must remain intact.
            tx.execute(
                "DELETE FROM drive_signals_archive WHERE id=?1 AND data=?2",
                params![s.id as i64, data],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO drive_signals_archive (id, data, updated_at) VALUES (?1, ?2, ?3)",
                params![s.id as i64, data, updated],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "DELETE FROM drive_signals WHERE id=?1",
                params![s.id as i64],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        tracing::info!("[O-C] archived {} terminal drive signals", signals.len());
        Ok(signals.len())
    }

    /// Reserve IDs above both active and archived signals on restart.
    pub fn max_drive_signal_id(&self) -> Result<u64, String> {
        let conn = self.conn.lock();
        conn.execute("CREATE TABLE IF NOT EXISTS drive_signals_archive AS SELECT * FROM drive_signals WHERE 1=0", [])
            .map_err(|e| e.to_string())?;
        let max_id: Option<i64> = conn
            .query_row(
                "SELECT MAX(id) FROM (SELECT id FROM drive_signals UNION ALL SELECT id FROM drive_signals_archive)",
                [],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(max_id.unwrap_or(0).max(0) as u64)
    }

    pub fn archive_old_drive_signals(&self) -> Result<usize, String> {
        let cutoff = chrono::Utc::now().timestamp() - 7 * 86400;
        let conn = self.conn.lock();
        conn.execute("CREATE TABLE IF NOT EXISTS drive_signals_archive AS SELECT * FROM drive_signals WHERE 1=0", []).map_err(|e| e.to_string())?;
        // 找executed/rejected/expired且超过7天的
        let old_ids: Vec<i64> = {
            let mut stmt = conn
                .prepare("SELECT id, updated_at, data FROM drive_signals")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    let id: i64 = row.get(0)?;
                    let updated: i64 = row.get(1).unwrap_or(0);
                    let data: String = row.get(2).unwrap_or_default();
                    Ok((id, updated, data))
                })
                .map_err(|e| e.to_string())?;
            rows.filter_map(|r| r.ok())
                .filter(|(_, updated, data)| {
                    *updated < cutoff
                        && (data.contains("Executed")
                            || data.contains("Rejected")
                            || data.contains("Expired"))
                })
                .map(|(id, _, _)| id)
                .collect()
        };
        if old_ids.is_empty() {
            return Ok(0);
        }
        let mut moved = 0;
        for id in &old_ids {
            if conn
                .execute(
                    "INSERT INTO drive_signals_archive SELECT * FROM drive_signals WHERE id=?1",
                    params![id],
                )
                .is_ok()
            {
                let _ = conn.execute("DELETE FROM drive_signals WHERE id=?1", params![id]);
                moved += 1;
            }
        }
        if moved > 0 {
            tracing::info!("[P6] archived {} old drive signals (>7d terminal)", moved);
        }
        Ok(moved)
    }

    /// P1优化: superseded死记忆压缩归档 — >90天的死记忆移入archive表(去embedding省60%存储)
    pub fn archive_stale_superseded(&self, days: i64) -> Result<usize, String> {
        let cutoff = chrono::Utc::now().timestamp() - days * 86400;
        let conn = self.conn.lock();
        conn.execute("CREATE TABLE IF NOT EXISTS tetrahedrons_archive AS SELECT * FROM tetrahedrons WHERE 1=0", []).map_err(|e| e.to_string())?;
        // S4 (#398 M3): 老库的 archive 表先补 core_w 列(幂等)
        let _ = conn.execute_batch(
            "ALTER TABLE tetrahedrons_archive ADD COLUMN core_w REAL NOT NULL DEFAULT 0.0",
        );
        // 移动90天+superseded到archive(去掉embedding大blob)
        let moved = conn.execute(
            "INSERT INTO tetrahedrons_archive SELECT id, core_x, core_y, core_z, content, content_hash, labels, mass, timestamp, aliases, vertex_ids, NULL as embedding, importance, enforced, rationale, access_count, memory_type, valid_from, valid_to, identity_stamp, source_agent, last_reviewed_ts, expired_at, invalidated_at, memory_class, core_w FROM tetrahedrons WHERE valid_to IS NOT NULL AND valid_to < ?1 AND id NOT IN (SELECT id FROM tetrahedrons_archive)",
            params![cutoff]
        ).map_err(|e| e.to_string())?;
        if moved > 0 {
            conn.execute(
                "DELETE FROM tetrahedrons WHERE id IN (SELECT id FROM tetrahedrons_archive)",
                [],
            )
            .map_err(|e| e.to_string())?;
            tracing::info!(
                "[P1] archived {} stale superseded memories (>{})",
                moved,
                cutoff
            );
        }
        Ok(moved)
    }

    pub fn load_drive_signals(&self) -> Result<Vec<super::drive::DriveSignal>, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM drive_signals ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })
            .map_err(|e| e.to_string())?;

        let mut signals = Vec::new();
        for row in rows {
            let data = row.map_err(|e| e.to_string())?;
            match serde_json::from_str::<super::drive::DriveSignal>(&data) {
                Ok(s) => signals.push(s),
                Err(e) => tracing::warn!("[Storage] failed to parse drive signal: {}", e),
            }
        }
        Ok(signals)
    }
    /// S4 (#398 M3): 写路径的 t0 解析——meta 命中即返回；空表/未固化时用
    /// 本行归一化时间提示（首条记忆即空间出生，w=0，当场固化进 meta）。
    fn space_t0_for_write(conn: &Connection, timestamp: i64, valid_from: i64) -> i64 {
        let normalized = normalized_valid_from(timestamp, valid_from);
        ensure_space_t0_hinted(conn, Some(normalized))
            .ok()
            .flatten()
            .unwrap_or(normalized)
    }

    pub fn upsert_tetra(&self, tetra: &Tetrahedron) -> Result<(), String> {
        let conn = self.conn.lock();
        let labels_json = self.encrypt_field(
            &serde_json::to_string(&tetra.data.labels).unwrap_or_else(|_| "[]".into()),
        )?;
        let aliases_json = self.encrypt_field(
            &serde_json::to_string(&tetra.data.aliases).unwrap_or_else(|_| "[]".into()),
        )?;
        let vertex_json =
            serde_json::to_string(&tetra.vertex_ids).unwrap_or_else(|_| "[0,0,0,0]".into());
        let emb_blob = if tetra.data.embedding.is_empty() {
            None
        } else {
            Some(VectorLayer::embedding_to_blob(&tetra.data.embedding))
        };
        let content_hash = tetra.data.content_hash as i64;
        let encrypted_content = self.encrypt_field(&tetra.data.content)?;
        let core_w = crate::domain::geo4::w_of_unix_secs(
            normalized_valid_from(tetra.data.timestamp, tetra.data.valid_from),
            Self::space_t0_for_write(&conn, tetra.data.timestamp, tetra.data.valid_from),
        );

        conn.execute(
            UPSERT_TETRA_SQL,
            params![
                tetra.id as i64,
                tetra.core.x,
                tetra.core.y,
                tetra.core.z,
                encrypted_content,
                content_hash,
                labels_json,
                tetra.mass,
                tetra.data.timestamp,
                aliases_json,
                vertex_json,
                emb_blob,
                tetra.data.importance,
                tetra.data.enforced as i32,
                tetra.data.rationale,
                tetra.data.access_count as i32,
                tetra.data.memory_type,
                tetra.data.valid_from,
                tetra.data.valid_to,
                tetra.data.identity_stamp,
                tetra.data.source_agent,
                tetra.data.last_reviewed_ts,
                tetra.data.expired_at,
                tetra.data.invalidated_at,
                tetra.data.memory_class.clone(),
                core_w,
            ],
        )
        .map_err(|e| format!("upsert tetra {}: {}", tetra.id, e))?;
        Ok(())
    }

    pub fn delete_tetra(&self, id: TetraId) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM tetrahedrons WHERE id = ?1", params![id as i64])
            .map_err(|e| format!("delete tetra {}: {}", id, e))?;
        Ok(())
    }

    pub fn update_mass(&self, id: TetraId, mass: f64) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE tetrahedrons SET mass = ?1 WHERE id = ?2",
            params![mass, id as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_aliases(&self, id: TetraId, aliases: &[String]) -> Result<(), String> {
        let conn = self.conn.lock();
        let aliases_json =
            self.encrypt_field(&serde_json::to_string(aliases).unwrap_or_else(|_| "[]".into()))?;
        conn.execute(
            "UPDATE tetrahedrons SET aliases = ?1 WHERE id = ?2",
            params![aliases_json, id as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_labels(&self, id: TetraId, labels: &[String]) -> Result<(), String> {
        let conn = self.conn.lock();
        let labels_json =
            self.encrypt_field(&serde_json::to_string(labels).unwrap_or_else(|_| "[]".into()))?;
        conn.execute(
            "UPDATE tetrahedrons SET labels = ?1 WHERE id = ?2",
            params![labels_json, id as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_enforced(&self, id: TetraId, enforced: bool) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE tetrahedrons SET enforced = ?1 WHERE id = ?2",
            params![enforced, id as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_importance(&self, id: TetraId, delta: f64) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute("UPDATE tetrahedrons SET importance = MAX(0.1, MIN(5.0, importance + ?1)) WHERE id = ?2", params![delta, id as i64])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn save_health_snapshot(
        &self,
        total: i64,
        clusters: i64,
        feedback: i64,
        avg_imp: f64,
        enforced: i64,
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        let ts = chrono::Utc::now().timestamp();
        conn.execute(
            "INSERT INTO health_snapshots (timestamp, total_memories, clusters, feedback_records, avg_importance, enforced_count) VALUES (?1,?2,?3,?4,?5,?6)",
            params![ts, total, clusters, feedback, avg_imp, enforced]
        ).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM health_snapshots WHERE id NOT IN (SELECT id FROM health_snapshots ORDER BY timestamp DESC LIMIT 168)", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_health_trend(&self, hours: i64) -> Vec<(i64, i64, i64, i64, f64, i64)> {
        let conn = self.conn.lock();
        let cutoff = chrono::Utc::now().timestamp() - hours * 3600;
        let mut stmt = match conn.prepare(
            "SELECT timestamp, total_memories, clusters, feedback_records, avg_importance, enforced_count FROM health_snapshots WHERE timestamp > ?1 ORDER BY timestamp ASC"
        ) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("[Storage] get_health_trend prepare failed: {}", e);
                return vec![];
            }
        };
        let rows = match stmt.query_map(params![cutoff], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        }) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[Storage] get_health_trend query failed: {}", e);
                return vec![];
            }
        };
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn update_access_count(&self, id: TetraId, count: u32) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE tetrahedrons SET access_count = ?1 WHERE id = ?2",
            params![count, id as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ========================================================================
    // archive_nodes 表 CRUD — 档案库树结构（替代脆弱的标签字符串方案）
    // ========================================================================

    /// 查询所有未归档的档案节点
    pub fn archive_list_nodes(&self) -> Vec<ArchiveNodeRow> {
        let conn = self.conn.lock();
        let mut stmt = match conn.prepare(
            "SELECT node_id, parent_id, node_type, category, created_ts, updated_ts FROM archive_nodes WHERE archived = 0"
        ) {
            Ok(s) => s,
            Err(e) => { tracing::warn!("[Storage] archive_list_nodes prepare failed: {}", e); return vec![]; }
        };
        let rows = match stmt.query_map([], |row| {
            Ok(ArchiveNodeRow {
                node_id: row.get(0)?,
                parent_id: row.get::<_, Option<i64>>(1).ok().flatten(),
                node_type: row.get(2)?,
                category: row.get(3)?,
                created_ts: row.get(4)?,
                updated_ts: row.get(5)?,
            })
        }) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[Storage] archive_list_nodes query failed: {}", e);
                return vec![];
            }
        };
        rows.filter_map(|r| r.ok()).collect()
    }

    /// 插入或忽略档案节点（幂等，用于数据迁移和创建）
    pub fn archive_upsert_node(
        &self,
        node_id: i64,
        parent_id: Option<i64>,
        node_type: &str,
        category: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        let now = chrono::Utc::now().timestamp();
        conn.execute(
            "INSERT OR IGNORE INTO archive_nodes (node_id, parent_id, node_type, category, archived, created_ts, updated_ts) VALUES (?1,?2,?3,?4,0,?5,?5)",
            params![node_id, parent_id, node_type, category, now]
        ).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 更新节点（移动父节点 / 改 category）
    pub fn archive_update_node(
        &self,
        node_id: i64,
        parent_id: Option<i64>,
        category: Option<&str>,
    ) -> Result<(), String> {
        let conn = self.conn.lock();
        let now = chrono::Utc::now().timestamp();
        if let Some(cat) = category {
            conn.execute(
                "UPDATE archive_nodes SET parent_id = ?1, category = ?2, updated_ts = ?3 WHERE node_id = ?4 AND archived = 0",
                params![parent_id, cat, now, node_id]
            ).map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE archive_nodes SET parent_id = ?1, updated_ts = ?2 WHERE node_id = ?3 AND archived = 0",
                params![parent_id, now, node_id]
            ).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// 软删除节点（archived=1）。子节点的 parent_id 不动——查询时 archived=0 过滤已排除
    pub fn archive_soft_delete(&self, node_id: i64) -> Result<(), String> {
        let conn = self.conn.lock();
        let now = chrono::Utc::now().timestamp();
        conn.execute(
            "UPDATE archive_nodes SET archived = 1, updated_ts = ?1 WHERE node_id = ?2",
            params![now, node_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 查询某节点是否存在（未归档）
    pub fn archive_node_exists(&self, node_id: i64) -> bool {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT 1 FROM archive_nodes WHERE node_id = ?1 AND archived = 0",
            params![node_id],
            |_| Ok(()),
        )
        .is_ok()
    }

    // ========================================================================
    // api_call_stats 表 CRUD — 调用趋势持久化（跟随用户 db）
    // ========================================================================

    /// 累加某日调用次数（ON CONFLICT 合并）
    pub fn api_stats_add(&self, date: &str, count: i64) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO api_call_stats (date, count) VALUES (?1, ?2) ON CONFLICT(date) DO UPDATE SET count = count + ?2",
            params![date, count]
        ).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 查询最近 N 天的调用统计，返回 (date, count) 按日期升序
    pub fn api_stats_recent(&self, days: i64) -> Vec<(String, i64)> {
        let conn = self.conn.lock();
        let cutoff = (chrono::Utc::now() - chrono::Duration::days(days))
            .format("%Y-%m-%d")
            .to_string();
        let mut stmt = match conn
            .prepare("SELECT date, count FROM api_call_stats WHERE date >= ?1 ORDER BY date ASC")
        {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("[Storage] api_stats_recent prepare failed: {}", e);
                return vec![];
            }
        };
        let rows = match stmt.query_map(params![cutoff], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        }) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("[Storage] api_stats_recent query failed: {}", e);
                return vec![];
            }
        };
        rows.filter_map(|r| r.ok()).collect()
    }

    /// 批量更新 access_count — 单事务一次锁，避免 N 次 update_access_count 的 N 次锁竞争
    pub fn batch_update_access_counts(&self, updates: &[(TetraId, u32)]) -> Result<(), String> {
        if updates.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut stmt = tx
            .prepare("UPDATE tetrahedrons SET access_count = ?1 WHERE id = ?2")
            .map_err(|e| e.to_string())?;
        for (id, count) in updates {
            stmt.execute(params![*count as i64, *id as i64])
                .map_err(|e| e.to_string())?;
        }
        drop(stmt);
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn batch_upsert(&self, space: &Space, ids: &[TetraId]) -> Result<usize, String> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut count = 0usize;
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let t0 = {
            let mut hint: Option<i64> = None;
            for &id in ids {
                if let Some(tetra) = space.get_tetrahedron(id) {
                    let n = normalized_valid_from(tetra.data.timestamp, tetra.data.valid_from);
                    hint = Some(match hint {
                        Some(h) if h <= n => h,
                        _ => n,
                    });
                }
            }
            ensure_space_t0_hinted(&conn, hint).ok().flatten()
        };
        for &id in ids {
            if let Some(tetra) = space.get_tetrahedron(id) {
                let labels_json = self.encrypt_field(
                    &serde_json::to_string(&tetra.data.labels).unwrap_or_else(|_| "[]".into()),
                )?;
                let aliases_json = self.encrypt_field(
                    &serde_json::to_string(&tetra.data.aliases).unwrap_or_else(|_| "[]".into()),
                )?;
                let vertex_json =
                    serde_json::to_string(&tetra.vertex_ids).unwrap_or_else(|_| "[0,0,0,0]".into());
                let emb_blob = if tetra.data.embedding.is_empty() {
                    None
                } else {
                    Some(VectorLayer::embedding_to_blob(&tetra.data.embedding))
                };
                let content_hash = tetra.data.content_hash as i64;
                let encrypted_content = self.encrypt_field(&tetra.data.content)?;
                let core_w = crate::domain::geo4::w_of_unix_secs(
                    normalized_valid_from(tetra.data.timestamp, tetra.data.valid_from),
                    t0.unwrap_or_else(|| {
                        normalized_valid_from(tetra.data.timestamp, tetra.data.valid_from)
                    }),
                );
                tx.execute(
                    UPSERT_TETRA_SQL,
                    params![
                        tetra.id as i64,
                        tetra.core.x,
                        tetra.core.y,
                        tetra.core.z,
                        encrypted_content,
                        content_hash,
                        labels_json,
                        tetra.mass,
                        tetra.data.timestamp,
                        aliases_json,
                        vertex_json,
                        emb_blob,
                        tetra.data.importance,
                        tetra.data.enforced as i32,
                        tetra.data.rationale,
                        tetra.data.access_count as i32,
                        tetra.data.memory_type,
                        tetra.data.valid_from,
                        tetra.data.valid_to,
                        tetra.data.identity_stamp,
                        tetra.data.source_agent,
                        tetra.data.last_reviewed_ts,
                        tetra.data.expired_at,
                        tetra.data.invalidated_at,
                        tetra.data.memory_class.clone(),
                        core_w,
                    ],
                )
                .map_err(|e| format!("batch upsert {}: {}", id, e))?;
                count += 1;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(count)
    }

    pub fn get_meta(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT value FROM meta WHERE key = ?1").ok()?;
        let val: Option<String> = stmt.query_row(params![key], |row| row.get(0)).ok();
        val
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_meta_batch(&self, entries: &[(&str, &str)]) -> Result<(), String> {
        if entries.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        for (key, value) in entries {
            tx.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
                params![key, value],
            )
            .map_err(|e| format!("set_meta_batch({}): {}", key, e))?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn checkpoint(&self) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .map_err(|e| format!("checkpoint failed: {}", e))?;
        Ok(())
    }

    pub fn tetra_count(&self) -> usize {
        let conn = self.conn.lock();
        conn.query_row("SELECT COUNT(*) FROM tetrahedrons", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap_or(0) as usize
    }

    pub fn relation_count(&self) -> usize {
        let conn = self.conn.lock();
        conn.query_row("SELECT COUNT(*) FROM relations", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap_or(0) as usize
    }

    pub fn backup(&self) -> Result<String, String> {
        let timestamp = chrono::Utc::now().format("%Y%m%d_%H%M%S").to_string();
        let backup_path = self.backup_dir.join(format!("epicode_{}.db", timestamp));
        let backup_str = backup_path
            .to_str()
            .ok_or_else(|| "backup path is not valid UTF-8".to_string())?;

        let conn = self.conn.lock();
        conn.execute("VACUUM INTO ?1", params![backup_str])
            .map_err(|e| format!("backup failed: {}", e))?;

        self.cleanup_old_backups()?;
        Ok(timestamp)
    }

    pub fn list_backups(&self) -> Vec<BackupInfo> {
        let mut backups = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.backup_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("epicode_") && name.ends_with(".db") {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    let ts = name
                        .strip_prefix("epicode_")
                        .and_then(|s| s.strip_suffix(".db"))
                        .unwrap_or("unknown")
                        .to_string();
                    backups.push(BackupInfo {
                        timestamp: ts,
                        size_bytes: size,
                        filename: name,
                    });
                }
            }
        }
        backups.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
        backups
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("tetramem.db")
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn load_tetrahedrons(&self, space: &Space) -> Result<usize, String> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, core_x, core_y, core_z, content, content_hash, labels, mass, timestamp, aliases, vertex_ids, embedding, importance, enforced, rationale, access_count, memory_type, valid_from, valid_to, identity_stamp, source_agent, last_reviewed_ts, expired_at, invalidated_at, memory_class FROM tetrahedrons ORDER BY id"
        ).map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                let id: u64 = row.get::<_, i64>(0)? as u64;
                let core_x: f64 = row.get(1)?;
                let core_y: f64 = row.get(2)?;
                let core_z: f64 = row.get(3)?;
                let content: String = row.get(4)?;
                let content_hash: u64 = {
                    let h: i64 = row.get(5)?;
                    h as u64
                };
                let labels_json: String = row.get(6)?;
                let mass: f64 = row.get(7)?;
                let timestamp: i64 = row.get(8)?;
                let aliases_json: String = row.get(9)?;
                let vertex_json: String = row
                    .get::<_, String>(10)
                    .unwrap_or_else(|_| "[0,0,0,0]".into());
                let emb_blob: Option<Vec<u8>> = row.get(11).unwrap_or(None);
                let importance: f64 = row.get::<_, f64>(12).unwrap_or(1.0);
                let enforced: bool = row.get::<_, i32>(13).unwrap_or(0) != 0;
                let rationale: Option<String> = row.get(14).unwrap_or(None);
                let access_count: u32 = row.get::<_, i32>(15).unwrap_or(0) as u32;
                let memory_type: Option<String> = row.get(16).unwrap_or(None);
                let valid_from: i64 = row.get::<_, i64>(17).unwrap_or(0);
                let valid_to: Option<i64> = row.get(18).unwrap_or(None);
                let identity_stamp: Option<String> = row.get(19).unwrap_or(None);
                let source_agent: Option<String> = row.get(20).unwrap_or(None);
                let last_reviewed_ts: Option<i64> = row.get(21).unwrap_or(None);
                let expired_at: Option<i64> = row.get(22).unwrap_or(None);
                let invalidated_at: Option<i64> = row.get(23).unwrap_or(None);
                let memory_class: Option<String> = row.get(24).unwrap_or(None);

                let embedding = emb_blob
                    .as_deref()
                    .map_or(vec![], VectorLayer::blob_to_embedding);

                Ok((
                    id,
                    core_x,
                    core_y,
                    core_z,
                    content,
                    content_hash,
                    labels_json,
                    mass,
                    timestamp,
                    aliases_json,
                    vertex_json,
                    embedding,
                    importance,
                    enforced,
                    rationale,
                    access_count,
                    memory_type,
                    valid_from,
                    valid_to,
                    identity_stamp,
                    source_agent,
                    last_reviewed_ts,
                    expired_at,
                    invalidated_at,
                    memory_class,
                ))
            })
            .map_err(|e| e.to_string())?;

        let mut count = 0;
        for row in rows {
            let (
                id,
                cx,
                cy,
                cz,
                content,
                hash,
                labels_json,
                mass,
                ts,
                aliases_json,
                vertex_json,
                embedding,
                importance,
                enforced,
                rationale,
                access_count,
                memory_type,
                valid_from,
                valid_to,
                identity_stamp,
                source_agent,
                last_reviewed_ts,
                expired_at,
                invalidated_at,
                memory_class,
            ) = row.map_err(|e: rusqlite::Error| e.to_string())?;
            let content = self.decrypt_field(&content)?;
            let labels_json = self.decrypt_field(&labels_json)?;
            let aliases_json = self.decrypt_field(&aliases_json)?;
            // Encrypted rows opened without a key look like invalid JSON here.
            // Replacing those fields with [] would destroy recoverable data on
            // the next full save, so a malformed row must fail the whole load.
            let labels: Vec<String> = serde_json::from_str(&labels_json)
                .map_err(|e| format!("invalid labels for tetra {}: {}", id, e))?;
            let aliases: Vec<String> = serde_json::from_str(&aliases_json)
                .map_err(|e| format!("invalid aliases for tetra {}: {}", id, e))?;
            let positions = Tetrahedron::compute_vertices(Point3::new(cx, cy, cz));
            let saved_vertex_ids: Vec<u64> = serde_json::from_str(&vertex_json).unwrap_or_default();
            let tetra = Tetrahedron {
                id,
                vertex_ids: [0; 4],
                core: Point3::new(cx, cy, cz),
                data: MemoryPayload {
                    content,
                    content_hash: hash,
                    labels,
                    timestamp: ts,
                    aliases,
                    embedding,
                    importance,
                    enforced,
                    rationale,
                    access_count,
                    memory_type,
                    identity_stamp,
                    source_agent,
                    valid_from,
                    valid_to,
                    expired_at,
                    invalidated_at,
                    memory_class,
                    last_reviewed_ts,
                },
                mass,
            };
            let tetra_id = if space.add_tetrahedron_with_id(&tetra, &positions).is_ok() {
                count += 1;
                id
            } else {
                continue;
            };
            if saved_vertex_ids.len() == 4 && saved_vertex_ids.iter().any(|&v| v != 0) {
                let loaded = space.get_tetrahedron(tetra_id);
                if let Some(t) = &loaded {
                    let current_ids = t.vertex_ids;
                    if current_ids == [0u64; 4] || current_ids.iter().all(|&v| v == current_ids[0])
                    {
                        if let Ok(loaded_verts) = serde_json::from_str::<[u64; 4]>(&vertex_json) {
                            if let Err(e) = space.update_vertex_ids(tetra_id, loaded_verts) {
                                tracing::debug!(
                                    "[Storage] vertex id restore failed for {}: {}",
                                    tetra_id,
                                    e
                                );
                            }
                        }
                    }
                }
            }
        }
        Ok(count)
    }

    fn load_relations(&self, kg: &KnowledgeGraph) -> Result<usize, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT source, target, rel_type, strength FROM relations")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                let source: u64 = row.get::<_, i64>(0)? as u64;
                let target: u64 = row.get::<_, i64>(1)? as u64;
                let rel_type_str: String = row.get(2)?;
                let strength: f64 = row.get(3)?;
                let rel_type = Self::parse_rel_type(&rel_type_str);
                Ok((source, target, rel_type, strength))
            })
            .map_err(|e| e.to_string())?;

        // L3审计修复: 跳过孤儿关系(端点tetra已不存在) — 曾3656条远古遗留每次全量重播
        let valid_ids: std::collections::HashSet<u64> = {
            let mut stmt_ids = conn
                .prepare("SELECT id FROM tetrahedrons")
                .map_err(|e| e.to_string())?;
            let collected: std::collections::HashSet<u64> = stmt_ids
                .query_map([], |row| row.get::<_, i64>(0).map(|v| v as u64))
                .map_err(|e| e.to_string())?
                .filter_map(|r| r.ok())
                .collect();
            collected
        };
        let mut count = 0;
        let mut skipped_orphans = 0usize;
        for row in rows {
            let (source, target, rel_type, strength) =
                row.map_err(|e: rusqlite::Error| e.to_string())?;
            if !valid_ids.contains(&source) || !valid_ids.contains(&target) {
                skipped_orphans += 1;
                continue;
            }
            kg.add_relation(source, target, rel_type, strength);
            count += 1;
        }
        if skipped_orphans > 0 {
            tracing::info!(
                "[Storage] load_relations: 跳过 {} 条孤儿关系(下次save自动清除)",
                skipped_orphans
            );
        }
        Ok(count)
    }

    fn load_concepts(
        &self,
        kg: &KnowledgeGraph,
        space: &Space,
        can_rebuild: bool,
    ) -> Result<usize, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT id, label, member_count, centroid, member_ids FROM concepts")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                let id: u64 = row.get::<_, i64>(0)? as u64;
                let label: String = row.get(1)?;
                let member_count: u64 = row.get::<_, i64>(2)? as u64;
                let centroid_blob: Option<Vec<u8>> = row.get(3).unwrap_or(None);
                let centroid = centroid_blob
                    .as_deref()
                    .map_or(vec![], VectorLayer::blob_to_embedding);
                let member_ids_json: Option<String> = row.get(4)?;
                let member_ids = match member_ids_json {
                    Some(json) => serde_json::from_str(&json).map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            4,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    })?,
                    None => vec![],
                };
                Ok(ConceptPrototype {
                    id,
                    centroid,
                    member_count,
                    label,
                    member_ids,
                })
            })
            .map_err(|e| e.to_string())?;

        let concepts = rows
            .collect::<Result<Vec<ConceptPrototype>, _>>()
            .map_err(|e| e.to_string())?;
        let count = concepts.len();
        let needs_rebuild = concepts
            .iter()
            .any(|c| c.member_count > c.member_ids.len() as u64);
        kg.restore_concepts(concepts);
        if needs_rebuild && can_rebuild {
            let tetras = space.all_tetrahedrons();
            let label_data: Vec<(TetraId, Vec<String>)> = tetras
                .iter()
                .map(|t| (t.id, t.data.labels.clone()))
                .collect();
            kg.replace_concepts(&label_data);
            kg.recompute_centroids(space);
            tracing::info!(
                "[Storage] rebuilt {} legacy concepts from {} stored memories; membership IDs were not persisted",
                kg.concept_count(),
                tetras.len()
            );
            Ok(kg.concept_count())
        } else {
            if needs_rebuild {
                tracing::warn!(
                    "[Storage] concept membership is incomplete and cannot be rebuilt until tetrahedrons load successfully"
                );
            }
            Ok(count)
        }
    }

    fn save_tetrahedrons_tx(
        &self,
        tx: &rusqlite::Transaction,
        space: &Space,
    ) -> Result<(), String> {
        let tetras = space.all_tetrahedrons();
        let space_ids: std::collections::HashSet<u64> = tetras.iter().map(|t| t.id).collect();

        let stale_ids: Vec<u64> = {
            let mut stmt = tx
                .prepare("SELECT id FROM tetrahedrons")
                .map_err(|e| e.to_string())?;
            let db_ids: std::collections::HashSet<u64> = stmt
                .query_map([], |row| row.get::<_, i64>(0).map(|v| v as u64))
                .map_err(|e| e.to_string())?
                .filter_map(|r| r.ok())
                .collect();
            db_ids.difference(&space_ids).copied().collect()
        };

        for id in &stale_ids {
            // 修复: 离开内存空间的行不再物理删除, 移入 tetrahedrons_archive (宪法: 记忆不可删除).
            // 与 archive_stale_superseded 的归档投影一致 (embedding 置 NULL 省 60% 存储).
            tx.execute(
                "CREATE TABLE IF NOT EXISTS tetrahedrons_archive AS SELECT * FROM tetrahedrons WHERE 1=0",
                [],
            )
            .map_err(|e| e.to_string())?;
            // S4 (#398 M3): 老库的 archive 表先补 core_w 列(幂等)
            let _ = tx.execute_batch(
                "ALTER TABLE tetrahedrons_archive ADD COLUMN core_w REAL NOT NULL DEFAULT 0.0",
            );
            tx.execute(
                "INSERT INTO tetrahedrons_archive SELECT id, core_x, core_y, core_z, content, content_hash, labels, mass, timestamp, aliases, vertex_ids, NULL as embedding, importance, enforced, rationale, access_count, memory_type, valid_from, valid_to, identity_stamp, source_agent, last_reviewed_ts, expired_at, invalidated_at, memory_class, core_w FROM tetrahedrons WHERE id = ?1 AND id NOT IN (SELECT id FROM tetrahedrons_archive)",
                params![*id as i64],
            )
            .map_err(|e| format!("archive stale tetra {}: {}", id, e))?;
            tx.execute(
                "DELETE FROM tetrahedrons WHERE id = ?1",
                params![*id as i64],
            )
            .map_err(|e| format!("delete stale tetra {}: {}", id, e))?;
        }
        if !stale_ids.is_empty() {
            tracing::warn!(
                "[Storage] {} rows left the memory space — preserved in tetrahedrons_archive instead of hard delete",
                stale_ids.len()
            );
        }

        let t0 = {
            let hint = tetras
                .iter()
                .map(|t| normalized_valid_from(t.data.timestamp, t.data.valid_from))
                .min();
            ensure_space_t0_hinted(tx, hint).ok().flatten()
        };
        for t in &tetras {
            let labels_json = self.encrypt_field(
                &serde_json::to_string(&t.data.labels).unwrap_or_else(|_| "[]".into()),
            )?;
            let aliases_json = self.encrypt_field(
                &serde_json::to_string(&t.data.aliases).unwrap_or_else(|_| "[]".into()),
            )?;
            let vertex_json =
                serde_json::to_string(&t.vertex_ids).unwrap_or_else(|_| "[0,0,0,0]".into());
            let emb_blob = if t.data.embedding.is_empty() {
                None
            } else {
                Some(VectorLayer::embedding_to_blob(&t.data.embedding))
            };
            let content_hash = t.data.content_hash as i64;
            let encrypted_content = self.encrypt_field(&t.data.content)?;
            let core_w = crate::domain::geo4::w_of_unix_secs(
                normalized_valid_from(t.data.timestamp, t.data.valid_from),
                t0.unwrap_or_else(|| normalized_valid_from(t.data.timestamp, t.data.valid_from)),
            );

            tx.execute(
                UPSERT_TETRA_SQL,
                params![
                    t.id as i64,
                    t.core.x,
                    t.core.y,
                    t.core.z,
                    encrypted_content,
                    content_hash,
                    labels_json,
                    t.mass,
                    t.data.timestamp,
                    aliases_json,
                    vertex_json,
                    emb_blob,
                    t.data.importance,
                    t.data.enforced as i32,
                    t.data.rationale,
                    t.data.access_count as i32,
                    t.data.memory_type,
                    t.data.valid_from,
                    t.data.valid_to,
                    t.data.identity_stamp,
                    t.data.source_agent,
                    t.data.last_reviewed_ts,
                    t.data.expired_at,
                    t.data.invalidated_at,
                    t.data.memory_class.clone(),
                    core_w,
                ],
            )
            .map_err(|e| format!("upsert tetra {}: {}", t.id, e))?;
        }
        Ok(())
    }

    fn save_relations_tx(
        &self,
        tx: &rusqlite::Transaction,
        kg: &KnowledgeGraph,
    ) -> Result<(), String> {
        let relations = kg.all_relations();
        tx.execute("DELETE FROM relations", [])
            .map_err(|e| e.to_string())?;
        if relations.is_empty() {
            return Ok(());
        }

        // 用 prepared statement 避免每次循环重新解析 SQL
        let mut stmt = tx.prepare("INSERT OR IGNORE INTO relations (source, target, rel_type, strength) VALUES (?1, ?2, ?3, ?4)")
            .map_err(|e| e.to_string())?;
        for r in &relations {
            let rel_type_str = Self::rel_type_str(&r.relation_type);
            stmt.execute(params![
                r.source as i64,
                r.target as i64,
                rel_type_str,
                r.strength
            ])
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn save_concepts_tx(
        &self,
        tx: &rusqlite::Transaction,
        kg: &KnowledgeGraph,
    ) -> Result<(), String> {
        let concepts = kg.get_concepts();
        tx.execute("DELETE FROM concepts", [])
            .map_err(|e| e.to_string())?;
        if concepts.is_empty() {
            return Ok(());
        }

        let mut stmt = tx
            .prepare(
                "INSERT INTO concepts (id, label, member_count, centroid, member_ids) VALUES (?1, ?2, ?3, ?4, ?5)",
            )
            .map_err(|e| e.to_string())?;
        for c in &concepts {
            let (member_count, member_ids_json) = if c.member_count <= c.member_ids.len() as u64 {
                let mut member_ids = c.member_ids.clone();
                member_ids.sort_unstable();
                member_ids.dedup();
                let member_count = member_ids.len() as u64;
                let member_ids_json = serde_json::to_string(&member_ids)
                    .map_err(|e| format!("serialize concept {} members: {}", c.id, e))?;
                (member_count, Some(member_ids_json))
            } else {
                (c.member_count, None)
            };
            let centroid_blob = if c.centroid.is_empty() {
                Vec::<u8>::new()
            } else {
                VectorLayer::embedding_to_blob(&c.centroid)
            };
            stmt.execute(params![
                c.id as i64,
                c.label,
                member_count as i64,
                centroid_blob,
                member_ids_json
            ])
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn cleanup_old_backups(&self) -> Result<(), String> {
        let mut backups: Vec<(String, PathBuf)> = Vec::new();
        for entry in fs::read_dir(&self.backup_dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("epicode_") && name.ends_with(".db") {
                backups.push((name, entry.path()));
            }
        }
        backups.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, path) in backups.iter().skip(5) {
            let _ = fs::remove_file(path);
        }
        Ok(())
    }

    fn rel_type_str(rt: &RelationType) -> &'static str {
        match rt {
            RelationType::SimilarTo => "SimilarTo",
            RelationType::Contradicts => "Contradicts",
            RelationType::Precedes => "Precedes",
            RelationType::Contains => "Contains",
            RelationType::Related => "Related",
            RelationType::BelongsTo => "BelongsTo",
            RelationType::MergedInto => "MergedInto",
            RelationType::SameEntity => "SameEntity",
        }
    }

    fn parse_rel_type(s: &str) -> RelationType {
        match s {
            "SimilarTo" => RelationType::SimilarTo,
            "Contradicts" => RelationType::Contradicts,
            "Precedes" => RelationType::Precedes,
            "Contains" => RelationType::Contains,
            "BelongsTo" => RelationType::BelongsTo,
            "MergedInto" => RelationType::MergedInto,
            "SameEntity" => RelationType::SameEntity,
            _ => RelationType::Related,
        }
    }

    // ═══ design-draft §b: append-only recall / outcome logging ═══
    // NEVER consulted by retrieval scoring. Dream usage edges (future) must
    // consume only `adopted` ids from outcome_event — never invent co-occurrence.

    /// Append a recall/search/ask log row. Returns the generated `recall_id` (uuid v4).
    pub fn log_recall(&self, rec: &RecallLogRecord<'_>) -> Result<String, String> {
        let recall_id = uuid::Uuid::new_v4().to_string();
        let ts = chrono::Utc::now().timestamp();
        let returned = serde_json::to_string(rec.returned).unwrap_or_else(|_| "[]".into());
        let sources = serde_json::to_string(rec.sources).unwrap_or_else(|_| "[]".into());
        let reserved = serde_json::to_string(rec.reserved).unwrap_or_else(|_| "[]".into());
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO recall_log (recall_id, ts, user_id, task_id, tool, query_hash, query_text, attempt, stage, returned, sources, reserved)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            rusqlite::params![
                recall_id,
                ts,
                rec.user_id,
                rec.task_id,
                rec.tool,
                rec.query_hash,
                rec.query_text,
                rec.attempt,
                rec.stage,
                returned,
                sources,
                reserved,
            ],
        )
        .map_err(|e| format!("log_recall: {}", e))?;
        Ok(recall_id)
    }

    /// Most recent `n` recall_ids for a task (newest first). Empty if task_id is empty.
    pub fn recent_recall_ids(&self, task_id: &str, n: usize) -> Vec<String> {
        if task_id.is_empty() || n == 0 {
            return Vec::new();
        }
        let conn = self.conn.lock();
        let Ok(mut stmt) = conn.prepare(
            "SELECT recall_id FROM recall_log WHERE task_id = ?1 ORDER BY ts DESC LIMIT ?2",
        ) else {
            return Vec::new();
        };
        let Ok(iter) = stmt.query_map(rusqlite::params![task_id, n as i64], |r| {
            r.get::<_, String>(0)
        }) else {
            return Vec::new();
        };
        iter.filter_map(|r| r.ok()).collect()
    }

    /// Load returned id lists for the given recall_ids (order preserved).
    pub fn recall_returned_ids(&self, recall_ids: &[String]) -> Vec<u64> {
        if recall_ids.is_empty() {
            return Vec::new();
        }
        let conn = self.conn.lock();
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for rid in recall_ids {
            let returned: Option<String> = conn
                .query_row(
                    "SELECT returned FROM recall_log WHERE recall_id = ?1",
                    rusqlite::params![rid],
                    |r| r.get(0),
                )
                .ok();
            if let Some(raw) = returned {
                if let Ok(ids) = serde_json::from_str::<Vec<u64>>(&raw) {
                    for id in ids {
                        if seen.insert(id) {
                            out.push(id);
                        }
                    }
                }
            }
        }
        out
    }

    /// Append an outcome event. `surfaced` / `adopted` distinguish appearance vs use
    /// (design-draft refinement): dream usage edges must consume only adopted.
    #[allow(clippy::too_many_arguments)] // mirrors design-draft columns; keep flat for callers
    pub fn log_outcome(
        &self,
        user_id: &str,
        kind: &str,
        task_id: Option<&str>,
        recall_ids: &[String],
        surfaced: &[u64],
        adopted: &[u64],
        payload: &serde_json::Value,
    ) -> Result<i64, String> {
        let ts = chrono::Utc::now().timestamp();
        let recall_ids_json = serde_json::to_string(recall_ids).unwrap_or_else(|_| "[]".into());
        let surfaced_json = serde_json::to_string(surfaced).unwrap_or_else(|_| "[]".into());
        let adopted_json = serde_json::to_string(adopted).unwrap_or_else(|_| "[]".into());
        let payload_json = serde_json::to_string(payload).unwrap_or_else(|_| "{}".into());
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO outcome_event (ts, user_id, task_id, kind, recall_ids, surfaced, adopted, payload)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![
                ts,
                user_id,
                task_id,
                kind,
                recall_ids_json,
                surfaced_json,
                adopted_json,
                payload_json,
            ],
        )
        .map_err(|e| format!("log_outcome: {}", e))?;
        Ok(conn.last_insert_rowid())
    }

    /// Delete recall_log / outcome_event rows older than `older_than_days`.
    /// Default retention is `RECALL_OUTCOME_RETENTION_DAYS` (90). Not auto-scheduled.
    pub fn prune_recall_outcome_logs(
        &self,
        older_than_days: i64,
    ) -> Result<(usize, usize), String> {
        let cutoff = chrono::Utc::now().timestamp() - older_than_days.saturating_mul(86_400);
        let conn = self.conn.lock();
        let recall_n = conn
            .execute(
                "DELETE FROM recall_log WHERE ts < ?1",
                rusqlite::params![cutoff],
            )
            .map_err(|e| e.to_string())?;
        let outcome_n = conn
            .execute(
                "DELETE FROM outcome_event WHERE ts < ?1",
                rusqlite::params![cutoff],
            )
            .map_err(|e| e.to_string())?;
        Ok((recall_n, outcome_n))
    }

    /// Test/ops helper: count rows (does not affect scoring).
    pub fn count_recall_logs(&self) -> usize {
        let conn = self.conn.lock();
        conn.query_row("SELECT COUNT(*) FROM recall_log", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap_or(0) as usize
    }

    pub fn count_outcome_events(&self, kind: Option<&str>) -> usize {
        let conn = self.conn.lock();
        match kind {
            Some(k) => conn
                .query_row(
                    "SELECT COUNT(*) FROM outcome_event WHERE kind = ?1",
                    rusqlite::params![k],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0) as usize,
            None => conn
                .query_row("SELECT COUNT(*) FROM outcome_event", [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap_or(0) as usize,
        }
    }

    /// Fetch one recall_log row as JSON for tests/ops. Returns None if missing.
    pub fn get_recall_log(&self, recall_id: &str) -> Option<serde_json::Value> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT recall_id, ts, user_id, task_id, tool, query_hash, query_text, attempt, stage, returned, sources, reserved
             FROM recall_log WHERE recall_id = ?1",
            rusqlite::params![recall_id],
            |r| {
                Ok(serde_json::json!({
                    "recall_id": r.get::<_, String>(0)?,
                    "ts": r.get::<_, i64>(1)?,
                    "user_id": r.get::<_, String>(2)?,
                    "task_id": r.get::<_, Option<String>>(3)?,
                    "tool": r.get::<_, String>(4)?,
                    "query_hash": r.get::<_, String>(5)?,
                    "query_text": r.get::<_, Option<String>>(6)?,
                    "attempt": r.get::<_, i64>(7)?,
                    "stage": r.get::<_, Option<String>>(8)?,
                    "returned": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(9)?).unwrap_or(serde_json::json!([])),
                    "sources": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(10)?).unwrap_or(serde_json::json!([])),
                    "reserved": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(11).unwrap_or_else(|_| "[]".into())).unwrap_or(serde_json::json!([])),
                }))
            },
        )
        .ok()
    }

    pub fn latest_outcome_event(&self, kind: &str) -> Option<serde_json::Value> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT id, ts, user_id, task_id, kind, recall_ids, surfaced, adopted, payload
             FROM outcome_event WHERE kind = ?1 ORDER BY id DESC LIMIT 1",
            rusqlite::params![kind],
            |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, i64>(0)?,
                    "ts": r.get::<_, i64>(1)?,
                    "user_id": r.get::<_, String>(2)?,
                    "task_id": r.get::<_, Option<String>>(3)?,
                    "kind": r.get::<_, String>(4)?,
                    "recall_ids": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(5).unwrap_or_else(|_| "[]".into())).unwrap_or(serde_json::json!([])),
                    "surfaced": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(6).unwrap_or_else(|_| "[]".into())).unwrap_or(serde_json::json!([])),
                    "adopted": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(7).unwrap_or_else(|_| "[]".into())).unwrap_or(serde_json::json!([])),
                    "payload": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(8)?).unwrap_or(serde_json::json!({})),
                }))
            },
        )
        .ok()
    }
}

#[derive(Debug, Default)]
pub struct LoadReport {
    pub space_ok: bool,
    pub kg_ok: bool,
    pub tetras_loaded: usize,
    pub relations_loaded: usize,
    pub concepts_loaded: usize,
    pub port_occupancy_restored: usize,
    pub space_error: Option<String>,
    pub kg_error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct BackupInfo {
    pub timestamp: String,
    pub size_bytes: u64,
    pub filename: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn tmp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("epicode_test_{}", name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub(super) fn make_tetra(id: u64, content: &str, mass: f64) -> Tetrahedron {
        let core = Point3::new(id as f64, 0.0, 0.0);
        Tetrahedron {
            id,
            vertex_ids: [0; 4],
            core,
            data: MemoryPayload {
                content: content.to_string(),
                content_hash: id * 100,
                labels: vec![format!("label_{}", id)],
                timestamp: 1000 + id as i64,
                aliases: if id > 0 {
                    vec![format!("alias_{}", id)]
                } else {
                    vec![]
                },
                embedding: vec![],
                importance: 1.0,
                enforced: false,
                rationale: None,
                access_count: 0,
                memory_type: None,
                identity_stamp: None,
                source_agent: None,
                valid_from: 0,
                valid_to: None,
                last_reviewed_ts: None,
                expired_at: None,
                invalidated_at: None,
                memory_class: None,
            },
            mass,
        }
    }

    #[test]
    fn save_all_preserves_rows_that_left_memory_in_archive() {
        // 回归: 2026-10-29 生产事故——压力驱逐的 final_save 把 4707 条
        // valid_to 墓碑记忆从主表物理删除。离场行必须进 tetrahedrons_archive。
        let dir = tmp_dir("stale_archive");
        let storage = StorageManager::new(&dir).unwrap();

        let space = Space::new();
        let kg = KnowledgeGraph::new();
        for i in 0..3u64 {
            let t = make_tetra(i, &format!("mem_{}", i), 1.0);
            let pos = Tetrahedron::compute_vertices(t.core);
            space.add_tetrahedron(&t, &pos).unwrap();
        }
        storage.save_all(&space, &kg).unwrap();

        // 模拟墓碑被移出内存空间 (forget 清扫 / 驱逐前清扫)
        space.remove_tetrahedron(2).unwrap();
        storage.save_all(&space, &kg).unwrap();

        let conn = storage.conn.lock();
        let main_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM tetrahedrons", [], |r| r.get(0))
            .unwrap();
        let archived: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tetrahedrons_archive WHERE id = 2",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let archived_content: Option<String> = conn
            .query_row(
                "SELECT content FROM tetrahedrons_archive WHERE id = 2",
                [],
                |r| r.get(0),
            )
            .ok();
        drop(conn);

        assert_eq!(main_count, 2, "离场行应离开主表");
        assert_eq!(archived, 1, "离场行必须保存在 tetrahedrons_archive");
        assert!(archived_content.is_some(), "归档行必须保留 content");

        // 幂等: 再次保存不得产生重复归档
        storage.save_all(&space, &kg).unwrap();
        let conn = storage.conn.lock();
        let archived_again: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tetrahedrons_archive WHERE id = 2",
                [],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);
        assert_eq!(archived_again, 1, "归档插入必须幂等");
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = tmp_dir("roundtrip");
        let storage = StorageManager::new(&dir).unwrap();

        let space = Space::new();
        let kg = KnowledgeGraph::new();

        for i in 0..5u64 {
            let t = make_tetra(i, &format!("mem_{}", i), 1.0 + i as f64 * 0.5);
            let pos = Tetrahedron::compute_vertices(t.core);
            space.add_tetrahedron(&t, &pos).unwrap();
        }
        kg.add_relation(0, 1, RelationType::SimilarTo, 0.8);
        kg.add_relation(2, 3, RelationType::Related, 0.5);

        storage.save_all(&space, &kg).unwrap();

        let space2 = Space::new();
        let kg2 = KnowledgeGraph::new();
        let report = storage.load_all(&space2, &kg2);

        assert!(report.space_ok);
        assert!(report.kg_ok);
        assert_eq!(report.tetras_loaded, 5);
        assert_eq!(report.relations_loaded, 2);

        for i in 0..5u64 {
            let t = space2.get_tetrahedron(i).unwrap();
            assert_eq!(t.id, i);
            assert_eq!(t.data.content, format!("mem_{}", i));
            assert_eq!(t.data.content_hash, i * 100);
            assert!((t.mass - (1.0 + i as f64 * 0.5)).abs() < 0.01);
        }

        let rels = kg2.query_relations(0);
        assert!(rels.iter().any(|(id, _, _)| *id == 1));
    }

    #[test]
    fn wrong_encryption_key_never_rewrites_existing_ciphertext() {
        let dir =
            std::env::temp_dir().join(format!("epicode-wrong-key-load-{}", uuid::Uuid::new_v4()));
        let original = StorageManager::new(&dir).unwrap().with_encryption(
            super::super::crypto::CryptoEngine::from_key(vec![1; 32]).unwrap(),
            "owner",
        );
        original
            .upsert_tetra(&make_tetra(7, "original secret", 1.0))
            .unwrap();
        drop(original);

        let wrong = StorageManager::new(&dir).unwrap().with_encryption(
            super::super::crypto::CryptoEngine::from_key(vec![2; 32]).unwrap(),
            "owner",
        );
        let space = Space::new();
        let report = wrong.load_all(&space, &KnowledgeGraph::new());
        assert!(!report.space_ok, "wrong key must fail the load");
        assert_eq!(space.tetra_count(), 0);
        assert!(
            wrong.save_space_only(&space).is_err(),
            "failed load must disable writes"
        );
        assert!(wrong.save_all(&space, &KnowledgeGraph::new()).is_err());
        drop(wrong);

        let restored = StorageManager::new(&dir).unwrap().with_encryption(
            super::super::crypto::CryptoEngine::from_key(vec![1; 32]).unwrap(),
            "owner",
        );
        let loaded = Space::new();
        assert!(restored.load_all(&loaded, &KnowledgeGraph::new()).space_ok);
        assert_eq!(
            loaded.get_tetrahedron(7).unwrap().data.content,
            "original secret"
        );
        drop(restored);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_encryption_key_never_rewrites_existing_ciphertext() {
        let dir =
            std::env::temp_dir().join(format!("epicode-missing-key-load-{}", uuid::Uuid::new_v4()));
        let encrypted = StorageManager::new(&dir).unwrap().with_encryption(
            super::super::crypto::CryptoEngine::from_key(vec![3; 32]).unwrap(),
            "owner",
        );
        encrypted
            .upsert_tetra(&make_tetra(8, "another secret", 1.0))
            .unwrap();
        drop(encrypted);

        let missing = StorageManager::new(&dir).unwrap();
        let space = Space::new();
        let report = missing.load_all(&space, &KnowledgeGraph::new());
        assert!(
            !report.space_ok,
            "encrypted labels must not load without the key"
        );
        assert_eq!(space.tetra_count(), 0);
        assert!(missing.save_space_only(&space).is_err());
        assert!(missing.save_all(&space, &KnowledgeGraph::new()).is_err());
        drop(missing);

        let restored = StorageManager::new(&dir).unwrap().with_encryption(
            super::super::crypto::CryptoEngine::from_key(vec![3; 32]).unwrap(),
            "owner",
        );
        let loaded = Space::new();
        assert!(restored.load_all(&loaded, &KnowledgeGraph::new()).space_ok);
        assert_eq!(
            loaded.get_tetrahedron(8).unwrap().data.content,
            "another secret"
        );
        drop(restored);
    }

    #[test]
    fn legacy_concept_counts_are_rebuilt_and_membership_survives_restart() {
        let dir = tmp_dir("legacy_concept_membership");
        let db_path = dir.join("tetramem.db");
        let legacy_db = Connection::open(&db_path).unwrap();
        legacy_db
            .execute_batch(
                "CREATE TABLE concepts (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    label TEXT NOT NULL,
                    member_count INTEGER NOT NULL DEFAULT 1,
                    centroid BLOB NOT NULL
                );
                INSERT INTO concepts (id, label, member_count, centroid)
                VALUES (0, 'legacy', 999, X'');",
            )
            .unwrap();
        drop(legacy_db);

        let storage = StorageManager::new(&dir).unwrap();
        let space = Space::new();
        for id in [1, 2] {
            let mut tetra = make_tetra(id, &format!("memory_{id}"), 1.0);
            tetra.data.labels = vec!["rust".to_string()];
            let positions = Tetrahedron::compute_vertices(tetra.core);
            space.add_tetrahedron_with_id(&tetra, &positions).unwrap();
        }
        storage.save_space_only(&space).unwrap();

        let restored_space = Space::new();
        let restored_kg = KnowledgeGraph::new();
        let report = storage.load_all(&restored_space, &restored_kg);
        assert!(report.space_ok);
        assert_eq!(report.concepts_loaded, 1);
        let concepts = restored_kg.get_concepts();
        assert_eq!(concepts[0].member_ids, vec![1, 2]);
        assert_eq!(concepts[0].member_count, 2);
        assert_eq!(
            concepts[0].member_count as usize,
            concepts[0].member_ids.len()
        );
        storage.save_kg_only(&restored_kg).unwrap();

        drop(storage);
        let storage = StorageManager::new(&dir).unwrap();
        let connection = Connection::open(&db_path).unwrap();
        let (member_count, member_ids): (i64, String) = connection
            .query_row(
                "SELECT member_count, member_ids FROM concepts WHERE label='rust'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(member_count, 2);
        assert_eq!(
            serde_json::from_str::<Vec<u64>>(&member_ids).unwrap(),
            vec![1, 2]
        );
        drop(connection);

        let restarted_space = Space::new();
        let restarted_kg = KnowledgeGraph::new();
        let report = storage.load_all(&restarted_space, &restarted_kg);
        assert_eq!(report.concepts_loaded, 1);
        let labels: Vec<(TetraId, Vec<String>)> = restarted_space
            .all_tetrahedrons()
            .iter()
            .map(|tetra| (tetra.id, tetra.data.labels.clone()))
            .collect();
        restarted_kg.replace_concepts(&labels);
        assert_eq!(restarted_kg.get_concepts()[0].member_count, 2);
        assert_eq!(restarted_kg.get_concepts()[0].member_ids, vec![1, 2]);
        restarted_kg.replace_concepts(&labels);
        assert_eq!(restarted_kg.get_concepts()[0].member_count, 2);
        assert_eq!(restarted_kg.get_concepts()[0].member_ids, vec![1, 2]);

        drop(storage);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn incremental_upsert() {
        let dir = tmp_dir("upsert");
        let storage = StorageManager::new(&dir).unwrap();

        let t1 = make_tetra(42, "original", 1.0);
        storage.upsert_tetra(&t1).unwrap();
        assert_eq!(storage.tetra_count(), 1);

        let t1_updated = make_tetra(42, "updated", 2.5);
        storage.upsert_tetra(&t1_updated).unwrap();
        assert_eq!(storage.tetra_count(), 1);

        let space = Space::new();
        storage.load_all(&space, &KnowledgeGraph::new());
        let loaded = space.get_tetrahedron(42).unwrap();
        assert_eq!(loaded.data.content, "updated");
        assert!((loaded.mass - 2.5).abs() < 0.01);
    }

    #[test]
    fn backup_and_list() {
        let dir = tmp_dir("backup");
        let storage = StorageManager::new(&dir).unwrap();

        let t = make_tetra(0, "backup test", 1.0);
        storage.upsert_tetra(&t).unwrap();

        let ts = storage.backup().unwrap();
        let backups = storage.list_backups();
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].timestamp, ts);
    }

    #[test]
    fn meta_key_value() {
        let dir = tmp_dir("meta");
        let storage = StorageManager::new(&dir).unwrap();

        assert!(storage.get_meta("version").is_none());
        storage.set_meta("version", "14.1.0").unwrap();
        assert_eq!(storage.get_meta("version").unwrap(), "14.1.0");
    }

    #[test]
    #[allow(clippy::approx_constant)] // 测试夹具值
    fn update_mass_and_aliases() {
        let dir = tmp_dir("updates");
        let storage = StorageManager::new(&dir).unwrap();

        let t = make_tetra(10, "test", 1.0);
        storage.upsert_tetra(&t).unwrap();

        storage.update_mass(10, 3.14).unwrap();
        storage
            .update_aliases(10, &["alias_a".into(), "alias_b".into()])
            .unwrap();

        let space = Space::new();
        storage.load_all(&space, &KnowledgeGraph::new());
        let loaded = space.get_tetrahedron(10).unwrap();
        assert!((loaded.mass - 3.14).abs() < 0.01);
        assert_eq!(loaded.data.aliases, vec!["alias_a", "alias_b"]);
    }

    #[test]
    fn empty_db_loads_cleanly() {
        let dir = tmp_dir("empty");
        let storage = StorageManager::new(&dir).unwrap();

        let space = Space::new();
        let kg = KnowledgeGraph::new();
        let report = storage.load_all(&space, &kg);

        assert!(report.space_ok);
        assert!(report.kg_ok);
        assert_eq!(report.tetras_loaded, 0);
        assert_eq!(report.relations_loaded, 0);
    }

    #[test]
    fn empty_database_restart_keeps_ordinary_vertices_out_of_ports() {
        let dir = tmp_dir("empty_restart_vertex_ids");
        let storage = StorageManager::new(&dir).unwrap();
        let space = Space::new();
        let kg = KnowledgeGraph::new();
        assert!(storage.load_all(&space, &kg).space_ok);

        let first = make_tetra(0, "first", 1.0);
        let first_positions = Tetrahedron::compute_vertices(first.core);
        let first_id = space.add_tetrahedron(&first, &first_positions).unwrap();
        assert_eq!(
            space.get_tetrahedron(first_id).unwrap().vertex_ids,
            [0, 1, 2, 3]
        );
        assert_eq!(space.port_vertex_of_tetra(first_id), None);
        storage.save_space_only(&space).unwrap();

        let restarted = Space::new();
        let report = storage.load_all(&restarted, &KnowledgeGraph::new());
        assert!(report.space_ok);
        assert_eq!(report.tetras_loaded, 1);
        assert_eq!(restarted.non_port_vertex_count(), 4);
        assert_eq!(restarted.port_vertex_of_tetra(first_id), None);

        let second = make_tetra(20, "second", 1.0);
        let second_positions = Tetrahedron::compute_vertices(second.core);
        let second_id = restarted
            .add_tetrahedron(&second, &second_positions)
            .unwrap();
        assert_eq!(
            restarted.get_tetrahedron(second_id).unwrap().vertex_ids,
            [4, 5, 6, 7]
        );
        assert_eq!(restarted.non_port_vertex_count(), 8);
        assert_eq!(restarted.port_vertex_of_tetra(second_id), None);
    }

    #[test]
    fn legacy_high_ordinary_vertex_ids_do_not_create_false_port_connections() {
        let dir = tmp_dir("legacy_high_ordinary_vertex_ids");
        let storage = StorageManager::new(&dir).unwrap();
        let mut legacy = make_tetra(42, "legacy", 1.0);
        legacy.vertex_ids = [1_000_080, 1_000_081, 1_000_082, 1_000_083];
        storage.upsert_tetra(&legacy).unwrap();

        let space = Space::new();
        let report = storage.load_all(&space, &KnowledgeGraph::new());
        assert!(report.space_ok);
        assert_eq!(report.tetras_loaded, 1);
        assert_eq!(space.non_port_vertex_count(), 4);
        assert_eq!(space.port_vertex_of_tetra(42), None);
        for (port_id, _) in space.cylinder_ports() {
            assert!(space.tetras_connected_to_port(port_id).is_empty());
        }

        let next = make_tetra(50, "next", 1.0);
        let positions = Tetrahedron::compute_vertices(next.core);
        let next_id = space.add_tetrahedron(&next, &positions).unwrap();
        assert_eq!(space.non_port_vertex_count(), 8);
        assert_eq!(space.port_vertex_of_tetra(next_id), None);
    }
}

#[cfg(test)]
mod recall_outcome_log_tests {
    use super::*;

    fn fresh() -> StorageManager {
        let dir = std::env::temp_dir().join(format!("epicode-recall-log-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        StorageManager::new(&dir).unwrap()
    }

    #[test]
    fn migration_creates_tables_and_log_roundtrip() {
        let s = fresh();
        assert_eq!(s.count_recall_logs(), 0);
        let sources = vec![vec!["vector".into()], vec!["kg".into()]];
        let rid = s
            .log_recall(&RecallLogRecord {
                user_id: "u1",
                task_id: Some("t1"),
                tool: "memory_recall",
                query_hash: "abc123deadbeef",
                query_text: None,
                attempt: 0,
                stage: None,
                returned: &[10, 20, 30],
                sources: &sources,
                reserved: &[],
            })
            .unwrap();
        assert!(!rid.is_empty());
        let row = s.get_recall_log(&rid).unwrap();
        assert_eq!(row["query_hash"], "abc123deadbeef");
        assert_eq!(row["tool"], "memory_recall");
        assert_eq!(row["returned"], serde_json::json!([10, 20, 30]));
        // Privacy: no query plaintext column / value.
        let raw = serde_json::to_string(&row).unwrap();
        assert!(!raw.contains("secret query"));
        // S1 opt-in: query_text roundtrips when provided (env 门控在调用侧)
        let rid2 = s
            .log_recall(&RecallLogRecord {
                user_id: "u1",
                task_id: None,
                tool: "memory_search",
                query_hash: "def456",
                query_text: Some("最近30天的部署"),
                attempt: 0,
                stage: None,
                returned: &[1],
                sources: &[],
                reserved: &[],
            })
            .unwrap();
        let row2 = s.get_recall_log(&rid2).unwrap();
        assert_eq!(row2["query_text"], "最近30天的部署");
        assert_eq!(s.recent_recall_ids("t1", 5), vec![rid.clone()]);
        s.log_outcome(
            "u1",
            "feedback",
            Some("t1"),
            std::slice::from_ref(&rid),
            &[10, 20],
            &[10],
            &serde_json::json!({"relevance": "highly_relevant"}),
        )
        .unwrap();
        let ev = s.latest_outcome_event("feedback").unwrap();
        assert_eq!(ev["surfaced"], serde_json::json!([10, 20]));
        assert_eq!(ev["adopted"], serde_json::json!([10]));
        assert_eq!(s.count_outcome_events(Some("feedback")), 1);
    }

    #[test]
    fn prune_respects_retention_cutoff() {
        let s = fresh();
        let rid = s
            .log_recall(&RecallLogRecord {
                user_id: "u",
                task_id: None,
                tool: "memory_search",
                query_hash: "h",
                query_text: None,
                attempt: 0,
                stage: None,
                returned: &[],
                sources: &[],
                reserved: &[],
            })
            .unwrap();
        // Force old ts
        {
            let conn = s.conn.lock();
            conn.execute(
                "UPDATE recall_log SET ts = 1 WHERE recall_id = ?1",
                rusqlite::params![rid],
            )
            .unwrap();
        }
        let (n, _) = s.prune_recall_outcome_logs(90).unwrap();
        assert_eq!(n, 1);
        assert_eq!(s.count_recall_logs(), 0);
    }
}

#[cfg(test)]
mod s4_core_w_tests {
    use super::*;

    // ---- S4 (#398 M3): core_w 物化缓存 + 空间灰度 meta -------------------

    fn read_meta_raw(conn: &Connection, key: &str) -> Option<String> {
        conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
            r.get::<_, String>(0)
        })
        .ok()
    }

    use super::tests::{make_tetra, tmp_dir};

    #[test]
    fn core_w_written_and_meta_initialized() {
        let dir = tmp_dir("core_w_write");
        let storage = StorageManager::new(&dir).unwrap();

        let space = Space::new();
        let kg = KnowledgeGraph::new();
        // make_tetra: timestamp = 1000 + id, valid_from = 0 → normalized = timestamp.
        // add_tetrahedron assigns its own sequential ids (0..3 here); capture them.
        let mut ids = Vec::new();
        for i in 0..4u64 {
            let t = make_tetra(i, &format!("mem_{}", i), 1.0);
            let pos = Tetrahedron::compute_vertices(t.core);
            ids.push((space.add_tetrahedron(&t, &pos).unwrap(), i));
        }
        storage.save_all(&space, &kg).unwrap();

        let conn = storage.conn.lock();
        let t0: i64 = read_meta_raw(&conn, "space_t0_secs")
            .expect("space_t0_secs meta")
            .parse()
            .unwrap();
        assert_eq!(t0, 1000); // MIN normalized over rows
        assert_eq!(read_meta_raw(&conn, "space4_kappa").as_deref(), Some("0.0"));
        assert_eq!(
            read_meta_raw(&conn, "space4_enabled").as_deref(),
            Some("off")
        );
        for (row_id, i) in ids {
            let w: f64 = conn
                .query_row(
                    "SELECT core_w FROM tetrahedrons WHERE id = ?1",
                    params![row_id as i64],
                    |r| r.get(0),
                )
                .unwrap();
            let expect = crate::domain::geo4::w_of_unix_secs(1000 + i as i64, t0);
            assert!(
                (w - expect).abs() < 1e-12,
                "core_w mismatch for id {row_id}: {w} vs {expect}"
            );
        }
    }

    // ---- M10 (#398): one-time graduation of the dials to the live profile ----

    #[test]
    fn space4_dials_graduate_once_and_later_choices_stick() {
        let dir = tmp_dir("space4_graduate");
        let storage = StorageManager::new(&dir).unwrap();
        {
            let conn = storage.conn.lock();
            // the grey seeds as v2.14 leaves them
            assert_eq!(
                read_meta_raw(&conn, "space4_enabled").as_deref(),
                Some("off")
            );
            assert_eq!(read_meta_raw(&conn, "space4_kappa").as_deref(), Some("0.0"));
            graduate_space4_dials_sql(&conn).unwrap();
            assert_eq!(
                read_meta_raw(&conn, "space4_enabled").as_deref(),
                Some("live")
            );
            assert_eq!(read_meta_raw(&conn, "space4_kappa").as_deref(), Some("1.0"));
            assert_eq!(read_meta_raw(&conn, "space4_dial_v2").as_deref(), Some("1"));
            // a deliberate choice after graduation is never touched again
            conn.execute(
                "UPDATE meta SET value = 'off' WHERE key = 'space4_enabled'",
                params![],
            )
            .unwrap();
            conn.execute(
                "UPDATE meta SET value = '0.5' WHERE key = 'space4_kappa'",
                params![],
            )
            .unwrap();
            graduate_space4_dials_sql(&conn).unwrap();
            assert_eq!(
                read_meta_raw(&conn, "space4_enabled").as_deref(),
                Some("off")
            );
            assert_eq!(read_meta_raw(&conn, "space4_kappa").as_deref(), Some("0.5"));
        }
        // ...not even across a reopen
        let storage = StorageManager::new(&dir).unwrap();
        let conn = storage.conn.lock();
        assert_eq!(
            read_meta_raw(&conn, "space4_enabled").as_deref(),
            Some("off")
        );
        assert_eq!(read_meta_raw(&conn, "space4_kappa").as_deref(), Some("0.5"));
    }

    #[test]
    fn space4_graduation_moves_mirror_to_live_but_keeps_a_tuned_kappa() {
        let dir = tmp_dir("space4_graduate_mirror");
        let storage = StorageManager::new(&dir).unwrap();
        let conn = storage.conn.lock();
        conn.execute_batch(
            "UPDATE meta SET value = 'mirror' WHERE key = 'space4_enabled'; \
             UPDATE meta SET value = '0.7' WHERE key = 'space4_kappa';",
        )
        .unwrap();
        graduate_space4_dials_sql(&conn).unwrap();
        assert_eq!(
            read_meta_raw(&conn, "space4_enabled").as_deref(),
            Some("live")
        );
        assert_eq!(read_meta_raw(&conn, "space4_kappa").as_deref(), Some("0.7"));
    }

    #[test]
    fn core_w_self_heals_on_reopen() {
        let dir = tmp_dir("core_w_heal");
        // add_tetrahedron assigns its own sequential id — use the returned one.
        let saved_id = {
            let storage = StorageManager::new(&dir).unwrap();
            let space = Space::new();
            let kg = KnowledgeGraph::new();
            let t = make_tetra(7, "mem_7", 1.0);
            let pos = Tetrahedron::compute_vertices(t.core);
            let id = space.add_tetrahedron(&t, &pos).unwrap();
            storage.save_all(&space, &kg).unwrap();
            let conn = storage.conn.lock();
            let saved: i64 = conn
                .query_row("SELECT COUNT(*) FROM tetrahedrons", [], |r| r.get(0))
                .unwrap();
            assert_eq!(saved, 1, "row must exist right after save_all");
            conn.execute(
                "UPDATE tetrahedrons SET core_w = 99.0 WHERE id = ?1",
                params![id as i64],
            )
            .unwrap();
            id
        };
        // 重开：自愈 backfill 必须把被污染的缓存列修回期望值
        let storage = StorageManager::new(&dir).unwrap();
        let conn = storage.conn.lock();
        let reopened: i64 = conn
            .query_row("SELECT COUNT(*) FROM tetrahedrons", [], |r| r.get(0))
            .unwrap();
        assert_eq!(reopened, 1, "row must survive reopen");
        let w: f64 = conn
            .query_row(
                "SELECT core_w FROM tetrahedrons WHERE id = ?1",
                params![saved_id as i64],
                |r| r.get(0),
            )
            .unwrap();
        let t0: i64 = read_meta_raw(&conn, "space_t0_secs")
            .unwrap()
            .parse()
            .unwrap();
        let expect = crate::domain::geo4::w_of_unix_secs(1007, t0);
        assert!((w - expect).abs() < 1e-12, "healed {w} vs {expect}");
    }

    #[test]
    fn core_w_migrates_legacy_database() {
        let dir = tmp_dir("core_w_legacy");
        fs::create_dir_all(&dir).unwrap();
        let day = 86_400_i64;
        let birth = 1_767_225_600_i64;
        {
            // 老库形状：core_w 列不存在（S4 之前的 schema）
            let conn = Connection::open(dir.join("tetramem.db")).unwrap();
            conn.execute_batch(
                "CREATE TABLE tetrahedrons (id INTEGER PRIMARY KEY, core_x REAL NOT NULL, \
                 core_y REAL NOT NULL, core_z REAL NOT NULL, content TEXT NOT NULL, \
                 content_hash INTEGER NOT NULL, labels TEXT NOT NULL, mass REAL NOT NULL DEFAULT 1.0, \
                 timestamp INTEGER NOT NULL DEFAULT 0, aliases TEXT NOT NULL DEFAULT '[]', \
                 vertex_ids TEXT NOT NULL DEFAULT '[0,0,0,0]', embedding BLOB, \
                 valid_from INTEGER NOT NULL DEFAULT 0, valid_to INTEGER DEFAULT NULL); \
                 CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO tetrahedrons (id, core_x, core_y, core_z, content, content_hash, \
                 labels, mass, timestamp, aliases, vertex_ids) VALUES \
                 (1, 0.0, 0.0, 0.0, 'legacy', 1, '[]', 1.0, ?, '[]', '[0,0,0,0]')",
                params![birth],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO tetrahedrons (id, core_x, core_y, core_z, content, content_hash, \
                 labels, mass, timestamp, aliases, vertex_ids) VALUES \
                 (2, 1.0, 0.0, 0.0, 'legacy2', 2, '[]', 1.0, ?, '[]', '[0,0,0,0]')",
                params![birth + day],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO tetrahedrons (id, core_x, core_y, core_z, content, content_hash, \
                 labels, mass, timestamp, aliases, vertex_ids, valid_from) VALUES \
                 (3, 2.0, 0.0, 0.0, 'bitemporal', 3, '[]', 1.0, ?, '[]', '[0,0,0,0]', ?)",
                params![birth + 30 * day, birth + 2 * day],
            )
            .unwrap();
        }

        let storage = StorageManager::new(&dir).unwrap();
        let conn = storage.conn.lock();
        let t0: i64 = read_meta_raw(&conn, "space_t0_secs")
            .expect("t0 fixed from legacy rows")
            .parse()
            .unwrap();
        assert_eq!(t0, birth);
        // 行1: timestamp = birth → w = 0；行2: +1 天；行3: valid_from=+2 天 优先于 timestamp
        for (id, expect_w) in [
            (1_i64, crate::domain::geo4::w_of_unix_secs(birth, birth)),
            (2, crate::domain::geo4::w_of_unix_secs(birth + day, birth)),
            (
                3,
                crate::domain::geo4::w_of_unix_secs(birth + 2 * day, birth),
            ),
        ] {
            let w: f64 = conn
                .query_row(
                    "SELECT core_w FROM tetrahedrons WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap();
            assert!((w - expect_w).abs() < 1e-12, "row {id}: {w} vs {expect_w}");
        }
    }

    #[test]
    fn normalized_valid_from_prefers_bitemporal_start() {
        assert_eq!(normalized_valid_from(500, 900), 900);
        assert_eq!(normalized_valid_from(500, 0), 500);
        assert_eq!(normalized_valid_from(500, -3), 500);
    }
}
