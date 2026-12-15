//! 管理端 HTTP handlers：用户管理、邀请码、备份、reindex、
//! admin panel / swagger / openapi / smrp-spec 静态入口。
//!
//! 注意：本模块位于 `src/bin/cloud/admin.rs`，相对 `backend/` 根还需要向上
//! 三级，因此 `include_str!` 路径为 `../../../`。

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde::Deserialize;

use epicode::engine::user_manager::UserPlan;

use super::helpers::{error_response, first_engine, require_admin, validate_user_id};
use super::state::CloudState;

pub async fn admin_list_users(
    State(st): State<CloudState>,
) -> (StatusCode, Json<serde_json::Value>) {
    let engine = first_engine(&st);
    let body = serde_json::json!({
        "total_users": st.user_mgr.total_users(),
        "active_engines": st.user_mgr.active_users(),
    });
    match engine {
        Some(e) => (
            StatusCode::OK,
            Json(epicode::engine::smrp::envelope_ok(
                &e,
                "admin_list_users",
                body,
            )),
        ),
        None => (StatusCode::OK, Json(body)),
    }
}

pub async fn admin_stats(State(st): State<CloudState>) -> (StatusCode, Json<serde_json::Value>) {
    let engine = first_engine(&st);
    let body = serde_json::json!({
        "total_users": st.user_mgr.total_users(),
        "active_engines": st.user_mgr.active_users(),
        "max_users": 1000,
    });
    match engine {
        Some(e) => (
            StatusCode::OK,
            Json(epicode::engine::smrp::envelope_ok(&e, "admin_stats", body)),
        ),
        None => (StatusCode::OK, Json(body)),
    }
}

pub async fn admin_users_list(
    State(st): State<CloudState>,
) -> (StatusCode, Json<serde_json::Value>) {
    let users = st.user_mgr.list_users();
    let items: Vec<serde_json::Value> = users
        .into_iter()
        .map(|u| {
            let identity = st.user_mgr.get_engine(&u.user_id).ok().and_then(|e| {
                e.identity_name()
                    .map(|name| serde_json::json!({"name": name}))
            });
            serde_json::json!({
                "user_id": u.user_id,
                "plan": serde_json::to_value(&u.plan).unwrap_or_default(),
                "max_memories": u.max_memories,
                "memories_used": u.memories_used,
                "created_at": u.created_at,
                "identity": identity,
            })
        })
        .collect();
    let engine = first_engine(&st);
    let body = serde_json::json!({
        "users": items,
    });
    match engine {
        Some(e) => (
            StatusCode::OK,
            Json(epicode::engine::smrp::envelope_ok(
                &e,
                "admin_users_list",
                body,
            )),
        ),
        None => (StatusCode::OK, Json(body)),
    }
}

