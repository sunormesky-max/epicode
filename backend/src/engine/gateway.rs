use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::Arc;
use tokio::sync::broadcast;

use crate::domain::space::{Space, PORT_RESERVATION_OWNER};
use crate::domain::tetra::{MemoryPayload, TetraId};
use crate::domain::vertex::Point3;

use super::bus::{EngineEvent, EventSender};
use super::cognitive::CognitiveEngine;
use super::embedding::EmbeddingService;
use super::hnsw::HnswIndex;
use super::index_manager::IndexManager;
use super::knowledge::KnowledgeGraph;
use super::layer_pipeline::{
    audit_to_string, memorialize_security_event, LayerPipeline, RequestContext,
};
use super::search_engine::{SearchCtx, SearchEngineState};
use super::vector::{VectorLayer, EMBEDDING_DIM};

pub struct GatewayCenter {
    space: Arc<Space>,
    cognitive: Arc<CognitiveEngine>,
    embedding: Arc<EmbeddingService>,
    vector: Option<Arc<VectorLayer>>,
    tx: EventSender,
    pub knowledge: Arc<KnowledgeGraph>,
    search: SearchEngineState,
    index: IndexManager,
    pipeline: LayerPipeline,
    /// O-B 矛盾感知: Mem0 UPDATE路径检测到的矛盾对(旧id, sim) — 新tetra插入后建Contradicts边
    pending_contradictions: parking_lot::Mutex<Vec<(TetraId, f32)>>,
    /// P1-1 会话时序链: 每个来源代理最近一次创建的 (tetra id, 时间戳)。
    /// 同源 10 分钟窗口内的连续创建串成 Precedes 链——与 auto_link_one 的
    /// 相似度门槛互补, 不相似但同会话先后出现的记忆也获得时序关联,
    /// 供 PPR 有向遍历的后继(Successor)语义使用。
    session_chain: parking_lot::Mutex<HashMap<String, (TetraId, i64)>>,
    /// S4 M5a (#398): 进程内 Space4 镜像（灰度旋钮 space4_enabled="mirror"）。
    /// 3D 空间仍是系统记录源——镜像只做投影，供 M6 检索通道与结构统计。
    space4_mirror: parking_lot::RwLock<Option<Arc<crate::engine::space4_mirror::Space4Mirror>>>,
}

impl GatewayCenter {
    pub fn new(
        space: Arc<Space>,
        cognitive: Arc<CognitiveEngine>,
        tx: EventSender,
        _rx: broadcast::Receiver<EngineEvent>,
        knowledge: Arc<KnowledgeGraph>,
        embedding: Arc<EmbeddingService>,
        vector: Option<Arc<VectorLayer>>,
    ) -> Self {
        let mut hnsw = HnswIndex::new(EMBEDDING_DIM, 16, 200);
        let mut label_idx: HashMap<String, Vec<TetraId>> = HashMap::new();
        let mut chash_idx: HashMap<u64, TetraId> = HashMap::new();
        {
            let tetras = space.all_tetrahedrons();
            for t in &tetras {
                if !t.data.embedding.is_empty() && t.data.embedding.len() == EMBEDDING_DIM {
                    hnsw.insert(t.id, t.data.embedding.clone());
                }
                for label in &t.data.labels {
                    label_idx.entry(label.clone()).or_default().push(t.id);
                }
                chash_idx.entry(t.data.content_hash).or_insert(t.id);
            }
        }
        let gateway = Self {
            space: space.clone(),
            cognitive,
            embedding,
            vector,
            tx,
            knowledge,
            search: SearchEngineState::new(hnsw),
            index: IndexManager::new(label_idx, chash_idx),
            pipeline: LayerPipeline::new(space),
            pending_contradictions: parking_lot::Mutex::new(Vec::new()),
            session_chain: parking_lot::Mutex::new(HashMap::new()),
            space4_mirror: parking_lot::RwLock::new(None),
        };
        // P2-5 双重建去重: new() 已内联建好 HNSW, 标记当前版本——
        // start() 的 rebuild_hnsw 将因版本未变而跳过(原启动建两次索引)。
        gateway.index.mark_hnsw_built(&gateway.space);
        gateway
    }

    pub fn mark_dirty(&self, id: TetraId) {
        self.index.mark_dirty(id);
    }

    /// S4 M5a: attach the in-process Space4 mirror (grey dial). After this,
    /// every successful create is projected into the 4D space.
    pub fn attach_space4_mirror(&self, mirror: Arc<crate::engine::space4_mirror::Space4Mirror>) {
        *self.space4_mirror.write() = Some(mirror);
    }

    /// M10 (#398): is the in-process 4D mirror this account's default channel?
    pub fn space4_live(&self) -> bool {
        self.space4_mirror.read().as_ref().is_some_and(|m| m.live())
    }

    /// The attached 4D mirror, when the account's dial installed one.
    pub fn space4_mirror(&self) -> Option<Arc<crate::engine::space4_mirror::Space4Mirror>> {
        self.space4_mirror.read().clone()
    }

    pub fn invalidate_placement_cache(&self) {
        self.index.invalidate_placement_cache();
    }

    pub fn drain_dirty(&self) -> Vec<TetraId> {
        self.index.drain_dirty()
    }

    pub fn rebuild_hnsw(&self) {
        self.index.rebuild_hnsw(&self.search.hnsw, &self.space);
    }

    pub fn vector_clone(&self) -> Option<Arc<VectorLayer>> {
        self.vector.clone()
    }

    /// L1相2d: 批量预热嵌入缓存 — 键与compute_embedding一致(strip_meta_prefix后的clean文本)
    pub fn prewarm_embeddings(&self, texts: &[String]) -> usize {
        let cleans: Vec<String> = texts.iter().map(|t| Self::strip_meta_prefix(t)).collect();
        if let Some(ref vl) = self.vector {
            match vl.embed_batch(&cleans) {
                Ok(n) => {
                    if n > 0 {
                        tracing::info!(
                            "[Gateway] prewarm embeddings: {}/{} warmed",
                            n,
                            texts.len()
                        );
                    }
                    n
                }
                Err(e) => {
                    tracing::warn!("[Gateway] prewarm failed: {}", e);
                    0
                }
            }
        } else {
            0
        }
    }

    fn compute_embedding(&self, text: &str) -> Vec<f64> {
        let clean = Self::strip_meta_prefix(text);
        if let Some(ref vl) = self.vector {
            match vl.embed_passage(&clean) {
                Ok(emb) => return emb,
                Err(e) => tracing::warn!("[Gateway] ONNX embed failed: {}", e),
            }
        }
        if self.embedding.enabled() {
            match self.embedding.embed(&clean) {
                Ok(emb) => return emb,
                Err(e) => tracing::warn!("[Gateway] HTTP embed failed: {}", e),
            }
        }
        vec![]
    }

    pub fn strip_meta_prefix(text: &str) -> String {
        let trimmed = text.trim_start();
        if !trimmed.starts_with('[') {
            return text.to_string();
        }
        if let Some(end) = trimmed.find(']') {
            let bracket = &trimmed[..end + 1];
            if bracket.starts_with("[session_")
                || bracket.starts_with("[session|")
                || bracket.starts_with("[finding]")
                || bracket.starts_with("[decision]")
                || bracket.starts_with("[pattern]")
                || bracket.starts_with("[preference]")
            {
                let after = trimmed[end + 1..].trim_start();
                return after.to_string();
            }
            if bracket.contains("|")
                && (bracket.contains("am") || bracket.contains("pm"))
                && bracket.len() < 80
            {
                let after = trimmed[end + 1..].trim_start();
                if !after.is_empty() {
                    return after.to_string();
                }
            }
        }
        text.to_string()
    }

    pub fn create_memory(
        &self,
        content: &str,
        labels: Vec<String>,
    ) -> Result<CreateOutcome, String> {
        self.create_memory_with_time(content, labels, 0)
    }

