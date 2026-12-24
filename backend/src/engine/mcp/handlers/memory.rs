use super::super::*;

impl McpHandler {
    pub(in crate::engine::mcp) fn tool_memory_create(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let raw = args["content"].as_str().unwrap_or("");
        let content = strip_html(raw);
        if content.trim().is_empty() {
            return self.smrp_err("memory_create", 400, "content is required");
        }
        let char_count = content.chars().count();
        let (content, truncated) = if char_count > 5000 {
            let s: String = content.chars().take(5000).collect();
            (s, true)
        } else {
            (content, false)
        };
        let labels: Vec<String> = args["labels"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        // 配额检查(与 REST check_and_increment_memory 对等,B1修复)
        if let Err(err_resp) = self.check_quota("memory_create") {
            return err_resp;
        }
        match self
            .engine
            .scheduler
            .api_create_memory_full(&content, labels)
        {
            Ok(r) => {
                self.rollback_quota(r.is_new); // dedup 回滚配额
                let preview: String = content.chars().take(200).collect();
                let mut data = crate::engine::smrp::create_data(&self.engine, &r, &preview);
                if truncated {
                    data["warning"] = serde_json::json!(format!(
                        "content truncated from {} to 5000 characters",
                        char_count
                    ));
                }
                self.smrp_ok("memory_create", data)
            }
            Err(e) => {
                self.rollback_quota(false); // 创建失败也回滚
                self.smrp_err("memory_create", 500, &e)
            }
        }
    }

    pub(in crate::engine::mcp) fn tool_memory_search(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let query = args["query"].as_str().unwrap_or("");
        if query.is_empty() {
            return self.smrp_err("memory_search", 400, "query is required");
        }
        let limit = args["limit"].as_u64().unwrap_or(10) as usize;
        let offset = args["offset"].as_u64().unwrap_or(0) as usize;
        let requested_limit = limit;
        let limit = requested_limit.min(200);
        let fetch = limit.saturating_add(offset).min(200);
        let filters = self.build_search_filters(args);
        let search_mode = filters
            .as_ref()
            .map(|filters| filters.mode)
            .unwrap_or_default();
        match self
            .engine
            .scheduler
            .api_search_scored(query, fetch, filters.as_ref())
        {
            Ok((results, notes)) => {
                let (total_found, picked) =
                    crate::engine::smrp::paginate_search_results(results, offset, limit);
                // SMRP §5.1 分桶：primary(强相关) / contextual(弱关联) / experiential(历史经历)。
                let mut flat: Vec<serde_json::Value> = Vec::with_capacity(picked.len());
                let mut primary: Vec<serde_json::Value> = Vec::new();
                let mut contextual: Vec<serde_json::Value> = Vec::new();
                let mut experiential: Vec<serde_json::Value> = Vec::new();
                let clusters = crate::engine::smrp::cluster_index(&self.engine);
                for (id, sim, _mass, payload) in &picked {
                    let matched_by = notes.matched_by_map.get(id).map(Vec::as_slice);
                    let tier = crate::engine::smrp::tier_search(*sim, &payload.labels);
                    let topo = clusters.get(id).map(|(cid, sz)| {
                        let degree = self.engine.scheduler.api_get_relations(*id).len();
                        serde_json::json!({"cluster_id": cid, "cluster_size": sz, "is_hub": degree >= 10})
                    });
                    let mut item = self.memory_item(
                        *id,
                        &payload.content,
                        &payload.labels,
                        payload.timestamp,
                        tier,
                        crate::engine::smrp::search_sources(search_mode, matched_by),
                        *sim,
                        topo,
                    );
                    // Phase 1: exact 模式附加 matched_by 命中来源
                    if let Some(matched) = notes.matched_by_map.get(id) {
                        item["matched_by"] = serde_json::json!(matched);
                    }
                    match tier {
                        "primary" => primary.push(item.clone()),
                        "experiential" => experiential.push(item.clone()),
                        _ => contextual.push(item.clone()),
                    }
                    flat.push(item);
                }
                // SMRP §6 score_notes：只报 picked 范围内的 boost 调整（分数可解释性）
                let picked_ids: std::collections::HashSet<u64> =
                    picked.iter().map(|(id, _, _, _)| *id).collect();
                let filter_ids = |v: &[u64]| {
                    v.iter()
                        .filter(|i| picked_ids.contains(i))
                        .copied()
                        .collect::<Vec<_>>()
                };
                let score_base = crate::engine::smrp::search_score_base(search_mode);
                let adjustments = vec![
                    serde_json::json!({"kind": "cluster_boost", "delta": 0.08, "applied_to": filter_ids(&notes.cluster_boosted)}),
                    serde_json::json!({"kind": "importance_boost", "delta": 0.06, "applied_to": filter_ids(&notes.importance_boosted)}),
                    serde_json::json!({"kind": "access_boost", "delta": 0.04, "applied_to": filter_ids(&notes.access_boosted)}),
                    serde_json::json!({"kind": "outdated_penalty", "delta": -0.30, "applied_to": filter_ids(&notes.penalized)}),
                ];
                let mut data = serde_json::json!({
                    "query": query,
                    "tiers": {
                        "primary": primary,
                        "contextual": contextual,
                        "experiential": experiential,
                        "hub": [],
                    },
                    "results": flat,
                    "count": picked.len(),
                    "total_found": total_found,
                    "offset": offset,
                    "score_notes": {
                        "base": score_base,
                        "adjustments": adjustments,
                    },
                });
                if requested_limit > 200 {
                    data["warning"] = serde_json::json!(
                        "limit capped at 200; request a higher offset to paginate"
                    );
                }
                // Spike S1 Slim Envelope (flag/arg); default path unchanged.
                if crate::engine::spike_flags::slim_envelope_requested(args) {
                    data = crate::engine::smrp::to_slim_envelope(
                        &data,
                        crate::engine::smrp::SLIM_MAX_CONTENT_CHARS,
                    );
                }
                self.attach_recall_log("memory_search", query, &mut data, 0, None);
                self.smrp_ok("memory_search", data)
            }
            Err(e) => self.smrp_err("memory_search", 500, &e),
        }
    }

    pub(in crate::engine::mcp) fn tool_memory_recall(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let query = args["query"].as_str().unwrap_or("");
        if query.is_empty() {
            return self.smrp_err("memory_recall", 400, "query is required");
        }
        let depth = args["depth"].as_u64().unwrap_or(2).min(3) as usize;
        match self.engine.scheduler.api_recall(query, depth) {
            Ok(result) => {
                let mut data =
                    crate::engine::smrp::recall_data(&self.engine, &result, query, depth);
                // Default matches memory_search and REST recall: SMRP tiers,
                // with each item keeping its tier. `verbosity:"slim"` or
                // EPICODE_SLIM_ENVELOPE still returns the compact envelope.
                // Full recall is capped by limit (default 20).
                let cap = args["limit"]
                    .as_u64()
                    .map(|n| n.clamp(1, 60) as usize)
                    .unwrap_or(crate::engine::smrp::SLIM_RECALL_MAX_ITEMS);
                let full = !crate::engine::spike_flags::slim_envelope_requested(args);
                if full {
                    crate::engine::smrp::cap_full_recall(&mut data, cap);
                } else {
                    data = crate::engine::smrp::to_slim_envelope(
                        &data,
                        crate::engine::smrp::SLIM_MAX_CONTENT_CHARS,
                    );
                    crate::engine::smrp::cap_slim_items(&mut data, cap);
                }
                let attempt = args["attempt"].as_i64().unwrap_or(0);
                let stage = args["stage"].as_str();
                self.attach_recall_log("memory_recall", query, &mut data, attempt, stage);
                self.smrp_ok("memory_recall", data)
            }
            Err(e) => self.smrp_err("memory_recall", 500, &e),
        }
    }

    pub(in crate::engine::mcp) fn tool_memory_get(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let id = match args["id"].as_u64() {
            Some(id) => id,
            None => return self.smrp_err("memory_get", 400, "id is required"),
        };
        match self.engine.scheduler.api_get_node(id) {
            Some(payload) => {
                // 合并 topology + relations_summary（SMRP §7.1：免去消费者额外调用）
                let topo = self.cluster_of(id).map(|(cid, sz)| {
                    let degree = self.engine.scheduler.api_get_relations(id).len();
                    serde_json::json!({"cluster_id": cid, "cluster_size": sz, "is_hub": degree >= 10})
                });
                let rels = self.engine.scheduler.api_get_relations(id);
                let mut type_dist = std::collections::HashMap::new();
                let mut strongest: Option<(&u64, &String, f64)> = None;
                for (tgt, rt, st) in &rels {
                    *type_dist.entry(rt.as_str()).or_insert(0u32) += 1;
                    if strongest.is_none_or(|(_, _, s)| *st > s) {
                        strongest = Some((tgt, rt, *st));
                    }
                }
                let relations_summary = serde_json::json!({
                    "degree": rels.len(),
                    "strongest": strongest.map(|(t,rt,s)| serde_json::json!({"target":t,"type":rt,"strength":(s*100.0).round()/100.0})),
                    "type_distribution": type_dist,
                });
                let data = serde_json::json!({
                    "id": id,
                    "tier": "primary",
                    "source": ["label"],
                    "similarity": 1.0,
                    "content": payload.content,
                    "labels": payload.labels,
                    "aliases": payload.aliases,
                    "timestamp": payload.timestamp,
                    "metrics": {
                        "importance": (payload.importance * 100.0).round() / 100.0,
                        "memory_type": payload.memory_type,
                        "rationale": payload.rationale,
                        "access_count": payload.access_count,
                        "embedding_dims": payload.embedding.len(),
                        "valid_from": payload.valid_from,
                        "valid_to": payload.valid_to,
                    },
                    "topology": topo,
                    "relations_summary": relations_summary,
                });
                self.smrp_ok("memory_get", data)
            }
            None => self.smrp_err("memory_get", 404, &format!("memory {} not found", id)),
        }
    }

    pub(in crate::engine::mcp) fn tool_memory_list(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let label_filters: Vec<String> = args["labels"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let offset = args["offset"].as_u64().unwrap_or(0) as usize;
        let limit = args["limit"].as_u64().unwrap_or(100) as usize;
        let include_noise = match &args["include_noise"] {
            serde_json::Value::Bool(b) => *b,
            serde_json::Value::String(s) => s.eq_ignore_ascii_case("true"),
            _ => false,
        };
        let now = chrono::Utc::now().timestamp();
        // Superseded, quarantined and expired memories are hidden unless the
        // caller asks for them. Filtering happens before pagination so a page
        // still holds up to `limit` visible memories, and `total` counts the
        // memories the caller can page through.
        let visible = |p: &crate::domain::tetra::MemoryPayload| {
            include_noise || !crate::engine::assembler::is_list_noise(p, now)
        };

        let mut rows: Vec<(u64, crate::domain::tetra::MemoryPayload)> = if label_filters.is_empty()
        {
            self.engine.scheduler().api_list_recent(0, usize::MAX)
        } else {
            let refs: Vec<&str> = label_filters.iter().map(|s| s.as_str()).collect();
            // `list_by_labels` already sorts newest first; keep its order.
            self.engine
                .scheduler()
                .api_list_by_labels(&refs, usize::MAX)
        };
        rows.retain(|(_, p)| visible(p));
        // With noise included, `total` stays the whole store, as before.
        let total = if include_noise {
            self.engine.space.tetra_count()
        } else {
            rows.len()
        };
        let items: Vec<serde_json::Value> = rows
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|(id, p)| {
                let preview: String = p.content.chars().take(120).collect();
                serde_json::json!({"id": id, "content_preview": preview, "labels": p.labels, "timestamp": p.timestamp, "importance": (p.importance * 100.0).round() / 100.0})
            })
            .collect();
        let data =
            serde_json::json!({"items": items, "total": total, "offset": offset, "limit": limit});
        self.smrp_ok("memory_list", data)
    }

    pub(in crate::engine::mcp) fn tool_memory_update(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let id = match args["id"].as_u64() {
            Some(id) => id,
            None => return self.smrp_err("memory_update", 400, "id is required"),
        };
        if self.engine.space().get_tetrahedron(id).is_none() {
            return self.smrp_err("memory_update", 404, &format!("memory {} not found", id));
        }
        let mut updated = Vec::new();
        let mut label_changed = false;
        if let Some(labels) = args["labels"].as_array() {
            let new_labels: Vec<String> = labels
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            let old_labels = self
                .engine
                .space()
                .get_tetrahedron(id)
                .map(|t| t.data.labels.clone())
                .unwrap_or_default();
            if let Err(e) = self.engine.space().update_labels(id, new_labels.clone()) {
                return self.smrp_err(
                    "memory_update",
                    500,
                    &format!("update labels failed: {}", e),
                );
            }
            if let Err(e) = self
                .engine
                .scheduler
                .storage_handle()
                .update_labels(id, &new_labels)
            {
                tracing::warn!("[MCP] label persist failed for {}: {}", id, e);
                let _ = self.engine.space().update_labels(id, old_labels);
                return self.smrp_err("memory_update", 500, &format!("persist failed: {}", e));
            }
            let final_labels = self
                .engine
                .space()
                .get_tetrahedron(id)
                .map(|t| t.data.labels.clone())
                .unwrap_or_default();
            self.engine.scheduler.gateway_handle().update_label_index(
                id,
                &old_labels,
                &final_labels,
            );
            label_changed = true;
            updated.push("labels");
        }
        if let Some(aliases) = args["aliases"].as_array() {
            let new_aliases: Vec<String> = aliases
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            if let Err(e) = self.engine.space().update_aliases(id, new_aliases.clone()) {
                return self.smrp_err(
                    "memory_update",
                    500,
                    &format!("update aliases failed: {}", e),
                );
            }
            if let Err(e) = self
                .engine
                .scheduler
                .storage_handle()
                .update_aliases(id, &new_aliases)
            {
                tracing::warn!("[MCP] alias persist failed for {}: {}", id, e);
                return self.smrp_err("memory_update", 500, &format!("persist failed: {}", e));
            }
            updated.push("aliases");
        }
        // enforced 标志已从 memory_update 移除（审计：硬约束保护）。
        // enforced 只能通过 enforced_rules 系统机制设置，不允许普通 API key 伪造。
        if args["enforced"].as_bool().is_some() {
            return self.smrp_err("memory_update", 403, "enforced flag cannot be set via memory_update. Use the enforced_rules system mechanism instead.");
        }
        if let Some(content) = args["content"].as_str() {
            let clean = strip_html(content);
            if clean.trim().is_empty() {
                return self.smrp_err("memory_update", 400, "content must not be empty");
            }
            if clean.len() > 10000 {
                return self.smrp_err(
                    "memory_update",
                    400,
                    "content must be under 10000 characters",
                );
            }
            match self.engine.scheduler.api_update_content(id, &clean) {
                Ok(()) => updated.push("content"),
                Err(e) => {
                    return self.smrp_err(
                        "memory_update",
                        500,
                        &format!("update content failed: {}", e),
                    )
                }
            }
        }
        if updated.is_empty() {
            return self.smrp_err(
                "memory_update",
                400,
                "no fields to update — provide content, labels, and/or aliases",
            );
        }
        let data = serde_json::json!({
            "status": "updated",
            "id": id,
            "fields_updated": updated,
            "side_effects": {
                "cluster_changed": label_changed,
                "label_index_updated": label_changed,
            },
        });
        self.smrp_ok("memory_update", data)
    }

    pub(in crate::engine::mcp) fn tool_memory_delete(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let id = match args["id"].as_u64() {
            Some(id) => id,
            None => return self.smrp_err("memory_delete", 400, "id is required"),
        };
        // 捕获删除前副产物（SMRP §7.2 side_effects）
        let vertices_before = self.engine.space.vertex_count();
        let cluster_before = self.cluster_of(id);
        let rels_before = self.engine.scheduler.api_get_relations(id).len();
        // memory_delete = 永久删除(space+storage+KG+HNSW+index)。软删除请用 memory_forget。
        // Previously this called api_forget_memory (soft, valid_to only), so memory_get
        // still returned the row after a "permanent" delete.
        match self.engine.scheduler.api_delete_memory(id) {
            Ok(mut data) => {
                let vertices_after = self.engine.space.vertex_count();
                data["side_effects"] = serde_json::json!({
                    "vertices_freed": vertices_before.saturating_sub(vertices_after),
                    "cluster_affected": cluster_before.map(|(cid, sz)| serde_json::json!({"id": cid, "size_before": sz})),
                    "relations_removed": rels_before,
                });
                self.smrp_ok("memory_delete", data)
            }
            Err(e) => {
                let code = if e.contains("not found") {
                    404
                } else if e.starts_with(crate::engine::scheduler::PROTECTED_ERR_PREFIX) {
                    403
                } else {
                    400
                };
                self.smrp_err("memory_delete", code, &format!("delete failed: {}", e))
            }
        }
    }

    pub(in crate::engine::mcp) fn tool_memory_export(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let limit = args["limit"].as_u64().unwrap_or(100).min(1000) as usize;
        let all = self.engine.scheduler().api_list_nodes_limit(limit);
        let mut exported: Vec<serde_json::Value> = Vec::new();
        for (id, payload) in &all {
            // 过滤已失效
            if payload.valid_to.is_some() {
                continue;
            }
            // 按 labels 过滤
            if let Some(filter_labels) = args.get("labels").and_then(|v| v.as_array()) {
                let filter: Vec<&str> = filter_labels.iter().filter_map(|v| v.as_str()).collect();
                if !filter.is_empty()
                    && !payload.labels.iter().any(|l| filter.contains(&l.as_str()))
                {
                    continue;
                }
            }
            // 按 memory_class 过滤
            if let Some(filter_class) = args.get("memory_class").and_then(|v| v.as_str()) {
                let actual_class = payload.memory_class.as_deref().unwrap_or("permanent");
                if actual_class != filter_class {
                    continue;
                }
            }
            exported.push(serde_json::json!({
                "id": id,
                "content": &payload.content,
                "labels": &payload.labels,
                "importance": payload.importance,
                "memory_type": payload.memory_type,
                "memory_class": payload.memory_class,
                "timestamp": payload.timestamp,
            }));
        }
        self.smrp_ok(
            "memory_export",
            serde_json::json!({
                "exported": exported.len(),
                "total_scanned": all.len(),
                "memories": exported,
            }),
        )
    }

    pub(in crate::engine::mcp) fn tool_memory_restore(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let id = match args["id"].as_u64() {
            Some(v) => v,
            None => {
                return self.smrp_err(
                    "memory_restore",
                    400,
                    "id is required and must be a positive integer",
                )
            }
        };
        match self.engine.space().get_tetrahedron(id) {
            Some(tetra) => {
                if tetra.data.valid_to.is_none() {
                    return self.smrp_err(
                        "memory_restore",
                        400,
                        "memory is not superseded (valid_to is empty)",
                    );
                }
                let mut data = tetra.data.clone();
                data.valid_to = None;
                data.importance = (data.importance.max(0.5) + 0.5).min(3.0);
                data.invalidated_at = None;
                let _ = self.engine.space().patch_payload(id, &tetra.data, data);
                self.engine.scheduler().gateway_handle().mark_dirty(id);
                self.smrp_ok("memory_restore", serde_json::json!({
                    "id": id, "status": "restored", "message": "Memory restored: valid_to cleared, importance boosted"
                }))
            }
            None => self.smrp_err("memory_restore", 404, "memory not found"),
        }
    }

    pub(in crate::engine::mcp) fn tool_memory_improve(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as usize; // P1-6: default 50
        let result = self.engine.scheduler().api_improve_memory(limit);
        self.smrp_ok("memory_improve", result)
    }

    pub(in crate::engine::mcp) fn tool_memory_forget(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let id = match args.get("id").and_then(|v| v.as_u64()) {
            Some(id) if id > 0 => id,
            _ => {
                return self.smrp_err(
                    "memory_forget",
                    400,
                    "id is required and must be a positive integer",
                )
            }
        };
        match self.engine.scheduler.api_forget_memory(id) {
            Ok(result) => self.smrp_ok("memory_forget", result),
            Err(e) => self.smrp_err("memory_forget", 404, &e),
        }
    }
}
