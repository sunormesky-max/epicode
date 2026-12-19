// Core orchestration
pub mod bus;
pub mod horizon;
pub mod run_layers;
pub mod scheduler;

// Memory lifecycle
pub mod dream;
pub mod gateway;
pub mod governor;
pub mod intake;
pub mod janitor;
pub mod storage;

// Search & retrieval
pub mod embedding;
pub mod hnsw;
pub mod index_manager;
pub mod retrieval;
pub mod search_engine;
pub mod vector;
pub mod walk_order;

// LLM client (classify / rerank / translate on demand)
pub mod cognitive;

// Protocol & API
pub mod assembler;
pub mod mcp;
pub mod smrp;

// Infrastructure
pub mod crypto;
pub mod knowledge;
pub mod security;
pub mod space4_mirror;
pub mod sparse_code;

pub mod user_manager;

// Auxiliary systems
pub mod auto_pipeline;
pub mod constitution;
pub mod dynamics;
pub mod layer_pipeline;
pub mod spike_flags;

use std::sync::Arc;
use tokio::task::JoinHandle;

use crate::domain::space::Space;

use self::bus::EventBus;
use self::cognitive::CognitiveEngine;
use self::embedding::EmbeddingService;
use self::gateway::GatewayCenter;
use self::knowledge::KnowledgeGraph;
use self::scheduler::SchedulerCenter;
use self::security::SecurityGuard;
use self::storage::StorageManager;
use self::vector::VectorLayer;