    pub fn create_memory_with_time(
        &self,
        content: &str,
        labels: Vec<String>,
        timestamp: i64,
    ) -> Result<CreateOutcome, String> {
        let mut ctx = RequestContext::new_create(content, labels);
        let decision = self.pipeline.process_create(&mut ctx);
        if !decision.allowed {
            tracing::warn!(
                "[Gateway] request denied by pipeline: {} | trail: {}",
                decision.reason,
                audit_to_string(&ctx)
            );
            memorialize_security_event(
                &self.space,
                "create",
                &decision.reason,
                &audit_to_string(&ctx),
            );
            return Err(decision.reason);
        }

        let content = &ctx.content;
        let mut labels = std::mem::take(&mut ctx.labels);
        for boost in &decision.boost_labels {
            if !labels.iter().any(|l| l == boost) {
                labels.push(boost.clone());
            }
        }

        let content_hash = super::search_engine::hash_content(content);

        {
            if let Some(existing_id) = self.index.check_content_hash(content_hash) {
                if let Some(t) = self.space.get_tetrahedron(existing_id) {
                    if t.data.content == content.as_str() {
                        tracing::info!(
                            "duplicate detected (hash index), returning existing tetra {}",
                            t.id
                        );
                        let rels = self.knowledge.query_relations(t.id).len();
                        return Ok(CreateOutcome {
                            id: t.id,
                            is_new: false,
                            placement: None,
                            relations_formed: rels,
                        });
                    }
                }
            }
        }

        let ts = if timestamp > 0 {
            timestamp
        } else {
            chrono::Utc::now().timestamp()
        };

        let layer = crate::domain::cylinder::CylinderLayer::from_labels(&labels);
        let placement = self.find_best_placement(&labels, layer);
        let core = Point3::new(placement.core[0], placement.core[1], placement.core[2]);
        let has_port = placement.has_port;
        let reserved_port_vid = if has_port {
            match placement.port_vid {
                Some(vid) => Some(vid),
                None => {
                    self.index.invalidate_placement_cache();
                    return Err("seed placement has no reserved Port ID".into());
                }
            }
        } else {
            None
        };

        let embedding = self.compute_embedding(content);
        tracing::debug!(
            "[Gateway] embedding result: {} dims (vector={}, embed_svc={})",
            embedding.len(),
            self.vector.is_some(),
            self.embedding.enabled()
        );

        // ── 突破2 + 能力C: Mem0 记忆调和（ADD/UPDATE/DELETE/NOOP 四操作）──
        // 设计来自大卫#1189 + Mem0 两阶段调和。embedding 算完后、插入前，做 top-1 相似度检测。
        // 四操作决策：
        //   sim > 0.92  → DELETE（supersede 旧记忆：标失效+降权，新记忆照常创建）
        //   0.75-0.92   → UPDATE（旧记忆补充新标签 + 矛盾检测，新记忆照常创建）
        //   < 0.75      → NOOP（纯新增 ADD，无调和）
        if embedding.len() == EMBEDDING_DIM {
            let hnsw = self.search.hnsw.read();
            let neighbors = hnsw.search_knn(&embedding, 1, 50);
            if let Some((dup_id, dup_sim)) = neighbors.first() {
                let sim = *dup_sim;
                // D1: 对话类内容(轮次前缀/对话标签)用更高supersede阈值 —
                // 知识陈述近重复=该替换, 对话轮同话题≠重复(曾致87%写入被连环吞噬)
                let is_dialogue = content.starts_with("[user]")
                    || content.starts_with("[assistant]")
                    || labels
                        .iter()
                        .any(|l| l == "lme" || l == "chat" || l == "dialogue");
                let supersede_at = if is_dialogue {
                    super::governor::MEM0_SUPERSEDE_DIALOGUE
                } else {
                    super::governor::MEM0_SUPERSEDE_KNOWLEDGE
                };
                // P3-1 DG 模式分离门: 原始余弦在 0.92-0.95 区间无法区分
                // "同主题改写"与"真重复"。稀疏码(随机投影+WTA)放大改写差异:
                // 真重复 overlap≈1.0(同一嵌入重编码), 改写显著分叉。
                // 余弦过线但稀疏码分歧 → 降级 UPDATE(标签富集), 不做 supersede。
                const DG_DUP_OVERLAP_GATE: f64 = 0.5;
                let dg_allows_supersede = if sim > supersede_at {
                    let old_emb = self
                        .space
                        .get_tetrahedron(*dup_id)
                        .map(|t| t.data.embedding)
                        .unwrap_or_default();
                    if old_emb.len() == EMBEDDING_DIM && embedding.len() == EMBEDDING_DIM {
                        let overlap = super::sparse_code::encode(&embedding)
                            .overlap(&super::sparse_code::encode(&old_emb));
                        let ok = overlap >= DG_DUP_OVERLAP_GATE;
                        if !ok {
                            tracing::info!(
                                "[Gateway] DG pattern-separation: cos={:.3} but sparse overlap={:.3} < {DG_DUP_OVERLAP_GATE} — paraphrase, not duplicate (tetra {})",
                                sim, overlap, dup_id
                            );
                        }
                        ok
                    } else {
                        true // 无嵌入可比: 维持原余弦判决
                    }
                } else {
                    false
                };
                if dg_allows_supersede {
                    // DELETE 操作：高相似度 → supersede 旧记忆
                    tracing::info!(
                        "[Gateway] Mem0 DELETE: new {:.3} similar to tetra {}, superseding old",
                        sim,
                        dup_id
                    );
                    if let Some(mut old_tetra) = self.space.get_tetrahedron(*dup_id) {
                        let base_old_tetra = old_tetra.data.clone();
                        if !old_tetra.data.labels.iter().any(|l| l == "superseded") {
                            old_tetra.data.labels.push("superseded".into());
                        }
                        old_tetra.data.importance = (old_tetra.data.importance * 0.15)
                            .max(super::governor::IMPORTANCE_FLOOR); // 重要性下限宪法(O-A): supersede是社会性死亡, 不是检索除名
                        old_tetra.data.valid_to = Some(ts);
                        // 能力B：双时序——记录失效得知时间
                        old_tetra.data.invalidated_at = Some(ts);
                        let _ = self
                            .space
                            .patch_payload(*dup_id, &base_old_tetra, old_tetra.data);
                        // S2修复: Mem0 调和的旧记忆进脏集, auto_save 持久化 (重启不回滚)
                        self.mark_dirty(*dup_id);
                    }
                } else if sim > 0.75 {
                    // O-B 矛盾感知器官(推演v2病灶B: Contradicts仅0.2%且最弱0.236):
                    // 相似但含更新/否定信号词 → 旧记忆双时序失效 + 延迟建Contradicts边。
                    // 规则版先行(女娲换心后升级LLM判定)。
                    if reads_as_a_replacement(content) {
                        match self.space.get_tetrahedron(*dup_id) {
                            // 存入的知识和强制规则只被人有意挪开(assembler::is_deliberate_knowledge)
                            Some(old) if super::assembler::is_deliberate_knowledge(&old.data) => {
                                tracing::info!(
                                    "[Gateway] word match against kept knowledge: tetra {} left current (sim={:.3})",
                                    dup_id,
                                    sim
                                );
                            }
                            Some(mut old_tetra) => {
                                let base_old_tetra = old_tetra.data.clone();
                                old_tetra.data.expired_at = Some(ts);
                                if old_tetra.data.valid_to.is_none() {
                                    old_tetra.data.valid_to = Some(ts);
                                }
                                let _ = self.space.patch_payload(
                                    *dup_id,
                                    &base_old_tetra,
                                    old_tetra.data,
                                );
                                self.mark_dirty(*dup_id);
                                self.pending_contradictions
                                    .lock()
                                    .push((*dup_id, sim as f32));
                                tracing::info!(
                                    "[Gateway] O-B contradiction detected: new memory contradicts tetra {} (sim={:.3})",
                                    dup_id,
                                    sim
                                );
                            }
                            None => {}
                        }
                    }
                    // UPDATE 操作：中等相似度 → 旧记忆补充新标签（Mem0 调和）
                    if let Some(mut old_tetra) = self.space.get_tetrahedron(*dup_id) {
                        let base_old_tetra = old_tetra.data.clone();
                        let mut added = Vec::new();
                        for l in &labels {
                            // a topic label enriches the neighbour; a category,
                            // a status or the project it was filed under is the
                            // memory's own and stays with it
                            if !old_tetra.data.labels.contains(l)
                                && crate::engine::intake::is_shared_label(content, &labels, l)
                                && old_tetra.data.labels.len() < 15
                            {
                                old_tetra.data.labels.push(l.clone());
                                added.push(l.clone());
                            }
                        }
                        if !added.is_empty() {
                            tracing::info!("[Gateway] Mem0 UPDATE: tetra {} enriched with labels {:?} (sim={:.3})", dup_id, added, sim);
                            let _ =
                                self.space
                                    .patch_payload(*dup_id, &base_old_tetra, old_tetra.data);
                            // S2修复: 标签富集同样持久化
                            self.mark_dirty(*dup_id);
                        }
                    }
                }
                // sim < 0.75: NOOP（纯新增）
            }
        }

        let importance = if let Some(imp) = decision.modified_importance {
            imp
        } else {
            Self::compute_importance(content, &labels)
        };
        let positions = crate::domain::tetra::Tetrahedron::compute_vertices(core);
        let identity_stamp = ctx.identity_hash.clone();
        let data = MemoryPayload {
            content: content.to_string(),
            content_hash,
            labels,
            timestamp: ts,
            aliases: vec![],
            embedding,
            importance,
            enforced: false,
            rationale: None,
            access_count: 0,
            memory_type: None,
            identity_stamp,
            source_agent: ctx.source_agent.clone(),
            valid_from: ts,
            valid_to: None,
            expired_at: None,
            invalidated_at: None,
            memory_class: None,
            last_reviewed_ts: None,
        };
        let tetra = crate::domain::tetra::Tetrahedron {
            id: 0,
            vertex_ids: [0; 4],
            core,
            data,
            mass: 1.0,
        };

        match self.space.add_tetrahedron(&tetra, &positions) {
            Ok(id) => {
                if let Some(port_vid) = reserved_port_vid {
                    if let Err(e) = self.space.transfer_cylinder_port_reservation(port_vid, id) {
                        let rollback = self.space.remove_tetrahedron(id);
                        let release = self.space.release_cylinder_port_reservation(port_vid);
                        self.index.invalidate_placement_cache();
                        if let Err(rollback_error) = rollback {
                            tracing::error!(
                                "[Gateway] failed to roll back tetra {}: {}",
                                id,
                                rollback_error
                            );
                        }
                        if let Err(release_error) = release {
                            tracing::error!(
                                "[Gateway] failed to release Port {}: {}",
                                port_vid,
                                release_error
                            );
                        }
                        return Err(format!(
                            "failed to connect seed tetrahedron {} to Port {}: {}",
                            id, port_vid, e
                        ));
                    }
                }
                {
                    let t = self.space.get_tetrahedron(id);
                    if let Some(t) = &t {
                        if !t.data.embedding.is_empty() && t.data.embedding.len() == EMBEDDING_DIM {
                            let mut hnsw = self.search.hnsw.write();
                            hnsw.insert(id, t.data.embedding.clone());
                        }
                    }
                }
                // S4 M5a (#398): grey-dial mirror — project the successful
                // create into the in-process Space4 (3D stays the record).
                if let Some(mirror) = self.space4_mirror.read().as_ref() {
                    let t = self.space.get_tetrahedron(id);
                    if let Some(t) = &t {
                        if mirror.mirror_create(t).is_none() {
                            tracing::debug!("[S4-mirror] create {} rejected by the 4D guards", id);
                        }
                    }
                }
                // P1-1 会话时序链(必须在 auto_link_one 之前): 同源 10 分钟窗口内的
                // 连续创建串成 Precedes 链——与相似度门槛互补, "先问 A 后问 B"这种
                // 不相似但同会话的先后关系是 SR/PPR 后继语义的核心转移来源。
                // 生产实测(v2.2.0): auto_link_one 用满 50 边上限后, 排在其后的
                // 链边会被 add_relation 的饱和检查静默丢弃——链边必须最先落位。
                {
                    const SESSION_CHAIN_WINDOW_SECS: i64 = 600;
                    let chain_key = ctx
                        .source_agent
                        .clone()
                        .unwrap_or_else(|| "default".to_string());
                    let mut chain = self.session_chain.lock();
                    if let Some(&(prev_id, prev_ts)) = chain.get(&chain_key) {
                        let gap = (ts - prev_ts).abs();
                        if prev_id != id && gap <= SESSION_CHAIN_WINDOW_SECS {
                            self.knowledge.add_relation(
                                prev_id,
                                id,
                                crate::engine::knowledge::RelationType::Precedes,
                                0.5,
                            );
                        }
                    }
                    chain.insert(chain_key, (id, ts));
                }
                // P1-6 多路召回: 向量近邻(HNSW top-20)并入 auto_link_one 候选——
                // 此前候选只有标签命中, 语义相近但标签不同的记忆永远连不上边
                let vector_candidates: Vec<TetraId> = {
                    let t = self.space.get_tetrahedron(id);
                    let emb = t.map(|t| t.data.embedding.clone()).unwrap_or_default();
                    if emb.len() == EMBEDDING_DIM {
                        let hnsw = self.search.hnsw.read();
                        hnsw.search_knn(&emb, 20, 50)
                            .into_iter()
                            .map(|(nid, _)| nid)
                            .collect()
                    } else {
                        Vec::new()
                    }
                };
                self.knowledge.auto_link_one(
                    id,
                    &self.space,
                    &self.index.label_index.lock(),
                    &vector_candidates,
                );
                // O-B: flush 矛盾对 → Contradicts 边(矛盾感知器官的突触)
                {
                    let pending: Vec<(TetraId, f32)> =
                        std::mem::take(&mut *self.pending_contradictions.lock());
                    for (old_id, csim) in pending {
                        self.knowledge.add_relation(
                            id,
                            old_id,
                            crate::engine::knowledge::RelationType::Contradicts,
                            (csim as f64).clamp(0.35, 0.85),
                        );
                    }
                }
                let created_labels = self
                    .space
                    .get_tetrahedron(id)
                    .map(|t| t.data.labels.clone())
                    .unwrap_or_default();
                self.index.insert_labels(id, &created_labels);
                self.index.insert_content_hash(content_hash, id);
                let _ = self.tx.send(EngineEvent::TetrahedronCreated(id));
                self.search.invalidate_df_cache();
                self.index.invalidate_placement_cache();
                let relations_formed = self.knowledge.query_relations(id).len();
                tracing::info!(
                    "memory created: tetra {} hash={} rels={}",
                    id,
                    content_hash,
                    relations_formed
                );
                Ok(CreateOutcome {
                    id,
                    is_new: true,
                    placement: Some(placement),
                    relations_formed,
                })
            }
            Err(e) => {
                if let Some(port_vid) = reserved_port_vid {
                    if let Err(release_error) =
                        self.space.release_cylinder_port_reservation(port_vid)
                    {
                        tracing::error!(
                            "[Gateway] failed to release Port {}: {}",
                            port_vid,
                            release_error
                        );
                    }
                }
                self.index.invalidate_placement_cache();
                Err(e)
            }
        }
    }

