use super::*;

impl McpHandler {
    /// 设置配额上下文(cloud.rs 的 mcp_endpoint / TCP 认证后调用)。
    /// Every callable tool needs an explicit permission. An unknown tool stays
    /// unmapped and is rejected for subaccounts before it reaches the dispatcher.
    pub(in crate::engine::mcp) fn tool_permission(
        name: &str,
    ) -> Option<crate::engine::user_manager::Permission> {
        use crate::engine::user_manager::Permission as P;
        match name {
            // Read access includes contextual and diagnostic views.
            "memory_search"
            | "memory_recall"
            | "memory_get"
            | "memory_list"
            | "ctx_load"
            | "pattern_recall"
            | "space_stats"
            | "knowledge_relations"
            | "concepts"
            | "enforced_rules"
            | "project_list"
            | "embedding_diagnostic"
            | "kg_quality"
            | "memory_export"
            | "session_list" => Some(P::MemoryRead),
            // These tools change memories or persistent account state.
            "memory_create" | "memory_update" | "ctx_save" | "pattern_learn"
            | "decision_record" | "bug_memory" | "session_summary" | "context_observe"
            | "feedback_submit" | "memory_improve" | "identity_confirm" => Some(P::MemoryWrite),
            // Deletion, quarantine and restoration change protected memory state;
            // the embedding migration rewrites every stored vector.
            "memory_delete" | "memory_forget" | "memory_restore" | "embedding_migrate" => {
                Some(P::MemoryDelete)
            }
            _ => None,
        }
    }

    /// MCP ToolAnnotations (spec): hints so clients can auto-approve safe reads
    /// and warn on destructive calls. Pure metadata — no runtime behavior change.
    pub(in crate::engine::mcp) fn tool_annotations(name: &str) -> serde_json::Value {
        let (read_only, destructive, idempotent, open_world) =
            Self::tool_annotation_class(name).unwrap_or((false, false, false, false));
        serde_json::json!({
            "readOnlyHint": read_only,
            "destructiveHint": destructive,
            "idempotentHint": idempotent,
            "openWorldHint": open_world,
        })
    }

    /// Explicit (readOnly, destructive, idempotent, openWorld) class per tool.
    /// `None` = unclassified; the catalog consistency test rejects that.
    pub(in crate::engine::mcp) fn tool_annotation_class(
        name: &str,
    ) -> Option<(bool, bool, bool, bool)> {
        let class = match name {
            // Pure reads
            "memory_search"
            | "memory_recall"
            | "memory_get"
            | "memory_list"
            | "memory_export"
            | "space_stats"
            | "concepts"
            | "knowledge_relations"
            | "pattern_recall"
            | "enforced_rules"
            | "project_list"
            | "embedding_diagnostic"
            | "kg_quality"
            | "session_list"
            | "ctx_load" => (true, false, true, false),
            // Destructive / hard-to-reverse
            "memory_delete" | "memory_forget" | "embedding_migrate" => (false, true, false, false),
            // Re-runnable writes (idempotent-ish)
            "memory_update" | "identity_confirm" | "feedback_submit" => (false, false, true, false),
            // Other writes / side-effects
            "memory_create" | "memory_restore" | "memory_improve" | "ctx_save"
            | "pattern_learn" | "decision_record" | "bug_memory" | "session_summary"
            | "context_observe" => (false, false, false, false),
            _ => return None,
        };
        Some(class)
    }
}