pub async fn admin_user_detail(
    State(st): State<CloudState>,
    Path(user_id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = validate_user_id(&user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    let u = match st.user_mgr.user_stats(&user_id) {
        Some(u) => u,
        None => {
            let engine = first_engine(&st);
            return match engine {
                Some(e) => (
                    StatusCode::NOT_FOUND,
                    Json(epicode::engine::smrp::envelope_err(
                        &e,
                        "admin_user_detail",
                        404,
                        "user not found",
                    )),
                ),
                None => error_response(StatusCode::NOT_FOUND, "user not found"),
            };
        }
    };
    let identity = st.user_mgr.get_engine(&user_id).ok().and_then(|e| {
        e.identity_name()
            .map(|name| serde_json::json!({"name": name}))
    });
    let stats = st.user_mgr.get_engine(&user_id).ok().map(|e| {
        let s = e.scheduler.api_stats();
        serde_json::json!({"clusters": s.clusters, "tetra_count": s.tetra_count})
    });
    let engine = first_engine(&st);
    let body = serde_json::json!({
        "user_id": u.user_id,
        "plan": serde_json::to_value(&u.plan).unwrap_or_default(),
        "max_memories": u.max_memories,
        "memories_used": u.memories_used,
        "created_at": u.created_at,
        "identity": identity,
        "stats": stats,
    });
    match engine {
        Some(e) => (
            StatusCode::OK,
            Json(epicode::engine::smrp::envelope_ok(
                &e,
                "admin_user_detail",
                body,
            )),
        ),
        None => (StatusCode::OK, Json(body)),
    }
}

pub async fn admin_reset_key(
    State(st): State<CloudState>,
    Path(user_id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = validate_user_id(&user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    let engine = first_engine(&st);
    match st.user_mgr.reset_api_key(&user_id) {
        Ok(new_key) => {
            let body = serde_json::json!({ "new_api_key": new_key });
            match engine {
                Some(e) => (
                    StatusCode::OK,
                    Json(epicode::engine::smrp::envelope_ok(
                        &e,
                        "admin_reset_key",
                        body,
                    )),
                ),
                None => (StatusCode::OK, Json(body)),
            }
        }
        Err(e) => match engine {
            Some(eng) => (
                StatusCode::NOT_FOUND,
                Json(epicode::engine::smrp::envelope_err(
                    &eng,
                    "admin_reset_key",
                    404,
                    &e,
                )),
            ),
            None => error_response(StatusCode::NOT_FOUND, &e),
        },
    }
}

#[derive(Deserialize)]
pub struct SetPasswordRequest {
    pub password: String,
}

pub async fn admin_set_password(
    State(st): State<CloudState>,
    Path(user_id): Path<String>,
    Json(req): Json<SetPasswordRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = validate_user_id(&user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    let engine = first_engine(&st);
    match st.user_mgr.set_password(&user_id, &req.password) {
        Ok(()) => {
            let body =
                serde_json::json!({ "message": format!("password set for user {}", user_id) });
            match &engine {
                Some(e) => (
                    StatusCode::OK,
                    Json(epicode::engine::smrp::envelope_ok(
                        e,
                        "admin_set_password",
                        body,
                    )),
                ),
                None => (StatusCode::OK, Json(body)),
            }
        }
        Err(e) => match &engine {
            Some(eng) => (
                StatusCode::BAD_REQUEST,
                Json(epicode::engine::smrp::envelope_err(
                    eng,
                    "admin_set_password",
                    400,
                    &e,
                )),
            ),
            None => error_response(StatusCode::BAD_REQUEST, &e),
        },
    }
}

#[derive(Deserialize)]
pub struct SetPlanRequest {
    pub plan: String,
}

pub async fn admin_set_plan(
    State(st): State<CloudState>,
    Path(user_id): Path<String>,
    Json(req): Json<SetPlanRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = validate_user_id(&user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    let engine = first_engine(&st);
    let plan = match req.plan.to_lowercase().as_str() {
        "free" => UserPlan::Free,
        "pro" => UserPlan::Pro,
        "enterprise" => UserPlan::Enterprise,
        _ => {
            return match &engine {
                Some(e) => (
                    StatusCode::BAD_REQUEST,
                    Json(epicode::engine::smrp::envelope_err(
                        e,
                        "admin_set_plan",
                        400,
                        "plan must be free, pro, or enterprise",
                    )),
                ),
                None => error_response(
                    StatusCode::BAD_REQUEST,
                    "plan must be free, pro, or enterprise",
                ),
            }
        }
    };
    match st.user_mgr.set_plan(&user_id, plan) {
        Ok(()) => {
            let body = serde_json::json!({ "user_id": user_id, "plan": req.plan });
            match &engine {
                Some(e) => (
                    StatusCode::OK,
                    Json(epicode::engine::smrp::envelope_ok(
                        e,
                        "admin_set_plan",
                        body,
                    )),
                ),
                None => (StatusCode::OK, Json(body)),
            }
        }
        Err(e) => match &engine {
            Some(eng) => (
                StatusCode::BAD_REQUEST,
                Json(epicode::engine::smrp::envelope_err(
                    eng,
                    "admin_set_plan",
                    400,
                    &e,
                )),
            ),
            None => error_response(StatusCode::BAD_REQUEST, &e),
        },
    }
}

pub async fn admin_delete_user(
    State(st): State<CloudState>,
    Path(user_id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = validate_user_id(&user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    let engine = first_engine(&st);
    match st.user_mgr.delete_user(&user_id) {
        Ok(()) => {
            let body = serde_json::json!({ "deleted": user_id });
            match &engine {
                Some(e) => (
                    StatusCode::OK,
                    Json(epicode::engine::smrp::envelope_ok(
                        e,
                        "admin_delete_user",
                        body,
                    )),
                ),
                None => (StatusCode::OK, Json(body)),
            }
        }
        Err(e) => match &engine {
            Some(eng) => (
                StatusCode::BAD_REQUEST,
                Json(epicode::engine::smrp::envelope_err(
                    eng,
                    "admin_delete_user",
                    400,
                    &e,
                )),
            ),
            None => error_response(StatusCode::BAD_REQUEST, &e),
        },
    }
}

#[derive(Deserialize)]
pub struct GenerateInvitesRequest {
    pub count: usize,
}

pub async fn admin_generate_invites(
    State(st): State<CloudState>,
    Json(req): Json<GenerateInvitesRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    let count = req.count.clamp(1, 100);
    let codes = st.user_mgr.generate_batch_codes(count);
    let engine = first_engine(&st);
    let body = serde_json::json!({
        "count": codes.len(),
        "codes": codes,
    });
    match engine {
        Some(e) => (
            StatusCode::OK,
            Json(epicode::engine::smrp::envelope_ok(
                &e,
                "admin_generate_invites",
                body,
            )),
        ),
        None => (StatusCode::OK, Json(body)),
    }
}

pub async fn admin_list_invites(
    State(st): State<CloudState>,
) -> (StatusCode, Json<serde_json::Value>) {
    let codes = st.user_mgr.all_invite_codes();
    let engine = first_engine(&st);
    let body = serde_json::json!({
        "count": codes.len(),
        "codes": codes,
    });
    match engine {
        Some(e) => (
            StatusCode::OK,
            Json(epicode::engine::smrp::envelope_ok(
                &e,
                "admin_list_invites",
                body,
            )),
        ),
        None => (StatusCode::OK, Json(body)),
    }
}

/// POST /admin/heal-memory — 记忆自愈(O-A塌缩回滚 + O1隔离池再消化)
/// Body: {"floor": 0.3}(可选, 缺省 IMPORTANCE_FLOOR); 对所有用户引擎执行。
pub async fn admin_heal_memory(
    State(st): State<CloudState>,
    headers: axum::http::HeaderMap,
    body: Option<Json<serde_json::Value>>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(resp) = super::helpers::require_admin(&st.admin_key, &headers) {
        return resp;
    }
    let floor = body
        .and_then(|Json(v)| v.get("floor").and_then(|f| f.as_f64()))
        .unwrap_or(0.0);
    let users = st.user_mgr.list_users();
    let mut results = Vec::new();
    for u in &users {
        if let Ok(engine) = st.user_mgr.get_engine(&u.user_id) {
            let r = engine.scheduler.heal_memory(floor);
            results.push(serde_json::json!({"user_id": u.user_id, "result": r}));
        }
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({ "success": true, "healed": results })),
    )
}

#[derive(Deserialize)]
pub struct Space4PprRequest {
    pub ppr: f64,
}

/// POST /admin/users/:user_id/space4-ppr — 4D 通道里扩散排名的分量(0..1, 其余归
/// “标签重合 × 时代远近”; 0 = 扩散不参与排序)。
/// Body: {"ppr": 0.6}; 写进该账号的设置, 引擎已加载则立刻生效(`applied_now`),
/// 否则下次加载引擎时读到。只动指定的这一个账号。
pub async fn admin_space4_ppr(
    State(st): State<CloudState>,
    Path(user_id): Path<String>,
    Json(req): Json<Space4PprRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = validate_user_id(&user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    match st.user_mgr.get_engine(&user_id) {
        Ok(engine) => match engine.scheduler.set_space4_ppr(req.ppr) {
            Ok(applied_now) => (
                StatusCode::OK,
                Json(epicode::engine::smrp::envelope_ok(
                    &engine,
                    "admin_space4_ppr",
                    serde_json::json!({
                        "user_id": user_id,
                        "ppr": req.ppr.clamp(0.0, 1.0),
                        "applied_now": applied_now,
                    }),
                )),
            ),
            Err(e) => (
                StatusCode::BAD_REQUEST,
                Json(epicode::engine::smrp::envelope_err(
                    &engine,
                    "admin_space4_ppr",
                    400,
                    &e,
                )),
            ),
        },
        Err(e) => match first_engine(&st) {
            Some(fe) => (
                StatusCode::NOT_FOUND,
                Json(epicode::engine::smrp::envelope_err(
                    &fe,
                    "admin_space4_ppr",
                    404,
                    &e,
                )),
            ),
            None => error_response(StatusCode::NOT_FOUND, &e),
        },
    }
}

pub async fn admin_backup_all(
    State(st): State<CloudState>,
) -> (StatusCode, Json<serde_json::Value>) {
    let users = st.user_mgr.list_users();
    let mut results = Vec::new();
    for u in &users {
        if let Ok(engine) = st.user_mgr.get_engine(&u.user_id) {
            match engine.backup() {
                Ok(ts) => results
                    .push(serde_json::json!({"user_id": u.user_id, "timestamp": ts, "ok": true})),
                Err(e) => {
                    results.push(serde_json::json!({"user_id": u.user_id, "error": e, "ok": false}))
                }
            }
        }
    }
    let engine = first_engine(&st);
    let body = serde_json::json!({
        "backed_up": results.len(),
        "results": results,
    });
    match engine {
        Some(e) => (
            StatusCode::OK,
            Json(epicode::engine::smrp::envelope_ok(
                &e,
                "admin_backup_all",
                body,
            )),
        ),
        None => (StatusCode::OK, Json(body)),
    }
}

pub async fn admin_backup_user(
    State(st): State<CloudState>,
    Path(user_id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = validate_user_id(&user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    match st.user_mgr.get_engine(&user_id) {
        Ok(engine) => match engine.backup() {
            Ok(ts) => (
                StatusCode::OK,
                Json(epicode::engine::smrp::envelope_ok(
                    &engine,
                    "admin_backup_user",
                    serde_json::json!({
                        "user_id": user_id, "timestamp": ts,
                    }),
                )),
            ),
            Err(e) => {
                tracing::error!("admin_backup_user error: {}", e);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(epicode::engine::smrp::envelope_err(
                        &engine,
                        "admin_backup_user",
                        500,
                        "internal error",
                    )),
                )
            }
        },
        Err(e) => match first_engine(&st) {
            Some(fe) => (
                StatusCode::NOT_FOUND,
                Json(epicode::engine::smrp::envelope_err(
                    &fe,
                    "admin_backup_user",
                    404,
                    &e,
                )),
            ),
            None => error_response(StatusCode::NOT_FOUND, &e),
        },
    }
}

pub async fn admin_list_user_backups(
    State(st): State<CloudState>,
    Path(user_id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = validate_user_id(&user_id) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    match st.user_mgr.get_engine(&user_id) {
        Ok(engine) => {
            let backups = engine.list_backups();
            (
                StatusCode::OK,
                Json(epicode::engine::smrp::envelope_ok(
                    &engine,
                    "admin_list_user_backups",
                    serde_json::json!({
                        "user_id": user_id, "backups": backups,
                    }),
                )),
            )
        }
        Err(e) => match first_engine(&st) {
            Some(fe) => (
                StatusCode::NOT_FOUND,
                Json(epicode::engine::smrp::envelope_err(
                    &fe,
                    "admin_list_user_backups",
                    404,
                    &e,
                )),
            ),
            None => error_response(StatusCode::NOT_FOUND, &e),
        },
    }
}

pub async fn admin_reindex(
    State(st): State<CloudState>,
    headers: axum::http::HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(resp) = require_admin(&st.admin_key, &headers) {
        return resp;
    }
    let user_id = params.get("user_id").cloned().unwrap_or_default();
    if user_id.is_empty() {
        let engine = first_engine(&st);
        return match engine {
            Some(e) => (
                StatusCode::BAD_REQUEST,
                Json(epicode::engine::smrp::envelope_err(
                    &e,
                    "admin_reindex",
                    400,
                    "user_id required",
                )),
            ),
            None => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"success": false, "error": "user_id required"})),
            ),
        };
    }
    match st.user_mgr.get_engine(&user_id) {
        Ok(engine) => match engine.reindex_embeddings() {
            Ok(count) => (
                StatusCode::OK,
                Json(epicode::engine::smrp::envelope_ok(
                    &engine,
                    "admin_reindex",
                    serde_json::json!({
                        "user_id": user_id, "reindexed": count
                    }),
                )),
            ),
            Err(e) => {
                tracing::error!("admin_reindex error: {}", e);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(epicode::engine::smrp::envelope_err(
                        &engine,
                        "admin_reindex",
                        500,
                        "internal error",
                    )),
                )
            }
        },
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"success": false, "error": e})),
        ),
    }
}

/// 清道夫系统：扫描全库，supersede 垃圾记忆
pub async fn admin_scavenge(
    State(st): State<CloudState>,
    headers: axum::http::HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(resp) = require_admin(&st.admin_key, &headers) {
        return resp;
    }
    let user_id = params
        .get("user_id")
        .cloned()
        .unwrap_or_else(|| "sunorme".to_string());
    match st.user_mgr.get_engine(&user_id) {
        Ok(engine) => {
            let result = engine.scavenge();
            (
                StatusCode::OK,
                Json(epicode::engine::smrp::envelope_ok(
                    &engine,
                    "admin_scavenge",
                    result,
                )),
            )
        }
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"success": false, "error": e})),
        ),
    }
}

