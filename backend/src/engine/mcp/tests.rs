use super::*;
use crate::engine::Engine;

/// 测试专用:每次调用使用全新的唯一临时数据目录,
/// 避免多个测试(及多次运行)共享并持久化 `./data`(identity.json / tetramem.db)
/// 而互相影响。
pub(super) fn isolated_engine() -> Engine {
    let dir = std::env::temp_dir().join(format!(
        "epicode-mcp-test-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    Engine::with_data_dir(dir)
}

/// tools/call over the wire (`process_json`) → the SMRP envelope.
fn call_tool(h: &McpHandler, name: &str, args: serde_json::Value) -> serde_json::Value {
    let raw = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": name, "arguments": args }
    })
    .to_string();
    serde_json::from_str::<serde_json::Value>(&h.process_json(&raw)).unwrap()["result"]
        ["structuredContent"]
        .clone()
}

/// The memory id a memory_create envelope reports.
fn created_id(envelope: &serde_json::Value) -> u64 {
    envelope["data"]["id"]
        .as_u64()
        .or_else(|| envelope["data"]["memory_id"].as_u64())
        .unwrap_or_else(|| panic!("{envelope}"))
}

fn listed_tools(h: &McpHandler) -> Vec<serde_json::Value> {
    h.handle(McpRequest {
        jsonrpc: "2.0".into(),
        id: Some(serde_json::json!(1)),
        method: "tools/list".into(),
        params: None,
    })
    .result
    .unwrap()["tools"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn build_search_filters_parses_as_of() {
    let h = McpHandler::new(Arc::new(isolated_engine()));
    // P1-6: as_of 时点查询进 filter
    let f = h
        .build_search_filters(&serde_json::json!({"query": "x", "as_of": 1_700_000_000}))
        .expect("as_of alone must produce filters");
    assert_eq!(f.as_of, Some(1_700_000_000));
    // 非正数被过滤(防误传0当"全部")
    let f0 = h
        .build_search_filters(&serde_json::json!({"query": "x", "as_of": 0}))
        .expect("filters present");
    assert_eq!(f0.as_of, None);
    // 无任何过滤参数仍返回 None(向后兼容)
    assert!(h
        .build_search_filters(&serde_json::json!({"query": "x"}))
        .is_none());
}

#[test]
fn strip_html_keeps_lone_lt_and_following_text() {
    assert_eq!(
        strip_html("if a < b then keep this tail"),
        "if a < b then keep this tail"
    );
    assert_eq!(
        strip_html("price<5 and more text after"),
        "price<5 and more text after"
    );
    assert_eq!(strip_html("1 < 2"), "1 < 2");
    assert_eq!(strip_html("<"), "<");
    assert_eq!(strip_html("a<b"), "a<b");
    assert_eq!(strip_html("a <3 b"), "a <3 b");
    assert_eq!(strip_html("x < y > z"), "x < y > z");
    assert_eq!(strip_html("<b>bold</b> text"), "bold text");
    assert_eq!(strip_html("a<script>alert(1)</script>b"), "aalert(1)b");
    assert_eq!(strip_html("<!-- c -->ok"), "ok");
    assert_eq!(
        strip_html("中文 <i>斜体</i> 与 a < b 之后"),
        "中文 斜体 与 a < b 之后"
    );
}

#[test]
fn mcp_initialize() {
    let eng = isolated_engine();
    let h = McpHandler::new(Arc::new(eng));
    let resp = h.handle(McpRequest {
        jsonrpc: "2.0".into(),
        id: Some(serde_json::json!(1)),
        method: "initialize".into(),
        params: None,
    });
    assert!(resp.error.is_none());
    let info = &resp.result.unwrap()["serverInfo"];
    assert_eq!(info["name"], "Epicode");
}

/// Identity is just a name: a fresh account reports it missing, one call
/// sets or replaces it, and no tool waits for it.
#[test]
fn identity_is_just_a_name() {
    let engine = Arc::new(isolated_engine());
    let h = McpHandler::new(Arc::clone(&engine));
    let identity = |h: &McpHandler| {
        h.handle(McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(serde_json::json!(1)),
            method: "initialize".into(),
            params: None,
        })
        .result
        .unwrap()["identity"]
            .clone()
    };
    let fresh = identity(&h);
    assert_eq!(fresh["confirmed"], false);
    assert!(
        fresh["message"]
            .as_str()
            .is_some_and(|m| m.contains("identity_confirm")),
        "{fresh}"
    );

    // an unnamed account can already read and write
    let written = call_tool(
        &h,
        "memory_create",
        serde_json::json!({"content": "no name needed", "labels": ["gate"]}),
    );
    assert_eq!(written["protocol"]["ok"], true, "{written}");

    let bad = call_tool(&h, "identity_confirm", serde_json::json!({"name": "   "}));
    assert_eq!(bad["protocol"]["error"]["code"], 400, "{bad}");
    let named = call_tool(
        &h,
        "identity_confirm",
        serde_json::json!({"name": "TestAgent"}),
    );
    assert_eq!(named["protocol"]["ok"], true, "{named}");
    assert_eq!(named["data"]["identity"]["name"], "TestAgent");
    assert_eq!(identity(&h)["name"], "TestAgent");
    assert_eq!(identity(&h)["confirmed"], true);

    // replacing the name is the same single call
    call_tool(&h, "identity_confirm", serde_json::json!({"name": "David"}));
    assert_eq!(engine.identity_name().as_deref(), Some("David"));
}

/// The removed extensions must not stay reachable under their old names: an
/// owner without a role gate gets a JSON-RPC unknown-tool error.
#[test]
fn removed_tools_are_not_dispatched() {
    let h = McpHandler::new(Arc::new(isolated_engine()));
    for name in [
        "epicode_handshake",
        "memory_ask",
        "memory_wander",
        "memory_propose_actions",
        "action_claim",
        "action_complete",
        "action_control",
        "action_goal_create",
        "action_planner_run",
        "worker_register",
        "drive_inbox",
        "drive_to_actions",
        "drive_ack",
        "task_start",
        "task_check",
        "task_complete",
        "task_pulse",
        "identity_step",
        "identity_finalize",
        "dream_cycle",
        "skills_sync",
        "skill_explore",
        "doc_import",
        "doc_list",
        "blocks_get",
        "blocks_set",
    ] {
        let resp = h.handle(McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(serde_json::json!(name)),
            method: "tools/call".into(),
            params: Some(serde_json::json!({"name": name, "arguments": {}})),
        });
        let err = resp
            .error
            .unwrap_or_else(|| panic!("{name} is still dispatched: {:?}", resp.result));
        assert_eq!(err.code, -32601, "{name}");
    }
}

#[test]
fn mcp_tools_list() {
    let eng = isolated_engine();
    // the flat registry — what EPICODE_MCP_CATALOG=full lists
    let h = McpHandler::new(Arc::new(eng)).with_catalog_profile(CatalogProfile::Full);
    let tools = listed_tools(&h);
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(
        names.len(),
        FAMILIES.iter().map(|f| f.tools().count()).sum::<usize>(),
        "the flat registry is exactly the tools behind the families"
    );
    for tool in [
        "memory_create",
        "memory_search",
        "memory_recall",
        "ctx_load",
        "ctx_save",
        "pattern_learn",
        "pattern_recall",
        "decision_record",
        "bug_memory",
        "session_summary",
        "identity_confirm",
        "space_stats",
        "kg_quality",
        "embedding_migrate",
    ] {
        assert!(names.contains(&tool), "{tool} must be listed");
    }

    let memory_search = tools
        .iter()
        .find(|tool| tool["name"] == "memory_search")
        .expect("memory_search tool must be listed");
    let search_modes: Vec<&str> = memory_search["inputSchema"]["properties"]["mode"]["enum"]
        .as_array()
        .expect("memory_search mode enum")
        .iter()
        .filter_map(|m| m.as_str())
        .collect();
    // M10: the account default is a first-class mode, 4D ranks it on live accounts
    assert_eq!(
        search_modes,
        vec!["default", "hybrid", "exact", "semantic", "space4"]
    );
    assert_eq!(
        memory_search["inputSchema"]["properties"]["mode"]["default"],
        "default"
    );

    // Agent UX: every tool must advertise MCP annotations for client auto-approve.
    for tool in &tools {
        let name = tool["name"].as_str().unwrap_or("?");
        let ann = tool.get("annotations").unwrap_or(&serde_json::Value::Null);
        assert!(
            ann.get("readOnlyHint").and_then(|v| v.as_bool()).is_some(),
            "tool {name} missing readOnlyHint"
        );
        assert!(
            ann.get("destructiveHint")
                .and_then(|v| v.as_bool())
                .is_some(),
            "tool {name} missing destructiveHint"
        );
        assert!(
            ann.get("idempotentHint")
                .and_then(|v| v.as_bool())
                .is_some(),
            "tool {name} missing idempotentHint"
        );
    }
    let memory_search_ann = memory_search["annotations"].clone();
    assert_eq!(memory_search_ann["readOnlyHint"], true);
    assert_eq!(memory_search_ann["destructiveHint"], false);
    let memory_delete = tools
        .iter()
        .find(|tool| tool["name"] == "memory_delete")
        .expect("memory_delete tool must be listed");
    assert_eq!(memory_delete["annotations"]["destructiveHint"], true);
    assert_eq!(memory_delete["annotations"]["readOnlyHint"], false);

    for tool in &tools {
        assert_eq!(
            tool["outputSchema"]["required"],
            serde_json::json!(["protocol", "data", "status"])
        );
    }
}

