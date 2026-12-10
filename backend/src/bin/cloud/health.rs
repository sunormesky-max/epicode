//! 公共/健康/注册登录 HTTP handlers：health、public_stats、register、login。

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;

use epicode::engine::user_manager::UserPlan;

use super::helpers::{disk_free_gb, error_response, require_admin, validate_user_id};
use super::state::CloudState;

pub async fn health(
    State(st): State<CloudState>,
    axum::extract::Query(q): axum::extract::Query<super::state::HealthQuery>,
) -> Json<serde_json::Value> {
    // Phase 3: 检查启动阶段
    use std::sync::atomic::Ordering;
    let phase = st.startup_phase.load(Ordering::Relaxed);
    let is_ready = phase == 1u8; // 1 = Ready, 0 = WarmingUp
    let shallow = serde_json::json!({
        "status": if is_ready { "ok" } else { "warming_up" },
        "ready": is_ready,
        "version": env!("CARGO_PKG_VERSION"),
        "success": true,
    });
    if q.deep != Some(1) {
        return Json(shallow);
    }

    let user_count = st.user_mgr.list_users().len();
    let disk_free_gb = disk_free_gb();
    let disk_ok = disk_free_gb > 2.0;

    let slot = st
        .user_mgr
        .list_users()
        .into_iter()
        .filter(|u| u.parent.is_none())
        .find_map(|u| st.user_mgr.try_get_engine_slot(&u.user_id));

    let space_stats = if let Some(ref engine) = slot {
        let stats = engine.scheduler.api_stats();
        let kg = engine.scheduler.api_graph_stats();
        serde_json::json!({
            "memories": stats.tetra_count,
            "vertices": stats.vertex_count,
            "clusters": stats.clusters,
            "kg_relations": kg.0,
            "kg_concepts": kg.1,
        })
    } else {
        serde_json::json!({"error": "main engine not loaded"})
    };

    let model_ok = st.user_mgr.vector_ready();
    let llm_ok = std::env::var("MINIMAX_API_KEY").is_ok()
        || std::env::var("DEEPSEEK_API_KEY").is_ok()
        || std::env::var("OPENAI_API_KEY").is_ok();
    let cache_ok = slot.is_some();
    let index_ok = slot.is_some();
    let components = serde_json::json!({
        "cache": if cache_ok { "ok" } else { "warming" },
        "index": if index_ok { "ok" } else { "warming" },
        "model": if model_ok { "ok" } else { "missing" },
        "llm": if llm_ok { "ok" } else { "unconfigured" },
        "disk": if disk_ok { "ok" } else { "low" },
    });

    let healthy = disk_ok && user_count > 0 && model_ok;
    let degraded = !healthy;

    Json(serde_json::json!({
        "status": if !is_ready { "warming_up" } else if degraded { "degraded" } else { "ok" },
        "ready": is_ready,
        "version": env!("CARGO_PKG_VERSION"),
        "success": true,
        "deep": true,
        "users": user_count,
        "disk_free_gb": (disk_free_gb * 100.0).round() / 100.0,
        "space": space_stats,
        "components": components,
    }))
}

pub async fn public_stats(State(st): State<CloudState>) -> Json<serde_json::Value> {
    let users = st.user_mgr.list_users();
    let total_memories: u64 = users.iter().map(|u| u.memories_used as u64).sum();
    Json(serde_json::json!({
        "total_users": users.len(),
        "total_memories": total_memories,
        "total_mcp_tools": epicode::engine::mcp::McpHandler::public_tool_count(),
        // the flat registry behind the family tools (what the tools can do)
        "total_mcp_operations": epicode::engine::mcp::McpHandler::tool_catalog()["tools"]
            .as_array()
            .map_or(0, |t| t.len()),
        "success": true
    }))
}

/// Phase 3: /ready — readiness probe for load balancer / k8s
/// Returns 200 when Ready, 503 when WarmingUp.
pub async fn ready(
    State(st): State<CloudState>,
) -> (axum::http::StatusCode, Json<serde_json::Value>) {
    use std::sync::atomic::Ordering;
    let is_ready = st.startup_phase.load(Ordering::Relaxed) == 1u8;
    let status_code = if is_ready {
        axum::http::StatusCode::OK
    } else {
        axum::http::StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status_code,
        Json(serde_json::json!({
            "ready": is_ready,
            "status": if is_ready { "ready" } else { "warming_up" },
        })),
    )
}

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub user_id: String,
    pub plan: Option<String>,
    pub password: String,
    /// Optional login alias. When set, login accepts this email as well as user_id.
    #[serde(default)]
    pub email: Option<String>,
}