// ---------- 静态入口 ----------

pub async fn admin_panel() -> axum::response::Html<String> {
    let html = include_str!("../../../admin/index.html");
    axum::response::Html(html.to_string())
}

/// 渗透修复#1b: swagger UI 直接加载 openapi.yaml, 同规格同门 — 管理员专用。
pub async fn swagger_ui(
    State(st): State<CloudState>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if let Err(resp) = require_admin(&st.admin_key, &headers) {
        return resp.into_response();
    }
    axum::response::Html("<!DOCTYPE html><html><head><title>Epicode API Docs</title>\
<meta charset=\"utf-8\"/><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<link rel=\"stylesheet\" type=\"text/css\" href=\"https://unpkg.com/swagger-ui-dist@5.11.0/swagger-ui.css\" integrity=\"sha384-r8YJaz91NCvmpEhQ5T4DkFZ+fn0HkAzdS0JJVq62PzOmzpW3ML4GvU5zOe7+8J5\" crossorigin=\"anonymous\">
</head><body><div id=\"swagger-ui\"></div>\
<script src=\"https://unpkg.com/swagger-ui-dist@5.11.0/swagger-ui-bundle.js\" integrity=\"sha384-vDDdjH4gB3gHvUk+ja1KQg7zY4H3l2WAm4MDQ2IuPFpcd7GzQFkHNzS22Lx2dCV\" crossorigin=\"anonymous\"></script>\
<script>SwaggerUIBundle({url:\"/openapi.yaml\",dom_id:\"#swagger-ui\"})</script>\
</body></html>".to_string()).into_response()
}