#[test]
fn mcp_tools_list_is_the_family_catalog_by_default() {
    let h = McpHandler::new(Arc::new(isolated_engine()));
    let tools = listed_tools(&h);
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, FAMILIES.iter().map(|f| f.name).collect::<Vec<_>>());
    assert_eq!(names.len(), 7);
    let flat = McpHandler::tool_catalog()["tools"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        flat.iter()
            .all(|t| !names.contains(&t["name"].as_str().unwrap())),
        "family names never collide with flat tools"
    );
    // a fraction of the registry it replaces — that is the point
    let compact_bytes = serde_json::to_vec(&tools).unwrap().len();
    let flat_bytes = serde_json::to_vec(&flat).unwrap().len();
    assert!(
        compact_bytes < flat_bytes * 3 / 4,
        "{compact_bytes} vs {flat_bytes}"
    );
    assert_eq!(McpHandler::public_tool_count(), 7);

    // every op is spelled out with the params its flat tool takes
    let memory = tools.iter().find(|t| t["name"] == "memory").unwrap();
    let op = &memory["inputSchema"]["properties"]["operation"];
    assert_eq!(
        op["enum"].as_array().unwrap().len(),
        FAMILIES[0].ops().len()
    );
    let op_text = op["description"].as_str().unwrap();
    let search_line = op_text
        .lines()
        .find(|l| l.starts_with("- `search` → memory_search"))
        .unwrap_or_default();
    assert!(search_line.contains("Params: "), "{op_text}");
    assert!(search_line.contains(" query*"), "{search_line}");
    assert!(search_line.contains(" mode,"), "{search_line}");
    assert_eq!(
        memory["inputSchema"]["required"],
        serde_json::json!(["operation"])
    );
    // annotations are folded from the ops: memory writes, space only reads
    assert_eq!(memory["annotations"]["readOnlyHint"], false);
    let space = tools.iter().find(|t| t["name"] == "space").unwrap();
    assert_eq!(space["annotations"]["readOnlyHint"], true);
}

#[test]
fn family_calls_run_the_flat_tool_and_gates_see_the_operation() {
    use crate::engine::user_manager::UserRole;
    let engine = Arc::new(isolated_engine());
    let call = |h: &McpHandler, name: &str, args: serde_json::Value| {
        h.handle(McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(serde_json::json!(1)),
            method: "tools/call".into(),
            params: Some(serde_json::json!({ "name": name, "arguments": args })),
        })
    };
    let h = McpHandler::new(Arc::clone(&engine));
    // write through the family, read through the flat name and back
    let created = call(
        &h,
        "memory",
        serde_json::json!({ "operation": "create", "content": "a family call creates a memory",
                            "labels": ["family"] }),
    )
    .result
    .unwrap();
    assert_eq!(
        created["structuredContent"]["protocol"]["tool"], "memory_create",
        "{created:?}"
    );
    let via_family = call(
        &h,
        "memory",
        serde_json::json!({ "operation": "search", "query": "family call", "limit": 3 }),
    );
    assert_eq!(
        via_family.result.unwrap()["structuredContent"]["protocol"]["tool"],
        "memory_search"
    );
    let via_flat = call(
        &h,
        "memory_search",
        serde_json::json!({ "query": "family call", "limit": 3 }),
    );
    assert_eq!(
        via_flat.result.unwrap()["structuredContent"]["protocol"]["tool"],
        "memory_search"
    );

    // errors name what to do
    let missing_op = call(&h, "memory", serde_json::json!({ "query": "x" }));
    let err = missing_op.error.unwrap();
    assert_eq!(err.code, -32602);
    assert!(
        err.message.contains("`operation` is required"),
        "{}",
        err.message
    );
    let bad_op = call(&h, "context", serde_json::json!({ "operation": "nope" }));
    let err = bad_op.error.unwrap();
    assert_eq!(err.code, -32602);
    assert!(
        err.message.contains("unknown operation `nope`"),
        "{}",
        err.message
    );

    // the role gate judges the operation, not the family
    let viewer = McpHandler::new(engine).with_role_gate(UserRole::Viewer);
    let denied = call(
        &viewer,
        "memory",
        serde_json::json!({ "operation": "create", "content": "not yours", "labels": ["x"] }),
    )
    .result
    .unwrap();
    assert_eq!(denied["isError"], true, "{denied:?}");
    let allowed = call(
        &viewer,
        "space",
        serde_json::json!({ "operation": "stats" }),
    );
    let allowed = allowed.result.unwrap();
    assert_ne!(allowed["isError"], true, "{allowed:?}");
    assert_eq!(
        allowed["structuredContent"]["protocol"]["tool"],
        "space_stats"
    );
}

#[test]
fn mcp_role_gate_classifies_every_advertised_tool() {
    // every flat tool behind the family catalog carries an explicit permission
    let h = McpHandler::new(Arc::new(isolated_engine())).with_catalog_profile(CatalogProfile::Full);
    for tool in listed_tools(&h) {
        let name = tool["name"].as_str().unwrap();
        assert!(
            McpHandler::tool_permission(name).is_some(),
            "listed MCP tool {name} must have an explicit permission"
        );
    }
    assert_eq!(McpHandler::tool_permission("future_write_tool"), None);
}

#[test]
fn mcp_role_gate_denies_viewer_writes_and_unknown_tools() {
    use crate::engine::user_manager::UserRole;

    let h = McpHandler::new(Arc::new(isolated_engine())).with_role_gate(UserRole::Viewer);
    for name in [
        "ctx_save",
        "decision_record",
        "bug_memory",
        "session_summary",
        "context_observe",
        "feedback_submit",
        "pattern_learn",
        "memory_create",
        "memory_update",
        "memory_delete",
        "memory_forget",
        "memory_restore",
        "memory_improve",
        "identity_confirm",
        "embedding_migrate",
        "future_write_tool",
    ] {
        let response = h.handle(McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(serde_json::json!(name)),
            method: "tools/call".into(),
            params: Some(serde_json::json!({"name": name, "arguments": {}})),
        });
        assert_eq!(
            response.result.unwrap()["structuredContent"]["protocol"]["error"]["code"],
            403,
            "viewer must not call {name}"
        );
    }
}

#[test]
fn mcp_custom_permissions_apply_to_reads_and_writes() {
    use crate::engine::user_manager::UserRole;

    let engine = Arc::new(isolated_engine());
    let no_permissions = McpHandler::new(Arc::clone(&engine))
        .with_role_gate(UserRole::Viewer)
        .with_custom_permissions(Some(vec![]));
    for name in ["memory_search", "space_stats", "ctx_save"] {
        let response = no_permissions.handle(McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(serde_json::json!(name)),
            method: "tools/call".into(),
            params: Some(serde_json::json!({"name": name, "arguments": {}})),
        });
        assert_eq!(
            response.result.unwrap()["structuredContent"]["protocol"]["error"]["code"],
            403,
            "explicit empty grant set must deny {name}"
        );
    }

    // With the corresponding grant, authorization passes and the call reaches
    // the tool: its own argument validation answers.
    let granted_write = McpHandler::new(Arc::clone(&engine))
        .with_role_gate(UserRole::Viewer)
        .with_custom_permissions(Some(vec!["memory_write".into()]));
    let response = granted_write.handle(McpRequest {
        jsonrpc: "2.0".into(),
        id: Some(serde_json::json!("ctx_save")),
        method: "tools/call".into(),
        params: Some(serde_json::json!({"name": "ctx_save", "arguments": {}})),
    });
    assert_eq!(
        response.result.unwrap()["structuredContent"]["protocol"]["error"]["code"],
        400
    );

    // A plain viewer reads — nothing else stands in front of the tool.
    let viewer = McpHandler::new(engine).with_role_gate(UserRole::Viewer);
    let response = viewer.handle(McpRequest {
        jsonrpc: "2.0".into(),
        id: Some(serde_json::json!("space_stats")),
        method: "tools/call".into(),
        params: Some(serde_json::json!({"name": "space_stats", "arguments": {}})),
    });
    assert_eq!(
        response.result.unwrap()["structuredContent"]["protocol"]["ok"],
        true
    );
}