    fn compute_importance(content: &str, labels: &[String]) -> f64 {
        let mut score: f64 = 1.0;
        let lower = content.to_lowercase();

        let high_value_keywords = [
            "架构",
            "architecture",
            "决策",
            "decision",
            "关键",
            "critical",
            "重要",
            "important",
            "核心",
            "core",
            "设计",
            "design",
            "安全",
            "security",
            "部署",
            "deploy",
            "production",
            "生产",
            "数据库",
            "database",
            "密钥",
            "secret",
            "密钥",
            "key",
            "约束",
            "constraint",
            "不能改",
            "陷阱",
            "坑",
            "pitfall",
            "血的教训",
            "lesson",
            "bug",
            "修复",
            "fix",
        ];
        for kw in &high_value_keywords {
            if lower.contains(kw) {
                score += 0.3;
            }
        }

        let low_value_keywords = [
            "测试",
            "test",
            "tmp",
            "临时",
            "scratch",
            "实验",
            "experiment",
            "随便",
            "hello world",
            "测试内容",
            "testing 123",
        ];
        for kw in &low_value_keywords {
            if lower.contains(kw) {
                score -= 0.3;
            }
        }

        let high_value_labels = [
            "decision",
            "architecture",
            "security",
            "critical",
            "project-context",
            "deployment",
            "configuration",
        ];
        for label in labels {
            let label_lower = label.to_lowercase();
            for hv in &high_value_labels {
                if label_lower.contains(hv) {
                    score += 0.4;
                }
            }
        }

        let low_value_labels = ["test", "testing", "tmp", "scratch", "junk"];
        for label in labels {
            let label_lower = label.to_lowercase();
            for lv in &low_value_labels {
                if label_lower == *lv {
                    score -= 0.5;
                }
            }
        }

        let content_len = content.len();
        if content_len > 500 {
            score += 0.2;
        }
        if content_len > 1500 {
            score += 0.3;
        }

        score.clamp(0.1, 3.0)
    }

    fn find_best_placement(
        &self,
        labels: &[String],
        layer: crate::domain::cylinder::CylinderLayer,
    ) -> PlacementOutcome {
        let mk = |core: Point3, has_port: bool, is_seed: bool, is_orphan: bool| {
            // 防堆叠终检: clamp_z 的层边界夹持(最多 ~0.7)可把候选核心平移到既有核心
            // 之上, 造成 4 顶点全合并——insert_tetra 守卫会拒绝并使创建失败。
            // 向日葵序让位(黄金角+√k 半径): 各方向准均匀铺开且无重复访问,
            // 精确检测"4 顶点全合并", 让位到 ≤3 共享的落点(合法单点共享)。
            let origin = core;
            let mut placed = origin;
            let mut resolved = false;
            for k in 0..24u8 {
                let probe = if k == 0 {
                    origin
                } else {
                    let theta = k as f64 * 2.399_963; // 黄金角 ≈137.5°
                    let r = 1.5 * (k as f64).sqrt();
                    Point3::new(
                        origin.x + r * theta.cos(),
                        origin.y + r * theta.sin(),
                        origin.z,
                    )
                };
                let verts = crate::domain::tetra::Tetrahedron::compute_vertices(probe);
                if self.space.count_vertex_merges(&verts) < 4 {
                    placed = probe;
                    resolved = true;
                    break;
                }
            }
            if !resolved {
                tracing::warn!(
                    "[Gateway] destack spiral exhausted near ({:.1},{:.1},{:.1})",
                    origin.x,
                    origin.y,
                    origin.z
                );
            }
            let verts = crate::domain::tetra::Tetrahedron::compute_vertices(placed);
            PlacementOutcome {
                layer: layer.as_str(),
                core: [placed.x, placed.y, placed.z],
                has_port,
                is_seed,
                is_orphan,
                vertices_shared: self.space.count_vertex_merges(&verts) as usize,
                port_vid: None,
            }
        };
        let zone = self.space.zone_for_layer(layer);

        // P2-5: 轻量层内元数据 (id, core, labels)——不再全库深拷贝四面体
        // (每只含 8KB 嵌入, N=10⁴ 时单次创建克隆 ~80MB)。
        let in_layer: Vec<(TetraId, Point3, Vec<String>)> = self.space.tetras_meta_in_zone(&zone);

        let clamp_z = |mut p: Point3| -> Point3 {
            p.z = p.z.max(zone.z_min + 0.1).min(zone.z_max - 0.1);
            p
        };

        if !in_layer.is_empty() {
            use rand::RngExt;
            let orphan_roll: f64 = rand::rng().random();
            let has_label_anchor = in_layer
                .iter()
                .any(|(_, _, ls)| ls.iter().any(|label| labels.contains(label)));
            if !has_label_anchor && orphan_roll < 0.07 {
                let z = zone.center_z();
                let mut rng = rand::rng();
                let angle: f64 = rng.random_range(0.0..std::f64::consts::TAU);
                let dist: f64 = rng.random_range(8.0..15.0);
                let orphan_pos = Point3::new(angle.cos() * dist, angle.sin() * dist, z);
                let result = clamp_z(self.find_adjacent_position(orphan_pos));
                tracing::debug!(
                    "[Gateway] orphan placement at ({:.1},{:.1},{:.1})",
                    result.x,
                    result.y,
                    result.z
                );
                return mk(result, false, false, true);
            }
        }

        if in_layer.is_empty() {
            let z = zone.center_z();
            let port_opt = self
                .space
                .assign_cylinder_port(layer, PORT_RESERVATION_OWNER);
            let port_vid = port_opt.map(|(vid, _)| vid);
            let anchor = if let Some((_vid, pos)) = port_opt {
                pos
            } else {
                Point3::new(0.0, 0.0, z)
            };
            let result = clamp_z(self.find_adjacent_position(anchor));
            let mut outcome = mk(result, port_opt.is_some(), true, false);
            outcome.port_vid = port_vid; // 精确 port vid（kimi2.7 #1）
            return outcome;
        }

        let anchor_center = self.find_anchor_by_labels(labels, &in_layer);
        let anchor_verts = crate::domain::tetra::Tetrahedron::compute_vertices(anchor_center);

        let mut best_result = clamp_z(self.find_adjacent_position(anchor_verts[0]));
        let mut best_merges = {
            let v = crate::domain::tetra::Tetrahedron::compute_vertices(best_result);
            self.space.count_vertex_merges(&v)
        };
        for &av in &anchor_verts[1..] {
            let candidate = clamp_z(self.find_adjacent_position(av));
            let cv = crate::domain::tetra::Tetrahedron::compute_vertices(candidate);
            let merges = self.space.count_vertex_merges(&cv);
            if merges > best_merges {
                best_merges = merges;
                best_result = candidate;
            }
        }

        // Joining an existing cluster: the new tetra shares vertices with the anchor and is
        // reachable from the cluster's seed-port via BFS — it does NOT need its own port.
        // One-port-per-polyhedron keeps Port count ≈ cluster count (avoids per-tetra port
        // exhaustion + keeps Port = cluster handle, not a per-tetra admin flag).
        mk(best_result, false, false, false)
    }

