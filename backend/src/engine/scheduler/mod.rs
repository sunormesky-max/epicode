use parking_lot::Mutex as ParkMutex;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast;

use crate::domain::space::Space;
use crate::domain::tetra::{MemoryPayload, TetraId, TetraMeta};
use crate::domain::vertex::Point3;

use super::bus::{EngineEvent, EventSender};
use super::cognitive::CognitiveEngine;
use super::knowledge::KnowledgeGraph;
use super::run_layers::{LayerMetrics, RunLayer};
use super::security::SecurityGuard;
use super::storage::StorageManager;

/// Mode reported by every permanent-delete entry point (REST + MCP).
pub const DELETE_MODE: &str = "purge";
/// Error prefix for refusals on protected memories (enforced rules, identity anchors).
pub const PROTECTED_ERR_PREFIX: &str = "protected: ";

/// SMRP §6 — 分数可解释性：记录各 boost 调整作用于哪些记忆。
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct SearchScoreNotes {
    pub cluster_boosted: Vec<TetraId>,
    pub importance_boosted: Vec<TetraId>,
    pub access_boosted: Vec<TetraId>,
    pub penalized: Vec<TetraId>,
    pub kg_expanded: Vec<TetraId>, // 突破1: multi_hop KG扩展的记忆
    /// Phase 1: exact 模式的命中来源(每条结果通过哪些信号命中)
    /// 非 exact 模式为空 HashMap
    #[serde(default)]
    pub matched_by_map: std::collections::HashMap<TetraId, Vec<String>>,
}

#[derive(Default)]
struct SingleFlightGate {
    in_flight: AtomicBool,
}

impl SingleFlightGate {
    fn try_acquire(self: &Arc<Self>) -> Option<SingleFlightPermit> {
        self.in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| SingleFlightPermit(Arc::clone(self)))
    }
}

struct SingleFlightPermit(Arc<SingleFlightGate>);

impl Drop for SingleFlightPermit {
    fn drop(&mut self) {
        self.0.in_flight.store(false, Ordering::Release);
    }
}

/// SMRP §7.2 — scheduler 层完整创建报告（gateway 安置 + scheduler 录入副产物）。
#[derive(Debug, Clone)]
pub struct CreateReport {
    pub id: TetraId,
    pub is_new: bool,
    pub placement: Option<super::gateway::PlacementOutcome>,
    pub relations_formed: usize,
    pub auto_labels: Vec<String>,
    pub importance: f64,
    pub memory_type: Option<String>,
    pub rationale: Option<String>,
    pub dedup_matched: Option<(TetraId, f64)>,
    pub conflicts_marked: Vec<TetraId>,
}

struct TickSnapshot {
    tick: u64,
    tetras: Vec<TetraMeta>,
    clusters: Vec<crate::domain::space::Cluster>,
    labels_map: HashMap<u64, Vec<String>>,
    core_map: HashMap<u64, Point3>,
}

/// 中央调度器: 记忆空间的唯一写入者(governance)。按固定节奏做维护
/// (裂变/合并/保存/检索计数落盘/巩固/低质量隔离), 并承接 API 层的空间读写。
pub struct SchedulerCenter {
    space: Arc<Space>,
    knowledge: Arc<KnowledgeGraph>,
    /// LLM 客户端: 写入时的自动分类与 memory_improve 改写(按需调用, 不驱动调度)。
    cognitive: Arc<CognitiveEngine>,
    gateway: Arc<super::gateway::GatewayCenter>,
    /// 调度循环单例: 重复启动直接忽略。
    loop_gate: Arc<SingleFlightGate>,
    /// tick 之间串行: 上一轮维护未结束时本轮跳过。
    cycle_gate: Arc<SingleFlightGate>,
    layers: LayerMetrics,
    tx: EventSender,
    horizon: parking_lot::Mutex<super::horizon::Horizon>,
    tick_count: AtomicU64,
    last_dream_tick: AtomicU64,
    security: Arc<SecurityGuard>,
    storage: Arc<super::storage::StorageManager>,
    /// How often each MCP tool was called on this account (names and counts).
    call_counts: super::mcp::call_counts::CallCounts,
    last_fission_tick: AtomicU64,
    last_merge_pairs: ParkMutex<HashSet<(usize, usize)>>,
    feedback_agg_cache: ParkMutex<Option<(usize, std::time::Instant, HashSet<u64>)>>,
}

mod api;
mod tasks;
mod tick;

#[cfg(test)]
mod tests;