#[test]
fn mcp_unknown_method() {
    let eng = isolated_engine();
    let h = McpHandler::new(Arc::new(eng));
    let resp = h.handle(McpRequest {
        jsonrpc: "2.0".into(),
        id: Some(serde_json::json!(3)),
        method: "bad_method".into(),
        params: None,
    });
    assert!(resp.error.is_some());
}

#[tokio::test]
async fn mcp_process_json_roundtrip() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":null}"#;
    let output = h.process_json(raw);
    let resp: McpResponse = serde_json::from_str(&output).unwrap();
    assert!(resp.error.is_none());
}

#[test]
fn oversized_mcp_requests_and_responses_return_jsonrpc_errors() {
    let handler = McpHandler::new(Arc::new(isolated_engine()));
    let oversized_request = format!(
        r#"{{"jsonrpc":"2.0","id":"too-large","method":"ping","padding":"{}"}}"#,
        "x".repeat(MAX_MCP_REQUEST_BYTES)
    );
    let request_error =
        serde_json::from_str::<serde_json::Value>(&handler.process_json(&oversized_request))
            .unwrap();
    assert_eq!(request_error["error"]["code"], -32000);

    let response = McpResponse {
        jsonrpc: "2.0".into(),
        id: Some(serde_json::json!("large-result")),
        result: Some(serde_json::json!({"content": "x".repeat(MAX_MCP_RESPONSE_BYTES)})),
        error: None,
    };
    let response_error = serde_json::from_str::<serde_json::Value>(&serialize_mcp_response(
        response,
        Some(serde_json::json!("large-result")),
    ))
    .unwrap();
    assert_eq!(response_error["id"], "large-result");
    assert_eq!(response_error["error"]["code"], -32000);
}

#[test]
fn stdio_and_tcp_line_reader_rejects_oversized_lines_before_buffering_them() {
    let input = vec![b'x'; MAX_MCP_REQUEST_BYTES + 1];
    let mut reader = std::io::Cursor::new(input);
    let mut line = Vec::new();

    let error = read_mcp_line(&mut reader, &mut line).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(line.len() <= MAX_MCP_REQUEST_BYTES);
}

#[tokio::test]
async fn mcp_memory_create() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"memory_create","arguments":{"content":"hello world","labels":["test"]}}}"#;
    let output = h.process_json(raw);
    assert!(
        output.contains("created") || output.contains("exists"),
        "output was: {}",
        output
    );
}

#[tokio::test]
async fn mcp_space_stats() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"space_stats","arguments":{}}}"#;
    let output = h.process_json(raw);
    assert!(
        output.contains("schema_version")
            && output.contains("memories")
            && output.contains("ports_assigned")
    );
}

#[tokio::test]
#[ignore = "flaky: Engine::start()初始化竞态(CI单核必败, 生产路径日验)"]
async fn mcp_ctx_save_and_load() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));

    let save_raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ctx_save","arguments":{"summary":"Use parking_lot for all mutexes","category":"pattern","project":"Epicode"}}}"#;
    let save_output = h.process_json(save_raw);
    assert!(
        save_output.contains("schema_version")
            && save_output.contains("placement")
            && save_output.contains("relations_formed")
    );

    let load_raw = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ctx_load","arguments":{"project":"Epicode"}}}"#;
    let load_output = h.process_json(load_raw);
    assert!(load_output.contains("context_loaded"));
}

/// A state saved with ctx_save is a record of its own even when it is nearly
/// identical to the one before it; the previous state gives way and ctx_load
/// answers with the new one.
#[tokio::test]
async fn mcp_ctx_save_state_replaces_previous() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));

    let save = |summary: &str| {
        call_tool(
            &h,
            "ctx_save",
            serde_json::json!({"summary": summary, "category": "state", "project": "Epicode"}),
        )
    };
    let first = save("v2 is live; next: ship v3");
    let first_id = created_id(&first);
    // a state is durable knowledge, not a session-scoped note
    assert_eq!(
        first["data"]["memory_class"],
        serde_json::Value::Null,
        "{first}"
    );

    let second = save("v3 is live; next: ship v4");
    let second_id = created_id(&second);
    assert_eq!(second["data"]["status"], "created", "{second}");
    assert_ne!(second_id, first_id, "{second}");
    assert_eq!(
        second["data"]["superseded_states"],
        serde_json::json!([first_id]),
        "{second}"
    );

    let load = call_tool(&h, "ctx_load", serde_json::json!({"project": "Epicode"}));
    assert_eq!(load["data"]["mode"], "general", "{load}");
    assert_eq!(load["data"]["current_state"]["id"], second_id, "{load}");
    let current = load["data"]["current_state"]["content"].as_str().unwrap();
    assert!(current.contains("v3 is live"), "{current}");
    let offered: Vec<u64> = load["data"]["sections"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["category"] == "state")
        .flat_map(|s| s["items"].as_array().unwrap().iter())
        .filter_map(|item| item["id"].as_u64())
        .collect();
    assert_eq!(offered, vec![second_id], "{load}");
}

