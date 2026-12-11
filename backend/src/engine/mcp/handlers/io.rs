use super::super::*;
use crate::domain::tetra::MemoryPayload;
use crate::engine::assembler::{age_days, has_category, is_retired, is_stale};

/// The most the structured lists of a general load may take up in a reply;
/// past that an agent's client starts cutting the reply off.
const SECTION_BUDGET_BYTES: usize = 20_000;
/// How much of a memory's text one entry of those lists carries.
const ENTRY_CHARS: usize = 800;
/// The state that speaks for the project now is the one thing worth reading
/// in full.
const STATE_CHARS: usize = 4000;
/// How much of a summary one entry of the session list carries.
const SESSION_LIST_CHARS: usize = 600;
/// How much of an entry that no longer speaks for the project is shown.
const STALE_CHARS: usize = 200;

/// The project an enforced rule is filed under, if it names one: a
/// `project: X` clause in its text or a `project:X` label.
fn declared_project(content: &str, labels: &[String]) -> Option<String> {
    let in_text = content
        .split(" | ")
        .find_map(|part| part.strip_prefix("project: "));
    let in_label = labels.iter().find_map(|l| l.strip_prefix("project:"));
    in_text.or(in_label).map(|p| p.trim().to_string())
}

/// Whether an enforced rule is in scope for a project load. A rule that names
/// no project applies everywhere; one that names another project does not.
pub(in crate::engine::mcp) fn rule_applies_to(
    content: &str,
    labels: &[String],
    project: &str,
) -> bool {
    match declared_project(content, labels) {
        None => true,
        Some(declared) => declared.eq_ignore_ascii_case(project),
    }
}

/// The scope rule every project load uses: a memory belongs to a project when
/// its text mentions the project or it carries the project as a label, either
/// way spelled in any case.
pub(in crate::engine::mcp) fn in_project(p: &MemoryPayload, project: &str) -> bool {
    let project = project.to_lowercase();
    p.content.to_lowercase().contains(&project)
        || p.labels.iter().any(|l| l.to_lowercase() == project)
}

/// For the label lookups of a load: only memories that still count.
fn is_current(_: u64, p: &MemoryPayload) -> bool {
    !is_retired(p)
}

/// What sits where a project name would but names none.
fn is_project_name(name: &str) -> bool {
    !matches!(
        name.to_lowercase().as_str(),
        "" | "-" | "none" | "null" | "unknown" | "global" | "n/a"
    ) && name.chars().count() <= 64
}

/// The projects memories were filed under, each with the number of live
/// memories in its scope, largest first. A project is known by the `project:`
/// labels and the `project: X` clause the write tools put in a memory's text;
/// its scope is every live memory that names it — the rule a project load
/// uses — so a project is not undercounted because its memories carry the
/// name as a plain label. Names are matched without regard to case and shown
/// in their most common spelling.
pub(in crate::engine::mcp) fn project_scope_counts(
    memories: impl IntoIterator<Item = (u64, MemoryPayload)>,
) -> Vec<(String, usize)> {
    type Spellings = std::collections::HashMap<String, std::collections::HashMap<String, usize>>;
    let mut spellings: Spellings = std::collections::HashMap::new();
    let mut rows: Vec<(bool, String, Vec<String>)> = Vec::new();
    for (_, p) in memories {
        let mut names: Vec<String> = p
            .labels
            .iter()
            .filter_map(|l| l.strip_prefix("project:"))
            .map(str::to_string)
            .collect();
        names.extend(
            p.content
                .split(" | ")
                .filter_map(|part| part.strip_prefix("project: "))
                .map(str::to_string),
        );
        for name in names {
            let name = name.trim();
            if is_project_name(name) {
                *spellings
                    .entry(name.to_lowercase())
                    .or_default()
                    .entry(name.to_string())
                    .or_default() += 1;
            }
        }
        rows.push((
            is_retired(&p),
            p.content.to_lowercase(),
            p.labels.iter().map(|l| l.to_lowercase()).collect(),
        ));
    }
    let mut projects: Vec<(String, usize)> = spellings
        .into_iter()
        .map(|(key, seen)| {
            let (shown, _) = seen
                .into_iter()
                .reduce(|best, next| {
                    if (next.1, &next.0) > (best.1, &best.0) {
                        next
                    } else {
                        best
                    }
                })
                .unwrap_or_default();
            let count = rows
                .iter()
                .filter(|(retired, text, labels)| {
                    !retired && (text.contains(&key) || labels.iter().any(|l| l == &key))
                })
                .count();
            (shown, count)
        })
        .collect();
    projects.sort_by_key(|(name, count)| (std::cmp::Reverse(*count), name.clone()));
    projects
}

