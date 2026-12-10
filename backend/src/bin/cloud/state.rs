//! Cloud 二进制共享状态：限流桶、全局状态、常量、公共查询结构。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use serde::Deserialize;

use epicode::engine::user_manager::UserManager;

/// 单客户端限流桶。
pub struct RateBucket {
    pub count: usize,
    pub window_start: Instant,
}

/// Phase 3: 启动阶段 — WarmingUp 时 /health 返回 warming_up, 非 health 请求返回 503
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // 启动期保留
pub enum StartupPhase {
    WarmingUp,
    Ready,
}

#[derive(Clone)]
pub struct CloudState {
    pub user_mgr: Arc<UserManager>,
    pub admin_key: String,
    pub rate_limits: Arc<Mutex<HashMap<String, RateBucket>>>,
    pub active_tasks: Arc<std::sync::atomic::AtomicU32>,
    /// 累计 API 调用次数（按用户 api_key 分桶）
    pub api_call_counts: Arc<Mutex<HashMap<String, u64>>>,
    /// 按日 API 调用统计（api_key → (date_str → count)），按用户分桶，用于前端曲线图 + 异步 flush 到用户 db
    pub api_calls_daily: Arc<Mutex<HashMap<String, HashMap<String, u64>>>>,
    /// Phase 3: 启动阶段标记(WarmingUp → Ready)
    pub startup_phase: Arc<std::sync::atomic::AtomicU8>,
}

pub const RATE_LIMIT_WINDOW_SECS: u64 = 60;
pub const RATE_LIMIT_MAX: usize = 120;

#[derive(Deserialize)]
pub struct HealthQuery {
    pub deep: Option<i32>,
}