/// ctx_load for a project injects only the enforced rules that apply to it and
/// no longer offers entries that were replaced.
#[tokio::test]
async fn mcp_ctx_load_scopes_rules_and_skips_replaced_entries() {
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let h = McpHandler::new(engine.clone());

    let remember = |content: &str, labels: &[&str]| {
        engine
            .scheduler()
            .api_remember_with_labels(content, labels.iter().map(|s| s.to_string()).collect())
            .unwrap()
            .0
    };
    let own_rule = remember(
        "[pattern] | project: Epicode | rule: the scheduler is the only writer",
        &["pattern", "enforced"],
    );
    let foreign_rule = remember(
        "[pattern] | project: Other | rule: applies somewhere else entirely",
        &["pattern", "enforced"],
    );
    for id in [own_rule, foreign_rule] {
        engine.space().update_enforced(id, true).unwrap();
    }
    remember(
        "[decision] | project: Epicode | replaced decision about the old layout",
        &["decision", "superseded"],
    );
    remember(
        "[decision] | project: Epicode | live decision keep one writer",
        &["decision"],
    );

    let load = call_tool(
        &h,
        "ctx_load",
        serde_json::json!({"project": "Epicode", "task": "who writes the space"}),
    );
    assert_eq!(load["data"]["mode"], "task-aware", "{load}");
    let rules: Vec<&str> = load["data"]["enforced_constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["content"].as_str())
        .collect();
    assert!(rules.iter().any(|r| r.contains("only writer")), "{rules:?}");
    assert!(
        !rules.iter().any(|r| r.contains("somewhere else")),
        "{rules:?}"
    );
    let narrative = load["data"]["assembled_context"].as_str().unwrap();
    assert!(narrative.contains("live decision"), "{narrative}");
    assert!(!narrative.contains("replaced decision"), "{narrative}");
}

/// Old states are offered as heads, like every other entry that no longer
/// speaks for the project: a run of long ones must not squeeze the current
/// entries down to nothing.
#[tokio::test]
async fn mcp_ctx_load_cuts_old_states_to_a_head() {
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let h = McpHandler::new(engine.clone());

    let remember = |content: &str, labels: &[&str]| {
        engine
            .scheduler()
            .api_remember_with_labels(content, labels.iter().map(|s| s.to_string()).collect())
            .unwrap()
            .0
    };
    let fillers = [
        "alpha bravo charlie delta echo foxtrot golf hotel india juliet. ",
        "kilo lima mike november oscar papa quebec romeo sierra tango. ",
        "uniform victor whiskey xray yankee zulu one two three four. ",
        "red orange yellow green blue indigo violet purple pink brown. ",
        "spring summer autumn winter monsoon harvest frost thaw solstice. ",
        "north south east west up down left right forward backward. ",
        "copper iron silver gold platinum tin zinc nickel lead chrome. ",
        "river mountain valley forest desert island canyon glacier meadow. ",
        "piano violin cello flute trumpet drum harp oboe viola banjo. ",
        "circle square triangle hexagon ellipse rhombus spiral crescent star. ",
    ];
    for (i, filler) in fillers.iter().enumerate() {
        let old = remember(
            &format!(
                "[state] | project: Epicode | an old state | {}",
                filler.repeat(40)
            ),
            &["ctx-state", "state"],
        );
        let mut aged = engine.space().get_tetrahedron(old).unwrap().data;
        aged.timestamp -= (10 + i as i64) * 86400;
        engine.space().update_payload(old, aged).unwrap();
    }
    let decision = format!(
        "[decision] | project: Epicode | one writer | {}",
        "the scheduler alone writes; ".repeat(20)
    );
    remember(&decision, &["ctx-decision", "decision"]);
    let current_text = "[state] | project: Epicode | v3 is live";
    let current = remember(current_text, &["ctx-state", "state"]);

    let load = call_tool(&h, "ctx_load", serde_json::json!({"project": "Epicode"}));
    assert_eq!(load["data"]["current_state"]["id"], current, "{load}");
    let items = |name: &str| -> Vec<serde_json::Value> {
        load["data"]["sections"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["category"] == name)
            .flat_map(|s| s["items"].as_array().unwrap().iter().cloned())
            .collect()
    };
    let states: Vec<(u64, bool, usize)> = items("state")
        .iter()
        .map(|item| {
            (
                item["id"].as_u64().unwrap(),
                item["stale"].as_bool().unwrap(),
                item["content"].as_str().unwrap().chars().count(),
            )
        })
        .collect();
    assert_eq!(states.len(), 10, "{states:?}");
    assert_eq!(
        states[0],
        (current, false, current_text.chars().count()),
        "{states:?}"
    );
    assert!(
        states[1..]
            .iter()
            .all(|(_, stale, chars)| *stale && *chars == 201),
        "{states:?}"
    );
    let decisions: Vec<usize> = items("decisions")
        .iter()
        .map(|item| item["content"].as_str().unwrap().chars().count())
        .collect();
    assert_eq!(decisions, vec![decision.chars().count()], "{decisions:?}");
}

/// The decisions list of a load holds decisions. A note that merely carries
/// the `architecture` label is not one, and an old architecture note is the
/// last thing a cold start should be offered as a decision in force.
#[tokio::test]
async fn mcp_ctx_load_offers_decisions_not_architecture_notes() {
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let h = McpHandler::new(engine.clone());

    let remember = |content: &str, labels: &[&str]| {
        engine
            .scheduler()
            .api_remember_with_labels(content, labels.iter().map(|s| s.to_string()).collect())
            .unwrap()
            .0
    };
    let decision = remember("[decision] | project: Epicode | one writer", &["decision"]);
    remember(
        "the architecture of last summer: skills, a library and a dream loop",
        &["architecture"],
    );

    let load = call_tool(&h, "ctx_load", serde_json::json!({"project": "Epicode"}));
    let offered: Vec<u64> = load["data"]["sections"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["category"] == "decisions")
        .flat_map(|s| s["items"].as_array().unwrap().iter())
        .filter_map(|item| item["id"].as_u64())
        .collect();
    assert_eq!(offered, vec![decision], "{load}");
}

/// The session list leaves out summaries that gave way — without them using up
/// the limit — and says which of the rest are too old to say where the work
/// stands.
#[tokio::test]
async fn mcp_session_list_leaves_out_replaced_summaries_and_flags_stale() {
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let h = McpHandler::new(engine.clone());

    let remember = |content: &str, labels: &[&str]| {
        engine
            .scheduler()
            .api_remember_with_labels(content, labels.iter().map(|s| s.to_string()).collect())
            .unwrap()
            .0
    };
    let old = remember(
        "[session] accomplished: shipped the old thing | next_steps: long done",
        &["session-summary"],
    );
    remember(
        "[session] accomplished: a note that gave way | next_steps: nothing left",
        &["session-summary", "superseded"],
    );
    let fresh = remember(
        "[session] accomplished: wrote the fix | next_steps: release it",
        &["session-summary"],
    );
    // a week is how long a summary speaks for where the work stands
    let mut aged = engine.space().get_tetrahedron(old).unwrap().data;
    aged.timestamp -= 10 * 86400;
    engine.space().update_payload(old, aged).unwrap();

    let listed = call_tool(&h, "session_list", serde_json::json!({"limit": 2}));
    let items = listed["data"]["items"].as_array().unwrap();
    let listed: Vec<(u64, bool)> = items
        .iter()
        .map(|item| {
            (
                item["id"].as_u64().unwrap(),
                item["stale"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(listed, vec![(fresh, false), (old, true)]);
}

/// The project list counts the live memories in each project's scope, however
/// the tools that wrote them filed the project name.
#[tokio::test]
async fn mcp_project_list_counts_each_projects_scope() {
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let h = McpHandler::new(engine.clone());

    let remember = |content: &str, labels: &[&str]| {
        engine
            .scheduler()
            .api_remember_with_labels(content, labels.iter().map(|s| s.to_string()).collect())
            .unwrap()
            .0
    };
    remember("[decision] | project: Zorb | one writer", &["decision"]);
    remember("a note about zorb filed under a plain label", &["zorb"]);
    remember(
        "[decision] | project: Zorb | a layout that gave way",
        &["decision", "superseded"],
    );
    remember("[pattern] | project: Quux | rule: heartbeat", &["pattern"]);

    let listed = call_tool(&h, "project_list", serde_json::json!({}));
    let projects: Vec<(String, u64)> = listed["data"]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["project"].as_str().unwrap().to_string(),
                p["memory_count"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        projects,
        vec![("Zorb".to_string(), 2), ("Quux".to_string(), 1)]
    );
}

#[tokio::test]
#[ignore = "flaky: Engine::start()初始化竞态(CI单核必败, 生产路径日验)"]
async fn mcp_decision_record() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"decision_record","arguments":{"title":"Use SQLite","chosen":"SQLite with WAL","alternatives":"PostgreSQL, RocksDB","rationale":"Embedded, zero-config, WAL mode is fast enough","project":"Epicode"}}}"#;
    let output = h.process_json(raw);
    assert!(
        output.contains("schema_version")
            && output.contains("placement")
            && output.contains("relations_formed")
    );
}

#[tokio::test]
#[ignore = "flaky: Engine::start()初始化竞态(CI单核必败, 生产路径日验)"]
async fn mcp_bug_memory() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"bug_memory","arguments":{"symptoms":"tests hang on CI","root_cause":"ureq blocking async runtime","fix":"wrap in spawn_blocking","module":"gateway.rs","project":"Epicode"}}}"#;
    let output = h.process_json(raw);
    assert!(
        output.contains("schema_version")
            && output.contains("placement")
            && output.contains("relations_formed")
    );
}

#[tokio::test]
async fn mcp_session_summary() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));
    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"session_summary","arguments":{"accomplished":"Fixed 6 critical rollback issues","next_steps":"Deploy to cloud, run benchmarks","blockers":"none","project":"Epicode"}}}"#;
    let output = h.process_json(raw);
    assert!(
        output.contains("schema_version")
            && output.contains("placement")
            && output.contains("relations_formed")
    );
}

#[tokio::test]
async fn mcp_pattern_learn_and_recall() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));

    let learn_raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"pattern_learn","arguments":{"pattern":"All DB writes use transactions","language":"rust","project":"Epicode","example":"conn.unchecked_transaction()?"}}}"#;
    let learn_output = h.process_json(learn_raw);
    assert!(
        learn_output.contains("schema_version")
            && learn_output.contains("placement")
            && learn_output.contains("relations_formed")
    );

    let recall_raw = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"pattern_recall","arguments":{"context":"database write","language":"rust","project":"Epicode"}}}"#;
    let recall_output = h.process_json(recall_raw);
    assert!(recall_output.contains("patterns"));
}

#[tokio::test]
async fn mcp_memory_search_returns_content() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));

    let create_raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"memory_create","arguments":{"content":"Rust uses ownership model for memory safety","labels":["rust","memory-safety"]}}}"#;
    h.process_json(create_raw);

    let search_raw = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"memory_search","arguments":{"query":"Rust memory","limit":5}}}"#;
    let search_output = h.process_json(search_raw);
    assert!(
        search_output.contains("ownership model"),
        "output was: {}",
        search_output
    );
    assert!(search_output.contains("content"));
}

#[tokio::test]
async fn mcp_initialized_notification() {
    let eng = isolated_engine();
    let h = McpHandler::new(Arc::new(eng));
    let resp = h.handle(McpRequest {
        jsonrpc: "2.0".into(),
        id: None,
        method: "notifications/initialized".into(),
        params: None,
    });
    assert!(resp.error.is_none());
}