    fn find_anchor_by_labels(
        &self,
        labels: &[String],
        in_layer: &[(TetraId, Point3, Vec<String>)],
    ) -> Point3 {
        let label_idx = self.index.label_index.lock();
        let mut score_map: HashMap<TetraId, usize> = HashMap::new();
        for label in labels {
            if let Some(ids) = label_idx.get(label) {
                for &id in ids {
                    *score_map.entry(id).or_insert(0) += 1;
                }
            }
        }

        if let Some((&best_id, _)) = score_map.iter().max_by_key(|(_, s)| *s) {
            if let Some((_, core, _)) = in_layer.iter().find(|(id, _, _)| *id == best_id) {
                return *core;
            }
        }

        if let Some(nearest) = self.space.nearest_tetrahedron_to(Point3::zero()) {
            if let Some((_, core, _)) = in_layer.iter().find(|(id, _, _)| *id == nearest.0) {
                return *core;
            }
        }

        Point3::zero()
    }

    fn find_adjacent_position(&self, anchor: Point3) -> Point3 {
        let offsets = crate::domain::tetra::Tetrahedron::compute_vertices(Point3::zero());

        let mut best_pos = None;
        let mut best_merges = -1i32;

        for offset in &offsets {
            let center = Point3::new(
                anchor.x - offset.x,
                anchor.y - offset.y,
                anchor.z - offset.z,
            );
            // Reusing an existing center would merge all four vertices and stack
            // a second tetrahedron on exactly the same geometry.
            // P2-5: tetra_grid 27 邻域查询 O(27k), 替代全层线性扫描。
            if self
                .space
                .core_exists_near(&center, crate::domain::vertex::VERTEX_MERGE_EPSILON)
            {
                continue;
            }
            let verts = crate::domain::tetra::Tetrahedron::compute_vertices(center);
            let merges = self.space.count_vertex_merges(&verts);

            if merges > best_merges {
                best_merges = merges;
                best_pos = Some(center);
            }
        }

        best_pos.unwrap_or_else(|| {
            // 饱和兜底: 全部 4 个槽位核心被占用时, 旧版返回 anchor 本身——
            // 可能与既有四面体完全堆叠(现被 insert_tetra 防堆叠守卫拒绝, 创建失败)。
            // 改为沿 +x 逐格退让, 找到与既有核心错开 ≥0.2 的第一个落点(27 邻域查询)。
            let mut probe = anchor;
            for _ in 0..16 {
                probe = Point3::new(probe.x + 2.0, probe.y, probe.z);
                if !self
                    .space
                    .core_exists_near(&probe, crate::domain::vertex::VERTEX_MERGE_EPSILON * 4.0)
                {
                    return probe;
                }
            }
            anchor
        })
    }

    pub fn search(
        &self,
        query: &str,
        k: usize,
    ) -> Result<Vec<(TetraId, f64, f64, MemoryPayload)>, String> {
        self.search_filtered(query, k, None)
    }

    pub fn search_filtered(
        &self,
        query: &str,
        k: usize,
        filters: Option<&super::search_engine::SearchFilters>,
    ) -> Result<Vec<(TetraId, f64, f64, MemoryPayload)>, String> {
        let mut ctx = RequestContext::new_search(query);
        let decision = self.pipeline.process_search(&mut ctx);
        if !decision.allowed {
            tracing::warn!(
                "[Gateway] search denied by pipeline: {} | trail: {}",
                decision.reason,
                audit_to_string(&ctx)
            );
            return Err(decision.reason);
        }

        let mirror_guard = self.space4_mirror.read();
        let ctx_s = SearchCtx {
            state: &self.search,
            space: &self.space,
            knowledge: &self.knowledge,
            cognitive: &self.cognitive,
            embedding: &self.embedding,
            label_index: &self.index.label_index,
            space4_mirror: mirror_guard.as_deref(),
        };
        super::search_engine::search(&ctx_s, query, k, self.vector.as_deref(), filters)
    }

    /// Phase 1 检索可信度重建: 带模式的搜索(返回 5-tuple 含 matched_by)
    ///
    /// mode 从 filters 里提取(未传 filters 时为账号默认 SearchMode::Default:
    /// 4D 档位 live → space4 排序, 否则 Hybrid; 一页不满时的回填在调度层,
    /// 治理过滤之后按真实的 limit 决定)。
    /// exact 模式走 search_exact 纯 BM25 通道, 其他模式走各自通道。
    /// L1相2b: 创建路径专用去重检索 — 纯向量topK(HNSW knn+过期过滤), 不走BM25/KG全混合管线。
    /// 每条写入的内嵌去重不该花1.2s混合检索; 精确重复已有content_hash索引拦截。
    pub fn search_vector_only(
        &self,
        query: &str,
        k: usize,
    ) -> Result<Vec<(TetraId, f64, f64, MemoryPayload)>, String> {
        let mut ctx = RequestContext::new_search(query);
        let decision = self.pipeline.process_search(&mut ctx);
        if !decision.allowed {
            return Err(decision.reason);
        }
        let embedding = self.compute_embedding(query);
        if embedding.len() != EMBEDDING_DIM {
            return Ok(Vec::new());
        }
        let now = chrono::Utc::now().timestamp();
        let hnsw = self.search.hnsw.read();
        let knn = hnsw.search_knn(&embedding, k, 50);
        let mut out = Vec::with_capacity(knn.len());
        for (id, sim) in knn {
            if let Some(t) = self.space.get_tetrahedron(id) {
                let expired = t.data.valid_to.is_some_and(|v| v <= now);
                let superseded = t.data.labels.iter().any(|l| l == "superseded");
                if !expired && !superseded {
                    out.push((id, sim, 0.0, t.data));
                }
            }
        }
        Ok(out)
    }

    pub fn search_filtered_with_mode(
        &self,
        query: &str,
        k: usize,
        filters: Option<&super::search_engine::SearchFilters>,
    ) -> Result<Vec<super::search_engine::ScoredWithMatch>, String> {
        let mut ctx = RequestContext::new_search(query);
        let decision = self.pipeline.process_search(&mut ctx);
        if !decision.allowed {
            tracing::warn!(
                "[Gateway] search denied by pipeline: {} | trail: {}",
                decision.reason,
                audit_to_string(&ctx)
            );
            return Err(decision.reason);
        }

        let mirror_guard = self.space4_mirror.read();
        let ctx_s = SearchCtx {
            state: &self.search,
            space: &self.space,
            knowledge: &self.knowledge,
            cognitive: &self.cognitive,
            embedding: &self.embedding,
            label_index: &self.index.label_index,
            space4_mirror: mirror_guard.as_deref(),
        };
        let mode = filters.map(|f| f.mode).unwrap_or_default();
        super::search_engine::search_with_mode(
            &ctx_s,
            query,
            k,
            self.vector.as_deref(),
            filters,
            mode,
        )
    }

    /// `visible` decides which memories the walk may enter (see
    /// `expand_ordered`). The seeds are the caller's to choose; they are not
    /// checked again.
    pub fn expand_from_seeds_with_clusters(
        &self,
        seed_results: &[(TetraId, f64, f64, MemoryPayload)],
        depth: usize,
        clusters: &[crate::domain::space::Cluster],
        visible: &dyn Fn(TetraId) -> bool,
    ) -> Vec<(TetraId, f64, f64, Vec<String>, String, i64)> {
        self.expand_ordered(
            seed_results,
            depth,
            clusters,
            super::walk_order::recall_seeds(),
            super::walk_order::recall_links(),
            visible,
        )
    }

    /// [`Self::expand_from_seeds_with_clusters`] with both orders given.
    ///
    /// A memory `visible` rejects is skipped like a missing one: it is not
    /// collected, not walked through and does not spend an expansion slot, so
    /// the order of the memories that are collected is the order the same walk
    /// reaches them in when nothing is rejected. The check runs outside the
    /// relation table's lock.
    fn expand_ordered(
        &self,
        seed_results: &[(TetraId, f64, f64, MemoryPayload)],
        depth: usize,
        clusters: &[crate::domain::space::Cluster],
        seed_order: super::walk_order::SeedOrder,
        links: super::walk_order::LinkOrder,
        visible: &dyn Fn(TetraId) -> bool,
    ) -> Vec<(TetraId, f64, f64, Vec<String>, String, i64)> {
        // 按编号有序: 结果里并列的条目落在截断线上时留下谁, 不能取决于哈希表的
        // 遍历顺序(每次启动都不一样)。每一步先走哪条关系见 get_relations。
        let mut collected: BTreeMap<u64, (f64, Vec<String>, String, i64, f64)> = BTreeMap::new();
        for (id, sim, _mass, payload) in seed_results {
            collected.insert(
                *id,
                (
                    *sim,
                    payload.labels.clone(),
                    payload.content.clone(),
                    payload.timestamp,
                    0.0,
                ),
            );
        }

        let mut frontier: Vec<(u64, usize, f64)> = seed_results
            .iter()
            .map(|(id, sim, _, _)| (*id, 0, *sim))
            .collect();
        let mut visited: HashSet<u64> = seed_results.iter().map(|(id, _, _, _)| *id).collect();

        let cluster_map: HashMap<u64, usize> = clusters
            .iter()
            .enumerate()
            .flat_map(|(ci, c)| c.tetra_ids.iter().map(move |&id| (id, ci)))
            .collect();

        let max_expand = 80;
        let mut expanded = 0;
        while let Some((current_id, d, inherited_sim)) = pop_next(&mut frontier, seed_order) {
            if expanded >= max_expand {
                break;
            }
            if d >= depth {
                continue;
            }
            for (target_id, _rel_type, strength) in self.recall_links(current_id, links, seed_order)
            {
                if visited.contains(&target_id) {
                    if let Some(entry) = collected.get_mut(&target_id) {
                        let new_assoc = inherited_sim * strength.clamp(0.0, 1.0);
                        if new_assoc > entry.4 {
                            entry.4 = new_assoc;
                        }
                    }
                    continue;
                }
                if !visible(target_id) {
                    continue;
                }
                visited.insert(target_id);
                if let Some(payload) = self.get_node(target_id) {
                    let assoc = inherited_sim * strength.clamp(0.0, 1.0);
                    collected.insert(
                        target_id,
                        (
                            0.0,
                            payload.labels,
                            payload.content,
                            payload.timestamp,
                            assoc,
                        ),
                    );
                    frontier.push((target_id, d + 1, assoc));
                    expanded += 1;
                }
            }

            if let Some(&ci) = cluster_map.get(&current_id) {
                if d + 1 < depth && ci < clusters.len() {
                    for &nid in &clusters[ci].tetra_ids {
                        if nid != current_id
                            && !visited.contains(&nid)
                            && expanded < max_expand
                            && visible(nid)
                        {
                            visited.insert(nid);
                            if let Some(p) = self.get_node(nid) {
                                let cs = inherited_sim * 0.5;
                                collected.insert(nid, (0.0, p.labels, p.content, p.timestamp, cs));
                                frontier.push((nid, d + 1, cs));
                                expanded += 1;
                            }
                        }
                    }
                }
            }
        }
        collected
            .into_iter()
            .map(|(id, (ds, ls, c, ts, a))| (id, ds, a, ls, c, ts))
            .collect()
    }

