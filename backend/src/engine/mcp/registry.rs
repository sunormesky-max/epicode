//! One row per callable tool — the single source for `tools/list`, the family
//! catalog, dispatch, the subaccount role gate and the MCP annotations. A new
//! tool is one row here plus its handler; nothing else to register.
use super::McpHandler;
use crate::engine::user_manager::Permission;

/// How a tool treats memory state — the MCP tool annotations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolClass {
    /// A pure read: no side effects, the same answer on repeat.
    ReadOnly,
    /// Deletes or rewrites protected memory state.
    Destructive,
    /// A write that can be repeated safely.
    RepeatableWrite,
    /// Any other write or side effect.
    Write,
}

impl ToolClass {
    /// (readOnlyHint, destructiveHint, idempotentHint, openWorldHint)
    pub fn hints(self) -> (bool, bool, bool, bool) {
        match self {
            Self::ReadOnly => (true, false, true, false),
            Self::Destructive => (false, true, false, false),
            Self::RepeatableWrite => (false, false, true, false),
            Self::Write => (false, false, false, false),
        }
    }
}

type Schema = fn() -> serde_json::Value;
type Call = fn(&McpHandler, &serde_json::Value) -> serde_json::Value;

/// Every callable tool. Row order is the `operation` order inside its family,
/// and families appear in [`FAMILIES`] order.
pub struct Tool {
    pub name: &'static str,
    /// The [`Family`] this tool is an operation of.
    pub family: &'static str,
    /// The operation name inside the family (its `operation` argument).
    pub op: &'static str,
    pub description: &'static str,
    /// What a subaccount needs to call it.
    pub permission: Permission,
    pub class: ToolClass,
    input_schema: Schema,
    call: Call,
}

impl Tool {
    pub fn input_schema(&self) -> serde_json::Value {
        (self.input_schema)()
    }

    /// The MCP tool annotations of this tool.
    pub fn annotations(&self) -> serde_json::Value {
        let (read_only, destructive, idempotent, open_world) = self.class.hints();
        serde_json::json!({
            "readOnlyHint": read_only,
            "destructiveHint": destructive,
            "idempotentHint": idempotent,
            "openWorldHint": open_world,
        })
    }

    /// The entry `tools/list` shows for it under the flat registry.
    pub fn listing(&self) -> serde_json::Value {
        serde_json::json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.input_schema(),
            "outputSchema": McpHandler::smrp_output_schema(),
            "annotations": self.annotations(),
        })
    }

    pub(in crate::engine::mcp) fn call(
        &self,
        handler: &McpHandler,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        (self.call)(handler, args)
    }
}

