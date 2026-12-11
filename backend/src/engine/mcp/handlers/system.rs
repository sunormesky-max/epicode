use super::super::*;

impl McpHandler {
    pub(in crate::engine::mcp) fn tool_feedback_submit(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        const MAX_FEEDBACK_IDS: usize = 32;
        const MAX_CONCEPT_LINKS: usize = 32;

        let mut ids: Vec<u64> = args["memory_ids"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_u64()).collect())
            .unwrap_or_default();
        if ids.is_empty() {
            return self.smrp_err(
                "feedback_submit",
                400,
                "memory_ids is required and must be non-empty",
            );
        }
        ids.truncate(MAX_FEEDBACK_IDS);
        // Stable unique order preserves first-seen ranking from search/recall.
        let mut seen = std::collections::HashSet::new();
        ids.retain(|id| seen.insert(*id));

        let relevance = args["relevance"].as_str().unwrap_or("irrelevant");
        let outcome = args["outcome"].as_str().unwrap_or("no_action_needed");
        let query = args["query"].as_str().unwrap_or("");
        let notes = args["notes"].as_str().unwrap_or("");
        let correction = args["correction"].as_str().unwrap_or("");

        let mass_delta = match relevance {
            "highly_relevant" => 0.15,
            "partially_relevant" => 0.05,
            _ => -0.05,
        };
        let outcome_bonus = match outcome {
            "task_completed" => 0.2,
            "task_partial" => 0.05,
            "task_failed" => -0.1,
            _ => 0.0,
        };

        let importance_delta = match relevance {
            "highly_relevant" => match outcome {
                "task_completed" => 0.3,
                "task_partial" => 0.15,
                _ => 0.1,
            },
            "partially_relevant" => 0.05,
            _ => -0.1,
        };

        let is_correction =
            correction == "outdated" || correction == "incorrect" || correction == "superseded";
        let is_restored = correction == "restored";
        let correction_importance = if is_correction {
            -0.8
        } else if is_restored {
            0.5
        } else {
            0.0
        };

        let total_delta = mass_delta + outcome_bonus;
        let mut affected = 0usize;
        let gateway = self.engine.scheduler.gateway_handle();
        for &id in &ids {
            let Some(before) = self.engine.space.get_tetrahedron(id) else {
                continue;
            };
            let old_labels = before.data.labels.clone();

            let _ = self.engine.space.update_mass(id, total_delta);
            if let Some(t) = self.engine.space.get_tetrahedron(id) {
                let _ = self
                    .engine
                    .scheduler
                    .storage_handle()
                    .update_mass(id, t.mass);
            }

            {
                let base = match self.engine.space.get_tetrahedron(id) {
                    Some(t) => t.data,
                    None => continue,
                };
                let mut payload = base.clone();
                let old_importance = payload.importance;
                let final_delta = importance_delta + correction_importance;
                payload.importance = (old_importance + final_delta)
                    .clamp(crate::engine::governor::IMPORTANCE_FLOOR, 5.0);
                if is_correction && !payload.labels.iter().any(|l| l == "outdated") {
                    payload.labels.push("outdated".to_string());
                }
                if is_restored {
                    payload
                        .labels
                        .retain(|l| l != "outdated" && l != "superseded");
                }
                let labels_changed = payload.labels != old_labels;
                let _ = self.engine.space.patch_payload(id, &base, payload.clone());
                let _ = self
                    .engine
                    .scheduler
                    .storage_handle()
                    .update_importance(id, final_delta);
                // 管道完整性：is_correction 和 is_restored 都改变标签，都需要持久化
                if labels_changed {
                    let _ = self
                        .engine
                        .scheduler
                        .storage_handle()
                        .update_labels(id, &payload.labels);
                    gateway.update_label_index(id, &old_labels, &payload.labels);
                }
                gateway.mark_dirty(id);
                tracing::info!(
                    "[Feedback] id={} importance {:.2} -> {:.2}{}",
                    id,
                    old_importance,
                    payload.importance,
                    if is_correction {
                        " [CORRECTED-outdated]"
                    } else {
                        ""
                    }
                );
            }

            affected += 1;
        }

