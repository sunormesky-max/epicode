//! 身份 HTTP handlers：GET/PUT /v1/identity 与 POST /v1/identity/confirm（只有名字）。

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;

use epicode::engine::user_manager::{Permission, UserInfo};

use super::helpers::{get_engine, require_perm};
use super::state::CloudState;

fn name_data(name: &str) -> serde_json::Value {
    serde_json::json!({"identity": {"name": name}})
}

pub async fn user_identity(
    State(st): State<CloudState>,
    user: axum::extract::Extension<UserInfo>,
) -> (StatusCode, Json<serde_json::Value>) {
    // 与其他读取接口一致:身份信息属于空间内容,需要 MemoryRead
    if let Some(denied) = require_perm(&user, Permission::MemoryRead) {
        return denied;
    }
    let engine = match get_engine(&st, &user) {
        Ok(e) => e,
        Err(json) => return (StatusCode::INTERNAL_SERVER_ERROR, json),
    };
    let name = engine.identity_name();
    (
        StatusCode::OK,
        Json(epicode::engine::smrp::envelope_ok(
            &engine,
            "identity",
            serde_json::json!({
                "confirmed": name.is_some(),
                "identity": name.as_deref().map(|n| serde_json::json!({ "name": n })),
            }),
        )),
    )
}

#[derive(Deserialize)]
pub struct ConfirmIdentityRequest {
    pub name: String,
}

/// 名字随时可改：confirm 与 PUT /v1/identity 等价。
pub async fn confirm_identity(
    State(st): State<CloudState>,
    user: axum::extract::Extension<UserInfo>,
    Json(req): Json<ConfirmIdentityRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    set_name(st, user.0, req.name, "identity_confirm").await
}

pub async fn update_identity_http(
    State(st): State<CloudState>,
    user: axum::extract::Extension<UserInfo>,
    Json(req): Json<ConfirmIdentityRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    set_name(st, user.0, req.name, "identity_update").await
}

async fn set_name(
    st: CloudState,
    user: UserInfo,
    name: String,
    tool: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    // 改名字属于账户写入
    if let Some(denied) = require_perm(&user, Permission::MemoryWrite) {
        return denied;
    }
    let engine = match get_engine(&st, &user) {
        Ok(e) => e,
        Err(json) => return (StatusCode::INTERNAL_SERVER_ERROR, json),
    };
    match engine.set_identity_name(name) {
        Ok(()) => {
            let name = engine.identity_name().unwrap_or_default();
            (
                StatusCode::OK,
                Json(epicode::engine::smrp::envelope_ok(
                    &engine,
                    tool,
                    name_data(&name),
                )),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(epicode::engine::smrp::envelope_err(&engine, tool, 400, &e)),
        ),
    }
}

#[cfg(test)]
mod permission_tests {
    use super::*;
    use axum::extract::Extension;
    use epicode::engine::user_manager::{UserPlan, UserRole};

    fn sub_account(role: UserRole, custom: Option<Vec<String>>) -> UserInfo {
        UserInfo {
            user_id: "identity-sub".into(),
            api_key: String::new(),
            password_hash: String::new(),
            plan: UserPlan::Free,
            max_memories: 1000,
            memories_used: 0,
            created_at: 0,
            parent: Some("owner".into()),
            sub_accounts: Vec::new(),
            role,
            email: String::new(),
            custom_permissions: custom,
            settings: None,
        }
    }

    fn state(dir: &std::path::Path) -> CloudState {
        CloudState {
            user_mgr: std::sync::Arc::new(epicode::engine::user_manager::UserManager::new(dir)),
            admin_key: String::new(),
            rate_limits: Default::default(),
            active_tasks: Default::default(),
            api_call_counts: Default::default(),
            api_calls_daily: Default::default(),
            startup_phase: Default::default(),
        }
    }

    fn assert_denied(r: (StatusCode, Json<serde_json::Value>), perm: &str) {
        assert_eq!(r.0, StatusCode::FORBIDDEN);
        assert_eq!(r.1 .0["code"], "FORBIDDEN_ROLE");
        assert_eq!(r.1 .0["required_permission"], perm);
    }

    #[tokio::test]
    async fn identity_name_writes_and_reads_follow_role_permissions() {
        let dir =
            std::env::temp_dir().join(format!("epicode-identity-rbac-{}", uuid::Uuid::new_v4()));
        let st = state(&dir);
        // a read-only role cannot rename the space
        let r = update_identity_http(
            State(st.clone()),
            Extension(sub_account(UserRole::Viewer, None)),
            Json(ConfirmIdentityRequest {
                name: "curious".into(),
            }),
        )
        .await;
        assert_denied(r, "memorywrite");
        // a sub-account whose custom grants exclude memory_read cannot read identity
        let r = user_identity(
            State(st.clone()),
            Extension(sub_account(
                UserRole::Developer,
                Some(vec!["memory_write".into()]),
            )),
        )
        .await;
        assert_denied(r, "memoryread");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
