use super::*;

impl McpHandler {
    pub(in crate::engine::mcp) fn initialize(&self, id: Option<serde_json::Value>) -> McpResponse {
        let identity_json = match self.engine.identity_name() {
            Some(name) => serde_json::json!({ "name": name, "confirmed": true }),
            None => serde_json::json!({
                "confirmed": false,
                "message": "No name yet. Call identity_confirm(name) to name this account."
            }),
        };
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(serde_json::json!({
                "protocolVersion": "2025-11-25",
                "serverInfo": { "name": "Epicode", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "listChanged": false }
                },
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2025-11-25",
                    "io.modelcontextprotocol/serverInfo": { "name": "Epicode", "version": env!("CARGO_PKG_VERSION") }
                },
                "identity": identity_json,
            })),
            error: None,
        }
    }

    /// MCP 2026-07-28: server/discover — servers MUST implement this RPC.
    /// Advertises supported protocol versions, capabilities, and identity.
    /// Replaces initialize as the primary discovery mechanism.
    pub(in crate::engine::mcp) fn server_discover(
        &self,
        id: Option<serde_json::Value>,
    ) -> McpResponse {
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(serde_json::json!({
                "protocolVersions": ["2026-07-28", "2025-11-25", "2024-11-05"],
                "protocolVersion": "2026-07-28",
                "serverInfo": { "name": "Epicode", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "listChanged": false }
                },
                "_meta": {
                    "io.modelcontextprotocol/serverInfo": {
                        "name": "Epicode",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            })),
            error: None,
        }
    }

    /// MCP 2026-07-28: ping removed from core but kept for backward compat.
    pub(in crate::engine::mcp) fn pong(&self, id: Option<serde_json::Value>) -> McpResponse {
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(serde_json::json!({})),
            error: None,
        }
    }

    /// MCP 2026-07-28: logging/setLevel deprecated — log level now per-request via _meta.
    /// Accept but no-op for backward compatibility.
    pub(in crate::engine::mcp) fn logging_set_level(
        &self,
        id: Option<serde_json::Value>,
        _params: Option<serde_json::Value>,
    ) -> McpResponse {
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(serde_json::json!({})),
            error: None,
        }
    }

    /// MCP 2026-07-28: subscriptions/listen — long-lived POST-response stream.
    /// Stub: returns immediately with empty subscriptions (the server pushes nothing).
    pub(in crate::engine::mcp) fn subscriptions_listen(
        &self,
        id: Option<serde_json::Value>,
        _params: Option<serde_json::Value>,
    ) -> McpResponse {
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(serde_json::json!({
                "subscriptions": [],
                "resultType": "complete"
            })),
            error: None,
        }
    }

    pub(in crate::engine::mcp) fn tools_list(&self, id: Option<serde_json::Value>) -> McpResponse {
        let result = Self::advertised_catalog(self.catalog_profile);
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(result),
            error: None,
        }
    }

    /// Number of MCP tools advertised by tools/list (the compact family
    /// catalog by default).
    pub fn public_tool_count() -> usize {
        Self::advertised_catalog(CatalogProfile::from_env())["tools"]
            .as_array()
            .map_or(0, |tools| tools.len())
    }

    pub(in crate::engine::mcp) fn smrp_output_schema() -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "required": ["protocol", "data", "status"],
            "properties": {
                "protocol": {
                    "type": "object",
                    "required": ["schema_version", "tool", "ok", "error"],
                    "properties": {
                        "schema_version": {"type": "string"},
                        "tool": {"type": "string"},
                        "ok": {"type": "boolean"},
                        "error": {"anyOf": [{"type": "object"}, {"type": "null"}]}
                    }
                },
                "data": {},
                "status": {"type": "object"}
            }
        })
    }

    pub(in crate::engine::mcp) fn tools_call(
        &self,
        id: Option<serde_json::Value>,
        params: Option<serde_json::Value>,
    ) -> McpResponse {
        let params = match params {
            Some(p) => p,
            None => return self.error(id, -32602, "missing params"),
        };

        let raw_name = params["name"].as_str().unwrap_or("");
        let raw_args = params
            .get("arguments")
            .cloned()
            .unwrap_or(serde_json::Value::Null);

        // A family tool (compact catalog) resolves to its legacy tool here, so
        // the role gate, dispatch and the response envelope all see the
        // operation that actually runs.
        let (name, args) = match Self::resolve_family_call(raw_name, &raw_args) {
            Ok(Some((legacy, rest))) => (legacy.to_string(), rest),
            Ok(None) => (raw_name.to_string(), raw_args),
            Err(msg) => return self.error(id, -32602, &msg),
        };
        let name = name.as_str();

        // Subaccount role gate: an unmapped tool is denied until it is explicitly
        // classified above. Owners and local handlers have no role gate.
        if let Some(role) = self.role_gate {
            let allowed = Self::tool_permission(name).is_some_and(|perm| {
                if let Some(custom) = &self.custom_permissions {
                    custom.iter().any(|n| n == perm.as_str())
                } else {
                    role.can(perm)
                }
            });
            if !allowed {
                let denied = self.smrp_err(name, 403, "insufficient role for this tool");
                let text = serde_json::to_string(&denied).unwrap_or_default();
                return McpResponse {
                    jsonrpc: "2.0".into(),
                    id,
                    result: Some(serde_json::json!({
                        "content": [{ "type": "text", "text": text }],
                        "structuredContent": denied,
                        "isError": true,
                        "resultType": "complete"
                    })),
                    error: None,
                };
            }
        }

        let result = match name {
            "memory_create" => self.tool_memory_create(&args),
            "memory_search" => self.tool_memory_search(&args),
            "memory_recall" => self.tool_memory_recall(&args),
            "memory_get" => self.tool_memory_get(&args),
            "memory_list" => self.tool_memory_list(&args),
            "memory_update" => self.tool_memory_update(&args),
            "memory_delete" => self.tool_memory_delete(&args),
            "ctx_load" => self.tool_ctx_load(&args),
            "ctx_save" => self.tool_ctx_save(&args),
            "pattern_learn" => self.tool_pattern_learn(&args),
            "pattern_recall" => self.tool_pattern_recall(&args),
            "decision_record" => self.tool_decision_record(&args),
            "bug_memory" => self.tool_bug_memory(&args),
            "session_summary" => self.tool_session_summary(&args),
            "space_stats" => self.tool_space_stats(),
            "knowledge_relations" => self.tool_knowledge_relations(&args),
            "concepts" => self.tool_concepts(),
            "context_observe" => self.tool_context_observe(&args),
            "identity_confirm" => self.tool_identity_confirm(&args),
            "feedback_submit" => self.tool_feedback_submit(&args),
            "enforced_rules" => self.tool_enforced_rules(&args),
            "project_list" => self.tool_project_list(),
            "embedding_diagnostic" => self.tool_embedding_diagnostic(),
            "embedding_migrate" => self.tool_embedding_migrate(),
            "kg_quality" => self.tool_kg_quality(&args),
            "memory_export" => self.tool_memory_export(&args),
            "session_list" => self.tool_session_list(&args),
            "memory_restore" => self.tool_memory_restore(&args),
            "memory_improve" => self.tool_memory_improve(&args),
            "memory_forget" => self.tool_memory_forget(&args),
            _ => return self.error(id, -32601, &format!("unknown tool: {}", name)),
        };

        let is_error = result["protocol"]["ok"].as_bool() == Some(false);
        let text = match serde_json::to_string(&result) {
            Ok(text) => text,
            Err(e) => {
                tracing::error!("[MCP] failed to serialize tool result for {}: {}", name, e);
                return self.error(id, -32603, "failed to serialize tool result");
            }
        };
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(serde_json::json!({
                "content": [{ "type": "text", "text": text }],
                "structuredContent": result,
                "isError": is_error,
                "resultType": "complete",
                "_meta": {
                    "io.modelcontextprotocol/serverInfo": { "name": "Epicode", "version": env!("CARGO_PKG_VERSION") }
                }
            })),
            error: None,
        }
    }

    // ═══ resources ═══

    pub(in crate::engine::mcp) fn resources_list(
        &self,
        id: Option<serde_json::Value>,
    ) -> McpResponse {
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(serde_json::json!({
                "resources": [
                    { "uri": "epicode://space/stats", "name": "Space Statistics", "mimeType": "application/json" }
                ]
            })),
            error: None,
        }
    }

    /// Resource URIs advertised by resources/list; each must be readable.
    pub const RESOURCE_URIS: &'static [&'static str] = &["epicode://space/stats"];

    /// MCP resources/read. Uses the same read permission as the backing tool.
    pub(in crate::engine::mcp) fn resources_read(
        &self,
        id: Option<serde_json::Value>,
        params: Option<serde_json::Value>,
    ) -> McpResponse {
        let uri = params
            .as_ref()
            .and_then(|p| p.get("uri"))
            .and_then(|u| u.as_str())
            .unwrap_or("");
        let backing_tool = match uri {
            "epicode://space/stats" => "space_stats",
            "" => return self.error(id, -32602, "missing params.uri"),
            other => return self.error(id, -32002, &format!("resource not found: {other}")),
        };
        if let Some(role) = self.role_gate {
            let allowed = Self::tool_permission(backing_tool).is_some_and(|perm| {
                if let Some(custom) = &self.custom_permissions {
                    custom.iter().any(|n| n == perm.as_str())
                } else {
                    role.can(perm)
                }
            });
            if !allowed {
                return self.error(id, -32003, "insufficient role for this resource");
            }
        }
        let body = self.tool_space_stats();
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: Some(serde_json::json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": serde_json::to_string(&body).unwrap_or_default(),
                }]
            })),
            error: None,
        }
    }

    pub(in crate::engine::mcp) fn error(
        &self,
        id: Option<serde_json::Value>,
        code: i64,
        msg: &str,
    ) -> McpResponse {
        McpResponse {
            jsonrpc: "2.0".into(),
            id,
            result: None,
            error: Some(McpError {
                code,
                message: msg.to_string(),
            }),
        }
    }

    pub fn process_json(&self, raw: &str) -> String {
        if raw.len() > MAX_MCP_REQUEST_BYTES {
            return serialize_mcp_response(
                McpResponse {
                    jsonrpc: "2.0".into(),
                    id: None,
                    result: None,
                    error: Some(McpError {
                        code: -32000,
                        message: format!(
                            "request too large; maximum is {} bytes",
                            MAX_MCP_REQUEST_BYTES
                        ),
                    }),
                },
                None,
            );
        }
        let req: McpRequest = match serde_json::from_str(raw) {
            Ok(r) => r,
            Err(e) => {
                let resp = McpResponse {
                    jsonrpc: "2.0".into(),
                    id: None,
                    result: None,
                    error: Some(McpError {
                        code: -32700,
                        message: format!("parse error: {}", e),
                    }),
                };
                return serialize_mcp_response(resp, None);
            }
        };
        let req_id = req.id.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.handle(req)));
        let resp = match result {
            Ok(r) => r,
            Err(_) => {
                tracing::error!("[MCP] panic caught in process_json (id={:?})", req_id);
                McpResponse {
                    jsonrpc: "2.0".into(),
                    id: req_id.clone(),
                    result: None,
                    error: Some(McpError {
                        code: -32603,
                        message: "internal error (panic caught)".into(),
                    }),
                }
            }
        };
        serialize_mcp_response(resp, req_id)
    }
}