pub const TOOLS: &[Tool] = &[
    // ── memory ──
    Tool {
        name: "memory_create",
        family: "memory",
        op: "create",
        description: "Store a memory in the tetrahedral space. Similar memories cluster together automatically. Returns the unique memory ID.",
        permission: Permission::MemoryWrite,
        class: ToolClass::Write,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "content": { "type": "string", "description": "The memory text to store" },
                    "labels": { "type": "array", "items": { "type": "string" }, "description": "Optional category tags (e.g. ['decision', 'architecture'])" }
                },
                "required": ["content"]
            })
        },
        call: McpHandler::tool_memory_create,
    },
    Tool {
        name: "memory_get",
        family: "memory",
        op: "get",
        description: "Retrieve a specific memory by its ID. Returns full content, labels, aliases, timestamp.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "The memory ID" }
                },
                "required": ["id"]
            })
        },
        call: McpHandler::tool_memory_get,
    },
    Tool {
        name: "memory_list",
        family: "memory",
        op: "list",
        description: "List memories newest first, with optional label filtering and pagination. By default superseded, quarantined and expired memories are hidden; pass include_noise=true to include them. Returns id + content preview for each.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "labels": { "type": "array", "items": { "type": "string" }, "description": "Filter by labels (OR match — returns memories that have ANY of these labels)" },
                    "offset": { "type": "integer", "description": "Pagination offset (default: 0)" },
                    "limit": { "type": "integer", "description": "Max results to return (default: 100)" },
                    "include_noise": { "type": "boolean", "description": "Include superseded, quarantined and expired memories (default: false)" }
                }
            })
        },
        call: McpHandler::tool_memory_list,
    },
    Tool {
        name: "memory_search",
        family: "memory",
        op: "search",
        description: "Search personal memories and inspect ranked evidence with tier and retrieval provenance. For the most recent memories, use memory_list (list), because search ranks by relevance, not by time. Use memory_recall for associative context. Supports pagination and default, hybrid, exact, semantic, and space4 modes.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "The search query — describe what you're looking for" },
                    "limit": { "type": "integer", "description": "Max results to return (default 10, max 200). Reduce the limit if the response exceeds the 1 MiB MCP result cap." },
                    "offset": { "type": "integer", "description": "Pagination offset, skip first N results (default 0)" },
                    "labels": { "type": "array", "items": { "type": "string" }, "description": "Filter: only return memories with ANY of these labels" },
                    "min_importance": { "type": "number", "description": "Filter: minimum importance score" },
                    "project": { "type": "string", "description": "Filter: project name" },
                    "since_days": { "type": "integer", "description": "Filter: only memories from the last N days" },
                    "as_of": { "type": "integer", "description": "Temporal query (unix seconds): return only memories valid at that moment (valid_from <= as_of < valid_to). Ask historical questions like 'where did they live last month' without current facts overriding." },
                    "mode": { "type": "string", "enum": ["default", "hybrid", "exact", "semantic", "space4"], "default": "default", "description": "Search mode. default (also when omitted): the account default — on 4D-enabled accounts (v2.15+) space4 ranks and hybrid only backfills the tail, otherwise hybrid. hybrid (vector+BM25 blend with the rerank/boost pipeline), exact (pure BM25 for identifiers and known phrases), semantic (vector similarity), space4 (pure 4D geometric retrieval: text→label bridge, era-proximal seeds, spatial PPR over the vertex-sharing graph; empty when the query bridges to no label; hybrid when 4D is off for the account)." },
                    "strict_filter": { "type": "boolean", "default": false, "description": "Phase 1: strict filter mode — no semantic backfill, only return exact filter matches. Combine with mode=exact for database-like lookups." },
                    "verbosity": { "type": "string", "enum": ["full", "slim"], "default": "full", "description": "Spike S1: 'slim' returns compact items[]+why+budget_spent (no tiers/sections/results duplicates); retains valid + timestamp fields when present. Also enabled by EPICODE_SLIM_ENVELOPE=1." }
                },
                "required": ["query"]
            })
        },
        call: McpHandler::tool_memory_search,
    },
    Tool {
        name: "memory_recall",
        family: "memory",
        op: "recall",
        description: "Search and expand through knowledge-graph associations. Returns SMRP tiers, source memories and provenance. Use memory_search for ranked direct matches.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "The recall query" },
                    "depth": { "type": "integer", "description": "Association depth (default 2, max 3)" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 60, "default": 20, "description": "Max items returned, top by score/similarity (default 20; applies to slim and full)" },
                    "verbosity": { "type": "string", "enum": ["full", "slim"], "default": "full", "description": "'full' (default) returns SMRP tiers with full content (no sections duplicate), capped by limit; items_total/items_truncated report what was cut. 'slim' returns compact items[]+why+budget_spent." }
                },
                "required": ["query"]
            })
        },
        call: McpHandler::tool_memory_recall,
    },
    Tool {
        name: "memory_update",
        family: "memory",
        op: "update",
        description: "Update a memory's content, labels, or aliases by ID (enforced status is managed only via pattern_learn/enforced_rules and is rejected here). Content updates recompute embedding and hash automatically while preserving ID, KG relations, and cluster topology.",
        permission: Permission::MemoryWrite,
        class: ToolClass::RepeatableWrite,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "The memory ID to update" },
                    "content": { "type": "string", "description": "New content for this memory (optional, recomputes embedding)" },
                    "labels": { "type": "array", "items": { "type": "string" }, "description": "New labels to replace existing ones (optional)" },
                    "aliases": { "type": "array", "items": { "type": "string" }, "description": "New aliases to replace existing ones (optional)" }
                },
                "required": ["id"]
            })
        },
        call: McpHandler::tool_memory_update,
    },
    Tool {
        name: "memory_delete",
        family: "memory",
        op: "delete",
        description: "Permanently purge a memory by ID (same semantics as REST DELETE /v1/memories/:id): removes it from space, storage, knowledge graph, and search index. Enforced rules and identity-anchor memories are refused (protected). For recoverable removal use memory_forget + memory_restore.",
        permission: Permission::MemoryDelete,
        class: ToolClass::Destructive,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "The memory ID to delete" }
                },
                "required": ["id"]
            })
        },
        call: McpHandler::tool_memory_delete,
    },
    Tool {
        name: "memory_forget",
        family: "memory",
        op: "forget",
        description: "Explicitly forget a memory by marking it superseded (valid_to) and dropping importance to FORGET_IMPORTANCE (0.01, explicit tombstone exception to the 0.3 live floor). Unlike auto-decay, this is a deliberate Agent/user decision. Enforced memories cannot be forgotten.",
        permission: Permission::MemoryDelete,
        class: ToolClass::Destructive,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "Memory ID to forget" }
                },
                "required": ["id"]
            })
        },
        call: McpHandler::tool_memory_forget,
    },
    Tool {
        name: "memory_restore",
        family: "memory",
        op: "restore",
        description: "Restore a superseded/expired memory by clearing its valid_to and boosting importance. Use when feedback correction was applied incorrectly or memory was auto-expired.",
        permission: Permission::MemoryDelete,
        class: ToolClass::Write,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "Memory ID to restore" }
                },
                "required": ["id"]
            })
        },
        call: McpHandler::tool_memory_restore,
    },
    Tool {
        name: "memory_export",
        family: "memory",
        op: "export",
        description: "Export memories as structured JSON. Filter by labels, project, or memory_class. Useful for backup, migration, or analysis.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "labels": { "type": "array", "items": { "type": "string" }, "description": "Filter by labels (OR match, optional)" },
                    "memory_class": { "type": "string", "enum": ["permanent", "session", "bridge"], "description": "Filter by memory class (optional)" },
                    "limit": { "type": "integer", "description": "Max memories to export (default 100, max 1000)" }
                }
            })
        },
        call: McpHandler::tool_memory_export,
    },
    Tool {
        name: "memory_improve",
        family: "memory",
        op: "improve",
        description: "Actively improve low-quality memories by rewriting them clearer using LLM. Finds memories with short content (<40 chars) or no labels and rewrites them to be more complete. Cognee-inspired improve operation.",
        permission: Permission::MemoryWrite,
        class: ToolClass::Write,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Max memories to improve (default 10)", "default": 10 }
                }
            })
        },
        call: McpHandler::tool_memory_improve,
    },
    // ── identity ──
    Tool {
        name: "identity_confirm",
        family: "identity",
        op: "confirm",
        description: "Set the account's name — the single piece of identity Epicode keeps. Call it whenever the name is missing or should change; it replaces the previous name.",
        permission: Permission::MemoryWrite,
        class: ToolClass::RepeatableWrite,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Name for this account's memory space (e.g. 'David', 'Alice')" }
                },
                "required": ["name"]
            })
        },
        call: McpHandler::tool_identity_confirm,
    },
    // ── context ──
    Tool {
        name: "ctx_load",
        family: "context",
        op: "load",
        description: "Load project context for the current coding session. If a task is provided, uses intent-aware retrieval for precision. Call this at the START of every new session before writing any code. The project's current state, when one has been saved with ctx_save, comes back first as `current_state`. Entries too old to speak for the project any more (old session summaries, decisions and patterns that were not saved as knowledge) come back flagged `stale`.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "project": { "type": "string", "description": "Project name or path (optional, for scoping)" },
                    "task": { "type": "string", "description": "Current task description (optional, enables intent-aware precision loading)" },
                    "scope": { "type": "string", "description": "Search scope: 'project' (default, only project memories), 'global' (include cross-project knowledge transfer)", "enum": ["project", "global"] }
                }
            })
        },
        call: McpHandler::tool_ctx_load,
    },
    Tool {
        name: "ctx_save",
        family: "context",
        op: "save",
        description: "Save key findings or decisions from the current session. Use when you complete a significant task: architecture choice, bug fix, new pattern discovered, or user preference noted. category=state keeps the project's current picture (what it is, what is next, what must not be touched): save it whenever that picture changes — it replaces the previous state and is what ctx_load shows first.",
        permission: Permission::MemoryWrite,
        class: ToolClass::Write,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "summary": { "type": "string", "description": "For state: the project's current situation. Otherwise: what was done or decided" },
                    "category": { "type": "string", "description": "One of: state (the project's current situation, replaces the previous state), decision, pattern, preference, finding, session-summary", "enum": ["state", "decision", "pattern", "preference", "finding", "session-summary"] },
                    "project": { "type": "string", "description": "Project name or path (optional)" },
                    "details": { "type": "string", "description": "Optional additional context or reasoning" }
                },
                "required": ["summary", "category"]
            })
        },
        call: McpHandler::tool_ctx_save,
    },
    Tool {
        name: "context_observe",
        family: "context",
        op: "observe",
        description: "Proactively observe AI conversation context. Send recent dialogue and the system will automatically extract and store valuable memories (decisions, bugs, patterns, preferences). Call periodically during long sessions — the system deduplicates against existing memories.",
        permission: Permission::MemoryWrite,
        class: ToolClass::Write,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "context": { "type": "string", "description": "Recent conversation context — paste the last few exchanges (user messages + assistant responses)" },
                    "project": { "type": "string", "description": "Project name or path (optional)" },
                    "role": { "type": "string", "description": "Context role: 'coding', 'debugging', 'designing', 'reviewing' (optional)" }
                },
                "required": ["context"]
            })
        },
        call: McpHandler::tool_context_observe,
    },
    // ── pattern ──
    Tool {
        name: "pattern_learn",
        family: "pattern",
        op: "learn",
        description: "Store a code pattern, convention, or idiom for this project. Examples: 'use parking_lot instead of std::sync', 'errors return Result<T, String>', 'test files mirror src structure'.",
        permission: Permission::MemoryWrite,
        class: ToolClass::Write,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "The pattern or convention to remember" },
                    "language": { "type": "string", "description": "Programming language (e.g. 'rust', 'typescript')" },
                    "project": { "type": "string", "description": "Project name (optional)" },
                    "example": { "type": "string", "description": "Optional code example demonstrating the pattern" },
                    "when": { "type": "string", "description": "When to apply this pattern (use case / scenario)" },
                    "steps": { "type": "string", "description": "Step-by-step procedure (numbered list)" },
                    "pitfalls": { "type": "string", "description": "Common mistakes or caveats to watch for" },
                    "enforced": { "type": "boolean", "description": "Mark as a HARD process constraint — enforced rules are listed by enforced_rules and must not be violated" }
                },
                "required": ["pattern"]
            })
        },
        call: McpHandler::tool_pattern_learn,
    },
    Tool {
        name: "pattern_recall",
        family: "pattern",
        op: "recall",
        description: "Recall code patterns and conventions relevant to the current task. Call this before writing code to check for established patterns.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "context": { "type": "string", "description": "What you're about to do (e.g. 'error handling', 'async task', 'database query')" },
                    "language": { "type": "string", "description": "Programming language filter (optional)" },
                    "project": { "type": "string", "description": "Project name filter (optional)" }
                },
                "required": ["context"]
            })
        },
        call: McpHandler::tool_pattern_recall,
    },
    // ── workspace ──
    Tool {
        name: "project_list",
        family: "workspace",
        op: "projects",
        description: "List the projects that have memories, largest first, each with the number of live memories in its scope (a memory is in a project's scope when its text or its labels name the project). Use to discover available project contexts.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({ "type": "object", "properties": {} })
        },
        call: |h, _| h.tool_project_list(),
    },
    Tool {
        name: "session_list",
        family: "workspace",
        op: "sessions",
        description: "List recent session summaries with timestamps and age in days. Shows what was accomplished and next steps from past sessions. Summaries that gave way are left out; ones a week old or more are flagged `stale`; every entry carries only the head of its text.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Number of sessions to return (default 10)" }
                }
            })
        },
        call: McpHandler::tool_session_list,
    },
    Tool {
        name: "session_summary",
        family: "workspace",
        op: "session_summary",
        description: "Summarize what was accomplished in this coding session. Call at the END of each session so the next session can pick up context.",
        permission: Permission::MemoryWrite,
        class: ToolClass::Write,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "accomplished": { "type": "string", "description": "What was done in this session" },
                    "next_steps": { "type": "string", "description": "What should be done next session" },
                    "blockers": { "type": "string", "description": "Any blockers or unresolved issues (optional)" },
                    "project": { "type": "string", "description": "Project name (optional)" }
                },
                "required": ["accomplished", "next_steps"]
            })
        },
        call: McpHandler::tool_session_summary,
    },
    // ── space ──
    Tool {
        name: "space_stats",
        family: "space",
        op: "stats",
        description: "Get tetrahedral space statistics: memory count, vertex count, clusters.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({ "type": "object", "properties": {} })
        },
        call: |h, _| h.tool_space_stats(),
    },
    Tool {
        name: "concepts",
        family: "space",
        op: "concepts",
        description: "List concept prototypes discovered by the knowledge graph. Shows topic clusters and their member counts.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({ "type": "object", "properties": {} })
        },
        call: |h, _| h.tool_concepts(),
    },
    Tool {
        name: "knowledge_relations",
        family: "space",
        op: "relations",
        description: "Query knowledge graph relations for a memory. Shows what other memories this one is connected to and how. Set inline_content=true to include target memory content and labels inline (avoids extra memory_get calls).",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "The memory ID" },
                    "inline_content": { "type": "boolean", "description": "If true, include target_content and target_labels for each relation (default: false)" }
                },
                "required": ["id"]
            })
        },
        call: McpHandler::tool_knowledge_relations,
    },
    Tool {
        name: "kg_quality",
        family: "space",
        op: "kg_quality",
        description: "Assess knowledge graph quality: relation density, orphan rate, average strength, and cluster connectivity. Returns metrics for evaluating KG health.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "sample_size": { "type": "integer", "description": "Number of memories to sample (default: 50, max: 200)" }
                }
            })
        },
        call: McpHandler::tool_kg_quality,
    },
    // ── system ──
    Tool {
        name: "enforced_rules",
        family: "system",
        op: "rules",
        description: "Get all enforced patterns that MUST be followed as hard constraints. These rules were marked with enforced=true during pattern_learn and cannot be violated. Inject these into system prompts as mandatory coding constraints.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "project": { "type": "string", "description": "Filter by project name (optional)" }
                }
            })
        },
        call: McpHandler::tool_enforced_rules,
    },
    Tool {
        name: "bug_memory",
        family: "system",
        op: "bug",
        description: "Record a bug pattern and its fix. Helps avoid repeating the same mistakes. Include symptoms, root cause, and fix.",
        permission: Permission::MemoryWrite,
        class: ToolClass::Write,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "symptoms": { "type": "string", "description": "What went wrong (error message, behavior)" },
                    "root_cause": { "type": "string", "description": "Why it happened" },
                    "fix": { "type": "string", "description": "How it was fixed" },
                    "module": { "type": "string", "description": "Affected module or file (optional)" },
                    "project": { "type": "string", "description": "Project name (optional)" }
                },
                "required": ["symptoms", "root_cause", "fix"]
            })
        },
        call: McpHandler::tool_bug_memory,
    },
    Tool {
        name: "decision_record",
        family: "system",
        op: "decision",
        description: "Record an architectural or design decision with rationale. Use when choosing approach A over B, adopting a library, or changing a fundamental design choice.",
        permission: Permission::MemoryWrite,
        class: ToolClass::Write,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Short decision title (e.g. 'Use SQLite over PostgreSQL')" },
                    "chosen": { "type": "string", "description": "What was chosen" },
                    "alternatives": { "type": "string", "description": "What was considered but rejected" },
                    "rationale": { "type": "string", "description": "Why this choice was made" },
                    "project": { "type": "string", "description": "Project name (optional)" }
                },
                "required": ["title", "chosen", "rationale"]
            })
        },
        call: McpHandler::tool_decision_record,
    },
    Tool {
        name: "feedback_submit",
        family: "system",
        op: "feedback",
        description: "Submit feedback on a previous tool result. This closes the agent feedback loop — the system learns from your outcomes. Use after search/recall/create when you have a concrete result (positive or negative). Feedback adjusts memory importance, search quality, and system behavior.",
        permission: Permission::MemoryWrite,
        class: ToolClass::RepeatableWrite,
        input_schema: || {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "memory_ids": {
                        "type": "array",
                        "items": { "type": "integer" },
                        "description": "Memory IDs that were involved (from search results, recall, etc.)"
                    },
                    "relevance": {
                        "type": "string",
                        "description": "How relevant were the results?",
                        "enum": ["highly_relevant", "partially_relevant", "irrelevant"]
                    },
                    "outcome": {
                        "type": "string",
                        "description": "What happened after you used the results?",
                        "enum": ["task_completed", "task_partial", "task_failed", "no_action_needed"]
                    },
                    "query": { "type": "string", "description": "The original query that led to these results (optional)" },
                    "recall_id": { "type": "string", "description": "Optional recall_id from a prior memory_recall/search response." },
                    "notes": { "type": "string", "description": "Free-text feedback (optional)" },
                    "correction": {
                        "type": "string",
                        "description": "Mark memories as outdated/incorrect/superseded (importance -0.8, adds label) or restored (importance +0.5, removes label). Optional.",
                        "enum": ["outdated", "incorrect", "superseded", "restored"]
                    },
                    "concept_links": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "from_id": { "type": "integer", "description": "Source memory ID" },
                                "to_id": { "type": "integer", "description": "Target memory ID" },
                                "relation": { "type": "string", "enum": ["similar", "contradicts", "precedes", "contains", "related"], "description": "Relation type" }
                            },
                            "required": ["from_id", "to_id", "relation"]
                        },
                        "description": "Manually create knowledge graph edges between memories. Use when you discover connections the system missed. Each link creates a KG relation with strength 0.8. Optional."
                    }
                },
                "required": ["memory_ids", "relevance", "outcome"]
            })
        },
        call: McpHandler::tool_feedback_submit,
    },
    Tool {
        name: "embedding_diagnostic",
        family: "system",
        op: "embedding_diagnostic",
        description: "Diagnose embedding dimension health. Detects stale embeddings (wrong dimension) that are excluded from vector search. Returns counts by dimension and lists affected memory IDs.",
        permission: Permission::MemoryRead,
        class: ToolClass::ReadOnly,
        input_schema: || {
            serde_json::json!({ "type": "object", "properties": {} })
        },
        call: |h, _| h.tool_embedding_diagnostic(),
    },
    Tool {
        name: "embedding_migrate",
        family: "system",
        op: "embedding_migrate",
        description: "Re-embed ALL memories using the current embedding model (bge-m3, 1024-dim). Fixes stale embeddings that were created with an older model. This is a heavy operation.",
        permission: Permission::MemoryDelete,
        class: ToolClass::Destructive,
        input_schema: || {
            serde_json::json!({ "type": "object", "properties": {} })
        },
        call: |h, _| h.tool_embedding_migrate(),
    },
];