/// 渗透修复#1: OpenAPI 规格含全部端点/认证机制/环境变量名, 与 .json 同权 —
/// 无 X-Admin-Key 一律 401(此前 yaml 无门而 json 有门, 属授权面只盖了扩展名)。
pub async fn openapi_spec(
    State(st): State<CloudState>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if let Err(resp) = require_admin(&st.admin_key, &headers) {
        return resp.into_response();
    }
    let mut h = axum::http::HeaderMap::new();
    h.insert("content-type", "text/yaml; charset=utf-8".parse().unwrap());
    (
        axum::http::StatusCode::OK,
        h,
        include_str!("../../../docs/openapi.yaml"),
    )
        .into_response()
}

/// SMRP 协议规范（公开，无需认证）—— 官网发布入口，返回 RFC/W3C 风格的 HTML 规范。
pub async fn smrp_spec() -> axum::response::Response {
    // 协议进化(2026-09-28): 返回机器可读协议卡 — 版本/能力/传输正交声明
    // 消费方(AI代理)可程序化发现协议版本与能力级, 无需解析HTML; 人类可读的
    // 规范页在 /v1/smrp/spec.html
    let card = serde_json::json!({
        "protocol": {
            "name": "SMRP",
            "title": "Structured Memory Response Protocol",
            "schema_version": epicode::engine::smrp::SMRP_SCHEMA_VERSION,
            "transports": ["REST", "MCP"],
            "orthogonal_to_transport": true,
            "spec_html": "/v1/smrp/spec.html"
        },
        "envelope": {
            "fields": ["protocol", "data", "status"],
            "protocol_fields": ["schema_version", "tool", "ok", "error"],
            "error_shape": {"code": "i64", "message": "string"}
        }
    });
    axum::Json(card).into_response()
}