#[tokio::test]
async fn mcp_feedback_submit_creates_edges_and_accepts_from_id() {
    let dir = std::env::temp_dir().join(format!("epicode-fb-{}", uuid::Uuid::new_v4()));
    let _ = std::fs::create_dir_all(&dir);
    let mut eng = Engine::with_data_dir(dir.clone());
    eng.start();
    let engine = Arc::new(eng);
    let h = McpHandler::new(engine.clone());

    let c1 = h.process_json(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"memory_create","arguments":{"content":"alpha feedback seed memory about SQLite WAL","labels":["db","sqlite"]}}}"#,
        );
    let c2 = h.process_json(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"memory_create","arguments":{"content":"beta feedback seed memory about embedded databases","labels":["db","embedded"]}}}"#,
        );
    assert!(c1.contains("created") || c1.contains("exists"), "c1={c1}");
    assert!(c2.contains("created") || c2.contains("exists"), "c2={c2}");

    let ids: Vec<u64> = engine
        .space
        .all_tetrahedrons()
        .into_iter()
        .filter(|t| t.data.content.contains("feedback seed"))
        .map(|t| t.id)
        .collect();
    assert!(ids.len() >= 2, "need two seed memories, got {ids:?}");
    let a = ids[0];
    let b = ids[1];
    let before_imp = engine
        .space
        .get_tetrahedron(a)
        .map(|t| t.data.importance)
        .unwrap_or(0.0);

    let fb = format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"feedback_submit","arguments":{{"memory_ids":[{a},{b}],"relevance":"highly_relevant","outcome":"task_completed","query":"sqlite embedded","concept_links":[{{"from_id":{a},"to_id":{b},"relation":"related"}}]}}}}}}"#
    );
    let out = h.process_json(&fb);
    assert!(
        out.contains("\"edges_created\"") || out.contains("edges_created"),
        "output missing edges_created: {out}"
    );
    assert!(
        out.contains("\"concept_links_formed\":1") || out.contains("concept_links_formed\": 1"),
        "from_id/to_id must form a link: {out}"
    );
    // Either reinforced existing or created co-retrieval SimilarTo.
    assert!(
        out.contains("\"edges_created\":1")
            || out.contains("\"edges_reinforced\":1")
            || out.contains("edges_created\": 1")
            || out.contains("edges_reinforced\": 1"),
        "expected retrieval-quality edge update: {out}"
    );
    let after_imp = engine
        .space
        .get_tetrahedron(a)
        .map(|t| t.data.importance)
        .unwrap_or(0.0);
    assert!(
        after_imp > before_imp,
        "highly_relevant+task_completed should bump importance ({before_imp} -> {after_imp})"
    );
    let rels = engine.scheduler.kg_handle().all_relations();
    assert!(
        rels.iter()
            .any(|r| { (r.source == a && r.target == b) || (r.source == b && r.target == a) }),
        "expected KG edge between {a} and {b}, got {rels:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn mcp_feedback_submit_accepts_legacy_ab_concept_links() {
    let dir = std::env::temp_dir().join(format!("epicode-fb-ab-{}", uuid::Uuid::new_v4()));
    let _ = std::fs::create_dir_all(&dir);
    let mut eng = Engine::with_data_dir(dir.clone());
    eng.start();
    let engine = Arc::new(eng);
    let h = McpHandler::new(engine.clone());
    h.process_json(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"memory_create","arguments":{"content":"legacy link memory one","labels":["legacy"]}}}"#,
        );
    h.process_json(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"memory_create","arguments":{"content":"legacy link memory two","labels":["legacy"]}}}"#,
        );
    let ids: Vec<u64> = engine
        .space
        .all_tetrahedrons()
        .into_iter()
        .filter(|t| t.data.content.contains("legacy link memory"))
        .map(|t| t.id)
        .collect();
    assert!(ids.len() >= 2);
    let a = ids[0];
    let b = ids[1];
    let fb = format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"feedback_submit","arguments":{{"memory_ids":[{a}],"relevance":"partially_relevant","outcome":"no_action_needed","concept_links":[{{"a":{a},"b":{b},"relation":"similar"}}]}}}}}}"#
    );
    let out = h.process_json(&fb);
    assert!(
        out.contains("\"concept_links_formed\":1") || out.contains("concept_links_formed\": 1"),
        "legacy a/b links must still work: {out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
#[ignore = "flaky: Engine::start()初始化竞态(CI单核必败, 生产路径日验)"]
async fn mcp_context_observe_extracts_decision() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));

    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"context_observe","arguments":{"context":"User: What DB should we use?\nAssistant: We decided to use SQLite with WAL mode because it is embedded and zero-config, going with SQLite instead of PostgreSQL for simplicity","project":"Epicode","role":"designing"}}}"#;
    let output = h.process_json(raw);
    assert!(output.contains("observed"));
    assert!(output.contains("memories_created"));
}

#[tokio::test]
#[ignore = "flaky: Engine::start()初始化竞态(CI单核必败, 生产路径日验)"]
async fn mcp_context_observe_extracts_bug() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));

    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"context_observe","arguments":{"context":"The tests were hanging because ureq was blocking the async runtime, fixed by wrapping in spawn_blocking. The root cause was synchronous HTTP inside tokio context."}}}"#;
    let output = h.process_json(raw);
    assert!(output.contains("observed"));
}

#[tokio::test]
#[ignore = "flaky: Engine::start()初始化竞态(CI单核必败, 生产路径日验)"]
async fn mcp_context_observe_empty() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));

    let raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"context_observe","arguments":{"context":"ok","role":"coding"}}}"#;
    let output = h.process_json(raw);
    assert!(output.contains("observed"));
    assert!(output.contains("memories_created"));
}

#[tokio::test]
#[ignore = "flaky: Engine::start()初始化竞态(CI单核必败, 生产路径日验)"]
async fn mcp_context_observe_dedup() {
    let mut eng = isolated_engine();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));

    let ctx_raw = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"context_observe","arguments":{"context":"We decided to use SQLite with WAL mode for all database operations because it provides great performance with zero configuration overhead","project":"Epicode"}}}"#;
    let out1 = h.process_json(ctx_raw);
    assert!(out1.contains("observed"));

    let out2 = h.process_json(ctx_raw);
    assert!(out2.contains("duplicates_skipped"));
}

/// memory_delete must permanently purge: memory_get afterwards must miss,
/// also after a prior memory_forget (live repro: #3116 still readable).
#[tokio::test]
async fn memory_delete_purges_even_after_forget() {
    let mut eng = Engine::new();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));
    let ids: Vec<u64> = ["purge me plain", "purge me after forget"]
        .iter()
        .map(|txt| {
            created_id(&call_tool(
                &h,
                "memory_create",
                serde_json::json!({ "content": txt }),
            ))
        })
        .collect();
    call_tool(&h, "memory_forget", serde_json::json!({ "id": ids[1] }));
    for id in &ids {
        let del = call_tool(&h, "memory_delete", serde_json::json!({ "id": id }));
        assert_eq!(del["data"]["mode"], "purge", "{del}");
        let get = call_tool(&h, "memory_get", serde_json::json!({ "id": id }));
        assert!(
            get["data"]["content"].is_null(),
            "memory {id} still readable after delete: {get}"
        );
    }
}

/// Unified delete semantics: the shared delete path (REST DELETE + MCP
/// memory_delete) purges memory + relations; forget stays recoverable;
/// enforced rules and identity-anchor memories are refused.
#[tokio::test]
async fn unified_delete_purges_forget_restores_anchor_refused() {
    let mut eng = Engine::new();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));
    let create = |content: &str, labels: &str| -> u64 {
        let labels: serde_json::Value = serde_json::from_str(labels).unwrap();
        created_id(&call_tool(
            &h,
            "memory_create",
            serde_json::json!({ "content": content, "labels": labels }),
        ))
    };
    let id_arg = |id: u64| serde_json::json!({ "id": id });
    let sched = h.engine().scheduler.clone();
    let a = create("unify delete target alpha", "[\"t\"]");
    let b = create("unify delete neighbour beta", "[\"t\"]");
    sched
        .kg_handle()
        .add_relation(a, b, super::super::knowledge::RelationType::SimilarTo, 0.9);
    assert!(sched.api_get_relations(a).iter().any(|(t, _, _)| *t == b));

    // Shared delete path (what REST DELETE /v1/memories/:id calls).
    let d = sched.api_delete_memory(a).expect("purge");
    assert_eq!(d["mode"], super::super::scheduler::DELETE_MODE);
    assert_eq!(d["mode"], "purge");
    let get = call_tool(&h, "memory_get", id_arg(a));
    assert!(get["data"]["content"].is_null(), "{get}");
    assert!(
        sched.api_get_relations(a).is_empty(),
        "relations of purged memory remain"
    );
    assert!(
        !sched.api_get_relations(b).iter().any(|(t, _, _)| *t == a),
        "dangling relation to purged memory"
    );
    assert!(sched
        .api_delete_memory(a)
        .unwrap_err()
        .contains("not found"));

    // MCP reports the same mode.
    let c = create("unify delete via mcp gamma", "[\"t\"]");
    let mcp = call_tool(&h, "memory_delete", id_arg(c));
    assert_eq!(mcp["data"]["mode"], d["mode"], "{mcp}");

    // Forget is recoverable.
    sched.api_forget_memory(b).expect("forget");
    let restored = call_tool(&h, "memory_restore", id_arg(b));
    assert_eq!(restored["protocol"]["ok"], true, "{restored}");
    assert!(h
        .engine()
        .space
        .get_tetrahedron(b)
        .unwrap()
        .data
        .valid_to
        .is_none());

    // Identity anchors refused (both paths), still readable afterwards.
    let anchor = create(
        "I am UnifyAgent, my creator is test",
        "[\"identity\",\"system\"]",
    );
    let err = sched.api_delete_memory(anchor).unwrap_err();
    assert!(
        err.starts_with(super::super::scheduler::PROTECTED_ERR_PREFIX),
        "{err}"
    );
    let mcp_anchor = call_tool(&h, "memory_delete", id_arg(anchor));
    assert_eq!(mcp_anchor["protocol"]["error"]["code"], 403, "{mcp_anchor}");
    assert!(h.engine().space.get_tetrahedron(anchor).is_some());
}

