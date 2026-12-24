use crate::domain::tetra::MemoryPayload;
use std::collections::HashSet;

pub struct ContextAssembler;

/// A state record older than this is flagged as stale when it is loaded.
pub const STATE_STALE_DAYS: i64 = 7;
/// A session summary older than this no longer says where the work stands.
pub const SESSION_STALE_DAYS: i64 = 7;
/// A decision, or a pattern, that was merely observed along the way and not
/// saved as knowledge speaks for the project this long.
const DECISION_DAYS: i64 = 14;
const PATTERN_DAYS: i64 = 30;

/// The categories the write tools stamp at the head of what they store.
const CATEGORY_STAMPS: &[&str] = &[
    "state",
    "decision",
    "pattern",
    "preference",
    "finding",
    "session-summary",
    "session",
    "bug",
    "fix",
];

#[derive(PartialEq, Eq, Hash, Clone, Copy)]
enum SectionKind {
    CurrentState,
    LatestSession,
    ProjectContext,
    ActiveDecisions,
    UserPreferences,
    Constraints,
    KnownPatterns,
    KnownBlockers,
}

impl SectionKind {
    fn priority(&self, intent: &str) -> u32 {
        match self {
            Self::CurrentState => 200,
            Self::LatestSession => match intent {
                "temporal" => 100,
                _ => 90,
            },
            Self::ProjectContext => 80,
            Self::ActiveDecisions => match intent {
                "decision" | "comparison" | "architecture" => 95,
                "fix" => 50,
                _ => 70,
            },
            Self::UserPreferences => match intent {
                "general" | "" => 75,
                _ => 45,
            },
            Self::Constraints => match intent {
                "pattern" | "fix" => 85,
                _ => 60,
            },
            Self::KnownPatterns => match intent {
                "pattern" | "fix" | "performance" => 90,
                _ => 50,
            },
            Self::KnownBlockers => match intent {
                "fix" => 95,
                _ => 40,
            },
        }
    }
}

struct Section {
    kind: SectionKind,
    title: String,
    body: String,
    token_estimate: usize,
}