/// 人类可读规范页(原smrp_spec保留形态)
pub async fn smrp_spec_html() -> (axum::http::StatusCode, axum::http::HeaderMap, &'static str) {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("content-type", "text/html; charset=utf-8".parse().unwrap());
    (
        axum::http::StatusCode::OK,
        headers,
        include_str!("../../../docs/smrp-spec.html"),
    )
}

pub async fn admin_purge_memory(
    State(st): State<CloudState>,
    headers: axum::http::HeaderMap,
    Path((user_id, id)): Path<(String, u64)>,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(resp) = require_admin(&st.admin_key, &headers) {
        return resp;
    }
    if let Err(e) = validate_user_id(&user_id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"success": false, "error": e})),
        );
    }
    match st.user_mgr.get_engine(&user_id) {
        Ok(engine) => {
            let scheduler = engine.scheduler.clone();
            let result = tokio::task::spawn_blocking(move || scheduler.api_purge_memory(id)).await;
            match result {
                Ok(Ok(_)) => {
                    st.user_mgr.decrement_memory_count(&user_id, 1);
                    (
                        StatusCode::OK,
                        Json(epicode::engine::smrp::envelope_ok(
                            &engine,
                            "admin_purge_memory",
                            serde_json::json!({
                                "purged": id, "user_id": user_id
                            }),
                        )),
                    )
                }
                Ok(Err(e)) => (
                    StatusCode::BAD_REQUEST,
                    Json(epicode::engine::smrp::envelope_err(
                        &engine,
                        "admin_purge_memory",
                        400,
                        &e,
                    )),
                ),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(epicode::engine::smrp::envelope_err(
                        &engine,
                        "admin_purge_memory",
                        500,
                        &format!("{}", e),
                    )),
                ),
            }
        }
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"success": false, "error": e})),
        ),
    }
}
