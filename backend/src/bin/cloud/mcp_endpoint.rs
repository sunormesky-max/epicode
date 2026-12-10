//! MCP HTTP 端点：POST /mcp，JSON-RPC 2.0 over HTTP。

use std::sync::Arc;

use axum::body;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;

use epicode::engine::mcp::{McpHandler, MAX_MCP_REQUEST_BYTES};

use super::helpers::truncate_str;
use super::state::CloudState;

pub(super) fn persona_readiness_response(
    id: Option<serde_json::Value>,
    code: &str,
) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "protocol": {
                "ok": false,
                "error": {
                    "code": code,
                    "message": "persona runtime loading; retry later",
                    "retryable": true,
                    "retry_after_ms": 5000
                }
            },
            "data": null,
            "status": {
                "persona": {"state": "warming_up", "phase": "restore"}
            }
        }
    })
}

/// 首次访问时启动该用户的维护调度器（幂等）。
pub(super) fn start_maintenance_loop_if_needed(
    state: &CloudState,
    user_id: &str,
    engine: Arc<epicode::engine::Engine>,
) {
    if state.user_mgr.try_mark_loop_started(user_id) {
        let uid = user_id.to_string();
        tokio::spawn(async move {
            engine.start_arc(120000);
            tracing::info!(
                "[MCP] maintenance loop started for user {} (async once)",
                uid
            );
        });
    }
}