impl ContextAssembler {
    pub fn assemble(
        memories: &[(u64, MemoryPayload)],
        enforced: &[(u64, String, Vec<String>)],
        limit: usize,
        intent: &str,
    ) -> String {
        let now = chrono::Utc::now().timestamp();
        let token_budget = limit * 180;

        let mut current_state: Option<&(u64, MemoryPayload)> = None;
        let mut latest_session: Option<&(u64, MemoryPayload)> = None;
        let mut recent_decisions: Vec<&(u64, MemoryPayload)> = Vec::new();
        let mut patterns: Vec<&(u64, MemoryPayload)> = Vec::new();
        let mut project_ctx: Vec<&(u64, MemoryPayload)> = Vec::new();
        let mut constraints: Vec<String> = Vec::new();
        let mut blockers: Vec<&(u64, MemoryPayload)> = Vec::new();
        let mut preferences: Vec<&(u64, MemoryPayload)> = Vec::new();

        for m in memories {
            if is_retired(&m.1) {
                continue;
            }
            let labels: HashSet<&str> = m.1.labels.iter().map(|s| s.as_str()).collect();

            if has_category(&m.1, "state")
                && (current_state.is_none() || m.1.timestamp > current_state.unwrap().1.timestamp)
            {
                current_state = Some(m);
            }
            // only a summary that still says where the work stands
            if (has_category(&m.1, "session-summary") || labels.contains("session"))
                && !is_stale(&m.1)
                && (latest_session.is_none() || m.1.timestamp > latest_session.unwrap().1.timestamp)
            {
                latest_session = Some(m);
            }
            if has_category(&m.1, "decision") && !is_stale(&m.1) {
                recent_decisions.push(m);
            }
            if has_category(&m.1, "pattern") && !is_stale(&m.1) {
                patterns.push(m);
            }
            if labels.contains("project-context") || labels.contains("architecture") {
                project_ctx.push(m);
            }
            if labels.contains("bug") || labels.contains("bugfix") {
                let lower = m.1.content.to_lowercase();
                if lower.contains("blocked")
                    || lower.contains("阻塞")
                    || lower.contains("unresolved")
                    || lower.contains("未解决")
                    || lower.contains("todo")
                    || lower.contains("pending")
                    || lower.contains("not working")
                    || lower.contains("crash")
                {
                    blockers.push(m);
                }
            }
            if has_category(&m.1, "preference") {
                preferences.push(m);
            }
        }

        for (_id, content, _labels) in enforced {
            constraints.push(content.clone());
        }

        recent_decisions.sort_by_key(|b| std::cmp::Reverse(b.1.timestamp));
        patterns.sort_by_key(|b| std::cmp::Reverse(b.1.timestamp));

        let mut used_ids: HashSet<u64> = HashSet::new();
        // The enforced rules get a section of their own; they are not repeated
        // as patterns.
        for (id, _, _) in enforced {
            used_ids.insert(*id);
        }
        let mut sections: Vec<Section> = Vec::new();

        // Build sections with dedup tracking
        if let Some(state) = current_state {
            used_ids.insert(state.0);
            let age_hours = (now - state.1.timestamp) / 3600;
            let mut title = format!("## Current State ({}", format_time_ago(age_hours));
            if age_hours >= 24 * STATE_STALE_DAYS {
                title.push_str(" — stale, refresh it with ctx_save category=state");
            }
            title.push(')');
            sections.push(Section {
                kind: SectionKind::CurrentState,
                title,
                body: truncate(&state.1.content, 1600),
                token_estimate: estimate_tokens(&state.1.content, 1600),
            });
        }

        if let Some(session) = latest_session {
            used_ids.insert(session.0);
            let age_hours = (now - session.1.timestamp) / 3600;
            sections.push(Section {
                kind: SectionKind::LatestSession,
                title: format!("## Latest Session ({})", format_time_ago(age_hours)),
                body: truncate(&session.1.content, 800),
                token_estimate: estimate_tokens(&session.1.content, 800),
            });
        }

        // A current state already says what the project looks like. Without
        // one, fall back to the first architecture-tagged memory — which is
        // only as current as the last time someone wrote one.
        if !project_ctx.is_empty() && current_state.is_none() {
            let ctx = project_ctx[0];
            if !used_ids.contains(&ctx.0) {
                used_ids.insert(ctx.0);
                sections.push(Section {
                    kind: SectionKind::ProjectContext,
                    title: "## Project Context".to_string(),
                    body: truncate(&ctx.1.content, 600),
                    token_estimate: estimate_tokens(&ctx.1.content, 600),
                });
            }
        }

        if !recent_decisions.is_empty() {
            let mut body = String::new();
            for d in recent_decisions.iter().take(8) {
                if used_ids.contains(&d.0) {
                    continue;
                }
                used_ids.insert(d.0);
                let line = if let Some(ref r) = d.1.rationale {
                    format!(
                        "\n- {} — why: {}",
                        truncate(&d.1.content, 120),
                        truncate(r, 80)
                    )
                } else {
                    format!("\n- {}", truncate(&d.1.content, 150))
                };
                body.push_str(&line);
            }
            if !body.is_empty() {
                let tokens = body.len() / 4;
                sections.push(Section {
                    kind: SectionKind::ActiveDecisions,
                    title: "## Active Decisions".to_string(),
                    body,
                    token_estimate: tokens,
                });
            }
        }

        if !preferences.is_empty() {
            let mut body = String::new();
            for p in preferences.iter().take(5) {
                if used_ids.contains(&p.0) {
                    continue;
                }
                used_ids.insert(p.0);
                body.push_str(&format!("\n- {}", truncate(&p.1.content, 120)));
            }
            if !body.is_empty() {
                let tokens = body.len() / 4;
                sections.push(Section {
                    kind: SectionKind::UserPreferences,
                    title: "## User Preferences".to_string(),
                    body,
                    token_estimate: tokens,
                });
            }
        }

        if !constraints.is_empty() {
            let mut body = String::new();
            for c in constraints.iter().take(10) {
                body.push_str(&format!("\n- {}", truncate(c, 150)));
            }
            let tokens = body.len() / 4;
            sections.push(Section {
                kind: SectionKind::Constraints,
                title: "## Hard Constraints (enforced)".to_string(),
                body,
                token_estimate: tokens,
            });
        }

        if !patterns.is_empty() {
            let mut body = String::new();
            for p in patterns.iter().take(6) {
                if used_ids.contains(&p.0) {
                    continue;
                }
                used_ids.insert(p.0);
                body.push_str(&format!("\n- {}", truncate(&p.1.content, 120)));
            }
            if !body.is_empty() {
                let tokens = body.len() / 4;
                sections.push(Section {
                    kind: SectionKind::KnownPatterns,
                    title: "## Known Patterns".to_string(),
                    body,
                    token_estimate: tokens,
                });
            }
        }

        if !blockers.is_empty() {
            let mut body = String::new();
            for b in blockers.iter().take(5) {
                if used_ids.contains(&b.0) {
                    continue;
                }
                used_ids.insert(b.0);
                body.push_str(&format!("\n- {}", truncate(&b.1.content, 120)));
            }
            if !body.is_empty() {
                let tokens = body.len() / 4;
                sections.push(Section {
                    kind: SectionKind::KnownBlockers,
                    title: "## Known Blockers".to_string(),
                    body,
                    token_estimate: tokens,
                });
            }
        }

        // Sort by priority and build output within token budget
        sections.sort_by_key(|s| std::cmp::Reverse(s.kind.priority(intent)));

        let mut output = String::new();
        let mut tokens_used = 0;

        for section in &sections {
            if tokens_used + section.token_estimate > token_budget {
                // Try to fit a truncated version
                let remaining = token_budget.saturating_sub(tokens_used);
                if remaining > 50 {
                    let max_chars = remaining * 4;
                    output.push_str(&section.title);
                    output.push('\n');
                    output.push_str(&truncate(&section.body, max_chars));
                    output.push_str("\n...\n");
                }
                break;
            }
            output.push_str(&section.title);
            output.push('\n');
            output.push_str(&section.body);
            output.push_str("\n\n");
            tokens_used += section.token_estimate;
        }

        output.trim_end().to_string()
    }
}