        // Retrieval-quality → graph: co-retrieved highly_relevant memories reinforce
        // existing edges or form a light SimilarTo bridge so next PPR/multi_hop prefers them.
        let mut edges_reinforced = 0usize;
        let mut edges_created = 0usize;
        if matches!(relevance, "highly_relevant" | "partially_relevant") && ids.len() >= 2 {
            let kg = self.engine.scheduler.kg_handle();
            let strength = if relevance == "highly_relevant" {
                0.65
            } else {
                0.45
            };
            let mut pairs: Vec<(u64, u64)> = Vec::new();
            for w in ids.windows(2) {
                pairs.push((w[0], w[1]));
            }
            // Dense clique only for small result sets to keep O(n^2) bounded.
            if ids.len() <= 5 {
                for i in 0..ids.len() {
                    for j in (i + 1)..ids.len() {
                        let a = ids[i];
                        let b = ids[j];
                        if !pairs
                            .iter()
                            .any(|(x, y)| (*x == a && *y == b) || (*x == b && *y == a))
                        {
                            pairs.push((a, b));
                        }
                    }
                }
            }
            let before_hits: std::collections::HashMap<(u64, u64), u16> = kg
                .all_relations()
                .into_iter()
                .map(|r| {
                    let key = if r.source < r.target {
                        (r.source, r.target)
                    } else {
                        (r.target, r.source)
                    };
                    (key, r.hits)
                })
                .collect();
            for &(a, b) in &pairs {
                if a == b {
                    continue;
                }
                if self.engine.space.get_tetrahedron(a).is_none()
                    || self.engine.space.get_tetrahedron(b).is_none()
                {
                    continue;
                }
                let key = if a < b { (a, b) } else { (b, a) };
                let existed = before_hits.contains_key(&key);
                if existed {
                    kg.reinforce_edges(&[(a, b)]);
                    edges_reinforced += 1;
                } else {
                    kg.add_relation(
                        a,
                        b,
                        crate::engine::knowledge::RelationType::SimilarTo,
                        strength,
                    );
                    edges_created += 1;
                }
            }
        }

        if !notes.is_empty() || !query.is_empty() {
            let feedback_content = format!(
                "[feedback] query: {} | relevance: {} | outcome: {} | correction: {} | notes: {} | affected_ids: {:?}",
                query, relevance, outcome, correction, notes, ids
            );
            let labels = vec!["feedback".to_string(), "agent-signal".to_string()];
            if let Err(e) = self
                .engine
                .scheduler
                .api_create_memory(&feedback_content, labels)
            {
                tracing::debug!("[MCP] feedback memory creation failed: {}", e);
            }
        }

        tracing::info!(
            "[Feedback] relevance={} outcome={} ids={:?} mass_delta={:.3} importance_delta={:.3} affected={} edges_reinforced={} edges_created={}",
            relevance, outcome, ids, total_delta, importance_delta, affected, edges_reinforced, edges_created
        );

        // concept_link — schema uses from_id/to_id; accept legacy a/b for compatibility.
        let mut links_formed = 0usize;
        if let Some(links) = args["concept_links"].as_array() {
            for link in links.iter().take(MAX_CONCEPT_LINKS) {
                let id_a = link["from_id"].as_u64().or_else(|| link["a"].as_u64());
                let id_b = link["to_id"].as_u64().or_else(|| link["b"].as_u64());
                let relation = link["relation"].as_str().unwrap_or("similar");
                if let (Some(a), Some(b)) = (id_a, id_b) {
                    if a != b
                        && self.engine.space.get_tetrahedron(a).is_some()
                        && self.engine.space.get_tetrahedron(b).is_some()
                    {
                        let rel_type = match relation {
                            "contradicts" => crate::engine::knowledge::RelationType::Contradicts,
                            "precedes" => crate::engine::knowledge::RelationType::Precedes,
                            "contains" => crate::engine::knowledge::RelationType::Contains,
                            "related" => crate::engine::knowledge::RelationType::Related,
                            _ => crate::engine::knowledge::RelationType::SimilarTo,
                        };
                        tracing::info!("[Feedback] concept_link: {} --{:?}--> {}", a, rel_type, b);
                        self.engine
                            .scheduler
                            .kg_handle()
                            .add_relation(a, b, rel_type, 0.8);
                        links_formed += 1;
                    }
                }
            }
        }

        // design-draft §b: link feedback to the recall it answers; split surfaced vs adopted.
        let mut recall_ids: Vec<String> = Vec::new();
        if let Some(rid) = args.get("recall_id").and_then(|v| v.as_str()) {
            if !rid.trim().is_empty() {
                recall_ids.push(rid.trim().to_string());
            }
        }
        let returned_ids = self.engine.storage.recall_returned_ids(&recall_ids);
        let returned_set: std::collections::HashSet<u64> = returned_ids.iter().copied().collect();
        let surfaced: Vec<u64> = ids
            .iter()
            .copied()
            .filter(|id| returned_set.contains(id))
            .collect();
        let is_relevant = matches!(relevance, "highly_relevant" | "partially_relevant");
        let adopted: Vec<u64> = if is_relevant { ids.clone() } else { Vec::new() };
        let payload = serde_json::json!({
            "relevance": relevance,
            "outcome": outcome,
            "memory_ids": ids,
            "correction": if correction.is_empty() { serde_json::Value::Null } else { serde_json::json!(correction) },
            "notes_present": !notes.is_empty(),
        });
        self.log_outcome_event("feedback", &recall_ids, &surfaced, &adopted, &payload);