impl SchedulerCenter {
    pub fn new(
        space: Arc<Space>,
        knowledge: Arc<KnowledgeGraph>,
        cognitive: Arc<CognitiveEngine>,
        gateway: Arc<super::gateway::GatewayCenter>,
        tx: EventSender,
        _rx: broadcast::Receiver<EngineEvent>,
        tick_interval_ms: u64,
    ) -> Self {
        Self::with_security(
            space,
            knowledge,
            cognitive,
            gateway,
            tx,
            _rx,
            tick_interval_ms,
            Arc::new(SecurityGuard::default()),
            Arc::new(
                super::storage::StorageManager::new(std::path::Path::new("data"))
                    .expect("storage init failed"),
            ),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_security(
        space: Arc<Space>,
        knowledge: Arc<KnowledgeGraph>,
        cognitive: Arc<CognitiveEngine>,
        gateway: Arc<super::gateway::GatewayCenter>,
        tx: EventSender,
        _rx: broadcast::Receiver<EngineEvent>,
        tick_interval_ms: u64,
        security: Arc<SecurityGuard>,
        storage: Arc<super::storage::StorageManager>,
    ) -> Self {
        Self {
            space,
            knowledge,
            cognitive,
            gateway,
            loop_gate: Arc::new(SingleFlightGate::default()),
            cycle_gate: Arc::new(SingleFlightGate::default()),
            layers: LayerMetrics::default(),
            tx,
            horizon: parking_lot::Mutex::new(super::horizon::Horizon::new(tick_interval_ms)),
            tick_count: AtomicU64::new(0),
            last_dream_tick: AtomicU64::new(0),
            security,
            storage,
            call_counts: super::mcp::call_counts::CallCounts::new(),
            last_fission_tick: AtomicU64::new(0),
            last_merge_pairs: ParkMutex::new(HashSet::new()),
            feedback_agg_cache: ParkMutex::new(None),
        }
    }

    fn build_snapshot(&self) -> TickSnapshot {
        let tick = self.tick_count.load(Ordering::SeqCst);
        let tetras = self.space.all_tetras_meta();
        let clusters = self.find_clusters_cached();
        let labels_map: HashMap<u64, Vec<String>> =
            tetras.iter().map(|t| (t.id, t.labels.clone())).collect();
        let core_map: HashMap<u64, Point3> = tetras.iter().map(|t| (t.id, t.core)).collect();
        TickSnapshot {
            tick,
            tetras,
            clusters,
            labels_map,
            core_map,
        }
    }

    pub fn kg_handle(&self) -> Arc<KnowledgeGraph> {
        self.knowledge.clone()
    }

    pub fn gateway_handle(&self) -> Arc<super::gateway::GatewayCenter> {
        self.gateway.clone()
    }

    /// Count one MCP tool call: the tool's name and a number, nothing else.
    pub fn record_tool_call(&self, tool: &str) {
        self.call_counts.record(tool);
    }

    /// How often each MCP tool was called on this account: `{tool: count}` for
    /// the tools called at least once, and the total.
    pub fn tool_call_counts(&self) -> (serde_json::Value, u64) {
        (self.call_counts.snapshot(), self.call_counts.total())
    }

    /// Take the stored tool call totals as the starting point of this start.
    pub fn load_tool_calls(&self, stored: &str) {
        self.call_counts.load(stored);
    }

    /// Write the tool call totals to the account's key-value store when they
    /// changed since the last write.
    pub fn flush_tool_calls(&self) {
        if !self.call_counts.is_dirty() {
            return;
        }
        let totals = self.call_counts.snapshot().to_string();
        match self.storage.save_kv("tool_call_counts", &totals) {
            Ok(()) => self.call_counts.clear_dirty(),
            Err(e) => tracing::warn!("[Scheduler] save tool_call_counts failed: {}", e),
        }
    }

    pub fn set_tick_interval(&self, ms: u64) {
        self.horizon.lock().set_base_ms(ms);
    }

    /// 分层运行观测:每层运行/推迟/耗时 + horizon 状态。
    pub fn run_layers_snapshot(&self) -> serde_json::Value {
        let (phase, pressure, missed) = self.horizon_observability();
        serde_json::json!({
            "layers": self.layers.snapshot(),
            "horizon": {
                "phase": phase,
                "pressure": pressure,
                "missed_beats": missed,
            },
            "in_flight": {
                "cycle": self.cycle_gate.in_flight.load(Ordering::Acquire),
            },
        })
    }

    /// Tick observability: phase / pressure / cumulative missed beats.
    pub fn horizon_observability(&self) -> (String, f64, u64) {
        let horizon = self.horizon.lock();
        (
            horizon.phase().as_str().to_string(),
            horizon.pressure(),
            horizon.missed_beats(),
        )
    }

    pub fn storage_handle(&self) -> Arc<StorageManager> {
        self.storage.clone()
    }
}