/// The category a write tool stamped at the head of a memory, if it did.
fn stamped_category(p: &MemoryPayload) -> Option<&'static str> {
    let rest = p.content.strip_prefix('[')?;
    let end = rest.find(']')?;
    let name = &rest[..end];
    CATEGORY_STAMPS.iter().copied().find(|c| *c == name)
}

/// Whether a memory belongs to a category. The stamp settles it: it is written
/// once, with the memory. Labels are not so firm — the write path used to copy
/// a new memory's labels onto similar older ones, and older memories still
/// carry what they got — so they are consulted only for a memory that carries
/// no stamp: by its label, or by the `ctx-` variant of that label (how the
/// context save tool files entries).
pub fn has_category(p: &MemoryPayload, name: &str) -> bool {
    match stamped_category(p) {
        Some(stamped) => stamped == name || (name == "session-summary" && stamped == "session"),
        None => p
            .labels
            .iter()
            .any(|l| l == name || l.strip_prefix("ctx-") == Some(name)),
    }
}

/// A memory that no longer counts: expired, tombstoned, quarantined or marked
/// as replaced or outdated.
pub fn is_retired(p: &MemoryPayload) -> bool {
    p.valid_to.is_some()
        || p.labels
            .iter()
            .any(|l| l == "superseded" || l == "quarantine" || l == "outdated")
}

/// Noise that the "recent" views (`memory_list`, `/v1/timeline`) hide by
/// default: labeled superseded or quarantined, or expired (a `valid_to` that
/// has been reached). Unlike `is_retired`, a `valid_to` still in the future
/// does not hide the memory, because it is valid now.
pub fn is_list_noise(p: &MemoryPayload, now: i64) -> bool {
    p.valid_to.is_some_and(|v| v <= now)
        || p.labels
            .iter()
            .any(|l| l == "superseded" || l == "quarantine")
}

/// Whether a memory was valid at `as_of`: it already existed, and it had not
/// yet been superseded or expired. A `valid_to` after `as_of` still counts as
/// valid at that moment, even if it has since been reached.
pub fn valid_at_as_of(p: &MemoryPayload, as_of: i64) -> bool {
    let from_anchor = if p.valid_from > 0 {
        p.valid_from
    } else {
        p.timestamp
    };
    if from_anchor > as_of {
        return false;
    }
    !matches!(p.valid_to, Some(vt) if vt <= as_of)
}