pub struct Engine {
    pub space: Arc<Space>,
    pub bus: Arc<EventBus>,
    pub scheduler: Arc<SchedulerCenter>,
    pub cognitive: Arc<CognitiveEngine>,
    pub guard: Arc<SecurityGuard>,
    pub storage: Arc<StorageManager>,
    handles: std::sync::Mutex<Vec<JoinHandle<()>>>,
    pub user_id: String,
    data_path: std::path::PathBuf,
    /// P4-3 项目隔离：当前激活项目（None = 全局，不做过滤）
    pub current_project: parking_lot::RwLock<Option<String>>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self::with_data_dir(std::path::PathBuf::from("data"))
    }

    pub fn with_data_dir(data_path: std::path::PathBuf) -> Self {
        Self::build(data_path, None, None)
    }

    /// A11(审计#134 P1): 带真实用户身份的降级构造 — Cloud 的共享向量不可用时,
    /// 引擎身份曾退回 mcp-default(owner/加密上下文错位)。此变体显式保留 user_id,
    /// 向量可用性不再决定身份。
    pub fn with_data_dir_and_user(data_path: std::path::PathBuf, user_id: &str) -> Self {
        Self::build(data_path, None, Some(user_id))
    }

    pub fn with_shared_vector(
        data_path: std::path::PathBuf,
        shared_vector: Arc<VectorLayer>,
        user_id: &str,
    ) -> Self {
        Self::build(data_path, Some(shared_vector), Some(user_id))
    }

    pub fn load_shared_vector() -> Option<Arc<VectorLayer>> {
        let model_dir = {
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(|p| p.to_path_buf()));
            let candidates: Vec<std::path::PathBuf> = vec![
                std::path::PathBuf::from("models"),
                exe_dir
                    .unwrap_or_else(|| std::path::PathBuf::from("."))
                    .join("models"),
            ];
            candidates
                .into_iter()
                .find(|d| d.join("model.onnx").exists())
                .unwrap_or_else(|| std::path::PathBuf::from("models"))
        };
        match VectorLayer::load(&model_dir) {
            Ok(v) => {
                tracing::info!(
                    "Shared VectorLayer initialized (ONNX, {} dims, 1 copy for all users)",
                    self::vector::EMBEDDING_DIM
                );
                Some(Arc::new(v))
            }
            Err(e) => {
                tracing::warn!(
                    "VectorLayer unavailable: {} — falling back to HTTP embedding",
                    e
                );
                None
            }
        }
    }

    fn build(
        data_path: std::path::PathBuf,
        shared_vector: Option<Arc<VectorLayer>>,
        user_id: Option<&str>,
    ) -> Self {
        let uid = user_id.unwrap_or("mcp-default");

        let llm_base = std::env::var("LLM_API_BASE")
            .unwrap_or_else(|_| self::cognitive::DEEPSEEK_BASE.to_string());
        let llm_key = std::env::var("LLM_API_KEY")
            .or_else(|_| std::env::var("DEEPSEEK_API_KEY"))
            .unwrap_or_default();
        let llm_model = std::env::var("LLM_MODEL").unwrap_or_else(|_| "deepseek-chat".to_string());

        if llm_key.is_empty() {
            tracing::warn!("No LLM API key set — LLM features disabled.");
        } else if llm_base != self::cognitive::DEEPSEEK_BASE {
            tracing::info!(
                "Using custom LLM provider: {} model={}",
                llm_base,
                llm_model
            );
        }

        let space = Arc::new(Space::new());
        let bus = Arc::new(EventBus::new(256));

        let knowledge = Arc::new(KnowledgeGraph::new());
        let security = Arc::new(SecurityGuard::default());

        let cognitive = Arc::new(CognitiveEngine::with_base(&llm_key, &llm_model, &llm_base));

        let vector = if let Some(sv) = shared_vector {
            tracing::info!("Using shared VectorLayer for user '{}'", uid);
            Some(sv)
        } else {
            let model_dir = {
                let exe_dir = std::env::current_exe()
                    .ok()
                    .and_then(|e| e.parent().map(|p| p.to_path_buf()));
                let candidates: Vec<std::path::PathBuf> = vec![
                    std::path::PathBuf::from("models"),
                    exe_dir
                        .unwrap_or_else(|| std::path::PathBuf::from("."))
                        .join("models"),
                    data_path.join("models"),
                ];
                candidates
                    .into_iter()
                    .find(|d| d.join("model.onnx").exists())
                    .unwrap_or_else(|| std::path::PathBuf::from("models"))
            };
            match VectorLayer::load(&model_dir) {
                Ok(v) => {
                    tracing::info!(
                        "VectorLayer initialized (in-process ONNX, {} dims)",
                        self::vector::EMBEDDING_DIM
                    );
                    Some(Arc::new(v))
                }
                Err(e) => {
                    tracing::warn!(
                        "VectorLayer unavailable: {} — falling back to HTTP embedding",
                        e
                    );
                    None
                }
            }
        };

        let embedding = Arc::new(EmbeddingService::from_env());
        if embedding.enabled() {
            tracing::info!("Embedding HTTP fallback enabled");
        }

        let storage = Arc::new({
            let sm = StorageManager::new(&data_path).unwrap_or_else(|e| {
                tracing::error!("FATAL: {}", e);
                std::process::exit(1);
            });
            match self::crypto::CryptoEngine::from_env() {
                Ok(crypto) => {
                    tracing::info!("Encryption enabled (AES-256-GCM) for user '{}'", uid);
                    sm.with_encryption(crypto, uid)
                }
                Err(_) => {
                    tracing::debug!(
                        "Encryption disabled (no EPICODE_MASTER_KEY / TETRAMEM_MASTER_KEY)"
                    );
                    sm
                }
            }
        });

        let report = storage.load_all(&space, &knowledge);
        assert!(
            report.space_ok,
            "[{}] refused to start with an incomplete memory load: {}",
            uid,
            report.space_error.as_deref().unwrap_or("unknown error")
        );

        // Geometric Port anchors are rebuilt by load_all. Existing orphan
        // clusters need their logical entry edges before any API call, including
        // in quiet mode where start() is never used.
        if report.space_ok {
            space.reseed_ports();
        }

        // S4 M5a/M10 (#398): in-process Space4 mirror (None unless
        // space4_enabled is "mirror" (opt-in channel) or "live" (default
        // channel)). Built by replaying the loaded space.
        let space4_mirror = self::space4_mirror::Space4Mirror::from_storage_dials(&storage, &space);
        if report.tetras_loaded > 0 {
            tracing::info!(
                "[{}] loaded {} tetras, {} relations, {} concepts",
                uid,
                report.tetras_loaded,
                report.relations_loaded,
                report.concepts_loaded
            );
        }

        {
            let identity_path = data_path.join("identity.json");
            if let Ok(data) = std::fs::read_to_string(&identity_path) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&data) {
                    if let Some(name) = v["name"].as_str().filter(|n| !n.is_empty()) {
                        space.set_identity_name(name.to_string());
                        tracing::info!("[{}] identity loaded: {}", uid, name);
                    }
                }
            }
        }

        let gateway = Arc::new(GatewayCenter::new(
            space.clone(),
            cognitive.clone(),
            bus.sender(),
            bus.subscribe(),
            knowledge.clone(),
            embedding.clone(),
            vector,
        ));
        if let Some(m) = &space4_mirror {
            gateway.attach_space4_mirror(Arc::clone(m));
        }

        let scheduler = Arc::new(SchedulerCenter::with_security(
            space.clone(),
            knowledge,
            cognitive.clone(),
            gateway.clone(),
            bus.sender(),
            bus.subscribe(),
            1000,
            security.clone(),
            storage.clone(),
        ));
        // 节拍计数跨重启存活(巩固/隔离按固定倍数触发)
        scheduler.restore_tick_state();
        // 工具调用计数从上次的累计值接着数
        if let Some(stored) = storage.load_kv("tool_call_counts") {
            scheduler.load_tool_calls(&stored);
        }

        let restored_project = storage.load_kv("current_project").filter(|s| !s.is_empty());

        Self {
            space,
            bus,
            scheduler,
            cognitive,
            guard: security,
            storage,
            handles: std::sync::Mutex::new(Vec::new()),
            user_id: uid.to_string(),
            data_path,
            current_project: parking_lot::RwLock::new(restored_project),
        }
    }

    pub fn space(&self) -> &Space {
        &self.space
    }

    /// 清道夫系统：扫描全库，supersede 垃圾记忆
    pub fn scavenge(&self) -> serde_json::Value {
        self.scheduler.api_scavenge()
    }

    pub fn scheduler(&self) -> &SchedulerCenter {
        &self.scheduler
    }

    /// 当前记忆空间的名字（未设置时为 None）。
    pub fn identity_name(&self) -> Option<String> {
        self.space
            .identity_info()
            .map(|info| info.system_name)
            .filter(|name| !name.is_empty())
    }

    /// 设置或覆盖记忆空间的名字。仅作显示用，不拦截任何操作。
    pub fn set_identity_name(&self, name: String) -> Result<(), String> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("name is required".into());
        }
        if name.chars().count() > 100 {
            return Err("name too long (max 100 characters)".into());
        }
        if name.chars().any(|c| c == '\n' || c == '\r' || c == '\0') {
            return Err("name contains invalid characters".into());
        }
        self.space.set_identity_name(name.clone());
        let data = serde_json::json!({
            "name": name,
            "updated_at": chrono::Utc::now().timestamp(),
        });
        let identity_path = self.data_path.join("identity.json");
        let json = serde_json::to_string_pretty(&data).map_err(|e| format!("serialize: {}", e))?;
        std::fs::write(&identity_path, &json).map_err(|e| format!("write: {}", e))?;
        tracing::info!("[{}] identity name set: {}", self.user_id, name);
        Ok(())
    }

    /// 启动维护调度器（tick 1 秒；本地与测试用）。
    pub fn start(&mut self) {
        self.start_arc(1000);
    }

    /// 启动维护调度器：按 `tick_ms` 节拍做裂变/落盘/巩固/隔离（生产为 120 秒）。
    pub fn start_arc(&self, tick_ms: u64) {
        self.gateway_rebuild();
        let scheduler = self.scheduler.clone();
        scheduler.set_tick_interval(tick_ms);
        let rx_s = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            scheduler.run(rx_s).await;
        }));

        tracing::info!("Engine ignited: maintenance scheduler (tick={}ms)", tick_ms);
    }

    fn gateway_rebuild(&self) {
        // 加载的记忆需重建 HNSW 索引，否则重启后语义搜索降级（kimi #1）
        self.scheduler.gateway_handle().rebuild_hnsw();
        // 深层突破1: Port reseed — 恢复脉冲星型拓扑
        self.space.reseed_ports();
    }

    pub fn save_all(&self) -> Result<(), String> {
        self.scheduler.flush_tool_calls();
        let kg = self.scheduler.kg_handle();
        self.storage.save_all(&self.space, &kg)
    }

    pub fn backup(&self) -> Result<String, String> {
        let timestamp = self.storage.backup()?;

        if let Ok(webhook) = std::env::var("TETRAMEM_BACKUP_WEBHOOK") {
            if !webhook.is_empty() {
                let backup_path = self
                    .storage
                    .data_dir()
                    .join("backups")
                    .join(format!("epicode_{}.db", timestamp));
                if backup_path.exists() {
                    let data = std::fs::read(&backup_path).unwrap_or_default();
                    let filename = format!("epicode_{}_{}.db", self.user_id, timestamp);
                    match ureq::post(&webhook)
                        .config()
                        .timeout_global(Some(std::time::Duration::from_secs(60)))
                        .build()
                        .header("Content-Type", "application/octet-stream")
                        .header("X-Filename", &filename)
                        .header("X-User", &self.user_id)
                        .send(&data)
                    {
                        Ok(_) => tracing::info!(
                            "[Backup] uploaded {} ({}KB) to remote",
                            filename,
                            data.len() / 1024
                        ),
                        Err(e) => tracing::warn!("[Backup] remote upload failed: {}", e),
                    }
                }
            }
        }

        Ok(timestamp)
    }

    pub fn list_backups(&self) -> Vec<self::storage::BackupInfo> {
        self.storage.list_backups()
    }

    pub fn final_save(&self) {
        self.scheduler.flush_tool_calls();
        let kg = self.scheduler.kg_handle();
        match self.storage.save_all(&self.space, &kg) {
            Ok(()) => tracing::info!("Final save complete — all data persisted."),
            Err(e) => tracing::error!("Final save FAILED: {} — data may be lost!", e),
        }
        if let Err(e) = self.storage.checkpoint() {
            tracing::warn!("Final WAL checkpoint failed: {}", e);
        }
    }

    pub fn request_shutdown(&self) {
        let _ = self.bus.sender().send(bus::EngineEvent::Shutdown);
    }

    pub async fn shutdown(self) {
        tracing::info!("Engine shutting down — saving all data...");
        let kg = self.scheduler.kg_handle();
        match self.storage.save_all(&self.space, &kg) {
            Ok(()) => tracing::info!("Final save complete."),
            Err(e) => tracing::error!("Final save failed: {}", e),
        }
        if let Err(e) = self.storage.checkpoint() {
            tracing::warn!("Final WAL checkpoint failed: {}", e);
        }
        let _ = self.bus.sender().send(bus::EngineEvent::Shutdown);
        // TODO(高优): std MutexGuard跨await(clippy::await_holding_lock), 生产在跑, 重构tokio::Mutex另立
        let handles: Vec<_> = self.handles.lock().unwrap().drain(..).collect();
        for handle in handles {
            let _ = handle.await;
        }
    }

    pub fn reindex_embeddings(&self) -> Result<usize, String> {
        let vector = self
            .scheduler
            .gateway_handle()
            .vector_clone()
            .ok_or("VectorLayer not available")?;
        let tetras = self.space.all_tetrahedrons();
        let mut updated = 0usize;
        for t in &tetras {
            let clean = self::gateway::GatewayCenter::strip_meta_prefix(&t.data.content);
            match vector.embed_passage(&clean) {
                Ok(emb) => {
                    let mut payload = t.data.clone();
                    payload.embedding = emb;
                    self.space.patch_payload(t.id, &t.data, payload)?;
                    updated += 1;
                }
                Err(e) => {
                    tracing::warn!("[Reindex] tetra {} embed failed: {}", t.id, e);
                }
            }
        }
        self.scheduler.gateway_handle().rebuild_hnsw();
        let kg = self.scheduler.kg_handle();
        self.storage.save_all(&self.space, &kg)?;
        tracing::info!(
            "[Reindex] re-embedded {}/{} memories, HNSW rebuilt, saved",
            updated,
            tetras.len()
        );
        Ok(updated)
    }
}