    /// 一个节点的全部关系, 按关系表的存储顺序给出。
    ///
    /// 召回的扩展名额有限、先走到谁谁占住, 这里的顺序就是答案的一部分:
    /// 同一份数据每次启动的行序相同。改成“最强的先走”会换掉一大批结果
    /// (3.2.0 的回放对比: 召回通道新旧只剩 6% 一致, 没过闸门, 没有上线)。
    /// 那个走法留在 `EPICODE_RECALL_LINK_ORDER` 里, 默认不启。
    pub fn get_relations(&self, id: TetraId) -> Vec<(TetraId, String, f64)> {
        self.knowledge
            .query_relations(id)
            .into_iter()
            .map(|(tid, rt, s)| (tid, format!("{}", rt), s))
            .collect()
    }

    /// The relations the recall expansion walks out of one node. A stack
    /// frontier leaves on the last relation pushed, so for it "the strongest
    /// link is walked first" means the list runs weak to strong (among equals
    /// the higher id first). The best-first frontier picks by inherited score
    /// and does not care; it gets the plain strong-to-weak list.
    fn recall_links(
        &self,
        id: TetraId,
        links: super::walk_order::LinkOrder,
        seed_order: super::walk_order::SeedOrder,
    ) -> Vec<(TetraId, String, f64)> {
        let mut relations = self.get_relations(id);
        if links == super::walk_order::LinkOrder::StrongestFirst {
            relations.sort_by(|a, b| {
                let strength = a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal);
                let id = a.0.cmp(&b.0);
                if seed_order == super::walk_order::SeedOrder::Stack {
                    // the stack leaves on the last one listed: weak to strong,
                    // and among equals the higher id first
                    strength.then(id.reverse())
                } else {
                    // best-first takes by inherited score: strong to weak
                    strength.reverse().then(id)
                }
            });
        }
        relations
    }

    pub fn get_concepts(&self) -> Vec<(String, usize)> {
        self.knowledge
            .get_concepts()
            .into_iter()
            .map(|c| (c.label, c.member_count as usize))
            .collect()
    }

    pub fn relation_count_kg(&self) -> usize {
        self.knowledge.relation_count()
    }

    pub fn concept_count_kg(&self) -> usize {
        self.knowledge.concept_count()
    }

    pub fn export_graph(&self, node_limit: usize) -> super::knowledge::GraphExport {
        self.knowledge.export_graph(&self.space, node_limit)
    }

    pub fn decay_relations(&self) -> usize {
        self.knowledge.decay_relations()
    }

    pub fn get_top_concepts(&self, limit: usize) -> Vec<(String, u64)> {
        self.knowledge.get_top_concepts(limit)
    }

    pub fn get_node(&self, id: TetraId) -> Option<MemoryPayload> {
        self.space.get_tetrahedron(id).map(|t| t.data)
    }

    pub fn stats(&self) -> SpaceStats {
        SpaceStats {
            tetra_count: self.space.tetra_count(),
            vertex_count: self.space.vertex_count(),
            clusters: self.space.find_clusters().len(),
        }
    }

    pub fn load_context(&self, limit: usize) -> Vec<(TetraId, f64, String, Vec<String>)> {
        let tetras = self.space.all_tetrahedrons();
        let mut scored: Vec<(TetraId, f64, String, Vec<String>)> = tetras
            .into_iter()
            .filter(|t| t.data.importance >= 0.3)
            .filter(|t| !t.data.labels.iter().any(|l| l == "junk"))
            .map(|t| {
                let score = t.data.importance * (1.0 + (t.mass - 1.0).max(0.0) * 0.1);
                let preview: String = t.data.content.chars().take(200).collect();
                (t.id, score, preview, t.data.labels)
            })
            .collect();
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(limit);
        scored
    }

    /// The rules in force: flagged `enforced` and not retired (expired,
    /// superseded, quarantined or marked outdated). A rule marked outdated
    /// used to keep coming back as a hard constraint — the label changed
    /// nothing until the flag was cleared. Listed by id, so the order of the
    /// constraints survives a restart.
    pub fn get_enforced_patterns(&self) -> Vec<(TetraId, String, Vec<String>)> {
        let label_idx = self.index.label_index.lock();
        let mut ids = label_idx.get("enforced").cloned().unwrap_or_default();
        drop(label_idx);
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .filter_map(|id| self.space.get_tetrahedron(id))
            .filter(|t| t.data.enforced && !super::assembler::is_retired(&t.data))
            .map(|t| (t.id, t.data.content, t.data.labels))
            .collect()
    }

    pub fn list_by_labels(&self, labels: &[&str], limit: usize) -> Vec<(TetraId, MemoryPayload)> {
        self.list_by_labels_matching(labels, limit, |_, _| true)
    }

    pub fn list_by_labels_matching(
        &self,
        labels: &[&str],
        limit: usize,
        mut include: impl FnMut(TetraId, &MemoryPayload) -> bool,
    ) -> Vec<(TetraId, MemoryPayload)> {
        let label_idx = self.index.label_index.lock();
        let mut seen = HashSet::new();
        let mut results = Vec::new();
        for label in labels {
            if let Some(ids) = label_idx.get(*label) {
                for &id in ids {
                    if seen.insert(id) {
                        if let Some(t) = self.space.get_tetrahedron(id) {
                            if include(id, &t.data) {
                                results.push((id, t.data.clone()));
                            }
                        }
                    }
                }
            }
        }
        drop(label_idx);
        results.sort_by_key(|b| std::cmp::Reverse(b.1.timestamp));
        results.truncate(limit);
        results
    }

    pub fn list_recent(&self, offset: usize, limit: usize) -> Vec<(TetraId, MemoryPayload)> {
        let mut all: Vec<(TetraId, MemoryPayload)> = self
            .space
            .all_tetrahedrons()
            .into_iter()
            .map(|t| (t.id, t.data))
            .collect();
        all.sort_by_key(|b| std::cmp::Reverse(b.1.timestamp));
        all.into_iter().skip(offset).take(limit).collect()
    }

    pub fn access_counts_snapshot(&self) -> Vec<(TetraId, u32)> {
        self.search.access_counts_snapshot()
    }

    /// 清空 session access_counts（flush 后调用，防止重启后覆写历史值）
    pub fn reset_session_access_counts(&self) {
        self.search.access_counts.lock().clear();
    }

    pub fn search_metrics(&self) -> SearchMetrics {
        let total = self.search.search_total.load(AtomicOrdering::Relaxed);
        let hits = self.search.search_hits.load(AtomicOrdering::Relaxed);
        let miss_queries: Vec<String> = self
            .search
            .search_miss_queries
            .lock()
            .iter()
            .cloned()
            .collect();
        let top_labels: Vec<(String, u32)> = {
            let mut v: Vec<_> = self
                .search
                .search_top_labels
                .lock()
                .iter()
                .map(|(k, &v)| (k.clone(), v))
                .collect();
            v.sort_by_key(|b| std::cmp::Reverse(b.1));
            v.truncate(10);
            v
        };
        let hot_memories: Vec<(TetraId, u32)> = {
            let mut v: Vec<_> = self
                .search
                .access_counts
                .lock()
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect();
            v.sort_by_key(|b| std::cmp::Reverse(b.1));
            v.truncate(10);
            v
        };
        SearchMetrics {
            total,
            hits,
            miss_queries,
            top_labels,
            hot_memories,
        }
    }

    pub fn list_nodes(&self) -> Vec<(TetraId, MemoryPayload)> {
        self.space
            .all_tetrahedrons()
            .into_iter()
            .map(|t| (t.id, t.data))
            .collect()
    }

    pub fn update_label_index(&self, id: TetraId, old_labels: &[String], new_labels: &[String]) {
        self.index.update_label_index(id, old_labels, new_labels);
        // M10 (#398): labels decide a cell's layer/band — re-project it so the
        // live 4D channel finds the memory by the labels it carries now.
        if let Some(mirror) = self.space4_mirror.read().as_ref() {
            if let Some(t) = self.space.get_tetrahedron(id) {
                let mut payload = t.data.clone();
                payload.labels = new_labels.to_vec();
                mirror.mirror_relabel(id, &payload);
            }
        }
    }

    pub fn remove_from_label_index(&self, id: TetraId, labels: &[String]) {
        self.index.remove_from_label_index(id, labels);
    }

    pub fn remove_from_hnsw(&self, id: TetraId) {
        self.search.hnsw.write().remove(id);
    }

    pub fn remove_from_content_hash(&self, id: TetraId) {
        self.index.remove_from_content_hash(id);
    }

    pub fn update_content(&self, id: TetraId, new_content: &str) -> Result<(), String> {
        let existing = self
            .space
            .get_tetrahedron(id)
            .ok_or_else(|| format!("tetrahedron {} not found", id))?;

        let new_hash = super::search_engine::hash_content(new_content);
        let new_embedding = self.compute_embedding(new_content);

        self.search.hnsw.write().remove(id);
        self.index.remove_from_content_hash(id);

        let mut new_payload = existing.data.clone();
        new_payload.content = new_content.to_string();
        new_payload.content_hash = new_hash;
        new_payload.embedding = new_embedding.clone();
        self.space.patch_payload(id, &existing.data, new_payload)?;

        if !new_embedding.is_empty() && new_embedding.len() == EMBEDDING_DIM {
            self.search.hnsw.write().insert(id, new_embedding);
        }
        self.index.insert_content_hash(new_hash, id);

        self.search.invalidate_df_cache();
        self.index.invalidate_placement_cache();

        tracing::info!("[Gateway] content updated: tetra {}", id);
        Ok(())
    }

    pub fn on_tetra_removed(&self, id: TetraId, labels: &[String]) {
        self.search.hnsw.write().remove(id);
        self.index.remove_from_label_index(id, labels);
        self.index.remove_from_content_hash(id);
        self.index.remove_dirty(id);
        self.index.invalidate_placement_cache();
        self.search.invalidate_df_cache();
        // M10 (#398): drop the cell from the live 4D mirror with its record.
        if let Some(mirror) = self.space4_mirror.read().as_ref() {
            mirror.mirror_remove(id);
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SpaceStats {
    pub tetra_count: usize,
    pub vertex_count: usize,
    pub clusters: usize,
}

/// SMRP §7.2 — 安置副产物：一条新记忆"住进了社区的什么位置"。
#[derive(Debug, Clone, serde::Serialize)]
pub struct PlacementOutcome {
    pub layer: &'static str,
    pub core: [f64; 3],
    pub has_port: bool,
    pub is_seed: bool,
    pub is_orphan: bool,
    pub vertices_shared: usize,
    /// 领取的 Port vertex id（kimi2.7 #1：精确 reassign 而非 sentinel 匹配）
    pub port_vid: Option<u64>,
}

/// SMRP §7.2 — 创建结果（含安置 + 建链计数）。
/// gateway 层填 placement/relations_formed；scheduler 层补 intake/classify/dedup/conflict。
#[derive(Debug, Clone, serde::Serialize)]
pub struct CreateOutcome {
    pub id: TetraId,
    pub is_new: bool,
    pub placement: Option<PlacementOutcome>,
    pub relations_formed: usize,
}

#[derive(Debug, Clone)]
pub struct SearchMetrics {
    pub total: u64,
    pub hits: u64,
    pub miss_queries: Vec<String>,
    pub top_labels: Vec<(String, u32)>,
    pub hot_memories: Vec<(TetraId, u32)>,
}

/// Whether a new text reads as replacing an older one it resembles: it
/// carries one of the update signals. A word match alone retires nothing that
/// was kept on purpose (`assembler::is_deliberate_knowledge`).
fn reads_as_a_replacement(content: &str) -> bool {
    const SIGNALS: &[&str] = &[
        "不再",
        "已改",
        "obsolete",
        "deprecated",
        "no longer",
        "replaced by",
        "instead of",
        "switched to",
    ];
    SIGNALS.iter().any(|s| content.contains(s))
}

#[cfg(test)]
mod replacement_word_tests {
    use super::*;

    #[test]
    fn update_signals_read_as_a_replacement() {
        for text in [
            "端口不再用 redis",
            "已改为 nft",
            "obsolete config",
            "deprecated option",
            "no longer used",
            "replaced by nft",
            "nft instead of iptables",
            "switched to nft",
        ] {
            assert!(reads_as_a_replacement(text), "{text}");
        }
        // an ordinary negation is not an update signal here
        for text in ["端口不能改", "这是错误的做法", "use nft"] {
            assert!(!reads_as_a_replacement(text), "{text}");
        }
    }
}

#[cfg(test)]
mod port_reservation_tests {
    use super::*;
    use crate::domain::cylinder::CylinderLayer;
    use crate::engine::bus::EventBus;

    pub(super) fn test_gateway() -> (Arc<Space>, GatewayCenter) {
        let space = Arc::new(Space::new());
        let bus = EventBus::new(16);
        let tx = bus.sender();
        let gateway = GatewayCenter::new(
            Arc::clone(&space),
            Arc::new(CognitiveEngine::new("", "")),
            tx,
            bus.subscribe(),
            Arc::new(KnowledgeGraph::new()),
            Arc::new(EmbeddingService::disabled_for_test()),
            None,
        );
        (space, gateway)
    }

    #[test]
    fn first_seed_in_each_port_layer_claims_its_exact_port() {
        let (space, gateway) = test_gateway();

        // Occupy the first ring so the Instinct seed uses a Port in the upper ring.
        let held_ports: Vec<_> = (0..8)
            .map(|_| {
                space
                    .assign_cylinder_port(CylinderLayer::Instinct, PORT_RESERVATION_OWNER)
                    .unwrap()
                    .0
            })
            .collect();
        let lower_ring_z = space
            .cylinder_ports()
            .into_iter()
            .find(|(id, _)| *id == held_ports[0])
            .unwrap()
            .1
            .z;
        let cases = [
            ("instinct", "port-test"),
            ("relation", "relation"),
            ("cognitive", "ai"),
            ("service", "security"),
            ("cycle", "cycle"),
        ];
        for (name, label) in cases {
            let created = gateway
                .create_memory(&format!("first seed for {name}"), vec![label.into()])
                .unwrap();
            let placement = created.placement.unwrap();
            assert!(placement.is_seed && placement.has_port, "{name}");
            assert_eq!(placement.layer, name);
            let port_vid = placement.port_vid.unwrap();
            assert!(space
                .get_tetrahedron(created.id)
                .unwrap()
                .vertex_ids
                .contains(&port_vid));
            assert_eq!(space.tetras_connected_to_port(port_vid), vec![created.id]);
            if name == "instinct" {
                let port_z = space
                    .cylinder_ports()
                    .into_iter()
                    .find(|(id, _)| *id == port_vid)
                    .unwrap()
                    .1
                    .z;
                assert!(port_z > lower_ring_z);
            }
        }
        for port_vid in held_ports {
            space.release_cylinder_port_reservation(port_vid).unwrap();
        }
        assert_eq!(space.port_stats().0, cases.len());
        assert_eq!(space.reseed_ports(), 0);
        assert_eq!(space.port_stats().0, cases.len());
    }

    #[test]
    fn provisional_seeds_do_not_share_a_cached_port_and_followup_joins_cluster() {
        let (space, gateway) = test_gateway();
        let labels = vec!["port-test".to_string()];
        let first_proposal = gateway.find_best_placement(&labels, CylinderLayer::Instinct);
        let second_proposal = gateway.find_best_placement(&labels, CylinderLayer::Instinct);
        assert!(first_proposal.is_seed && second_proposal.is_seed);
        let first_port = first_proposal.port_vid.unwrap();
        let second_port = second_proposal.port_vid.unwrap();
        assert_ne!(first_port, second_port);
        assert_ne!(first_proposal.core, second_proposal.core);
        space.release_cylinder_port_reservation(first_port).unwrap();
        space
            .release_cylinder_port_reservation(second_port)
            .unwrap();

        let first = gateway
            .create_memory("first cluster memory", labels.clone())
            .unwrap();
        let second = gateway
            .create_memory("second cluster memory", labels)
            .unwrap();
        assert!(first.placement.as_ref().unwrap().is_seed);
        assert!(!second.placement.as_ref().unwrap().is_seed);
        assert!(!second.placement.as_ref().unwrap().is_orphan);
        let first_tetra = space.get_tetrahedron(first.id).unwrap();
        let second_tetra = space.get_tetrahedron(second.id).unwrap();
        assert_ne!(first_tetra.vertex_ids, second_tetra.vertex_ids);
        assert!(space.neighbors_of(first.id).contains(&second.id));
        assert_eq!(space.port_stats().0, 1);
    }
}

/// The next node the recall expansion leaves on: the last one pushed, or —
/// best first — the one with the highest inherited score, ties by id.
fn pop_next(
    frontier: &mut Vec<(u64, usize, f64)>,
    seed_order: super::walk_order::SeedOrder,
) -> Option<(u64, usize, f64)> {
    if seed_order == super::walk_order::SeedOrder::Stack {
        return frontier.pop();
    }
    let best = frontier
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            a.2.partial_cmp(&b.2)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.0.cmp(&a.0))
        })
        .map(|(i, _)| i)?;
    Some(frontier.swap_remove(best))
}