/// A memory that a current (not `as_of`) search must not return: labeled
/// superseded, or expired (`valid_to` reached). Quarantine is deliberately not
/// part of this check.
pub fn is_superseded_or_expired(p: &MemoryPayload, now: i64) -> bool {
    p.valid_to.is_some_and(|v| v <= now) || p.labels.iter().any(|l| l == "superseded")
}

/// Whether a current (not `as_of`) search may return a memory: no `valid_to`
/// at all (reached or still in the future — the rule every search channel
/// already applied) and neither the `superseded` nor the `quarantine` label.
/// The walks over relations ask this too: what it rejects is not entered, so
/// it takes no answer slot and spends no expansion slot.
pub fn is_search_visible(p: &MemoryPayload) -> bool {
    p.valid_to.is_none()
        && !p
            .labels
            .iter()
            .any(|l| l == "superseded" || l == "quarantine")
}

/// Knowledge saved through the context tools is durable by design; unlike
/// decisions and patterns picked up along the way, it never ages out — here
/// on the read side, and in the consolidation cycle, which does not weigh it
/// down or quarantine it for being old (dream.rs). The `ctx-` label is the
/// first label of an entry the save tool wrote; a copy of it that arrived
/// from a neighbour comes after the memory's own labels.
pub fn is_saved_knowledge(p: &MemoryPayload) -> bool {
    p.labels.first().is_some_and(|l| l.starts_with("ctx-"))
}

/// Knowledge that stays until someone takes it out of the way on purpose: a
/// rule in force, or an entry the context tools saved — a session summary
/// excepted, since it belongs to one session and ages out with it. The write
/// path's word-based contradiction checks (intake.rs, gateway.rs) used to
/// expire any of these as soon as a newer memory that read like a negation
/// resembled it: a rule learned two minutes after a decision retired the
/// decision (2026-12-11), and no tool could bring it back. A label still
/// retires it at once (`is_retired`).
pub fn is_deliberate_knowledge(p: &MemoryPayload) -> bool {
    p.enforced || (is_saved_knowledge(p) && !has_category(p, "session-summary"))
}

/// How many days old a memory is.
pub fn age_days(p: &MemoryPayload) -> i64 {
    (chrono::Utc::now().timestamp() - p.timestamp) / 86400
}

/// Whether a memory is too old to speak for the project: a state record, a
/// session summary (or a memory merely labelled a session), or a decision or a
/// pattern that was not saved as knowledge. What was saved to keep never goes
/// stale this way.
pub fn is_stale(p: &MemoryPayload) -> bool {
    let limit = if has_category(p, "state") {
        STATE_STALE_DAYS
    } else if has_category(p, "session-summary") || p.labels.iter().any(|l| l == "session") {
        SESSION_STALE_DAYS
    } else if is_saved_knowledge(p) {
        return false;
    } else if has_category(p, "decision") {
        DECISION_DAYS
    } else if has_category(p, "pattern") {
        PATTERN_DAYS
    } else {
        return false;
    };
    age_days(p) >= limit
}

fn format_time_ago(age_hours: i64) -> String {
    if age_hours < 1 {
        "just now".to_string()
    } else if age_hours < 24 {
        format!("{}h ago", age_hours)
    } else {
        format!("{}d ago", age_hours / 24)
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        let boundary = s
            .char_indices()
            .take_while(|(i, _)| *i < max)
            .last()
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(max);
        let end = s[..boundary].rfind('\n').unwrap_or(boundary);
        s[..end.min(boundary)].to_string() + "..."
    }
}

