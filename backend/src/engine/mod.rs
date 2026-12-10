// Core orchestration
pub mod bus;
pub mod grains;
pub mod horizon;
pub mod run_layers;
pub mod scheduler;

// Memory lifecycle
pub mod dream;
pub mod gateway;
pub mod governor;
#[cfg(test)]
mod importance_floor_bench;
pub mod intake;
pub mod janitor;
pub mod storage;

// Search & retrieval
pub mod embedding;
pub mod hnsw;
pub mod index_manager;
pub mod library;
pub mod retrieval;
pub mod search_engine;
pub mod vector;

// Cognitive & LLM
pub mod classifier;
pub mod cognitive;
pub mod cognitive_hooks;
pub mod insight;
pub mod reasoning;
pub mod tools;

// Protocol & API
pub mod assembler;
pub mod mcp;
pub mod skills;
pub mod smrp;
pub mod system_skills;

// Infrastructure
pub mod consciousness;
pub mod crypto;
pub mod e2e;
pub mod energy;
pub mod knowledge;
pub mod pulse;
pub mod security;
pub mod space4_mirror;
pub mod sparse_code;
pub mod spectral;
pub mod user_manager;
pub mod wander;

// Auxiliary systems
pub mod adaptive;
pub mod agent_action;
pub mod auto_pipeline;
pub mod constitution;
pub mod digestion;
pub mod dispatch;
pub mod drive;
pub mod dynamics;
pub mod emotion;
pub mod layer_pipeline;
pub mod memcard;
pub mod outcome;
pub mod planner_pass;
pub mod spike_flags;

use std::sync::Arc;
use tokio::task::JoinHandle;

use crate::domain::space::Space;

use self::bus::EventBus;
use self::classifier::CategoryClassifier;
use self::cognitive::CognitiveEngine;
use self::embedding::EmbeddingService;
use self::energy::EnergyCenter;
use self::gateway::GatewayCenter;
use self::knowledge::KnowledgeGraph;
use self::scheduler::SchedulerCenter;
use self::security::SecurityGuard;
use self::skills::SkillEngine;
use self::storage::StorageManager;
use self::vector::VectorLayer;