        self.smrp_ok(
            "feedback_submit",
            serde_json::json!({
                "status": "recorded",
                "affected_memories": affected,
                "mass_adjustment": total_delta,
                "importance_adjustment": importance_delta,
                "feedback_learned": !notes.is_empty() || !query.is_empty(),
                "concept_links_formed": links_formed,
                "edges_reinforced": edges_reinforced,
                "edges_created": edges_created,
                "recall_ids": recall_ids,
                "surfaced_ids": surfaced,
                "adopted_ids": adopted,
            }),
        )
    }

    pub(in crate::engine::mcp) fn tool_enforced_rules(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let project = args["project"].as_str().unwrap_or("");
        let rules = self.engine.scheduler().api_get_enforced_rules();
        let filtered: Vec<serde_json::Value> = rules.into_iter()
            .filter(|(_, content, labels)| {
                if project.is_empty() { return true; }
                labels.iter().any(|l| l.contains(project)) || content.contains(project)
            })
            .map(|(id, content, labels)| {
                serde_json::json!({"id": id, "pattern": content, "labels": labels})
            })
            .collect();
        let count = filtered.len();
        self.smrp_ok("enforced_rules", serde_json::json!({
            "rules": filtered,
            "count": count,
            "warning": "These rules are ENFORCED and MUST be followed as hard constraints. Inject them into system prompts as mandatory requirements."
        }))
    }

    pub(in crate::engine::mcp) fn tool_project_list(&self) -> serde_json::Value {
        let projects = super::io::project_scope_counts(
            self.engine
                .space()
                .all_tetrahedrons()
                .into_iter()
                .map(|t| (t.id, t.data)),
        );
        let items: Vec<serde_json::Value> = projects
            .into_iter()
            .map(|(name, count)| serde_json::json!({"project": name, "memory_count": count}))
            .collect();
        self.smrp_ok(
            "project_list",
            serde_json::json!({
                "projects": items,
                "total": items.len()
            }),
        )
    }

    pub(in crate::engine::mcp) fn tool_embedding_diagnostic(&self) -> serde_json::Value {
        let tetras = self.engine.space().all_tetrahedrons();
        let total = tetras.len();
        let mut dim_counts: std::collections::HashMap<usize, usize> =
            std::collections::HashMap::new();
        let mut stale_ids: Vec<u64> = Vec::new();
        let mut zero_dim_ids: Vec<u64> = Vec::new();

        for t in &tetras {
            let dim = t.data.embedding.len();
            *dim_counts.entry(dim).or_insert(0) += 1;
            if dim != 0 && dim != crate::engine::vector::EMBEDDING_DIM {
                stale_ids.push(t.id);
            }
            if dim == 0 {
                zero_dim_ids.push(t.id);
            }
        }

        let correct = *dim_counts
            .get(&crate::engine::vector::EMBEDDING_DIM)
            .unwrap_or(&0);
        let empty = *dim_counts.get(&0).unwrap_or(&0);
        let stale = total - correct - empty;

        let status = if stale > 0 {
            "action_needed"
        } else if empty > 0 {
            "degraded"
        } else {
            "healthy"
        };

        let recommendation = if stale > 0 {
            "Call embedding_migrate to re-embed stale memories with the current model"
        } else if empty > 0 {
            "Some memories have no embedding (dim=0) and are invisible to vector search. Call embedding_migrate to generate embeddings."
        } else {
            "All embeddings are up to date"
        };

        self.smrp_ok(
            "embedding_diagnostic",
            serde_json::json!({
                "total_memories": total,
                "correct_dim": correct,
                "expected_dim": crate::engine::vector::EMBEDDING_DIM,
                "stale_embeddings": stale,
                "no_embedding": empty,
                "zero_dim_ids": zero_dim_ids.iter().take(50).collect::<Vec<_>>(),
                "zero_dim_count": zero_dim_ids.len(),
                "dimension_breakdown": dim_counts.into_iter()
                    .map(|(dim, count)| serde_json::json!({"dim": dim, "count": count}))
                    .collect::<Vec<_>>(),
                "stale_ids": stale_ids.iter().take(50).collect::<Vec<_>>(),
                "stale_id_count": stale_ids.len(),
                "status": status,
                "recommendation": recommendation,
            }),
        )
    }

    pub(in crate::engine::mcp) fn tool_embedding_migrate(&self) -> serde_json::Value {
        let tetras = self.engine.space().all_tetrahedrons();
        let stale_count = tetras
            .iter()
            .filter(|t| {
                let dim = t.data.embedding.len();
                dim != 0 && dim != crate::engine::vector::EMBEDDING_DIM
            })
            .count();

        if stale_count == 0 {
            return self.smrp_ok("embedding_migrate", serde_json::json!({
                "status": "ok", "message": "No stale embeddings found. All memories are up to date.", "migrated": 0,
            }));
        }

        tracing::info!(
            "[MCP] embedding_migrate: re-embedding {} stale memories",
            stale_count
        );

        match self.engine.reindex_embeddings() {
            Ok(updated) => self.smrp_ok("embedding_migrate", serde_json::json!({
                "status": "success", "migrated": updated, "total_before": tetras.len(),
                "message": format!("Re-embedded {} memories with bge-m3 ({}-dim)", updated, crate::engine::vector::EMBEDDING_DIM),
            })),
            Err(e) => self.smrp_err("embedding_migrate", 500, &format!("Migration failed: {}", e)),
        }
    }
}