pub async fn register_user(
    State(st): State<CloudState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    let invite_code = headers
        .get("X-Invite-Code")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    // 先验证输入（kimi #4：邀请码应在验证通过后才消耗，避免注册失败也作废）
    if let Err(e) = validate_user_id(&req.user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    if req.password.len() < 6 {
        return error_response(
            StatusCode::BAD_REQUEST,
            "password must be at least 6 characters",
        );
    }
    if let Some(email) = req.email.as_deref() {
        if !email.trim().is_empty()
            && epicode::engine::user_manager::normalize_email(email).is_err()
        {
            return error_response(StatusCode::BAD_REQUEST, "invalid email");
        }
    }

    // 验证通过后检查授权（邀请码/admin）
    let mut via_admin = false;
    if invite_code.is_empty() {
        if let Err(resp) = require_admin(&st.admin_key, &headers) {
            return resp;
        }
        via_admin = true;
    } else {
        // 保留名检查必须在消耗邀请码之前 — 否则用保留名注册的失败尝试
        // 也会白烧一个名额 (审计二轮)
        if epicode::engine::user_manager::UserManager::is_reserved_id(&req.user_id) {
            return error_response(StatusCode::FORBIDDEN, "this username is reserved");
        }
        if let Err(e) = st.user_mgr.use_invite_code(invite_code) {
            return error_response(StatusCode::FORBIDDEN, &e);
        }
    }

    // P17 越权修复: 套餐只能由admin路径授予 — 邀请码注册一律Free
    // (此前任何持码者可自选enterprise, 10万记忆额度自助封顶)
    let plan = match if via_admin {
        req.plan.as_deref().unwrap_or("free")
    } else {
        "free"
    } {
        "pro" => UserPlan::Pro,
        "enterprise" => UserPlan::Enterprise,
        _ => UserPlan::Free,
    };
    let api_key = format!("tm-{}", uuid::Uuid::new_v4().to_string().replace("-", ""));

    match st.user_mgr.register(
        &req.user_id,
        &api_key,
        plan,
        &req.password,
        req.email.as_deref(),
    ) {
        Ok(info) => {
            tracing::info!("user registered: {} plan={:?}", info.user_id, info.plan);
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "user_id": info.user_id,
                    "email": info.email,
                    "api_key": api_key,
                    "plan": serde_json::to_value(&info.plan).unwrap_or_default(),
                    "max_memories": info.max_memories,
                })),
            )
        }
        Err(e) => {
            // 邀请码与账户创建非同事务: 注册失败时回补邀请码, 持码者不损失名额
            // (审计 2026-09 低优 #22)
            if !via_admin {
                st.user_mgr.refund_invite_code(invite_code);
            }
            error_response(StatusCode::BAD_REQUEST, &e)
        }
    }
}

#[derive(Deserialize)]
pub struct LoginRequest {
    /// user_id or registered email
    pub user_id: String,
    pub password: String,
}

pub async fn login_user(
    State(st): State<CloudState>,
    Json(req): Json<LoginRequest>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if req.user_id.contains('@') {
        if epicode::engine::user_manager::normalize_email(&req.user_id).is_err() {
            return error_response(StatusCode::BAD_REQUEST, "invalid email").into_response();
        }
    } else if let Err(e) = validate_user_id(&req.user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e).into_response();
    }
    if req.password.is_empty() {
        return error_response(StatusCode::BAD_REQUEST, "password is required").into_response();
    }
    if req.password.len() > 128 {
        return error_response(
            StatusCode::BAD_REQUEST,
            "password too long (max 128 characters)",
        )
        .into_response();
    }
    match st.user_mgr.login(&req.user_id, &req.password) {
        Ok(info) => {
            // 安全债收口: 登录体不再回传 api_key — 认证中间件已支持 HttpOnly cookie(header→cookie 两级),
            // 响应体回传密钥会抵消 HttpOnly 的 XSS 防护。注册响应保留首次返回(唯一一次明文下发)。
            let cookie = format!(
                "epicode_session={}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=604800",
                info.api_key
            );
            let body = Json(serde_json::json!({
                "success": true,
                "user_id": info.user_id,
                "plan": serde_json::to_value(&info.plan).unwrap_or_default(),
                "max_memories": info.max_memories,
            }));
            (StatusCode::OK, [("set-cookie", cookie.as_str())], body).into_response()
        }
        Err(e) => error_response(StatusCode::UNAUTHORIZED, &e).into_response(),
    }
}

/// B6: 登出 — 清除 HttpOnly session cookie
pub async fn logout_user() -> impl axum::response::IntoResponse {
    let cookie = "epicode_session=; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=0";
    (
        StatusCode::OK,
        [("set-cookie", cookie)],
        Json(serde_json::json!({"success": true})),
    )
}