/// A family is one consolidated tool in the default catalog; `operation`
/// picks one of its tools.
pub struct Family {
    pub name: &'static str,
    pub summary: &'static str,
}

/// The 30 tools as 7 families. Order is the listing order.
pub const FAMILIES: &[Family] = &[
    Family {
        name: "memory",
        summary: "Memory lifecycle over the 4D space — write, read, search (account default: 4D ranking with hybrid backfill), associations and maintenance",
    },
    Family {
        name: "identity",
        summary: "The account's name — the single piece of identity Epicode keeps",
    },
    Family {
        name: "context",
        summary: "Working context — load and save session context, observe it",
    },
    Family {
        name: "pattern",
        summary: "Enforced patterns — learn from failures, recall what applies",
    },
    Family {
        name: "workspace",
        summary: "Projects and sessions",
    },
    Family {
        name: "space",
        summary: "Read-only views of the 4D space — statistics, concepts, knowledge relations, graph quality",
    },
    Family {
        name: "system",
        summary: "Governance and diagnostics — enforced rules, bug memory, decisions, feedback, embedding tools",
    },
];

impl Family {
    /// The family's tools in `operation` order.
    pub fn tools(&self) -> impl Iterator<Item = &'static Tool> {
        let name = self.name;
        TOOLS.iter().filter(move |t| t.family == name)
    }

    /// The `operation` names of the family, in order.
    pub fn ops(&self) -> Vec<&'static str> {
        self.tools().map(|t| t.op).collect()
    }
}

/// The tool called `name`, if the table has it.
pub fn tool(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.name == name)
}

impl McpHandler {
    /// Permission a call to `name` needs. An unknown tool stays unmapped and
    /// is rejected for subaccounts before it reaches the dispatcher.
    pub(in crate::engine::mcp) fn tool_permission(name: &str) -> Option<Permission> {
        tool(name).map(|t| t.permission)
    }
}