/// The head of a text, counted in characters, with a mark when there is more.
fn head(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

/// How much of an entry's text a list shows. What no longer speaks for the
/// project keeps just enough of a head to be recognised — otherwise a few old
/// long entries squeeze the current ones down to nothing.
fn shown_chars(p: &MemoryPayload, max_chars: usize, trim_stale: bool) -> usize {
    if trim_stale && is_stale(p) {
        max_chars.min(STALE_CHARS)
    } else {
        max_chars
    }
}

/// Whether a state record falls in the scope a save or load names: with a
/// project, the records that mention it; without one, only unscoped records.
fn same_state_scope(p: &MemoryPayload, project: &str) -> bool {
    if project.is_empty() {
        !p.content.contains(" | project: ")
    } else {
        in_project(p, project)
    }
}

/// Labels the context save tool files an entry under: the `ctx-` label that
/// marks it as saved knowledge plus the plain category the loaders look up.
pub(in crate::engine::mcp) fn ctx_save_labels(category: &str) -> Vec<String> {
    if category.starts_with("custom:") {
        vec![format!("ctx-{category}")]
    } else {
        vec![format!("ctx-{category}"), category.to_string()]
    }
}

/// The `current_state` field of a context load: what the project looks like
/// right now, and how old that picture is.
fn state_json(state: Option<&(u64, MemoryPayload)>) -> serde_json::Value {
    let Some((id, p)) = state else {
        return serde_json::Value::Null;
    };
    let age = age_days(p);
    serde_json::json!({
        "id": id,
        "age_days": age,
        "stale": age >= crate::engine::assembler::STATE_STALE_DAYS,
        "content": truncate_str(&p.content, 4000),
    })
}

pub(in crate::engine::mcp) struct ExtractedMemory {
    category: String,
    content: String,
    labels: Vec<String>,
}

pub(in crate::engine::mcp) fn extract_context_memories(
    context: &str,
    project: &str,
    role: &str,
) -> Vec<ExtractedMemory> {
    let mut results: Vec<ExtractedMemory> = Vec::new();
    let mut used_lines: std::collections::HashSet<usize> = std::collections::HashSet::new();

    for (line_idx, line) in context.lines().enumerate() {
        if used_lines.contains(&line_idx) {
            continue;
        }
        if line.len() < 15 || line.len() > 2000 {
            continue;
        }
        let line_lower = line.to_lowercase();
        let truncated = if line.len() > 500 {
            truncate_str(line, 500)
        } else {
            line
        };

        let extracted = if has_bug_and_fix(&line_lower) {
            Some(make_extraction(
                "bug",
                truncated,
                context,
                project,
                &["bug", "fix"],
            ))
        } else if matches_decision(&line_lower) {
            Some(make_extraction(
                "decision",
                truncated,
                context,
                project,
                &["decision"],
            ))
        } else if matches_pattern(&line_lower) {
            Some(make_extraction(
                "pattern",
                truncated,
                context,
                project,
                &["pattern", "convention"],
            ))
        } else if matches_preference(&line_lower) {
            Some(make_extraction(
                "preference",
                truncated,
                context,
                project,
                &["preference"],
            ))
        } else {
            None
        };

        if let Some(ext) = extracted {
            used_lines.insert(line_idx);
            results.push(ext);
        }

        if results.len() >= 3 {
            break;
        }
    }

    if results.is_empty() {
        extract_fallback(context, project, role, &mut results);
    }

    results
}

pub(in crate::engine::mcp) fn make_extraction(
    category: &str,
    line: &str,
    context: &str,
    project: &str,
    base_labels: &[&str],
) -> ExtractedMemory {
    let content = format!(
        "[{}] {} | context: {}",
        category,
        line.trim(),
        summarize_context(context)
    );
    let mut labels: Vec<String> = base_labels
        .iter()
        .map(|s| s.to_string())
        .chain(std::iter::once("auto-extracted".to_string()))
        .collect();
    if !project.is_empty() {
        labels.push(sanitize_label(project));
    }
    ExtractedMemory {
        category: category.to_string(),
        content,
        labels,
    }
}

pub(in crate::engine::mcp) fn has_bug_and_fix(line: &str) -> bool {
    let bug = [
        "bug", "bugs", "crash", "panic", "broken", "error", "fail", "wrong", "issue",
    ];
    let fix = [
        "fixed by",
        "root cause",
        "the fix",
        "workaround",
        "resolved",
        "fixed in",
        "both fixed",
        "fix:",
    ];
    bug.iter().any(|k| line.contains(k)) && fix.iter().any(|k| line.contains(k))
}

pub(in crate::engine::mcp) fn matches_decision(line: &str) -> bool {
    let keywords = [
        "decided to",
        "we chose",
        "going with",
        "switched to",
        "migrated to",
        "adopted",
        "settled on",
        "instead of",
        "we should",
        "let's use",
        "we'll use",
        "we need to use",
    ];
    keywords.iter().any(|k| line.contains(k))
}

pub(in crate::engine::mcp) fn matches_pattern(line: &str) -> bool {
    let keywords = [
        "always use",
        "convention",
        "pattern is",
        "we follow",
        "standard practice",
        "rule:",
        "best practice",
        "make sure to",
        "remember to",
        "don't forget",
    ];
    keywords.iter().any(|k| line.contains(k))
}

pub(in crate::engine::mcp) fn matches_preference(line: &str) -> bool {
    let keywords = [
        "prefer",
        "i like",
        "i want",
        "don't use",
        "avoid",
        "never use",
        "must use",
        "i'd rather",
        "favorite",
    ];
    keywords.iter().any(|k| line.contains(k))
}

pub(in crate::engine::mcp) fn extract_fallback(
    context: &str,
    project: &str,
    role: &str,
    results: &mut Vec<ExtractedMemory>,
) {
    let significant_lines: Vec<&str> = context
        .lines()
        .filter(|l| l.len() > 30 && l.len() < 800)
        .collect();

    if significant_lines.is_empty() {
        return;
    }

    let summary = summarize_context(context);
    if summary.len() < 10 {
        return;
    }

    let role_label = if role.is_empty() { "general" } else { role };
    let content = format!("[{}] session context: {}", role_label, summary);
    let mut labels = vec!["auto-extracted".to_string(), format!("role-{}", role_label)];
    if !project.is_empty() {
        labels.push(sanitize_label(project));
    }

    results.push(ExtractedMemory {
        category: "context".to_string(),
        content,
        labels,
    });
}

pub(in crate::engine::mcp) fn summarize_context(context: &str) -> String {
    let lines: Vec<&str> = context.lines().take(5).collect();
    lines.join(" ").chars().take(200).collect()
}

impl McpHandler {
    pub(in crate::engine::mcp) fn tool_ctx_load(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let project = args["project"].as_str().unwrap_or("");
        let task_arg = args["task"].as_str().unwrap_or("");
        let scope = args["scope"].as_str().unwrap_or("project");
        let global_scope = scope == "global";
        let sched = self.engine.scheduler();
        let stats = sched.api_stats();

        // Only a summary that still says where the work stands may stand in
        // for the task.
        let task = if task_arg.is_empty() {
            let sessions = sched.api_list_by_labels_where(
                &["session-summary", "ctx-session-summary"],
                5,
                |id, p| is_current(id, p) && !is_stale(p),
            );
            let filtered: Vec<_> = if !project.is_empty() {
                sessions
                    .into_iter()
                    .filter(|(_, p)| in_project(p, project))
                    .collect()
            } else {
                sessions
            };
            let mut parts: Vec<String> = Vec::new();
            for (_, sess) in filtered.iter().take(2) {
                let content = &sess.content;
                if let Some(pos) = content.find("next_steps") {
                    let start = pos + 11;
                    if let Some(slice) = content.get(start..) {
                        let end = slice.find('\n').unwrap_or_else(|| {
                            let safe = truncate_str(slice, 200);
                            safe.len()
                        });
                        let next = truncate_str(slice, end).trim();
                        if !next.is_empty() && next.len() > 3 {
                            parts.push(next.to_string());
                        }
                    }
                }
                if let Some(pos) = content.find("accomplished") {
                    let start = pos + 13;
                    if let Some(slice) = content.get(start..) {
                        let end = slice.find('\n').unwrap_or_else(|| {
                            let safe = truncate_str(slice, 150);
                            safe.len()
                        });
                        let acc = truncate_str(slice, end).trim();
                        if !acc.is_empty() && acc.len() > 3 && parts.len() < 2 {
                            parts.push(acc.to_string());
                        }
                    }
                }
            }
            let inferred = parts.join(" | ");
            if !inferred.is_empty() {
                tracing::info!(
                    "[ctx_load] auto-inferred task from sessions: {:?}",
                    truncate_str(&inferred, 80)
                );
            }
            inferred
        } else {
            task_arg.to_string()
        };

        let mut enforced = sched.api_get_enforced_rules();
        if !project.is_empty() && !global_scope {
            enforced.retain(|(_, content, labels)| rule_applies_to(content, labels, project));
        }

        let health = {
            let feedback_mems = sched.api_list_by_labels(&["feedback"], 50);
            let positive_fb = feedback_mems
                .iter()
                .filter(|(_, p)| p.content.contains("highly_relevant"))
                .count();
            let total_fb = feedback_mems.len();
            let enforced_count = enforced.len();
            let high_imp = sched.api_load_context(20);
            let avg_importance = if !high_imp.is_empty() {
                high_imp.iter().map(|(_, s, _, _)| s).sum::<f64>() / high_imp.len() as f64
            } else {
                0.0
            };
            let trend_7d = sched.storage_handle().get_health_trend(168);
            let trend_json: Vec<serde_json::Value> = trend_7d
                .iter()
                .map(|(ts, total, clusters, fb, avg, enf)| {
                    serde_json::json!({
                        "timestamp": ts,
                        "total_memories": total,
                        "clusters": clusters,
                        "feedback_records": fb,
                        "avg_importance": (avg * 100.0).round() / 100.0,
                        "enforced": enf,
                    })
                })
                .collect();
            serde_json::json!({
                "total_memories": stats.tetra_count,
                "clusters": stats.clusters,
                "feedback_records": total_fb,
                "positive_feedback_ratio": if total_fb > 0 { (positive_fb as f64 / total_fb as f64 * 100.0).round() / 100.0 } else { 0.0 },
                "enforced_constraints": enforced_count,
                "avg_importance": (avg_importance * 100.0).round() / 100.0,
                "trend_7d": trend_json,
            })
        };

        if !task.is_empty() {
            let query = if project.is_empty() {
                task.to_string()
            } else {
                format!("{} {}", project, task)
            };

            let intent = crate::engine::retrieval::RetrievalEngine::parse_intent(&query);

            let mut search_results = sched.api_search(&query, 20).unwrap_or_default();

            if !project.is_empty() && !global_scope {
                search_results.retain(|(_, _, _, p)| in_project(p, project));
            }

            let mut label_results: Vec<(u64, MemoryPayload)> = Vec::new();
            for lbl in &["state", "session-summary", "decision", "pattern"] {
                let ctx_lbl = format!("ctx-{lbl}");
                let items =
                    sched.api_list_by_labels_where(&[*lbl, ctx_lbl.as_str()], 5, is_current);
                for (id, p) in items {
                    if global_scope || project.is_empty() || in_project(&p, project) {
                        label_results.push((id, p));
                    }
                }
            }

            let current_state = label_results
                .iter()
                .find(|(_, p)| has_category(p, "state"))
                .cloned();

            let mut all_memories: Vec<(u64, MemoryPayload)> = Vec::new();
            for (id, _, _, p) in &search_results {
                all_memories.push((*id, p.clone()));
            }
            all_memories.extend(label_results);

            let mut seen = std::collections::HashSet::new();
            all_memories.retain(|(id, _)| seen.insert(*id));

            let narrative = crate::engine::assembler::ContextAssembler::assemble(
                &all_memories,
                &enforced,
                15,
                &intent.primary_intent,
            );

            let task_context: Vec<serde_json::Value> = search_results.iter().take(8).map(|(id, sim, _, p)| {
                serde_json::json!({
                    "id": id,
                    "relevance": (*sim * 100.0).round() / 100.0,
                    "content": truncate_str(&p.content, 200),
                    "labels": p.labels,
                    "importance": (p.importance * 100.0).round() / 100.0,
                    "memory_type": p.memory_type,
                    "feedback_hint": "After using this memory, call feedback_submit with this id to help the system learn"
                })
            }).collect();

            return self.smrp_ok("ctx_load", serde_json::json!({
                "context_loaded": true,
                "mode": "task-aware",
                "task": task,
                "intent_detected": intent.primary_intent,
                "task_context": task_context,
                "current_state": state_json(current_state.as_ref()),
                "assembled_context": narrative,
                "enforced_constraints": enforced.iter().map(|(_, c, l)| serde_json::json!({"content": c, "labels": l})).take(10).collect::<Vec<_>>(),
                "total_memories": stats.tetra_count,
                "system_health": health,
                "space_stats": {
                    "clusters": stats.clusters,
                },
                "project": if project.is_empty() { "global" } else { project },
            }));
        }

        let mut states = sched.api_list_by_labels_where(&["state", "ctx-state"], 15, is_current);
        // a memory is a decision by its own marks (the stamp or the label);
        // a note merely filed under `architecture` is not one, and an old
        // architecture note is the last thing a cold start should be offered
        let mut decisions =
            sched.api_list_by_labels_where(&["decision", "ctx-decision"], 40, is_current);
        let mut patterns = sched.api_list_by_labels_where(
            &["pattern", "convention", "ctx-pattern"],
            40,
            is_current,
        );
        let mut bugs = sched.api_list_by_labels_where(&["bug", "fix"], 40, is_current);
        let mut sessions = sched.api_list_by_labels_where(
            &["session-summary", "ctx-session-summary"],
            40,
            is_current,
        );
        let mut preferences =
            sched.api_list_by_labels_where(&["preference", "ctx-preference"], 40, is_current);

        let filter_project = |items: &mut Vec<(u64, MemoryPayload)>| {
            if project.is_empty() {
                return;
            }
            items.retain(|(_, p)| in_project(p, project));
        };
        filter_project(&mut states);
        filter_project(&mut decisions);
        filter_project(&mut patterns);
        filter_project(&mut bugs);
        filter_project(&mut sessions);
        filter_project(&mut preferences);

        // newest first is how the label index returns them
        let current_state = states.first().cloned();

        // One entry of the structured lists: the head of the text (the whole
        // of it is one lookup away), the entry's age, and whether it is too
        // old to speak for the project any more.
        fn entry(
            id: u64,
            p: &MemoryPayload,
            max_chars: usize,
            trim_stale: bool,
        ) -> serde_json::Value {
            let stale = is_stale(p);
            serde_json::json!({
                "id": id,
                "content": head(&p.content, shown_chars(p, max_chars, trim_stale)),
                "labels": &p.labels,
                "timestamp": p.timestamp,
                "age_days": age_days(p),
                "stale": stale,
            })
        }
        let list = |items: &[(u64, MemoryPayload)], max_chars: usize| -> Vec<serde_json::Value> {
            items
                .iter()
                .take(10)
                .map(|(id, p)| entry(*id, p, max_chars, true))
                .collect()
        };
        let build = |max_chars: usize| -> Vec<serde_json::Value> {
            let mut sections: Vec<serde_json::Value> = Vec::new();
            let mut add = |name: &'static str, items: Vec<serde_json::Value>| {
                if !items.is_empty() {
                    sections.push(serde_json::json!({"category": name, "items": items}));
                }
            };
            // the state that speaks for the project now is read in full; an
            // older one keeps a head like everything else that no longer does
            let states: Vec<serde_json::Value> = states
                .iter()
                .take(10)
                .map(|(id, p)| entry(*id, p, STATE_CHARS, true))
                .collect();
            add("state", states);
            add("decisions", list(&decisions, max_chars));
            add("patterns", list(&patterns, max_chars));
            add("bugs", list(&bugs, max_chars));
            add("sessions", list(&sessions, max_chars));
            add("preferences", list(&preferences, max_chars));
            sections
        };
        // The lists are cut shorter until all of them fit a reply an agent can
        // read to the end: one long report must not push the rest off the page.
        let mut sections = build(ENTRY_CHARS);
        for max_chars in [ENTRY_CHARS / 2, ENTRY_CHARS / 4, ENTRY_CHARS / 8] {
            if serde_json::to_vec(&sections).is_ok_and(|v| v.len() <= SECTION_BUDGET_BYTES) {
                break;
            }
            sections = build(max_chars);
        }

        let high_priority: Vec<serde_json::Value> = sched
            .api_load_context(10)
            .into_iter()
            .map(|(id, score, preview, labels)| {
                serde_json::json!({"id": id, "importance_score": (score * 100.0).round() / 100.0, "preview": preview, "labels": labels})
            })
            .collect();

        self.smrp_ok(
            "ctx_load",
            serde_json::json!({
                "context_loaded": true,
                "mode": "general",
                "current_state": state_json(current_state.as_ref()),
                "sections": sections,
                "high_priority_memories": high_priority,
                "total_memories": stats.tetra_count,
                "system_health": health,
                "space_stats": {
                    "clusters": stats.clusters,
                },
                "project": if project.is_empty() { "global" } else { project },
            }),
        )
    }

    pub(in crate::engine::mcp) fn tool_ctx_save(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let summary = args["summary"].as_str().unwrap_or("");
        if summary.is_empty() {
            return self.smrp_err("ctx_save", 400, "summary is required");
        }
        let category_raw = args["category"].as_str().unwrap_or("");
        let project = args["project"].as_str().unwrap_or("");
        let details = args["details"].as_str().unwrap_or("");

        // 自动分类：若用户未提供 category，从 summary 内容推断
        let category = if category_raw.is_empty() {
            Self::infer_category(summary)
        } else {
            // 验证用户提供的 category，规范化到已知集合
            let c = category_raw.trim().to_lowercase();
            const VALID: &[&str] = &[
                "state",
                "decision",
                "pattern",
                "finding",
                "preference",
                "session-summary",
                "bug",
                "fix",
            ];
            if VALID.contains(&c.as_str()) {
                c
            } else {
                // 未知类别：保留原值但附加前缀以便后续审查
                format!("custom:{}", sanitize_label(&c))
            }
        };

        let mut content_parts = vec![format!("[{}]", category)];
        if !project.is_empty() {
            content_parts.push(format!("project: {}", project));
        }
        content_parts.push(summary.to_string());
        if !details.is_empty() {
            content_parts.push(format!("details: {}", details));
        }
        let content = content_parts.join(" | ");

        let mut labels = ctx_save_labels(&category);
        if !project.is_empty() {
            labels.push(sanitize_label(project));
        }

        let echo = self.create_echo_as(
            "ctx_save",
            &content,
            labels,
            serde_json::json!({"category": category, "auto_classified": category_raw.is_empty()}),
            category == "state",
        );
        if category == "state" {
            self.retire_previous_states(echo, project)
        } else {
            echo
        }
    }

    /// After a state record is stored, every other current state of the same
    /// scope gives way to it. Reports the retired ids alongside the echo.
    fn retire_previous_states(
        &self,
        mut echo: serde_json::Value,
        project: &str,
    ) -> serde_json::Value {
        let Some(new_id) = echo["data"]["id"].as_u64() else {
            return echo;
        };
        let mut retired = Vec::new();
        for (id, p) in self
            .engine
            .scheduler()
            .api_list_by_labels(&["state", "ctx-state"], 100)
        {
            if id == new_id || is_retired(&p) || !same_state_scope(&p, project) {
                continue;
            }
            let mut labels = p.labels.clone();
            labels.push("superseded".to_string());
            match self.replace_labels(id, labels) {
                Ok(()) => retired.push(id),
                Err(e) => tracing::warn!("[ctx_save] previous state #{} left current: {}", id, e),
            }
        }
        echo["data"]["superseded_states"] = serde_json::json!(retired);
        echo
    }

    /// Swap a memory's label set everywhere it is kept: space, storage, label index.
    fn replace_labels(&self, id: u64, new_labels: Vec<String>) -> Result<(), String> {
        let space = self.engine.space();
        let old_labels = space
            .get_tetrahedron(id)
            .map(|t| t.data.labels.clone())
            .unwrap_or_default();
        space.update_labels(id, new_labels.clone())?;
        if let Err(e) = self
            .engine
            .scheduler
            .storage_handle()
            .update_labels(id, &new_labels)
        {
            let _ = space.update_labels(id, old_labels);
            return Err(e);
        }
        self.engine
            .scheduler
            .gateway_handle()
            .update_label_index(id, &old_labels, &new_labels);
        Ok(())
    }

    /// 从 summary 内容推断类别（无需 LLM 的轻量启发式）
    pub(in crate::engine::mcp) fn infer_category(summary: &str) -> String {
        let lower = summary.to_lowercase();
        // 按优先级匹配关键词
        if lower.contains("决定")
            || lower.contains("选择")
            || lower.contains("采用")
            || lower.contains("decided")
            || lower.contains("chose")
            || lower.contains("adopted")
            || lower.contains("will use")
            || lower.contains("改为")
            || lower.contains("切换到")
        {
            "decision".into()
        } else if lower.contains("bug")
            || lower.contains("错误")
            || lower.contains("崩溃")
            || lower.contains("crash")
            || lower.contains("panic")
            || lower.contains("失败")
        {
            if lower.contains("修复") || lower.contains("fixed") || lower.contains("解决") {
                "fix".into()
            } else {
                "bug".into()
            }
        } else if lower.contains("偏好")
            || lower.contains("习惯")
            || lower.contains("喜欢")
            || lower.contains("prefer")
            || lower.contains("always use")
            || lower.contains("不要用")
        {
            "preference".into()
        } else if lower.contains("模式")
            || lower.contains("惯例")
            || lower.contains("约定")
            || lower.contains("pattern")
            || lower.contains("convention")
            || lower.contains("idiom")
        {
            "pattern".into()
        } else {
            "finding".into()
        }
    }

    pub(in crate::engine::mcp) fn tool_session_summary(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let accomplished = args["accomplished"].as_str().unwrap_or("");
        let next_steps = args["next_steps"].as_str().unwrap_or("");
        if accomplished.is_empty() || next_steps.is_empty() {
            return self.smrp_err(
                "session_summary",
                400,
                "accomplished and next_steps are required",
            );
        }
        let blockers = args["blockers"].as_str().unwrap_or("");
        let project = args["project"].as_str().unwrap_or("");

        let mut content_parts = vec!["[session]".to_string()];
        content_parts.push(format!("accomplished: {}", accomplished));
        content_parts.push(format!("next_steps: {}", next_steps));
        if !blockers.is_empty() {
            content_parts.push(format!("blockers: {}", blockers));
        }
        if !project.is_empty() {
            content_parts.push(format!("project: {}", project));
        }
        let content = content_parts.join(" | ");

        let mut labels = vec!["session-summary".to_string()];
        if !project.is_empty() {
            labels.push(sanitize_label(project));
        }

        self.create_echo(
            "session_summary",
            &content,
            labels,
            serde_json::json!({"accomplished": accomplished}),
        )
    }

    pub(in crate::engine::mcp) fn tool_context_observe(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let context = args["context"].as_str().unwrap_or("");
        if context.is_empty() {
            return self.smrp_err("context_observe", 400, "context is required");
        }
        let context = if context.len() > 50000 {
            truncate_str(context, 50000)
        } else {
            context
        };
        let project = args["project"].as_str().unwrap_or("");
        let role = args["role"].as_str().unwrap_or("coding");

        let extractions = extract_context_memories(context, project, role);

        if extractions.is_empty() {
            return self.smrp_ok(
                "context_observe",
                serde_json::json!({
                    "status": "observed",
                    "memories_created": 0,
                    "message": "no extractable memories found in this context"
                }),
            );
        }

        let mut created: Vec<serde_json::Value> = Vec::new();
        let mut skipped: usize = 0;

        for ext in &extractions {
            let check_query = &ext.content.chars().take(100).collect::<String>();
            let is_dup = match self.engine.scheduler.api_search(check_query, 3) {
                Ok(results) => results.iter().any(|(_, sim, _, payload)| {
                    if *sim > 0.85 {
                        let overlap = ext.content.chars().take(60).collect::<String>();
                        payload.content.contains(&overlap)
                    } else {
                        false
                    }
                }),
                Err(_) => false,
            };

            if is_dup {
                skipped += 1;
                continue;
            }

            // 配额检查(批量工具每条检查,与 REST 对等,B1修复)
            if self.check_quota("context_observe").is_err() {
                // 配额耗尽:已创建的保留,剩余跳过,返回部分结果
                break;
            }

            match self
                .engine
                .scheduler
                .api_create_memory(&ext.content, ext.labels.clone())
            {
                Ok((id, _)) => {
                    created.push(serde_json::json!({
                        "id": id,
                        "category": ext.category,
                        "preview": ext.content.chars().take(80).collect::<String>(),
                    }));
                }
                Err(_) => {
                    self.rollback_quota(false); // 创建失败回滚
                    skipped += 1;
                }
            }
        }

        self.smrp_ok(
            "context_observe",
            serde_json::json!({
                "status": "observed",
                "memories_created": created.len(),
                "duplicates_skipped": skipped,
                "memories": created,
            }),
        )
    }

    /// 名字是账户唯一的身份信息: 只需要 name, 随时可改。
    pub(in crate::engine::mcp) fn tool_identity_confirm(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let name = args["name"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() {
            return self.smrp_err("identity_confirm", 400, "name is required");
        }
        if let Err(e) = self.engine.set_identity_name(name.clone()) {
            return self.smrp_err("identity_confirm", 500, &e);
        }
        self.smrp_ok(
            "identity_confirm",
            serde_json::json!({"status": "confirmed", "identity": {"name": name}}),
        )
    }

    // ── P4: 新增 MCP 工具 ──

    pub(in crate::engine::mcp) fn tool_session_list(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let limit = args["limit"].as_u64().unwrap_or(10).min(200) as usize;
        let sessions = self.engine.scheduler().api_list_by_labels_where(
            &["session-summary", "ctx-session-summary"],
            limit,
            is_current,
        );
        let session_data: Vec<serde_json::Value> = sessions
            .iter()
            .map(|(id, p)| {
                serde_json::json!({
                    "id": id,
                    "content": head(&p.content, shown_chars(p, SESSION_LIST_CHARS, true)),
                    "labels": &p.labels,
                    "timestamp": p.timestamp,
                    "age_days": age_days(p),
                    "stale": is_stale(p),
                })
            })
            .collect();
        self.smrp_ok(
            "session_list",
            serde_json::json!({
                "sessions": session_data.len(),
                "items": session_data,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem(content: &str, labels: &[&str]) -> MemoryPayload {
        MemoryPayload {
            content: content.to_string(),
            labels: labels.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_rule_that_names_a_project_is_that_projects_alone() {
        let own = "[pattern] | project: Epicode | rule: one writer";
        let other = "[pattern] | project: 智税云 | rule: heartbeat";
        let free = "[pattern] | rule: commit small";
        assert!(rule_applies_to(own, &[], "Epicode"));
        assert!(rule_applies_to(own, &[], "epicode"));
        assert!(!rule_applies_to(other, &[], "Epicode"));
        assert!(rule_applies_to(free, &[], "Epicode"));
        assert!(!rule_applies_to(
            "anything",
            &["enforced".to_string(), "project:Other".to_string()],
            "Epicode"
        ));
        assert!(rule_applies_to(
            "anything",
            &["enforced".to_string(), "project:Epicode".to_string()],
            "Epicode"
        ));
    }

    #[test]
    fn saved_entries_carry_the_label_the_loaders_look_up() {
        assert_eq!(
            ctx_save_labels("decision"),
            vec!["ctx-decision", "decision"]
        );
        assert_eq!(ctx_save_labels("state"), vec!["ctx-state", "state"]);
        assert_eq!(ctx_save_labels("custom:foo"), vec!["ctx-custom:foo"]);
    }

    #[test]
    fn a_state_belongs_to_the_scope_it_names() {
        let scoped = mem(
            "[state] | project: Epicode | v3 is live",
            &["ctx-state", "state", "Epicode"],
        );
        let unscoped = mem("[state] | v3 is live", &["ctx-state", "state"]);
        assert!(same_state_scope(&scoped, "Epicode"));
        assert!(same_state_scope(&scoped, "epicode"));
        assert!(!same_state_scope(&scoped, "Other"));
        assert!(!same_state_scope(&scoped, ""));
        assert!(same_state_scope(&unscoped, ""));
        assert!(!same_state_scope(&unscoped, "Epicode"));
    }

    #[test]
    fn a_project_is_recognized_however_it_is_spelled() {
        let by_text = mem("[decision] | project: epicode | one writer", &["decision"]);
        let by_label = mem("one writer", &["decision", "Epicode"]);
        assert!(in_project(&by_text, "Epicode"));
        assert!(in_project(&by_label, "epicode"));
        assert!(!in_project(&by_text, "Other"));
    }

    #[test]
    fn the_head_of_a_text_is_counted_in_characters() {
        assert_eq!(head("short", 10), "short");
        assert_eq!(head("abcdef", 3), "abc…");
        assert_eq!(head("记忆操作系统", 4), "记忆操作…");
    }

    #[test]
    fn what_no_longer_speaks_for_the_project_keeps_only_a_head() {
        let old = MemoryPayload {
            timestamp: chrono::Utc::now().timestamp() - 40 * 86400,
            ..mem("we chose x", &["decision"])
        };
        assert_eq!(shown_chars(&old, 800, true), 200);
        assert_eq!(shown_chars(&old, 120, true), 120);
        assert_eq!(shown_chars(&old, 800, false), 800);
        let mut current = mem("[decision] | project: Epicode | one writer", &["decision"]);
        current.timestamp = chrono::Utc::now().timestamp();
        assert_eq!(shown_chars(&current, 800, true), 800);
    }

    #[test]
    fn an_old_state_keeps_a_head_the_current_one_is_read_in_full() {
        let mut old = mem(
            "[state] | project: Epicode | v2 is live",
            &["ctx-state", "state"],
        );
        old.timestamp = chrono::Utc::now().timestamp() - 10 * 86400;
        let mut current = mem(
            "[state] | project: Epicode | v3 is live",
            &["ctx-state", "state"],
        );
        current.timestamp = chrono::Utc::now().timestamp();
        assert_eq!(shown_chars(&old, STATE_CHARS, true), STALE_CHARS);
        assert_eq!(shown_chars(&current, STATE_CHARS, true), STATE_CHARS);
    }

    #[test]
    fn projects_are_counted_over_their_whole_scope() {
        let memories = vec![
            (
                1,
                mem("[decision] | project: Epicode | one writer", &["decision"]),
            ),
            (
                2,
                mem(
                    "a note about epicode filed under a plain label",
                    &["epicode"],
                ),
            ),
            (
                3,
                mem(
                    "[pattern] | project: Epicode | a rule that gave way",
                    &["pattern", "superseded"],
                ),
            ),
            (
                4,
                mem(
                    "[pattern] | project: Other | rule: heartbeat",
                    &["pattern", "project:Other"],
                ),
            ),
            (
                5,
                mem(
                    "[decision] | project: none | no project here",
                    &["decision"],
                ),
            ),
        ];
        assert_eq!(
            project_scope_counts(memories),
            vec![("Epicode".to_string(), 2), ("Other".to_string(), 1)]
        );
    }
}