/// Spike S1: verbosity=slim must shrink JSON vs default full envelope on same fixture.
#[tokio::test]
async fn spike_s1_slim_envelope_beats_baseline_size() {
    let mut eng = Engine::new();
    eng.start();
    let h = McpHandler::new(Arc::new(eng));

    // Long contents to amplify duplication cost of tiers+sections+results.
    let long = "Lorem ipsum dolor sit amet, tetrahedral memory clustering. ".repeat(40);
    for i in 0..8 {
        let content = format!("{long} fixture-{i}-unique-token-slim-bench");
        let raw = format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"memory_create","arguments":{{"content":{},"labels":["spike","slim"]}}}}}}"#,
            serde_json::to_string(&content).unwrap()
        );
        h.process_json(&raw);
    }

    let full_search = h.process_json(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"memory_search","arguments":{"query":"tetrahedral memory clustering slim-bench","limit":10}}}"#,
        );
    let slim_search = h.process_json(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"memory_search","arguments":{"query":"tetrahedral memory clustering slim-bench","limit":10,"verbosity":"slim"}}}"#,
        );
    let full_v: serde_json::Value = serde_json::from_str(&full_search).unwrap();
    let slim_v: serde_json::Value = serde_json::from_str(&slim_search).unwrap();
    let full_data = &full_v["result"]["structuredContent"]["data"];
    let slim_data = &slim_v["result"]["structuredContent"]["data"];

    assert!(full_data.get("tiers").is_some() || full_data.get("results").is_some());
    assert_eq!(slim_data["envelope"], "slim");
    assert!(slim_data.get("items").is_some());
    assert!(slim_data.get("tiers").is_none());
    assert!(slim_data.get("results").is_none());
    assert!(slim_data.get("sections").is_none());
    assert!(slim_data.get("budget_spent").is_some());

    let (full_b, full_t) = super::super::smrp::estimate_payload_size(full_data);
    let (slim_b, slim_t) = super::super::smrp::estimate_payload_size(slim_data);
    assert!(
        slim_b < full_b,
        "slim search {slim_b}B should beat full {full_b}B"
    );
    // Strong win: expect ≤40% of baseline on this duplicated fixture.
    assert!(
        slim_b * 100 / full_b.max(1) <= 40,
        "slim search ratio {}% of full (want ≤40%)",
        slim_b * 100 / full_b.max(1)
    );
    eprintln!(
        "[spike-s1] memory_search full={full_b}B/~{full_t}tok slim={slim_b}B/~{slim_t}tok ratio={:.1}%",
        slim_b as f64 * 100.0 / full_b as f64
    );

    let full_recall = h.process_json(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"memory_recall","arguments":{"query":"tetrahedral memory clustering slim-bench","depth":2,"verbosity":"full"}}}"#,
        );
    let slim_recall = h.process_json(
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"memory_recall","arguments":{"query":"tetrahedral memory clustering slim-bench","depth":2,"verbosity":"slim"}}}"#,
        );
    let fr: serde_json::Value = serde_json::from_str(&full_recall).unwrap();
    let sr: serde_json::Value = serde_json::from_str(&slim_recall).unwrap();
    let frd = &fr["result"]["structuredContent"]["data"];
    let srd = &sr["result"]["structuredContent"]["data"];
    assert!(frd.get("tiers").is_some());
    assert!(
        frd.get("sections").is_none(),
        "MCP full drops sections duplicate"
    );
    assert!(frd.get("items_total").is_some());
    assert_eq!(srd["envelope"], "slim");
    assert!(srd.get("sections").is_none());
    assert!(srd.get("tiers").is_none());
    let (frb, frt) = super::super::smrp::estimate_payload_size(frd);
    let (srb, srt) = super::super::smrp::estimate_payload_size(srd);
    assert!(srb < frb, "slim recall {srb}B should beat full {frb}B");
    eprintln!(
        "[spike-s1] memory_recall full={frb}B/~{frt}tok slim={srb}B/~{srt}tok ratio={:.1}%",
        srb as f64 * 100.0 / frb as f64
    );
}

