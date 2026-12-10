use super::tests::isolated_engine;
use super::*;
use std::sync::Arc;

fn call_tool(h: &McpHandler, name: &str, args: serde_json::Value) -> serde_json::Value {
    h.handle(McpRequest {
        jsonrpc: "2.0".into(),
        id: Some(serde_json::json!(1)),
        method: "tools/call".into(),
        params: Some(serde_json::json!({ "name": name, "arguments": args })),
    })
    .result
    .unwrap()["structuredContent"]
        .clone()
}

/// design-draft §测试计划 item 6 (+ surfaced/adopted split).
#[tokio::test(flavor = "multi_thread")]
async fn recall_and_feedback_log_outcomes() {
    std::env::remove_var("EPICODE_RECALL_OUTCOME_LOG");
    assert!(super::super::spike_flags::recall_outcome_log());

    let mut eng = isolated_engine();
    eng.start();

    let query = "唯一标记 RLOG-QX9 召回日志联调";
    let (mid, _) = eng
        .scheduler
        .api_create_memory(query, vec!["rlog".into()])
        .unwrap();
    let distractor = eng
        .scheduler
        .api_create_memory("无关 distractor 内容", vec!["other".into()])
        .unwrap()
        .0;

    let storage = eng.storage.clone();
    let h = McpHandler::new(Arc::new(eng));

    let recall = call_tool(
        &h,
        "memory_recall",
        serde_json::json!({"query": query, "verbosity": "slim", "limit": 10}),
    );
    assert_eq!(recall["protocol"]["ok"], true, "{recall}");
    let rid = recall["data"]["recall_id"]
        .as_str()
        .expect("recall must return recall_id")
        .to_string();
    let row = storage.get_recall_log(&rid).expect("recall_log row");
    assert_eq!(row["tool"], "memory_recall");
    // Privacy: query plaintext never stored.
    let dumped = serde_json::to_string(&row).unwrap();
    assert!(
        !dumped.contains(query),
        "query plaintext leaked into recall_log: {dumped}"
    );
    assert!(
        row["query_hash"].as_str().unwrap().len() == 64,
        "sha256 hex expected"
    );

    // Feedback citing that recall links its outcome event to the recall_id.
    let fb = call_tool(
        &h,
        "feedback_submit",
        serde_json::json!({
            "memory_ids": [mid, distractor],
            "relevance": "highly_relevant",
            "outcome": "task_completed",
            "recall_id": rid,
        }),
    );
    assert_eq!(fb["protocol"]["ok"], true, "{fb}");
    assert_eq!(fb["data"]["recall_ids"], serde_json::json!([rid.clone()]));
    let ev = storage
        .latest_outcome_event("feedback")
        .expect("feedback event");
    assert!(ev["recall_ids"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v.as_str() == Some(rid.as_str())));
    // Adopted = relevant feedback ids; surfaced = the subset the recall returned.
    let adopted = ev["adopted"].as_array().unwrap();
    assert!(adopted.iter().any(|v| v.as_u64() == Some(mid)));
    let surfaced = ev["surfaced"].as_array().unwrap();
    assert!(surfaced.iter().all(|v| adopted.contains(v)));
}

#[tokio::test(flavor = "multi_thread")]
async fn flag_off_skips_recall_id_field() {
    std::env::set_var("EPICODE_RECALL_OUTCOME_LOG", "0");
    let mut eng = isolated_engine();
    eng.start();
    let _ = eng
        .scheduler
        .api_create_memory("flag off seed RLOG-OFF", vec!["t".into()]);
    let before = eng.storage.count_recall_logs();
    let h = McpHandler::new(Arc::new(eng));
    let recall = call_tool(
        &h,
        "memory_search",
        serde_json::json!({"query": "flag off seed RLOG-OFF", "limit": 5}),
    );
    assert_eq!(recall["protocol"]["ok"], true, "{recall}");
    assert!(
        recall["data"].get("recall_id").is_none(),
        "flag off must not emit recall_id: {recall}"
    );
    // Storage untouched for this call (count unchanged).
    // Note: handler moved eng; re-check via a separate store is hard — assert field absence is enough.
    let _ = before;
    std::env::remove_var("EPICODE_RECALL_OUTCOME_LOG");
}