/// 同样的数据, 每次启动答案顺序都一样(#468): 哈希表的遍历顺序每次启动都
/// 不同, 这几条让并列的条目按编号定下来。关系的存储顺序不动——扩展名额
/// 有限, 先走谁就是答案的一部分(见 get_relations)。
#[cfg(test)]
mod retrieval_order_tests {
    use super::*;
    use crate::domain::tetra::Tetrahedron;
    use crate::engine::knowledge::RelationType;
    use crate::engine::search_engine::{by_score_then_id, SearchFilters, SearchMode};
    use crate::engine::walk_order::{LinkOrder, SeedOrder};

    /// 直接放进空间的一批记忆(不走入库流程, 不自动建链), 编号 1..=n; 内容形状
    /// 相同、标签各不相同, 所以同一条查询对它们的分数相同。
    fn plain_memories(space: &Arc<Space>, n: u64) -> Vec<TetraId> {
        (1..=n)
            .map(|i| {
                let core = Point3::new(i as f64 * 5.0, 0.0, 0.0);
                let data = MemoryPayload {
                    content: format!("plain note number {i}"),
                    labels: vec![format!("note-{i}")],
                    importance: 1.0,
                    ..Default::default()
                };
                space
                    .add_tetrahedron(
                        &Tetrahedron {
                            id: 0,
                            vertex_ids: [0; 4],
                            core,
                            data,
                            mass: 1.0,
                        },
                        &Tetrahedron::compute_vertices(core),
                    )
                    .unwrap()
            })
            .collect()
    }