pub struct Engine {
    pub space: Arc<Space>,
    pub bus: Arc<EventBus>,
    #[allow(dead_code)] // kept alive for SchedulerCenter's Arc lifetime
    gateway: Arc<GatewayCenter>,
    pub energy: Arc<EnergyCenter>,
    pub scheduler: Arc<SchedulerCenter>,
    pub cognitive: Arc<CognitiveEngine>,
    pub guard: Arc<SecurityGuard>,
    pub storage: Arc<StorageManager>,
    pub skills: Arc<SkillEngine>,
    handles: std::sync::Mutex<Vec<JoinHandle<()>>>,
    pub user_id: String,
    data_path: std::path::PathBuf,
    /// P4-3 项目隔离：当前激活项目（None = 全局，不做过滤）
    pub current_project: parking_lot::RwLock<Option<String>>,
    /// Spike S2: MemCard store (persona/user/project/working). Always constructed;
    /// MemCard store (blocks_get/blocks_set). EPICODE_MEMCARD only adds card meta to SMRP status.
    pub memcards: self::memcard::SharedMemCards,
    /// S4 M5a (#398): 进程内 Space4 镜像（灰度旋钮 space4_enabled="mirror" 时存在）。
    space4_mirror: Option<Arc<self::space4_mirror::Space4Mirror>>,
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
            tracing::warn!("No LLM API key set — cognitive engine disabled.");
        } else if llm_base != self::cognitive::DEEPSEEK_BASE {
            tracing::info!(
                "Using custom LLM provider: {} model={}",
                llm_base,
                llm_model
            );
        }

        let space = Arc::new(Space::new());
        let bus = Arc::new(EventBus::new(256));

        let energy = Arc::new(EnergyCenter::new(
            energy::DEFAULT_MAX_ENERGY,
            energy::RECHARGE_RATE,
            bus.sender(),
            bus.subscribe(),
        ));

        let knowledge = Arc::new(KnowledgeGraph::new());
        let security = Arc::new(SecurityGuard::from_env());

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
                    tracing::debug!("Encryption disabled (no TETRAMEM_MASTER_KEY)");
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
            // S1破案: 构造调用栈 (临时诊断, 定位幽灵加载触发者)
            tracing::info!(
                "[{}] loaded {} tetras, {} relations, {} concepts",
                uid,
                report.tetras_loaded,
                report.relations_loaded,
                report.concepts_loaded
            );
        }

        // L0: Restore drive queue from SQLite (survives restarts)
        match storage.load_drive_signals() {
            Ok(drive_signals) => {
                if !drive_signals.is_empty() {
                    tracing::info!(
                        "[{}] restoring {} drive signals from SQLite",
                        uid,
                        drive_signals.len()
                    );
                }
                // Will be passed to scheduler below
                let _ = drive_signals; // stored for scheduler init
            }
            Err(e) => tracing::warn!("[{}] failed to load drive signals: {}", uid, e),
        }

        {
            let identity_path = data_path.join("identity.json");
            if identity_path.exists() {
                if let Ok(data) = std::fs::read_to_string(&identity_path) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&data) {
                        let name = v["name"].as_str().unwrap_or("").to_string();
                        let mission = v["mission"].as_str().unwrap_or("").to_string();
                        let author = v["author"].as_str().unwrap_or("").to_string();
                        let extra: std::collections::HashMap<String, String> = v
                            .get("extra")
                            .and_then(|e| serde_json::from_value(e.clone()).ok())
                            .unwrap_or_default();
                        if !name.is_empty() {
                            let name_clone = name.clone();
                            space.confirm_identity(name, mission, author, extra);
                            tracing::info!("[{}] identity loaded: {}", uid, name_clone);
                        }
                    }
                }
            } else {
                let pending_path = data_path.join("identity_pending.json");
                if pending_path.exists() {
                    if let Ok(data) = std::fs::read_to_string(&pending_path) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&data) {
                            let pending = space.pending_identity();
                            let mut p = pending;
                            if let Some(n) = v["name"].as_str() {
                                if !n.is_empty() {
                                    p.name = Some(n.to_string());
                                }
                            }
                            if let Some(m) = v["mission"].as_str() {
                                if !m.is_empty() {
                                    p.mission = Some(m.to_string());
                                }
                            }
                            if let Some(a) = v["author"].as_str() {
                                if !a.is_empty() {
                                    p.author = Some(a.to_string());
                                }
                            }
                            if let Some(pe) = v["personality"].as_str() {
                                p.personality = Some(pe.to_string());
                            }
                            if let Some(l) = v["language"].as_str() {
                                p.language = Some(l.to_string());
                            }
                            for (step, val) in [
                                (1, &p.name),
                                (2, &p.mission),
                                (3, &p.author),
                                (4, &p.personality),
                                (5, &p.language),
                            ] {
                                if let Some(v) = val {
                                    space.set_identity_step(step, v.clone());
                                }
                            }
                            tracing::info!(
                                "[{}] pending identity restored: step {}/5",
                                uid,
                                space.pending_identity().current_step()
                            );
                        }
                    }
                } else {
                    tracing::info!(
                        "[{}] no identity confirmed yet, awaiting first connection",
                        uid
                    );
                }
            }
        }

        let vector_for_skills = vector.clone();

        let gateway = Arc::new(GatewayCenter::new(
            space.clone(),
            energy.clone(),
            cognitive.clone(),
            Arc::new(CategoryClassifier::new(&llm_key, &llm_model)),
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
            energy.clone(),
            knowledge,
            cognitive.clone(),
            gateway.clone(),
            bus.sender(),
            bus.subscribe(),
            1000,
            energy::DEFAULT_MAX_ENERGY,
            security.clone(),
            storage.clone(),
        ));
        scheduler.set_owner_user(uid);

        // L0: Restore drive queue from SQLite after scheduler init
        scheduler.restore_drive_queue();
        scheduler.restore_action_frontier();
        scheduler.restore_worker_registry();
        // Restart recovery: claims whose lease lapsed while we were down go back to Open.
        scheduler.sweep_action_leases();
        scheduler.restore_tick_state();
        // 稳态恢复: 演化权重/历史跨重启存活 + ingested去重集
        scheduler.restore_drive_engine();
        scheduler.restore_ingested();
        let restored_project = storage
            .load_drive_kv("current_project")
            .filter(|s| !s.is_empty());

        let tool_ctx = Arc::new(self::tools::ToolContext::new(
            space.clone(),
            energy.clone(),
            scheduler.kg_handle(),
            security.clone(),
            energy::DEFAULT_MAX_ENERGY,
        ));
        let registry = Arc::new(self::tools::ToolRegistry::new(tool_ctx));
        cognitive.set_tools(registry);

        let skills = Arc::new(SkillEngine::new(storage.clone()));
        scheduler.set_skills(skills.clone());

        if let Some(vec) = vector_for_skills {
            skills.set_vector(vec);
        }

        // MemCard is first-class: always persisted next to the engine's data.
        let memcards = std::sync::Arc::new(self::memcard::MemCardStore::open(&data_path));

        Self {
            space,
            bus,
            gateway,
            energy,
            scheduler,
            cognitive,
            guard: security,
            storage,
            skills,
            handles: std::sync::Mutex::new(Vec::new()),
            user_id: uid.to_string(),
            data_path: data_path.clone(),
            current_project: parking_lot::RwLock::new(restored_project),
            memcards,
            space4_mirror,
        }
    }

    pub fn space(&self) -> &Space {
        &self.space
    }

    /// S4 M5a: structural stats of the in-process Space4 mirror (grey dial).
    pub fn space4_stats(&self) -> Option<crate::domain::space4::SpaceStats> {
        self.space4_mirror.as_ref().map(|m| m.stats())
    }

    /// 智能化突破：认知状态快照（emotion/drive/cognitive_status/latest_thought）
    pub fn cognitive_snapshot(&self) -> (serde_json::Value, serde_json::Value, String, String) {
        self.scheduler.cognitive_snapshot()
    }

    /// 决策历史数量
    pub fn decision_history_count(&self) -> usize {
        self.scheduler.decision_history_count()
    }

    /// 批次C：获取认知引擎的学习记录
    pub fn cognitive_learning(&self) -> Option<serde_json::Value> {
        self.cognitive.get_learning()
    }

    /// 批次C：获取认知引擎的上次反思
    pub fn cognitive_reflection(&self) -> Option<(String, String)> {
        self.cognitive.get_reflection()
    }

    /// 清道夫系统：扫描全库，supersede 垃圾记忆
    pub fn scavenge(&self) -> serde_json::Value {
        self.scheduler.api_scavenge()
    }

    pub fn gateway(&self) -> &GatewayCenter {
        &self.gateway
    }

    pub fn scheduler(&self) -> &SchedulerCenter {
        &self.scheduler
    }

    pub fn confirm_identity(
        &self,
        name: String,
        mission: String,
        author: String,
        extra: std::collections::HashMap<String, String>,
    ) -> Result<(), String> {
        if self.space.identity_info().is_some() {
            return Err("identity already confirmed and cannot be changed".into());
        }
        self.space
            .confirm_identity(name.clone(), mission.clone(), author.clone(), extra.clone());
        let identity_path = self.data_path.join("identity.json");
        let data = serde_json::json!({
            "name": name,
            "mission": mission,
            "author": author,
            "extra": extra,
            "confirmed_at": chrono::Utc::now().timestamp(),
            "immutable": true,
        });
        let json = serde_json::to_string_pretty(&data).map_err(|e| format!("serialize: {}", e))?;
        std::fs::write(&identity_path, &json).map_err(|e| format!("write: {}", e))?;
        tracing::info!(
            "[{}] identity confirmed and persisted: {}",
            self.user_id,
            name
        );
        Ok(())
    }

    pub fn update_identity(
        &self,
        name: Option<String>,
        mission: Option<String>,
        author: Option<String>,
        extra: Option<std::collections::HashMap<String, String>>,
    ) -> Result<(), String> {
        if self.space.identity_info().is_none() {
            return Err("identity not yet confirmed".into());
        }
        self.space
            .update_identity(name.clone(), mission.clone(), author.clone(), extra.clone());
        let info = self.space.identity_info().unwrap();
        let identity_path = self.data_path.join("identity.json");
        let data = serde_json::json!({
            "name": info.system_name,
            "mission": info.mission,
            "author": info.author,
            "extra": info.extra,
            "confirmed_at": chrono::Utc::now().timestamp(),
        });
        let json = serde_json::to_string_pretty(&data).map_err(|e| format!("serialize: {}", e))?;
        std::fs::write(&identity_path, &json).map_err(|e| format!("write: {}", e))?;
        tracing::info!("[{}] identity updated", self.user_id);
        Ok(())
    }

    pub fn identity_step(
        &self,
        step: usize,
        value: String,
    ) -> Result<super::domain::cylinder::PendingIdentity, String> {
        if self.space.identity_info().is_some() {
            return Err("identity already confirmed".into());
        }
        if !(1..=5).contains(&step) {
            return Err("step must be 1-5".into());
        }
        let trimmed = value.trim();
        if trimmed.is_empty() && step <= 3 {
            return Err("value is required for this step".into());
        }
        if trimmed.len() > 500 {
            return Err("value too long (max 500 characters)".into());
        }
        if trimmed.chars().any(|c| c == '\n' || c == '\r' || c == '\0') {
            return Err("value contains invalid characters".into());
        }
        self.space.set_identity_step(step, trimmed.to_string());
        let pending = self.space.pending_identity();
        let pending_clone = pending.clone();
        let identity_path = self.data_path.join("identity_pending.json");
        let json = serde_json::to_string_pretty(&serde_json::json!({
            "name": pending.name,
            "mission": pending.mission,
            "author": pending.author,
            "personality": pending.personality,
            "language": pending.language,
        }))
        .map_err(|e| format!("serialize: {}", e))?;
        std::fs::write(&identity_path, &json).map_err(|e| format!("write: {}", e))?;
        Ok(pending_clone)
    }

    pub fn confirm_ritual(&self) -> Result<super::domain::cylinder::IdentityInfo, String> {
        if self.space.identity_info().is_some() {
            return Err("identity already confirmed".into());
        }
        let pending = self.space.pending_identity();
        if !pending.is_complete() {
            return Err(format!(
                "ritual incomplete: step {} not done. Required: name(1), mission(2), author(3)",
                pending.current_step()
            ));
        }
        if !self.space.confirm_pending_identity() {
            return Err("confirmation failed".into());
        }
        let info = self
            .space
            .identity_info()
            .ok_or("identity not set after confirmation")?;
        let identity_path = self.data_path.join("identity.json");
        let data = serde_json::json!({
            "name": info.system_name,
            "mission": info.mission,
            "author": info.author,
            "extra": info.extra,
            "confirmed_at": chrono::Utc::now().timestamp(),
            "immutable": true,
        });
        let json = serde_json::to_string_pretty(&data).map_err(|e| format!("serialize: {}", e))?;
        std::fs::write(&identity_path, &json).map_err(|e| format!("write: {}", e))?;
        let _ = std::fs::remove_file(self.data_path.join("identity_pending.json"));
        tracing::info!(
            "[{}] identity ritual complete: {}",
            self.user_id,
            info.system_name
        );
        Ok(info)
    }

    pub fn start(&mut self) {
        // 加载的记忆需重建 HNSW 索引，否则重启后语义搜索降级（kimi #1）
        self.gateway.rebuild_hnsw();
        // 深层突破1: Port reseed — 恢复脉冲星型拓扑
        self.space.reseed_ports();
        let energy = self.energy.clone();
        let rx_e = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            EnergyCenter::run_detached(energy, rx_e).await;
        }));

        let scheduler = self.scheduler.clone();
        let rx_s = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            scheduler.run_with_rx(rx_s).await;
        }));

        tracing::info!("Engine ignited: scheduler-only mode");
    }

    pub fn start_quiet(&mut self) {
        let energy = self.energy.clone();
        let rx_e = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            EnergyCenter::run_detached(energy, rx_e).await;
        }));

        let scheduler = self.scheduler.clone();
        let rx_s = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            scheduler.run_quiet(rx_s).await;
        }));

        tracing::info!("Engine ignited: quiet mode (auto-save only, no cognitive ticks)");
    }

    pub fn start_with_interval(&mut self, tick_ms: u64) {
        // 深层突破1: Port reseed — 恢复脉冲星型拓扑
        self.gateway.rebuild_hnsw();
        self.space.reseed_ports();
        let energy = self.energy.clone();
        let rx_e = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            EnergyCenter::run_detached(energy, rx_e).await;
        }));

        let scheduler = self.scheduler.clone();
        scheduler.set_tick_interval(tick_ms);
        let rx_s = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            scheduler.run_with_rx(rx_s).await;
        }));

        tracing::info!(
            "Engine ignited: full mode (tick={}ms, cognitive+LLM enabled)",
            tick_ms
        );
    }

    pub fn start_quiet_with_interval(&mut self, tick_ms: u64) {
        let energy = self.energy.clone();
        let rx_e = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            EnergyCenter::run_detached(energy, rx_e).await;
        }));

        let scheduler = self.scheduler.clone();
        scheduler.set_tick_interval(tick_ms);
        let rx_s = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            scheduler.run_quiet(rx_s).await;
        }));

        tracing::info!(
            "Engine ignited: quiet mode (tick={}ms, auto-save only)",
            tick_ms
        );
    }
    /// Phase 3 P0-2a: Arc-friendly quiet loop startup (Tester-Q契约 #1658)
    /// 不需要 &mut self — 用 Mutex<Vec> 内部可变性
    /// 在 async 路径调用（AuthedEngine extractor 放行 Ready 后）
    pub fn start_quiet_arc(&self, tick_ms: u64) {
        let energy = self.energy.clone();
        let rx_e = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            EnergyCenter::run_detached(energy, rx_e).await;
        }));

        let scheduler = self.scheduler.clone();
        scheduler.set_tick_interval(tick_ms);
        let rx_s = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            scheduler.run_quiet(rx_s).await;
        }));

        tracing::info!(
            "Engine ignited via Arc: quiet mode (tick={}ms, auto-save only)",
            tick_ms
        );
    }
    /// Phase 3 P0-2b: Arc-friendly full cognitive loop startup
    /// cognitive tick LLM calls are already in spawn_blocking (scheduler.run_unified)
    pub fn start_full_arc(&self, tick_ms: u64) {
        self.gateway.rebuild_hnsw();
        self.space.reseed_ports();

        let energy = self.energy.clone();
        let rx_e = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            EnergyCenter::run_detached(energy, rx_e).await;
        }));

        let scheduler = self.scheduler.clone();
        scheduler.set_tick_interval(tick_ms);
        let rx_s = self.bus.subscribe();
        self.handles.lock().unwrap().push(tokio::spawn(async move {
            scheduler.run_with_rx(rx_s).await;
        }));

        tracing::info!(
            "Engine ignited via Arc: full mode (tick={}ms, cognitive+LLM)",
            tick_ms
        );
    }

    pub fn save_all(&self) -> Result<(), String> {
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
        self.scheduler.save_drive_queue();
        self.scheduler.save_action_frontier();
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
            .gateway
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
        self.gateway.rebuild_hnsw();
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