pub async fn mcp_endpoint(
    State(st): State<CloudState>,
    headers: axum::http::HeaderMap,
    body: axum::extract::Request,
) -> axum::response::Response {
    let (parts, body_parts) = body.into_parts();

    let api_key = parts
        .headers
        .get("X-API-Key")
        .or_else(|| headers.get("X-API-Key"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let user_info = match st.user_mgr.authenticate(api_key) {
        Some(u) => u,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({
                    "jsonrpc": "2.0", "id": null,
                    "error": {"code": -32001, "message": "invalid API key"}
                })),
            )
                .into_response();
        }
    };

    let bytes = match body::to_bytes(body_parts, MAX_MCP_REQUEST_BYTES).await {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "jsonrpc": "2.0", "id": null,
                    "error": {
                        "code": -32000,
                        "message": format!(
                            "request body exceeds {} bytes or could not be read: {}",
                            MAX_MCP_REQUEST_BYTES, e
                        )
                    }
                })),
            )
                .into_response();
        }
    };

    let raw_body =
        match String::from_utf8(bytes.to_vec()) {
            Ok(s) => s,
            Err(e) => {
                let pos = e.utf8_error().valid_up_to();
                let byte_preview: Vec<u8> = bytes.iter().take(64).cloned().collect();
                tracing::error!(
                "[MCP] invalid UTF-8 body: valid_up_to={} error={:?} first_64_bytes_hex={:02x?}",
                pos, e, byte_preview
            );
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({
                        "jsonrpc": "2.0", "id": null,
                        "error": {"code": -32700, "message": "request body is not valid UTF-8"}
                    })),
                )
                    .into_response();
            }
        };
    if raw_body.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "jsonrpc": "2.0", "id": null,
                "error": {"code": -32700, "message": "empty body"}
            })),
        )
            .into_response();
    }

    let req_parsed: Option<serde_json::Value> =
        serde_json::from_slice::<serde_json::Value>(&bytes).ok();
    let request_id = req_parsed
        .as_ref()
        .and_then(|request| request.get("id").cloned());
    let notification_method = req_parsed.as_ref().and_then(|request| {
        (request.get("id").is_none())
            .then(|| request.get("method").and_then(serde_json::Value::as_str))
            .flatten()
    });
    let is_notification = notification_method.is_some();
    let engine = match st.user_mgr.get_engine_strict(&user_info.user_id) {
        Ok(e) => e,
        Err(e) => {
            // Phase 3 P0: PERSONA_WARMING_UP 不假空（Tester-Q契约 #1658）
            if e == "PERSONA_WARMING_UP" || e == "PERSONA_DEGRADED" {
                let code = if e == "PERSONA_WARMING_UP" {
                    "PERSONA_WARMING_UP"
                } else {
                    "PERSONA_DEGRADED"
                };
                if is_notification {
                    return StatusCode::ACCEPTED.into_response();
                }
                return (
                    StatusCode::OK,
                    Json(persona_readiness_response(request_id.clone(), code)),
                )
                    .into_response();
            }
            if is_notification {
                return StatusCode::ACCEPTED.into_response();
            }
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "jsonrpc": "2.0", "id": request_id.clone(),
                    "error": {"code": -32603, "message": e}
                })),
            )
                .into_response();
        }
    };

    start_maintenance_loop_if_needed(&st, &user_info.user_id, engine.clone());

    let mut handler = McpHandler::new(engine).with_quota(epicode::engine::mcp::QuotaContext {
        user_mgr: Arc::clone(&st.user_mgr),
        user_id: user_info.user_id.clone(),
    });
    // A01(审计#134): 子账户注入角色门 — 主账户不设(全权)
    if user_info.parent.is_some() {
        handler = handler
            .with_role_gate(user_info.role)
            .with_custom_permissions(user_info.custom_permissions.clone());
    }

    // MCP规范(basic/transports): notification = 不含 id 字段的JSON-RPC请求,
    // 服务器MUST NOT返回JSON-RPC响应对象 — HTTP层应为 202 Accepted + 空body。
    // 曾返回 200+{"id":null,"result":{}} → 严格客户端(如Codex)按协议违规断连,
    // 表现为"发送notifications/initialized时连接关闭"→工具加载失败(2026-10-01刘启航实测)。
    let is_notification = req_parsed
        .as_ref()
        .map(|v| v.get("id").is_none() && v.get("method").is_some())
        .unwrap_or(false);
    if is_notification {
        // 通知仍交handler执行副作用(如initialized标记), 但按规范丢弃响应体
        let _ = handler.process_json(&raw_body);
        let method = req_parsed
            .as_ref()
            .and_then(|v| v["method"].as_str())
            .unwrap_or("");
        tracing::info!(
            "[MCP] notification {} accepted (202, no body per spec)",
            method
        );
        return StatusCode::ACCEPTED.into_response();
    }

    let t_start = std::time::Instant::now();
    let resp = match tokio::task::spawn_blocking(move || handler.process_json(&raw_body)).await {
        Ok(response) => response,
        Err(e) => {
            tracing::error!("[MCP] request worker failed: {}", e);
            if is_notification {
                return StatusCode::ACCEPTED.into_response();
            }
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": req_parsed.as_ref().and_then(|request| request.get("id").cloned()),
                    "error": {"code": -32603, "message": "internal error"}
                })),
            )
                .into_response();
        }
    };
    if let Some(method) = notification_method {
        tracing::info!(
            "[MCP] notification {} accepted (202, no body per spec)",
            method
        );
        return StatusCode::ACCEPTED.into_response();
    }
    let elapsed = t_start.elapsed();
    let tool_name: String = match req_parsed.as_ref() {
        Some(request) => {
            let method = request["method"].as_str().unwrap_or("");
            if method == "tools/call" {
                request["params"]["name"]
                    .as_str()
                    .unwrap_or(method)
                    .to_string()
            } else {
                method.to_string()
            }
        }
        None => "parse_error".to_string(),
    };
    tracing::info!(
        "[MCP] user={} tool={} elapsed={}ms",
        user_info.user_id,
        tool_name,
        elapsed.as_millis()
    );
    match serde_json::from_str::<serde_json::Value>(&resp) {
        Ok(v) => {
            let mut response = (StatusCode::OK, Json(v)).into_response();
            response.headers_mut().insert(
                axum::http::header::CONTENT_TYPE,
                "application/json; charset=utf-8".parse().unwrap(),
            );
            response
        }
        Err(e) => {
            tracing::error!(
                "MCP response parse error: {} — raw: {}",
                e,
                truncate_str(&resp, 200)
            );
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "jsonrpc": "2.0", "id": null,
                    "error": {"code": -32603, "message": "internal error"}
                })),
            )
                .into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persona_readiness_response_is_retryable_and_preserves_request_id() {
        let response = persona_readiness_response(
            Some(serde_json::json!("initialize-1")),
            "PERSONA_WARMING_UP",
        );
        assert_eq!(response["id"], "initialize-1");
        assert_eq!(response["result"]["protocol"]["ok"], false);
        assert_eq!(
            response["result"]["protocol"]["error"]["code"],
            "PERSONA_WARMING_UP"
        );
        assert_eq!(
            response["result"]["protocol"]["error"]["retry_after_ms"],
            5000
        );
    }
}