    /// 一个种子 → 三个中间节点(边强度 0.9 / 0.6 / 0.3)→ 每个中间节点各 45 个
    /// 叶子。扩展名额是 80 个, 三组叶子(135 个)容不下, 所以“先走谁”会改变
    /// 结果。返回种子的编号。
    fn fan_out_graph(space: &Arc<Space>, gateway: &GatewayCenter, reverse: bool) -> TetraId {
        let ids = plain_memories(space, 139);
        let seed = ids[0];
        let mids = [ids[1], ids[2], ids[3]];
        let mut links: Vec<(TetraId, TetraId, f64)> = Vec::new();
        for (mi, &mid) in mids.iter().enumerate() {
            links.push((seed, mid, 0.9 - mi as f64 * 0.3));
            for &leaf in &ids[4 + mi * 45..4 + (mi + 1) * 45] {
                links.push((mid, leaf, 0.8));
            }
        }
        if reverse {
            links.reverse();
        }
        for (a, b, strength) in links {
            gateway
                .knowledge
                .add_relation(a, b, RelationType::SimilarTo, strength);
        }
        seed
    }

    #[test]
    fn exact_search_breaks_equal_scores_by_id() {
        let (space, gateway) = super::port_reservation_tests::test_gateway();
        let ids = plain_memories(&space, 12);
        let filters = SearchFilters {
            mode: SearchMode::Exact,
            ..Default::default()
        };
        let hits = gateway
            .search_filtered_with_mode("plain", 20, Some(&filters))
            .unwrap();
        assert_eq!(hits.len(), 12, "{hits:?}");
        assert!(
            hits.windows(2).all(|w| (w[0].1 - w[1].1).abs() < 1e-12),
            "the twelve scores are equal: {hits:?}"
        );
        assert_eq!(hits.iter().map(|h| h.0).collect::<Vec<_>>(), ids);
    }