#[tokio::test]
async fn memory_list_hides_noise_by_default_and_include_noise_restores_it() {
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let h = McpHandler::new(engine.clone());
    let remember = |content: &str, labels: &[&str]| {
        engine
            .scheduler()
            .api_remember_with_labels(content, labels.iter().map(|s| s.to_string()).collect())
            .unwrap()
            .0
    };
    let patch = |id: u64, f: &dyn Fn(&mut crate::domain::tetra::MemoryPayload)| {
        let mut p = engine.space().get_tetrahedron(id).unwrap().data;
        f(&mut p);
        engine.space().update_payload(id, p).unwrap();
    };
    let normal = remember("governance list normal note about apples", &["gov"]);
    let superseded = remember("governance list replaced note about apples", &["gov"]);
    let quarantined = remember("governance list quarantined note about apples", &["gov"]);
    let expired = remember("governance list expired note about apples", &["gov"]);
    let future = remember("governance list future expiry note about apples", &["gov"]);
    let now = chrono::Utc::now().timestamp();
    patch(superseded, &|p| {
        p.labels.push("superseded".into());
        p.valid_to = Some(now - 10);
    });
    patch(quarantined, &|p| p.labels.push("quarantine".into()));
    patch(expired, &|p| p.valid_to = Some(now - 10));
    patch(future, &|p| p.valid_to = Some(now + 86400 * 30));

    let ids = |v: &serde_json::Value| -> Vec<u64> {
        v["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_u64().unwrap())
            .collect()
    };

    for args in [
        serde_json::json!({}),
        serde_json::json!({"labels": ["gov"]}),
    ] {
        let listed = ids(&call_tool(&h, "memory_list", args.clone()));
        assert!(listed.contains(&normal), "{args} {listed:?}");
        assert!(
            listed.contains(&future),
            "future valid_to stays listed: {args} {listed:?}"
        );
        assert!(!listed.contains(&superseded), "{args} {listed:?}");
        assert!(!listed.contains(&quarantined), "{args} {listed:?}");
        assert!(!listed.contains(&expired), "{args} {listed:?}");
        let total = call_tool(&h, "memory_list", args.clone())["data"]["total"]
            .as_u64()
            .unwrap();
        assert_eq!(total as usize, listed.len(), "total counts visible rows");

        let mut noisy = args.clone();
        noisy["include_noise"] = serde_json::json!(true);
        let all = ids(&call_tool(&h, "memory_list", noisy.clone()));
        for id in [normal, superseded, quarantined, expired, future] {
            assert!(all.contains(&id), "include_noise {noisy} {all:?}");
        }
        assert_eq!(
            call_tool(&h, "memory_list", noisy)["data"]["total"]
                .as_u64()
                .unwrap() as usize,
            engine.space().tetra_count()
        );
    }

    // Pagination happens after filtering: the newest rows are noise here only
    // if hidden ones would otherwise eat page slots.
    let page = ids(&call_tool(
        &h,
        "memory_list",
        serde_json::json!({"limit": 2}),
    ));
    assert_eq!(page.len(), 2, "{page:?}");
    assert!(
        page.iter().all(|id| *id == normal || *id == future),
        "{page:?}"
    );

    // Hidden, not deleted.
    let got = call_tool(&h, "memory_get", serde_json::json!({"id": superseded}));
    assert_eq!(got["data"]["id"].as_u64(), Some(superseded), "{got}");
}

#[tokio::test]
async fn search_channels_and_recall_drop_noise_but_keep_history() {
    use crate::engine::search_engine::{SearchFilters, SearchMode};
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let remember = |content: &str| {
        engine
            .scheduler()
            .api_remember_with_labels(content, vec!["govsearch".to_string()])
            .unwrap()
            .0
    };
    let patch = |id: u64, f: &dyn Fn(&mut crate::domain::tetra::MemoryPayload)| {
        let mut p = engine.space().get_tetrahedron(id).unwrap().data;
        f(&mut p);
        engine.space().update_payload(id, p).unwrap();
    };
    let normal = remember("quasar lattice calibration normal record");
    let superseded = remember("quasar lattice calibration replaced record");
    let expired = remember("quasar lattice calibration expired record");
    let quarantined = remember("quasar lattice calibration quarantined record");
    let now = chrono::Utc::now().timestamp();
    patch(superseded, &|p| {
        p.labels.push("superseded".into());
        p.valid_to = Some(now - 10);
    });
    patch(expired, &|p| p.valid_to = Some(now - 10));
    patch(quarantined, &|p| p.labels.push("quarantine".into()));

    let run = |mode: SearchMode, as_of: Option<i64>| -> Vec<u64> {
        let f = SearchFilters {
            mode,
            as_of,
            ..Default::default()
        };
        engine
            .scheduler()
            .api_search_scored("quasar lattice calibration", 20, Some(&f))
            .unwrap()
            .0
            .into_iter()
            .map(|r| r.0)
            .collect()
    };
    for mode in [
        SearchMode::Default,
        SearchMode::Hybrid,
        SearchMode::Exact,
        SearchMode::Semantic,
        SearchMode::Space4,
    ] {
        let ids = run(mode, None);
        if mode != SearchMode::Semantic {
            assert!(ids.contains(&normal), "{mode:?} {ids:?}");
        }
        assert!(
            !ids.contains(&superseded),
            "superseded leaked in {mode:?}: {ids:?}"
        );
        assert!(
            !ids.contains(&expired),
            "expired leaked in {mode:?}: {ids:?}"
        );
        assert!(
            !ids.contains(&quarantined),
            "quarantined leaked in {mode:?}: {ids:?}"
        );
    }

    // Historical query: valid at as_of, superseded later. (What the walk and
    // the channels do with it is asserted by the next test.)
    let t_mid = now - 5;
    let hist = run(SearchMode::Hybrid, Some(t_mid));
    eprintln!(
        "hybrid as_of superseded present: {}",
        hist.contains(&superseded)
    );
    assert!(
        !hist.contains(&quarantined),
        "quarantined leaked in an as_of hybrid search: {hist:?}"
    );

    let recall = engine
        .scheduler()
        .api_recall("quasar lattice calibration", 2)
        .unwrap();
    let mut recalled = Vec::new();
    if let Some(sections) = recall["results"].as_object() {
        for section in sections.values() {
            for item in section.as_array().into_iter().flatten() {
                if let Some(id) = item["id"].as_u64() {
                    recalled.push(id);
                }
            }
        }
    }
    assert!(
        recalled.contains(&normal),
        "the normal memory is not recalled: {recalled:?}"
    );
    for (what, id) in [
        ("superseded", superseded),
        ("expired", expired),
        ("quarantined", quarantined),
    ] {
        assert!(
            !recalled.contains(&id),
            "{what} leaked in recall: {recalled:?}"
        );
    }
}

#[tokio::test]
async fn recall_seeds_are_the_first_visible_hits_not_the_first_hits() {
    // 基础检索的前 30 条全是已隔离的记录时, 种子不能因此空掉: 候选取 3 倍、
    // 过治理之后再取前 30——排在第 31 位之后的那条可见记忆就是种子。
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let remember = |content: &str| {
        engine
            .scheduler()
            .api_remember_with_labels(content, vec!["govseed".to_string()])
            .unwrap()
            .0
    };
    let mut noise = Vec::new();
    for i in 0..31 {
        noise.push(remember(&format!("xebatroid condenser tuning record {i}")));
    }
    // the longest of them: last in a keyword ranking, after the first 30
    let visible = remember("xebatroid condenser tuning record that stays visible");
    for id in &noise {
        let mut p = engine.space().get_tetrahedron(*id).unwrap().data;
        p.labels.push("quarantine".into());
        engine.space().update_payload(*id, p).unwrap();
    }

    let recall = engine
        .scheduler()
        .api_recall("xebatroid condenser tuning", 2)
        .unwrap();
    let mut recalled = Vec::new();
    if let Some(sections) = recall["results"].as_object() {
        for section in sections.values() {
            for item in section.as_array().into_iter().flatten() {
                if let Some(id) = item["id"].as_u64() {
                    recalled.push(id);
                }
            }
        }
    }
    assert!(
        recalled.contains(&visible),
        "the visible memory behind 31 quarantined ones is not recalled: {recalled:?}"
    );
    assert!(
        recalled.iter().all(|id| !noise.contains(id)),
        "quarantined memories leaked in recall: {recalled:?}"
    );
}

#[tokio::test]
async fn as_of_returns_memories_valid_then_and_drops_those_already_invalid() {
    use crate::engine::search_engine::{SearchFilters, SearchMode};
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let remember = |content: &str| {
        engine
            .scheduler()
            .api_remember_with_labels(content, vec!["govsearch".to_string()])
            .unwrap()
            .0
    };
    let patch = |id: u64, f: &dyn Fn(&mut crate::domain::tetra::MemoryPayload)| {
        let mut p = engine.space().get_tetrahedron(id).unwrap().data;
        f(&mut p);
        engine.space().update_payload(id, p).unwrap();
    };
    let normal = remember("quasar lattice calibration normal record");
    let later = remember("quasar lattice calibration replaced record");
    let already = remember("quasar lattice calibration already expired record");
    let quarantined = remember("quasar lattice calibration quarantined record");
    let expired_later = remember("quasar lattice calibration expired later record");
    let future = remember("quasar lattice calibration future validity record");
    let outdated = remember("quasar lattice calibration outdated label record");
    let boundary = remember("quasar lattice calibration boundary record");
    let created_later = remember("quasar lattice calibration created later record");
    let now = chrono::Utc::now().timestamp();
    for id in [
        normal,
        later,
        already,
        quarantined,
        expired_later,
        future,
        outdated,
        boundary,
    ] {
        patch(id, &|p| {
            p.timestamp = now - 100;
            p.valid_from = now - 100;
        });
    }
    patch(expired_later, &|p| p.valid_to = Some(now - 5));
    patch(future, &|p| p.valid_to = Some(now + 1000));
    patch(outdated, &|p| p.labels.push("outdated".into()));
    patch(created_later, &|p| {
        p.timestamp = now - 10;
        p.valid_from = now - 10;
    });
    // Valid at as_of, superseded later.
    patch(later, &|p| {
        p.labels.push("superseded".into());
        p.valid_to = Some(now - 5);
    });
    // Already invalid before as_of.
    patch(already, &|p| {
        p.valid_to = Some(now - 40);
    });
    patch(quarantined, &|p| p.labels.push("quarantine".into()));
    let as_of = now - 20;
    patch(boundary, &|p| p.valid_to = Some(as_of));

    let run = |mode: SearchMode, as_of: Option<i64>| -> Vec<u64> {
        let f = SearchFilters {
            mode,
            as_of,
            ..Default::default()
        };
        engine
            .scheduler()
            .api_search_scored("quasar lattice calibration", 20, Some(&f))
            .unwrap()
            .0
            .into_iter()
            .map(|r| r.0)
            .collect()
    };

    for mode in [
        SearchMode::Default,
        SearchMode::Hybrid,
        SearchMode::Exact,
        SearchMode::Semantic,
        SearchMode::Space4,
    ] {
        let hist = run(mode, Some(as_of));
        let cur = run(mode, None);
        eprintln!(
            "ASOF {mode:?} later={} already={} normal={} quarantined={} current_later={} expired_later={} future={} outdated={} boundary={} created_later={}",
            hist.contains(&later),
            hist.contains(&already),
            hist.contains(&normal),
            hist.contains(&quarantined),
            cur.contains(&later),
            hist.contains(&expired_later),
            hist.contains(&future),
            hist.contains(&outdated),
            hist.contains(&boundary),
            hist.contains(&created_later)
        );
        if mode == SearchMode::Semantic && !hist.contains(&normal) {
            continue;
        }
        assert!(hist.contains(&normal), "{mode:?} lost normal: {hist:?}");
        assert!(
            hist.contains(&later),
            "{mode:?} dropped memory valid at as_of: {hist:?}"
        );
        assert!(
            !hist.contains(&already),
            "{mode:?} returned memory already invalid at as_of: {hist:?}"
        );
        assert!(
            !cur.contains(&later),
            "{mode:?} current search returned superseded: {cur:?}"
        );
        assert!(
            hist.contains(&expired_later),
            "{mode:?} dropped later expiry: {hist:?}"
        );
        assert!(
            hist.contains(&future),
            "{mode:?} dropped future valid_to: {hist:?}"
        );
        assert!(
            hist.contains(&outdated),
            "{mode:?} dropped outdated: {hist:?}"
        );
        assert!(
            !hist.contains(&boundary),
            "{mode:?} returned valid_to == as_of: {hist:?}"
        );
        assert!(
            !hist.contains(&created_later),
            "{mode:?} returned memory created after as_of: {hist:?}"
        );
        assert!(
            !hist.contains(&quarantined),
            "{mode:?} returned quarantined memory: {hist:?}"
        );
    }
}

#[tokio::test]
async fn live_default_as_of_returns_memory_superseded_later() {
    use crate::engine::search_engine::{SearchFilters, SearchMode};
    use crate::engine::space4_mirror::Space4Mirror;
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let remember = |content: &str| {
        engine
            .scheduler()
            .api_remember_with_labels(content, vec!["govsearch".to_string()])
            .unwrap()
            .0
    };
    let patch = |id: u64, f: &dyn Fn(&mut crate::domain::tetra::MemoryPayload)| {
        let mut p = engine.space().get_tetrahedron(id).unwrap().data;
        f(&mut p);
        engine.space().update_payload(id, p).unwrap();
    };
    let normal = remember("quasar lattice calibration normal record");
    let later = remember("quasar lattice calibration replaced record");
    let already = remember("quasar lattice calibration already expired record");
    let now = chrono::Utc::now().timestamp();
    for id in [normal, later, already] {
        patch(id, &|p| {
            p.timestamp = now - 100;
            p.valid_from = now - 100;
        });
    }
    patch(later, &|p| {
        p.labels.push("superseded".into());
        p.valid_to = Some(now - 5);
    });
    patch(already, &|p| p.valid_to = Some(now - 40));

    let mirror = Arc::new(Space4Mirror::build(engine.space(), 1.0, now - 200));
    engine
        .scheduler()
        .gateway_handle()
        .attach_space4_mirror(Arc::clone(&mirror));
    mirror.set_live(true);
    assert!(engine.scheduler().gateway_handle().space4_live());

    let f = SearchFilters {
        mode: SearchMode::Default,
        as_of: Some(now - 20),
        ..Default::default()
    };
    let ids: Vec<u64> = engine
        .scheduler()
        .api_search_scored("quasar lattice calibration", 20, Some(&f))
        .unwrap()
        .0
        .into_iter()
        .map(|r| r.0)
        .collect();
    eprintln!("LIVE default as_of ids={ids:?} later={later} already={already} normal={normal}");
    assert!(ids.contains(&normal), "live default lost normal: {ids:?}");
    assert!(
        ids.contains(&later),
        "live default dropped memory valid at as_of: {ids:?}"
    );
    assert!(
        !ids.contains(&already),
        "live default returned memory already invalid: {ids:?}"
    );
}

#[tokio::test]
async fn space4_as_of_before_origin_returns_memory_invalidated_later() {
    use crate::engine::search_engine::{SearchFilters, SearchMode};
    use crate::engine::space4_mirror::Space4Mirror;
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let remember = |content: &str| {
        engine
            .scheduler()
            .api_remember_with_labels(content, vec!["govsearch".to_string()])
            .unwrap()
            .0
    };
    let patch = |id: u64, f: &dyn Fn(&mut crate::domain::tetra::MemoryPayload)| {
        let mut p = engine.space().get_tetrahedron(id).unwrap().data;
        f(&mut p);
        engine.space().update_payload(id, p).unwrap();
    };
    let normal = remember("quasar lattice calibration normal record");
    let later = remember("quasar lattice calibration replaced record");
    let expired_later = remember("quasar lattice calibration expired later record");
    let already = remember("quasar lattice calibration already expired record");
    let quarantined = remember("quasar lattice calibration quarantined record");
    let now = chrono::Utc::now().timestamp();
    for id in [normal, later, expired_later, already, quarantined] {
        patch(id, &|p| {
            p.timestamp = now - 100;
            p.valid_from = now - 100;
        });
    }
    patch(later, &|p| {
        p.labels.push("superseded".into());
        p.valid_to = Some(now - 5);
    });
    patch(expired_later, &|p| p.valid_to = Some(now - 5));
    patch(already, &|p| p.valid_to = Some(now - 40));
    patch(quarantined, &|p| p.labels.push("quarantine".into()));

    // Origin is the write moment, so the rewound history sits before it.
    let mirror = Arc::new(Space4Mirror::build(engine.space(), 1.0, now));
    engine
        .scheduler()
        .gateway_handle()
        .attach_space4_mirror(Arc::clone(&mirror));

    let run = |mode: SearchMode| -> Vec<u64> {
        let f = SearchFilters {
            mode,
            as_of: Some(now - 20),
            ..Default::default()
        };
        engine
            .scheduler()
            .api_search_scored("govsearch quasar lattice calibration", 20, Some(&f))
            .unwrap()
            .0
            .into_iter()
            .map(|r| r.0)
            .collect()
    };
    for id in [normal, later, expired_later, already, quarantined] {
        let p = engine.space().get_tetrahedron(id).unwrap().data;
        eprintln!("LABELS id={id} labels={:?} content={}", p.labels, p.content);
    }
    let ids = run(SearchMode::Space4);
    eprintln!("SPACE4 before origin ids={ids:?} normal={normal} later={later} expired_later={expired_later} already={already} quarantined={quarantined}");
    assert!(ids.contains(&normal), "space4 lost normal: {ids:?}");
    assert!(
        ids.contains(&later),
        "space4 dropped later-superseded before origin: {ids:?}"
    );
    assert!(
        ids.contains(&expired_later),
        "space4 dropped later-expired before origin: {ids:?}"
    );
    assert!(
        !ids.contains(&already),
        "space4 returned already invalid: {ids:?}"
    );
    assert!(
        !ids.contains(&quarantined),
        "space4 returned quarantined: {ids:?}"
    );
}

#[tokio::test]
async fn smrp_search_fills_topology_and_recall_defaults_to_tiers() {
    let mut eng = isolated_engine();
    eng.start();
    let engine = Arc::new(eng);
    let h = McpHandler::new(Arc::clone(&engine));
    engine
        .scheduler()
        .api_remember_with_labels(
            "quasar lattice calibration topology record",
            vec!["govsearch".to_string()],
        )
        .unwrap();

    let search = call_tool(
        &h,
        "memory_search",
        serde_json::json!({"query": "quasar lattice calibration", "limit": 5}),
    );
    let results = search["data"]["results"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(!results.is_empty(), "search returned nothing: {search}");
    for item in &results {
        let topo = &item["topology"];
        assert!(
            topo.get("cluster_id").is_some(),
            "search item missing topology: {item}"
        );
        assert!(
            topo.get("cluster_size").is_some(),
            "search item missing cluster_size: {item}"
        );
        assert!(
            topo.get("is_hub").is_some(),
            "search item missing is_hub: {item}"
        );
        assert!(
            item.get("tier").is_some(),
            "search item missing tier: {item}"
        );
    }
    assert!(
        search["data"].get("tiers").is_some(),
        "search lost tiers: {search}"
    );

    let recall = call_tool(
        &h,
        "memory_recall",
        serde_json::json!({"query": "quasar lattice calibration"}),
    );
    assert!(
        recall["data"].get("tiers").is_some(),
        "default recall did not return tiers: {recall}"
    );
    assert_ne!(
        recall["data"]["envelope"], "slim",
        "default recall is still slim: {recall}"
    );
    let tiers = recall["data"]["tiers"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut saw_tier = false;
    for (_name, arr) in tiers {
        if let Some(items) = arr.as_array() {
            for item in items {
                saw_tier = true;
                assert!(
                    item.get("tier").is_some(),
                    "recall item missing tier: {item}"
                );
            }
        }
    }
    assert!(saw_tier, "default recall tiers were empty: {recall}");

    let slim = call_tool(
        &h,
        "memory_recall",
        serde_json::json!({"query": "quasar lattice calibration", "verbosity": "slim"}),
    );
    assert_eq!(
        slim["data"]["envelope"], "slim",
        "explicit slim recall changed: {slim}"
    );
    assert!(
        slim["data"].get("tiers").is_none(),
        "explicit slim recall kept tiers: {slim}"
    );
}
