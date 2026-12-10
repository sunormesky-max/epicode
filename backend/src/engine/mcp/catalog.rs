use super::*;

impl McpHandler {
    /// Single source of truth for the advertised MCP tool catalog (`tools/list`).
    /// Public counts (e.g. `/api/stats/public`) must derive from this, never a literal.
    pub fn tool_catalog() -> serde_json::Value {
        let mut result = serde_json::json!({
            "resultType": "complete",
            "ttlMs": 300000,
            "cacheScope": "private",
            "tools": [
                {
                    "name": "memory_create",
                    "description": "Store a memory in the tetrahedral space. Similar memories cluster together automatically. Returns the unique memory ID.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "content": { "type": "string", "description": "The memory text to store" },
                            "labels": { "type": "array", "items": { "type": "string" }, "description": "Optional category tags (e.g. ['decision', 'architecture'])" }
                        },
                        "required": ["content"]
                    }
                },
                {
                    "name": "memory_search",
                    "description": "Search personal memories and inspect ranked evidence with tier and retrieval provenance. Use memory_recall for associative context. Supports pagination and default, hybrid, exact, semantic, and space4 modes.",
                    "inputSchema": {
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
                    }
                },
                {
                    "name": "memory_recall",
                    "description": "Search and expand through knowledge-graph associations. Returns SMRP tiers, source memories and provenance. Use memory_search for ranked direct matches.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "query": { "type": "string", "description": "The recall query" },
                            "depth": { "type": "integer", "description": "Association depth (default 2, max 3)" },
                            "limit": { "type": "integer", "minimum": 1, "maximum": 60, "default": 20, "description": "Max items returned, top by score/similarity (default 20; applies to slim and full)" },
                            "verbosity": { "type": "string", "enum": ["full", "slim"], "default": "slim", "description": "'slim' (default) returns compact items[]+why+budget_spent. 'full' returns SMRP tiers with full content (no sections duplicate), capped by limit; items_total/items_truncated report what was cut." }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "memory_get",
                    "description": "Retrieve a specific memory by its ID. Returns full content, labels, aliases, timestamp.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "integer", "description": "The memory ID" }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "memory_list",
                    "description": "List memories with optional filtering and pagination. Returns id + content preview for each.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "labels": { "type": "array", "items": { "type": "string" }, "description": "Filter by labels (OR match — returns memories that have ANY of these labels)" },
                            "offset": { "type": "integer", "description": "Pagination offset (default: 0)" },
                            "limit": { "type": "integer", "description": "Max results to return (default: 100)" }
                        }
                    }
                },
                {
                    "name": "memory_update",
                    "description": "Update a memory's content, labels, or aliases by ID (enforced status is managed only via pattern_learn/enforced_rules and is rejected here). Content updates recompute embedding and hash automatically while preserving ID, KG relations, and cluster topology.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "integer", "description": "The memory ID to update" },
                            "content": { "type": "string", "description": "New content for this memory (optional, recomputes embedding)" },
                            "labels": { "type": "array", "items": { "type": "string" }, "description": "New labels to replace existing ones (optional)" },
                            "aliases": { "type": "array", "items": { "type": "string" }, "description": "New aliases to replace existing ones (optional)" }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "memory_delete",
                    "description": "Permanently purge a memory by ID (same semantics as REST DELETE /v1/memories/:id): removes it from space, storage, knowledge graph, and search index. Enforced rules and identity-anchor memories are refused (protected). For recoverable removal use memory_forget + memory_restore.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "integer", "description": "The memory ID to delete" }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "memory_forget",
                    "description": "Explicitly forget a memory by marking it superseded (valid_to) and dropping importance to FORGET_IMPORTANCE (0.01, explicit tombstone exception to the 0.3 live floor). Unlike auto-decay, this is a deliberate Agent/user decision. Enforced memories cannot be forgotten.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "integer", "description": "Memory ID to forget" }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "memory_restore",
                    "description": "Restore a superseded/expired memory by clearing its valid_to and boosting importance. Use when feedback correction was applied incorrectly or memory was auto-expired.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "integer", "description": "Memory ID to restore" }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "memory_export",
                    "description": "Export memories as structured JSON. Filter by labels, project, or memory_class. Useful for backup, migration, or analysis.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "labels": { "type": "array", "items": { "type": "string" }, "description": "Filter by labels (OR match, optional)" },
                            "memory_class": { "type": "string", "enum": ["permanent", "session", "bridge"], "description": "Filter by memory class (optional)" },
                            "limit": { "type": "integer", "description": "Max memories to export (default 100, max 1000)" }
                        }
                    }
                },
                {
                    "name": "memory_improve",
                    "description": "Actively improve low-quality memories by rewriting them clearer using LLM. Finds memories with short content (<40 chars) or no labels and rewrites them to be more complete. Cognee-inspired improve operation.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "limit": { "type": "integer", "description": "Max memories to improve (default 10)", "default": 10 }
                        }
                    }
                },
                {
                    "name": "ctx_load",
                    "description": "Load project context for the current coding session. If a task is provided, uses intent-aware retrieval for precision. Call this at the START of every new session before writing any code.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "project": { "type": "string", "description": "Project name or path (optional, for scoping)" },
                            "task": { "type": "string", "description": "Current task description (optional, enables intent-aware precision loading)" },
                            "scope": { "type": "string", "description": "Search scope: 'project' (default, only project memories), 'global' (include cross-project knowledge transfer)", "enum": ["project", "global"] }
                        }
                    }
                },
                {
                    "name": "ctx_save",
                    "description": "Save key findings or decisions from the current session. Use when you complete a significant task: architecture choice, bug fix, new pattern discovered, or user preference noted.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "summary": { "type": "string", "description": "What was done or decided" },
                            "category": { "type": "string", "description": "One of: decision, pattern, preference, finding, session-summary", "enum": ["decision", "pattern", "preference", "finding", "session-summary"] },
                            "project": { "type": "string", "description": "Project name or path (optional)" },
                            "details": { "type": "string", "description": "Optional additional context or reasoning" }
                        },
                        "required": ["summary", "category"]
                    }
                },
                {
                    "name": "context_observe",
                    "description": "Proactively observe AI conversation context. Send recent dialogue and the system will automatically extract and store valuable memories (decisions, bugs, patterns, preferences). Call periodically during long sessions — the system deduplicates against existing memories.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "context": { "type": "string", "description": "Recent conversation context — paste the last few exchanges (user messages + assistant responses)" },
                            "project": { "type": "string", "description": "Project name or path (optional)" },
                            "role": { "type": "string", "description": "Context role: 'coding', 'debugging', 'designing', 'reviewing' (optional)" }
                        },
                        "required": ["context"]
                    }
                },
                {
                    "name": "identity_confirm",
                    "description": "Set the account's name — the single piece of identity Epicode keeps. Call it whenever the name is missing or should change; it replaces the previous name.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string", "description": "Name for this account's memory space (e.g. 'David', 'Alice')" }
                        },
                        "required": ["name"]
                    }
                },
                {
                    "name": "pattern_learn",
                    "description": "Store a code pattern, convention, or idiom for this project. Examples: 'use parking_lot instead of std::sync', 'errors return Result<T, String>', 'test files mirror src structure'.",
                    "inputSchema": {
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
                    }
                },
                {
                    "name": "pattern_recall",
                    "description": "Recall code patterns and conventions relevant to the current task. Call this before writing code to check for established patterns.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "context": { "type": "string", "description": "What you're about to do (e.g. 'error handling', 'async task', 'database query')" },
                            "language": { "type": "string", "description": "Programming language filter (optional)" },
                            "project": { "type": "string", "description": "Project name filter (optional)" }
                        },
                        "required": ["context"]
                    }
                },
                {
                    "name": "decision_record",
                    "description": "Record an architectural or design decision with rationale. Use when choosing approach A over B, adopting a library, or changing a fundamental design choice.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "title": { "type": "string", "description": "Short decision title (e.g. 'Use SQLite over PostgreSQL')" },
                            "chosen": { "type": "string", "description": "What was chosen" },
                            "alternatives": { "type": "string", "description": "What was considered but rejected" },
                            "rationale": { "type": "string", "description": "Why this choice was made" },
                            "project": { "type": "string", "description": "Project name (optional)" }
                        },
                        "required": ["title", "chosen", "rationale"]
                    }
                },
                {
                    "name": "bug_memory",
                    "description": "Record a bug pattern and its fix. Helps avoid repeating the same mistakes. Include symptoms, root cause, and fix.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "symptoms": { "type": "string", "description": "What went wrong (error message, behavior)" },
                            "root_cause": { "type": "string", "description": "Why it happened" },
                            "fix": { "type": "string", "description": "How it was fixed" },
                            "module": { "type": "string", "description": "Affected module or file (optional)" },
                            "project": { "type": "string", "description": "Project name (optional)" }
                        },
                        "required": ["symptoms", "root_cause", "fix"]
                    }
                },
                {
                    "name": "session_summary",
                    "description": "Summarize what was accomplished in this coding session. Call at the END of each session so the next session can pick up context.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "accomplished": { "type": "string", "description": "What was done in this session" },
                            "next_steps": { "type": "string", "description": "What should be done next session" },
                            "blockers": { "type": "string", "description": "Any blockers or unresolved issues (optional)" },
                            "project": { "type": "string", "description": "Project name (optional)" }
                        },
                        "required": ["accomplished", "next_steps"]
                    }
                },
                {
                    "name": "feedback_submit",
                    "description": "Submit feedback on a previous tool result. This closes the agent feedback loop — the system learns from your outcomes. Use after search/recall/create when you have a concrete result (positive or negative). Feedback adjusts memory importance, search quality, and system behavior.",
                    "inputSchema": {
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
                    }
                },
                {
                    "name": "enforced_rules",
                    "description": "Get all enforced patterns that MUST be followed as hard constraints. These rules were marked with enforced=true during pattern_learn and cannot be violated. Inject these into system prompts as mandatory coding constraints.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "project": { "type": "string", "description": "Filter by project name (optional)" }
                        }
                    }
                },
                {
                    "name": "project_list",
                    "description": "List all projects that have memories stored, with memory counts. Use to discover available project contexts.",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "session_list",
                    "description": "List recent session summaries with timestamps. Shows what was accomplished and next steps from past sessions.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "limit": { "type": "integer", "description": "Number of sessions to return (default 10)" }
                        }
                    }
                },
                {
                    "name": "space_stats",
                    "description": "Get tetrahedral space statistics: memory count, vertex count, clusters.",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "concepts",
                    "description": "List concept prototypes discovered by the knowledge graph. Shows topic clusters and their member counts.",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "knowledge_relations",
                    "description": "Query knowledge graph relations for a memory. Shows what other memories this one is connected to and how. Set inline_content=true to include target memory content and labels inline (avoids extra memory_get calls).",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "integer", "description": "The memory ID" },
                            "inline_content": { "type": "boolean", "description": "If true, include target_content and target_labels for each relation (default: false)" }
                        },
                        "required": ["id"]
                    }
                },
                {
                    "name": "kg_quality",
                    "description": "Assess knowledge graph quality: relation density, orphan rate, average strength, and cluster connectivity. Returns metrics for evaluating KG health.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "sample_size": { "type": "integer", "description": "Number of memories to sample (default: 50, max: 200)" }
                        }
                    }
                },
                {
                    "name": "embedding_diagnostic",
                    "description": "Diagnose embedding dimension health. Detects stale embeddings (wrong dimension) that are excluded from vector search. Returns counts by dimension and lists affected memory IDs.",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "embedding_migrate",
                    "description": "Re-embed ALL memories using the current embedding model (bge-m3, 1024-dim). Fixes stale embeddings that were created with an older model. This is a heavy operation.",
                    "inputSchema": { "type": "object", "properties": {} }
                }
            ]
        });
        let output_schema = Self::smrp_output_schema();
        if let Some(tools) = result["tools"].as_array_mut() {
            for tool in tools {
                tool["outputSchema"] = output_schema.clone();
                if let Some(name) = tool.get("name").and_then(|v| v.as_str()) {
                    tool["annotations"] = Self::tool_annotations(name);
                }
            }
        }
        result
    }

    /// What `tools/list` advertises under a profile: the compact family
    /// catalog by default, the flat registry under `EPICODE_MCP_CATALOG=full`.
    pub fn advertised_catalog(profile: CatalogProfile) -> serde_json::Value {
        match profile {
            CatalogProfile::Full => Self::tool_catalog(),
            CatalogProfile::Compact => Self::compact_catalog(&Self::tool_catalog()),
        }
    }

    /// Derive the compact catalog from the flat registry: one tool per
    /// [`Family`], `operation` selects the legacy tool and every other argument
    /// is passed to it verbatim. Nothing is hand-written here, so a legacy tool
    /// can never drift from its family entry.
    pub fn compact_catalog(full: &serde_json::Value) -> serde_json::Value {
        use std::collections::BTreeMap;
        let by_name: BTreeMap<&str, &serde_json::Value> = full["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .map(|t| (t["name"].as_str().expect("tool name"), t))
            .collect();
        let mut result = full.as_object().cloned().unwrap_or_default();
        let mut tools = Vec::with_capacity(FAMILIES.len());
        for family in FAMILIES {
            let mut op_lines = Vec::new();
            let mut enum_values = Vec::new();
            // param name → groups of (ops sharing one schema, schema)
            let mut params: BTreeMap<String, Vec<(Vec<String>, serde_json::Value)>> =
                BTreeMap::new();
            let mut read_only = true;
            let mut idempotent = true;
            let mut destructive = false;
            let mut open_world = false;
            let mut output_schema = None;
            for (op, legacy) in family.ops {
                let t = by_name.get(legacy).unwrap_or_else(|| {
                    panic!("family {} op {op}: unknown tool {legacy}", family.name)
                });
                let required: Vec<&str> = t["inputSchema"]["required"]
                    .as_array()
                    .map(|r| r.iter().filter_map(|v| v.as_str()).collect())
                    .unwrap_or_default();
                let mut names: Vec<String> = Vec::new();
                for (name, schema) in t["inputSchema"]["properties"]
                    .as_object()
                    .into_iter()
                    .flatten()
                {
                    let slot = params.entry(name.clone()).or_default();
                    match slot.iter_mut().find(|(_, s)| s == schema) {
                        Some(entry) => entry.0.push(op.to_string()),
                        None => slot.push((vec![op.to_string()], schema.clone())),
                    }
                    names.push(if required.contains(&name.as_str()) {
                        format!("{name}*")
                    } else {
                        name.clone()
                    });
                }
                op_lines.push(format!(
                    "- `{op}` → {legacy}: {} Params: {}",
                    first_sentence(t["description"].as_str().unwrap_or("")),
                    if names.is_empty() {
                        "none".to_string()
                    } else {
                        names.join(", ")
                    }
                ));
                enum_values.push(*op);
                let ann = &t["annotations"];
                read_only &= ann["readOnlyHint"].as_bool().unwrap_or(false);
                idempotent &= ann["idempotentHint"].as_bool().unwrap_or(false);
                destructive |= ann["destructiveHint"].as_bool().unwrap_or(false);
                open_world |= ann["openWorldHint"].as_bool().unwrap_or(false);
                output_schema.get_or_insert(t["outputSchema"].clone());
            }
            let mut properties = serde_json::Map::new();
            for (name, groups) in params {
                let description = groups
                    .iter()
                    .map(|(ops, schema)| {
                        let d = schema["description"].as_str().unwrap_or("");
                        if groups.len() == 1 {
                            d.to_string()
                        } else {
                            format!("[{}] {d}", ops.join(", "))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" | ");
                let mut schema = groups[0].1.clone();
                schema["description"] = serde_json::Value::String(description);
                properties.insert(name, schema);
            }
            properties.insert(
                "operation".into(),
                serde_json::json!({
                    "type": "string",
                    "enum": enum_values,
                    "description": format!(
                        "One operation per call (`*` marks required params):\n{}",
                        op_lines.join("\n")
                    )
                }),
            );
            tools.push(serde_json::json!({
                "name": family.name,
                "description": format!(
                    "{}. Call it with `operation` plus that operation's params. The flat tool names it maps to \
                     (e.g. {}) stay callable for existing clients but are no longer listed.",
                    family.summary,
                    family.ops[0].1
                ),
                "inputSchema": {
                    "type": "object",
                    "properties": properties,
                    "required": ["operation"]
                },
                "outputSchema": output_schema,
                "annotations": {
                    "readOnlyHint": read_only,
                    "destructiveHint": destructive,
                    "idempotentHint": idempotent,
                    "openWorldHint": open_world
                }
            }));
        }
        result.insert("tools".into(), serde_json::Value::Array(tools));
        serde_json::Value::Object(result)
    }

    /// A call to a family tool resolves to its legacy tool with `operation`
    /// stripped. `Ok(None)` = not a family name (a legacy tool or unknown).
    pub fn resolve_family_call(
        name: &str,
        args: &serde_json::Value,
    ) -> Result<Option<(&'static str, serde_json::Value)>, String> {
        let Some(family) = FAMILIES.iter().find(|f| f.name == name) else {
            return Ok(None);
        };
        let ops = || {
            family
                .ops
                .iter()
                .map(|(o, _)| *o)
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut rest = args.as_object().cloned().unwrap_or_default();
        let Some(op) = rest
            .remove("operation")
            .and_then(|v| v.as_str().map(String::from))
        else {
            return Err(format!("`operation` is required (one of: {})", ops()));
        };
        match family.ops.iter().find(|(o, _)| *o == op) {
            Some((_, legacy)) => Ok(Some((legacy, serde_json::Value::Object(rest)))),
            None => Err(format!(
                "unknown operation `{op}` for `{name}` (one of: {})",
                ops()
            )),
        }
    }
}

/// First sentence of a legacy description, capped — the one-liner in an op list.
fn first_sentence(text: &str) -> String {
    let cut = text
        .find(". ")
        .or_else(|| text.find('\n'))
        .unwrap_or(text.len());
    let mut s = text[..cut].trim().trim_end_matches('.').to_string();
    if s.chars().count() > 160 {
        s = s.chars().take(157).collect::<String>() + "…";
    }
    s
}

/// How the catalog is listed. Compact is the v2.15 default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogProfile {
    Compact,
    Full,
}

impl CatalogProfile {
    pub fn from_env() -> Self {
        match std::env::var("EPICODE_MCP_CATALOG").as_deref() {
            Ok("full") => CatalogProfile::Full,
            _ => CatalogProfile::Compact,
        }
    }
}

/// One consolidated tool: a family of legacy tools dispatched by `op`.
pub struct Family {
    pub name: &'static str,
    pub summary: &'static str,
    /// `(op, legacy tool)` — every legacy tool of the registry, exactly once.
    pub ops: &'static [(&'static str, &'static str)],
}

/// The 30 flat tools as 7 families. Order is the listing order.
pub const FAMILIES: &[Family] = &[
    Family {
        name: "memory",
        summary: "Memory lifecycle over the 4D space — write, read, search (account default: 4D ranking with hybrid backfill), associations and maintenance",
        ops: &[
            ("create", "memory_create"),
            ("get", "memory_get"),
            ("list", "memory_list"),
            ("search", "memory_search"),
            ("recall", "memory_recall"),
            ("update", "memory_update"),
            ("delete", "memory_delete"),
            ("forget", "memory_forget"),
            ("restore", "memory_restore"),
            ("export", "memory_export"),
            ("improve", "memory_improve"),
        ],
    },
    Family {
        name: "identity",
        summary: "The account's name — the single piece of identity Epicode keeps",
        ops: &[("confirm", "identity_confirm")],
    },
    Family {
        name: "context",
        summary: "Working context — load and save session context, observe it",
        ops: &[
            ("load", "ctx_load"),
            ("save", "ctx_save"),
            ("observe", "context_observe"),
        ],
    },
    Family {
        name: "pattern",
        summary: "Enforced patterns — learn from failures, recall what applies",
        ops: &[("learn", "pattern_learn"), ("recall", "pattern_recall")],
    },
    Family {
        name: "workspace",
        summary: "Projects and sessions",
        ops: &[
            ("projects", "project_list"),
            ("sessions", "session_list"),
            ("session_summary", "session_summary"),
        ],
    },
    Family {
        name: "space",
        summary: "Read-only views of the 4D space — statistics, concepts, knowledge relations, graph quality",
        ops: &[
            ("stats", "space_stats"),
            ("concepts", "concepts"),
            ("relations", "knowledge_relations"),
            ("kg_quality", "kg_quality"),
        ],
    },
    Family {
        name: "system",
        summary: "Governance and diagnostics — enforced rules, bug memory, decisions, feedback, embedding tools",
        ops: &[
            ("rules", "enforced_rules"),
            ("bug", "bug_memory"),
            ("decision", "decision_record"),
            ("feedback", "feedback_submit"),
            ("embedding_diagnostic", "embedding_diagnostic"),
            ("embedding_migrate", "embedding_migrate"),
        ],
    },
];