    #[test]
    fn hybrid_search_breaks_equal_scores_by_id() {
        let (space, gateway) = super::port_reservation_tests::test_gateway();
        let ids = plain_memories(&space, 12);
        let hits = gateway.search("plain", 20).unwrap();
        assert_eq!(hits.len(), 12, "{hits:?}");
        let mut expected = ids;
        expected.sort_by(|a, b| {
            let score = |id: &TetraId| hits.iter().find(|h| h.0 == *id).unwrap().1;
            by_score_then_id((*a, score(a)), (*b, score(b)))
        });
        assert_eq!(hits.iter().map(|h| h.0).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn relations_are_listed_in_stored_order() {
        // 故意不按强度存: 列表跟着存储顺序走, 不按强度重排。
        let (space, gateway) = super::port_reservation_tests::test_gateway();
        let ids = plain_memories(&space, 5);
        for (target, strength) in [(1usize, 0.2), (2, 0.9), (3, 0.5)] {
            gateway
                .knowledge
                .add_relation(ids[0], ids[target], RelationType::SimilarTo, strength);
        }
        let listed: Vec<(TetraId, f64)> = gateway
            .get_relations(ids[0])
            .into_iter()
            .map(|(target, _, strength)| (target, strength))
            .collect();
        assert_eq!(listed, vec![(ids[1], 0.2), (ids[2], 0.9), (ids[3], 0.5)]);
    }

    #[test]
    fn recall_expansion_follows_the_stored_order_of_the_relations() {
        // 同一个图、两种存储顺序: 名额(80)容不下三组叶子, 进来的是哪两组由存储
        // 顺序决定——这是今天答案的一部分(3.2.0 把它改成“最强的先走”, 回放
        // 对比里召回通道新旧只剩 6% 一致)。这里不改它, 只钉住“结果按编号列出”。
        let (space_a, gateway_a) = super::port_reservation_tests::test_gateway();
        let seed = fan_out_graph(&space_a, &gateway_a, false);
        let (space_b, gateway_b) = super::port_reservation_tests::test_gateway();
        let seed_b = fan_out_graph(&space_b, &gateway_b, true);
        assert_eq!(seed, seed_b);

        let expand = |space: &Arc<Space>, gateway: &GatewayCenter| {
            let payload = space.get_tetrahedron(seed).unwrap().data;
            let seeds = vec![(seed, 0.8, 1.0, payload)];
            gateway.expand_from_seeds_with_clusters(&seeds, 2, &[], &|_| true)
        };
        let a = expand(&space_a, &gateway_a);
        let b = expand(&space_b, &gateway_b);
        // 名额用完: 种子 + 3 个中间节点 + 两组叶子(各 45), 第三组进不来
        for got in [&a, &b] {
            assert_eq!(got.len(), 1 + 3 + 90, "{}", got.len());
            assert!(
                got.windows(2).all(|w| w[0].0 < w[1].0),
                "results are listed by id: {got:?}"
            );
        }
        // 名额从种子的最后一条关系那头开始花(待走名单是后进先出): 先存的那组
        // 叶子反而进不来。编号连着排: 第一组的第一片叶子, 第三组的最后一片。
        let (first_leaf, last_leaf) = (seed + 4, seed + 138);
        let in_a = |id: TetraId| a.iter().any(|item| item.0 == id);
        let in_b = |id: TetraId| b.iter().any(|item| item.0 == id);
        assert!(in_a(last_leaf) && !in_a(first_leaf), "{a:?}");
        assert!(in_b(first_leaf) && !in_b(last_leaf), "{b:?}");
    }

    #[test]
    fn recall_expansion_skips_what_is_not_visible_and_keeps_the_order_of_the_rest() {
        // 第二组叶子不可见: 它们不进来, 也不花名额——名额于是轮到默认走法下进不来的
        // 第一组。可见的记忆之间, 先后与关联分同“什么都不拒绝”的那一遍相同。
        type Item = (TetraId, f64, f64, Vec<String>, String, i64);
        let (space, gateway) = super::port_reservation_tests::test_gateway();
        let seed = fan_out_graph(&space, &gateway, false);
        let leaves_of =
            |group: usize| seed + 4 + (group * 45) as u64..seed + 4 + ((group + 1) * 45) as u64;
        let payload = space.get_tetrahedron(seed).unwrap().data;
        let seeds = vec![(seed, 0.8, 1.0, payload)];
        let everything = gateway.expand_from_seeds_with_clusters(&seeds, 2, &[], &|_| true);
        let hidden: std::collections::HashSet<TetraId> = leaves_of(1).collect();
        let got =
            gateway.expand_from_seeds_with_clusters(&seeds, 2, &[], &|id| !hidden.contains(&id));
        let count = |run: &[Item], group: usize| {
            leaves_of(group)
                .filter(|id| run.iter().any(|item| item.0 == *id))
                .count()
        };
        let per_group = |run: &[Item]| (0..3).map(|g| count(run, g)).collect::<Vec<_>>();
        assert_eq!(per_group(&everything), vec![0, 45, 45], "{everything:?}");
        assert_eq!(per_group(&got), vec![45, 0, 45], "{got:?}");
        assert_eq!(got.len(), everything.len());
        assert!(
            got.windows(2).all(|w| w[0].0 < w[1].0),
            "results are listed by id: {got:?}"
        );
        let third = |run: &[Item]| {
            run.iter()
                .filter(|item| leaves_of(2).contains(&item.0))
                .map(|item| (item.0, item.2))
                .collect::<Vec<_>>()
        };
        assert_eq!(third(&got), third(&everything));
    }

    #[test]
    fn the_switches_spend_the_recall_budget_on_the_strongest_links() {
        // 同一张扇出图(链强度 0.9 / 0.6 / 0.3): 默认走法把名额花在后两条链
        // 的叶子上, 最强那条链一片叶子都进不来。两个开关各自都能翻过来;
        // 都不启, 结果与上面的测试相同。
        let leaves_of = |seed: TetraId, group: usize| {
            seed + 4 + (group * 45) as u64..seed + 4 + ((group + 1) * 45) as u64
        };
        type Item = (TetraId, f64, f64, Vec<String>, String, i64);
        let count = |got: &[Item], seed: TetraId, group: usize| {
            leaves_of(seed, group)
                .filter(|id| got.iter().any(|item| item.0 == *id))
                .count()
        };
        let run = |seeds: SeedOrder, links: LinkOrder| {
            let (space, gateway) = super::port_reservation_tests::test_gateway();
            let seed = fan_out_graph(&space, &gateway, false);
            let payload = space.get_tetrahedron(seed).unwrap().data;
            let rows = vec![(seed, 0.8, 1.0, payload)];
            let got = gateway.expand_ordered(&rows, 2, &[], seeds, links, &|_| true);
            (0..3)
                .map(|group| count(&got, seed, group))
                .collect::<Vec<usize>>()
        };
        assert_eq!(run(SeedOrder::Stack, LinkOrder::Stored), vec![0, 45, 45]);
        assert_eq!(
            run(SeedOrder::Stack, LinkOrder::StrongestFirst),
            vec![45, 45, 0],
            "strongest link first"
        );
        assert_eq!(
            run(SeedOrder::BestFirst, LinkOrder::Stored),
            vec![45, 45, 0],
            "the best-inherited node leaves first"
        );
        assert_eq!(
            run(SeedOrder::BestFirst, LinkOrder::StrongestFirst),
            vec![45, 45, 0]
        );
    }

    #[test]
    fn best_first_leaves_on_the_best_inherited_seed() {
        // 种子按检索排名给入: 栈走法先走最后一个(排名最低的), 先扩排名高的
        // 那个走法先走分数最高的; 分数相同时编号小的先走。
        let ranked = || vec![(10u64, 0usize, 0.9f64), (11, 0, 0.5), (12, 0, 0.5)];
        let mut frontier = ranked();
        assert_eq!(
            pop_next(&mut frontier, SeedOrder::Stack),
            Some((12, 0, 0.5))
        );
        let mut frontier = ranked();
        assert_eq!(
            pop_next(&mut frontier, SeedOrder::BestFirst),
            Some((10, 0, 0.9))
        );
        assert_eq!(
            pop_next(&mut frontier, SeedOrder::BestFirst),
            Some((11, 0, 0.5))
        );
        assert_eq!(
            pop_next(&mut frontier, SeedOrder::BestFirst),
            Some((12, 0, 0.5))
        );
        assert_eq!(pop_next(&mut frontier, SeedOrder::BestFirst), None);
    }
}

/// A rule marked outdated, superseded, quarantined or expired is no longer a
/// hard constraint; taking the label back restores it.
#[cfg(test)]
mod enforced_rules_tests {
    use super::*;
    use crate::domain::tetra::Tetrahedron;

    fn enforced_rule(gateway: &GatewayCenter, space: &Arc<Space>) -> TetraId {
        let core = Point3::new(1.0, 2.0, 3.0);
        let labels = vec!["pattern".to_string(), "enforced".to_string()];
        let data = MemoryPayload {
            content: "rule: keep the dial at its default".to_string(),
            labels: labels.clone(),
            importance: 1.0,
            ..Default::default()
        };
        let id = space
            .add_tetrahedron(
                &Tetrahedron {
                    id: 0,
                    vertex_ids: [0; 4],
                    core,
                    data,
                    mass: 1.0,
                },
                &Tetrahedron::compute_vertices(core),
            )
            .unwrap();
        gateway.update_label_index(id, &[], &labels);
        space.update_enforced(id, true).unwrap();
        id
    }

    fn relabel(gateway: &GatewayCenter, space: &Arc<Space>, id: TetraId, labels: &[&str]) {
        let old = space.get_tetrahedron(id).unwrap().data.labels;
        let new: Vec<String> = labels.iter().map(|s| s.to_string()).collect();
        space.update_labels(id, new.clone()).unwrap();
        gateway.update_label_index(id, &old, &new);
    }

    #[test]
    fn a_retired_rule_is_not_served_as_a_constraint() {
        let (space, gateway) = super::port_reservation_tests::test_gateway();
        let rule = enforced_rule(&gateway, &space);
        let in_force = |gateway: &GatewayCenter| {
            gateway
                .get_enforced_patterns()
                .iter()
                .map(|(id, _, _)| *id)
                .collect::<Vec<_>>()
        };
        assert_eq!(in_force(&gateway), vec![rule]);

        for label in ["outdated", "superseded", "quarantine"] {
            relabel(&gateway, &space, rule, &["pattern", "enforced", label]);
            assert!(
                in_force(&gateway).is_empty(),
                "a rule marked {label} is still in force"
            );
        }
        // taking the label back restores the rule: the flag was never touched
        relabel(&gateway, &space, rule, &["pattern", "enforced"]);
        assert_eq!(in_force(&gateway), vec![rule]);

        // a closed validity retires it as well
        let mut payload = space.get_tetrahedron(rule).unwrap().data;
        payload.valid_to = Some(chrono::Utc::now().timestamp());
        space.update_payload(rule, payload).unwrap();
        assert!(
            in_force(&gateway).is_empty(),
            "an expired rule is still in force"
        );
    }
}

#[cfg(test)]
mod space4_live_tests {
    use super::*;
    use crate::engine::search_engine::{SearchFilters, SearchMode};
    use crate::engine::space4_mirror::Space4Mirror;

    fn live_gateway() -> (Arc<Space>, GatewayCenter, Arc<Space4Mirror>) {
        // the mirror is attached before the creates so the incremental hooks run
        let (space, gateway) = super::port_reservation_tests::test_gateway();
        let mirror = Arc::new(Space4Mirror::build(&space, 1.0, 1_767_225_600));
        gateway.attach_space4_mirror(Arc::clone(&mirror));
        (space, gateway, mirror)
    }

    fn default_search(
        gateway: &GatewayCenter,
        query: &str,
    ) -> Vec<crate::engine::search_engine::ScoredWithMatch> {
        gateway.search_filtered_with_mode(query, 5, None).unwrap()
    }

    #[test]
    fn live_dial_ranks_by_space4_and_leaves_the_backfill_to_the_scheduler() {
        let (space, gateway, mirror) = live_gateway();
        let rust = gateway
            .create_memory("rust deploy script proxy notes", vec!["rust".into()])
            .unwrap()
            .id;
        let _ident = gateway
            .create_memory("identity of david the assistant", vec!["identity".into()])
            .unwrap()
            .id;
        assert_eq!(mirror.stats().pentas, 2, "both creates mirrored");

        // dial off: the account default is plain hybrid (no provenance tags)
        assert!(!gateway.space4_live());
        let hits = default_search(&gateway, "rust");
        assert!(hits.iter().all(|h| h.4.is_empty()), "{hits:?}");

        // dial live: a bridged query is ranked by the 4D channel
        mirror.set_live(true);
        assert!(gateway.space4_live());
        let hits = default_search(&gateway, "rust");
        assert!(!hits.is_empty(), "bridged query must retrieve");
        assert_eq!(hits[0].0, rust, "{hits:?}");
        assert_eq!(hits[0].4, vec!["space4"]);
        // ...and an unbridged query is empty at this level: whether Hybrid
        // backfills is decided after governance against the caller's real
        // limit (scheduler::api::api_search_inner), not on the over-fetched k
        let hits = default_search(&gateway, "proxy");
        assert!(hits.is_empty(), "{hits:?}");

        // explicit modes are still honoured next to the live default
        let pure = gateway
            .search_filtered_with_mode(
                "proxy",
                5,
                Some(&SearchFilters {
                    mode: SearchMode::Space4,
                    ..Default::default()
                }),
            )
            .unwrap();
        assert!(
            pure.is_empty(),
            "pure space4 is empty when nothing bridges: {pure:?}"
        );
        let hybrid = gateway
            .search_filtered_with_mode(
                "rust",
                5,
                Some(&SearchFilters {
                    mode: SearchMode::Hybrid,
                    ..Default::default()
                }),
            )
            .unwrap();
        assert!(hybrid.iter().all(|h| h.4.is_empty()));
        drop(space);
    }

    #[test]
    fn space4_slices_the_space_at_the_requests_as_of() {
        // the mirror's anchor is 2026-01-01; three notes on one label in
        // different eras, all valid today
        let (_space, gateway, mirror) = live_gateway();
        mirror.set_live(true);
        let (t0, day) = (1_767_225_600_i64, 86_400_i64);
        let early = gateway
            .create_memory_with_time(
                "deployment notes written early",
                vec!["deploy".into()],
                t0 + 10 * day,
            )
            .unwrap()
            .id;
        let mid = gateway
            .create_memory_with_time(
                "deployment notes written mid-year",
                vec!["deploy".into()],
                t0 + 100 * day,
            )
            .unwrap()
            .id;
        let late = gateway
            .create_memory_with_time(
                "deployment notes written much later",
                vec!["deploy".into()],
                t0 + 300 * day,
            )
            .unwrap()
            .id;
        let search_at = |as_of: i64, k: usize| {
            gateway
                .search_filtered_with_mode(
                    "deploy",
                    k,
                    Some(&SearchFilters {
                        mode: SearchMode::Space4,
                        as_of: Some(as_of),
                        ..Default::default()
                    }),
                )
                .unwrap()
        };
        // anchored just after the early note, room for one: only that note
        // existed then, so it is the hit. Slicing at "now" instead would rank
        // the late note first and the as_of filter would leave nothing.
        let hits = search_at(t0 + 12 * day, 1);
        assert_eq!(
            hits.iter().map(|h| h.0).collect::<Vec<_>>(),
            vec![early],
            "{hits:?}"
        );
        assert_eq!(hits[0].4, vec!["space4"]);
        // anchored near the late note: it is the era-proximate seed now, and
        // the two older notes are still in the slice, behind it
        let hits = search_at(t0 + 301 * day, 5);
        assert_eq!(hits[0].0, late, "{hits:?}");
        assert!(hits.iter().any(|h| h.0 == early), "{hits:?}");
        assert!(hits.iter().any(|h| h.0 == mid), "{hits:?}");
    }

    #[test]
    fn relabel_and_removal_follow_the_record_into_the_mirror() {
        let (space, gateway, mirror) = live_gateway();
        mirror.set_live(true);
        let id = gateway
            .create_memory("deployment notes for the exporter", vec!["rust".into()])
            .unwrap()
            .id;

        // not yet findable through 4D by a label it does not carry
        let before = default_search(&gateway, "python");
        assert!(before.iter().all(|h| h.0 != id) || before.iter().any(|h| h.4 == vec!["hybrid"]));

        gateway.update_label_index(id, &["rust".to_string()], &["python".to_string()]);
        let hits = default_search(&gateway, "python");
        let via_4d = hits
            .iter()
            .find(|h| h.0 == id)
            .expect("relabelled memory is a hit");
        assert_eq!(
            via_4d.4,
            vec!["space4"],
            "now ranked by the 4D channel: {hits:?}"
        );
        let hits = default_search(&gateway, "rust");
        assert!(
            hits.iter().all(|h| h.0 != id || h.4 == vec!["hybrid"]),
            "old label only reaches it through hybrid backfill: {hits:?}"
        );

        // the caller owns the record (space), the hook owns the indexes and the mirror
        space.remove_tetrahedron(id).unwrap();
        gateway.on_tetra_removed(id, &["python".to_string()]);
        let hits = default_search(&gateway, "python");
        assert!(hits.iter().all(|h| h.0 != id), "{hits:?}");
        assert_eq!(mirror.stats().pentas, 0, "the cell left with its record");
    }
}