fn estimate_tokens(content: &str, max_chars: usize) -> usize {
    let text = if content.len() <= max_chars {
        content
    } else {
        let mut end = max_chars;
        while end > 0 && !content.is_char_boundary(end) {
            end -= 1;
        }
        &content[..end]
    };
    text.len() / 3 + text.chars().filter(|c| c.is_ascii()).count() / 5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tetra::MemoryPayload;

    fn make_mem(id: u64, content: &str, labels: Vec<&str>) -> (u64, MemoryPayload) {
        (
            id,
            MemoryPayload {
                content: content.to_string(),
                content_hash: 0,
                labels: labels.iter().map(|s| s.to_string()).collect(),
                timestamp: chrono::Utc::now().timestamp(),
                aliases: vec![],
                embedding: vec![],
                importance: 1.0,
                enforced: false,
                rationale: None,
                access_count: 0,
                memory_type: None,
                identity_stamp: None,
                source_agent: None,
                ..Default::default()
            },
        )
    }

    #[test]
    fn assemble_basic_sections() {
        let memories = vec![
            make_mem(
                1,
                "Session summary for today: deployed v1.0.0",
                vec!["session-summary"],
            ),
            make_mem(2, "Use nft instead of firewalld", vec!["decision"]),
            make_mem(
                3,
                "Always use atomic replace for deployment",
                vec!["pattern"],
            ),
        ];
        let enforced: Vec<(u64, String, Vec<String>)> = vec![];
        let result = ContextAssembler::assemble(&memories, &enforced, 10, "general");
        assert!(result.contains("Latest Session"));
        assert!(result.contains("Active Decisions"));
        assert!(result.contains("Known Patterns"));
    }

    #[test]
    fn dedup_no_repeat() {
        let mem = make_mem(
            1,
            "Important session + decision hybrid content",
            vec!["session-summary", "decision"],
        );
        let enforced: Vec<(u64, String, Vec<String>)> = vec![];
        let result = ContextAssembler::assemble(&[mem], &enforced, 10, "general");
        let count = result.matches("Important session").count();
        assert!(
            count <= 1,
            "content should not appear more than once, got {} times",
            count
        );
    }

    #[test]
    fn fix_intent_prioritizes_blockers() {
        let session = make_mem(1, "Session summary", vec!["session-summary"]);
        let bug = make_mem(
            2,
            "Bug in deployment — blocked by port 9111 still occupied. Unresolved.",
            vec!["bug"],
        );
        let enforced: Vec<(u64, String, Vec<String>)> = vec![];
        let result = ContextAssembler::assemble(&[session, bug], &enforced, 10, "fix");
        let blocker_pos = result.find("Known Blockers");
        let session_pos = result.find("Latest Session");
        if let (Some(bp), Some(sp)) = (blocker_pos, session_pos) {
            assert!(
                bp < sp,
                "blockers should come before session for fix intent"
            );
        }
    }

    #[test]
    fn truncate_utf8_safe() {
        let chinese = "这是一个中文字符串，用于测试UTF8截断是否安全";
        let truncated = truncate(chinese, 20);
        assert!(!truncated.is_empty());
        for ch in truncated.chars() {
            assert_ne!(ch, '\u{fffd}', "should not contain replacement characters");
        }
    }

    fn make_mem_at(
        id: u64,
        content: &str,
        labels: Vec<&str>,
        age_secs: i64,
    ) -> (u64, MemoryPayload) {
        let (id, mut p) = make_mem(id, content, labels);
        p.timestamp -= age_secs;
        (id, p)
    }

    #[test]
    fn current_state_comes_first_and_replaces_the_old_one() {
        let old = make_mem_at(
            1,
            "[state] | project: Epicode | v2 is live",
            vec!["ctx-state", "state"],
            3 * 86400,
        );
        let new = make_mem(
            2,
            "[state] | project: Epicode | v3 is live",
            vec!["ctx-state", "state"],
        );
        let session = make_mem(
            3,
            "[session] accomplished: x | next_steps: y",
            vec!["session-summary"],
        );
        let result = ContextAssembler::assemble(&[old, session, new], &[], 15, "general");
        assert!(result.starts_with("## Current State"));
        assert!(result.contains("v3 is live"));
        assert!(!result.contains("v2 is live"));
        assert!(result.contains("## Latest Session"));
    }

    #[test]
    fn retired_memories_are_left_out() {
        let (_, expired) = make_mem(1, "expired decision", vec!["decision"]);
        let expired = (
            1,
            MemoryPayload {
                valid_to: Some(1),
                ..expired
            },
        );
        let flagged = make_mem(2, "superseded decision", vec!["decision", "superseded"]);
        let live = make_mem(3, "live decision", vec!["decision"]);
        let result = ContextAssembler::assemble(&[expired, flagged, live], &[], 15, "general");
        assert!(result.contains("live decision"));
        assert!(!result.contains("expired decision"));
        assert!(!result.contains("superseded decision"));
    }

    #[test]
    fn saved_entries_count_by_their_own_labels_and_by_the_content_prefix() {
        // the way ctx_save filed entries before it also wrote the plain label
        let legacy = make_mem(
            1,
            "[decision] | project: Epicode | chose sqlite",
            vec!["ctx-decision", "Epicode"],
        );
        let result = ContextAssembler::assemble(&[legacy], &[], 15, "general");
        assert!(result.contains("Active Decisions"));
        assert!(result.contains("chose sqlite"));
    }

    #[test]
    fn saved_knowledge_does_not_age_out() {
        let saved = make_mem_at(
            1,
            "[decision] | project: Epicode | the scheduler is the only writer",
            vec!["ctx-decision", "decision"],
            40 * 86400,
        );
        let observed = make_mem_at(
            2,
            "we chose x",
            vec!["decision", "auto-extracted"],
            40 * 86400,
        );
        let result = ContextAssembler::assemble(&[saved, observed], &[], 15, "general");
        assert!(result.contains("the scheduler is the only writer"));
        assert!(!result.contains("we chose x"));
    }

    #[test]
    fn a_stale_state_says_so_and_a_stale_session_is_left_out() {
        let state = make_mem_at(
            1,
            "[state] | project: Epicode | v3 is live",
            vec!["state"],
            10 * 86400,
        );
        let old_session = make_mem_at(
            2,
            "[session] accomplished: x | next_steps: y",
            vec!["session-summary"],
            10 * 86400,
        );
        let result =
            ContextAssembler::assemble(&[state.clone(), old_session.clone()], &[], 15, "general");
        assert!(result.contains("## Current State (10d ago — stale"));
        assert!(!result.contains("Latest Session"));

        let fresh_session = make_mem(
            3,
            "[session] accomplished: z | next_steps: ship it",
            vec!["session-summary"],
        );
        let result =
            ContextAssembler::assemble(&[state, old_session, fresh_session], &[], 15, "general");
        assert!(result.contains("## Latest Session (just now)"));
        assert!(result.contains("ship it"));
        assert!(!result.contains("accomplished: x"));
    }

    #[test]
    fn a_memory_merely_labelled_a_session_goes_stale_too() {
        let old = make_mem_at(1, "handover notes", vec!["session"], 10 * 86400);
        assert!(is_stale(&old.1));
        let result = ContextAssembler::assemble(&[old], &[], 15, "general");
        assert!(!result.contains("Latest Session"));
    }

    #[test]
    fn a_tagged_memory_is_not_shown_as_the_identity() {
        let tagged = make_mem(
            1,
            "the project runs on the old architecture",
            vec!["identity", "system"],
        );
        let result = ContextAssembler::assemble(&[tagged], &[], 15, "general");
        assert!(result.is_empty(), "{result}");
    }

    #[test]
    fn category_and_retirement_helpers() {
        let plain = make_mem(1, "x", vec!["decision"]).1;
        let prefixed = make_mem(2, "x", vec!["ctx-decision"]).1;
        let stamped = make_mem(3, "[decision] chose sqlite", vec!["Epicode"]).1;
        let other = make_mem(4, "[decision-extra] x", vec!["ctx-decision-extra"]).1;
        assert!(has_category(&plain, "decision"));
        assert!(has_category(&prefixed, "decision"));
        assert!(has_category(&stamped, "decision"));
        assert!(!has_category(&other, "decision"));
        assert!(!has_category(&plain, "state"));

        assert!(!is_retired(&plain));
        assert!(is_retired(
            &make_mem(5, "x", vec!["decision", "superseded"]).1
        ));
        assert!(is_retired(
            &make_mem(6, "x", vec!["decision", "outdated"]).1
        ));
        let mut expired = plain.clone();
        expired.valid_to = Some(1);
        assert!(is_retired(&expired));
    }

    #[test]
    fn the_stamp_decides_the_category_not_a_label_copied_from_a_neighbour() {
        // the write path copies a new memory's labels onto similar older ones
        let state = make_mem(
            1,
            "[state] | project: Epicode | v3 is live",
            vec!["ctx-state", "state", "ctx-decision", "decision"],
        );
        let ruling = make_mem(
            2,
            "[decision] | project: Epicode | prune the outliers",
            vec!["ctx-decision", "decision", "pattern", "enforced"],
        );
        assert!(has_category(&state.1, "state"));
        assert!(!has_category(&state.1, "decision"));
        assert!(has_category(&ruling.1, "decision"));
        assert!(!has_category(&ruling.1, "pattern"));

        let summary = make_mem(
            3,
            "[session] accomplished: x | next_steps: y",
            vec!["session-summary"],
        );
        assert!(has_category(&summary.1, "session-summary"));

        // a bracketed word that is no category leaves the labels in charge
        let chat = make_mem(4, "[user] we decided on sqlite", vec!["decision"]);
        assert!(has_category(&chat.1, "decision"));
    }

    #[test]
    fn only_the_save_tools_first_label_makes_knowledge_durable() {
        let written = make_mem(
            1,
            "[decision] | project: Epicode | one writer",
            vec!["ctx-decision", "decision"],
        );
        let copied = make_mem(1, "we chose x", vec!["decision", "ctx-decision"]);
        assert!(is_saved_knowledge(&written.1));
        assert!(!is_saved_knowledge(&copied.1));
    }

    #[test]
    fn kept_knowledge_goes_out_of_the_way_only_on_purpose() {
        let (_, written) = make_mem(
            1,
            "[decision] | project: Epicode | one writer",
            vec!["ctx-decision", "decision"],
        );
        let (_, mut rule) = make_mem(
            2,
            "[pattern] | project: Epicode | rule: one writer",
            vec!["pattern", "convention", "enforced"],
        );
        rule.enforced = true;
        let (_, summary) = make_mem(
            3,
            "[session-summary] | project: Epicode | one writer",
            vec!["ctx-session-summary", "session-summary"],
        );
        let (_, picked_up) = make_mem(4, "we chose one writer", vec!["decision"]);
        assert!(is_deliberate_knowledge(&written));
        assert!(is_deliberate_knowledge(&rule));
        // a summary belongs to one session; an ordinary decision was picked up
        // along the way
        assert!(!is_deliberate_knowledge(&summary));
        assert!(!is_deliberate_knowledge(&picked_up));
    }

    #[test]
    fn a_current_state_replaces_the_project_blurb() {
        let state = make_mem(
            1,
            "[state] | project: Epicode | v3 is live",
            vec!["ctx-state", "state"],
        );
        let blurb = make_mem_at(
            2,
            "the project runs on the old architecture",
            vec!["architecture"],
            200 * 86400,
        );
        let with_state = ContextAssembler::assemble(&[state, blurb.clone()], &[], 15, "general");
        assert!(with_state.contains("## Current State"));
        assert!(!with_state.contains("Project Context"));
        assert!(!with_state.contains("old architecture"));

        let without = ContextAssembler::assemble(&[blurb], &[], 15, "general");
        assert!(without.contains("## Project Context"));
    }

    #[test]
    fn staleness_follows_the_category_and_saved_knowledge_is_exempt() {
        let state = make_mem_at(
            1,
            "[state] | project: Epicode | v3 is live",
            vec!["ctx-state", "state"],
            8 * 86400,
        );
        let session = make_mem_at(
            2,
            "[session] accomplished: x | next_steps: y",
            vec!["session-summary"],
            8 * 86400,
        );
        let ruling = make_mem_at(
            3,
            "[decision] | project: Epicode | one writer",
            vec!["ctx-decision", "decision"],
            300 * 86400,
        );
        let observed = make_mem_at(4, "we chose x", vec!["decision"], 20 * 86400);
        let habit = make_mem_at(5, "always run the tests", vec!["pattern"], 40 * 86400);
        let note = make_mem_at(6, "a note", vec!["general"], 900 * 86400);
        assert!(is_stale(&state.1));
        assert!(is_stale(&session.1));
        assert!(!is_stale(&ruling.1));
        assert!(is_stale(&observed.1));
        assert!(is_stale(&habit.1));
        assert!(!is_stale(&note.1));
    }

    #[test]
    fn enforced_rules_are_listed_once() {
        let text = "[pattern] | project: Epicode | rule: one writer";
        let rule = make_mem(1, text, vec!["pattern", "convention", "enforced"]);
        let enforced = vec![(
            1,
            text.to_string(),
            vec!["pattern".to_string(), "enforced".to_string()],
        )];
        let result = ContextAssembler::assemble(&[rule], &enforced, 15, "general");
        assert_eq!(result.matches("one writer").count(), 1);
        assert!(result.contains("## Hard Constraints (enforced)"));
        assert!(!result.contains("## Known Patterns"));
    }
}
