use super::super::*;

impl McpHandler {
    pub(in crate::engine::mcp) fn tool_pattern_learn(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let pattern = args["pattern"].as_str().unwrap_or("");
        if pattern.is_empty() {
            return self.smrp_err("pattern_learn", 400, "pattern is required");
        }
        let language = args["language"].as_str().unwrap_or("");
        let project = args["project"].as_str().unwrap_or("");
        let example = args["example"].as_str().unwrap_or("");
        let when = args["when"].as_str().unwrap_or("");
        let steps = args["steps"].as_str().unwrap_or("");
        let pitfalls = args["pitfalls"].as_str().unwrap_or("");
        let enforced = args["enforced"].as_bool().unwrap_or(false);

        let mut content_parts = vec!["[pattern]".to_string()];
        if !language.is_empty() {
            content_parts.push(format!("lang: {}", language));
        }
        if !project.is_empty() {
            content_parts.push(format!("project: {}", project));
        }
        content_parts.push(format!("rule: {}", pattern));
        if !when.is_empty() {
            content_parts.push(format!("when: {}", when));
        }
        if !steps.is_empty() {
            content_parts.push(format!("steps: {}", steps));
        }
        if !example.is_empty() {
            content_parts.push(format!("example: {}", example));
        }
        if !pitfalls.is_empty() {
            content_parts.push(format!("pitfalls: {}", pitfalls));
        }
        let content = content_parts.join(" | ");

        let mut labels = vec!["pattern".to_string(), "convention".to_string()];
        if !language.is_empty() {
            labels.push(format!("lang-{}", language));
        }
        if !project.is_empty() {
            labels.push(sanitize_label(project));
        }
        if enforced {
            labels.push("enforced".to_string());
        }

        let resp = self.create_echo(
            "pattern_learn",
            &content,
            labels,
            serde_json::json!({"pattern": pattern}),
        );
        if enforced {
            if let Some(id) = resp
                .get("data")
                .and_then(|d| d.get("id"))
                .and_then(|v| v.as_u64())
            {
                let _ = self.engine.space().update_enforced(id, true);
            }
        }
        resp
    }

    pub(in crate::engine::mcp) fn tool_pattern_recall(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let context = args["context"].as_str().unwrap_or("");
        if context.is_empty() {
            return self.smrp_err("pattern_recall", 400, "context is required");
        }
        let language = args["language"].as_str().unwrap_or("");
        let project = args["project"].as_str().unwrap_or("");

        let mut query = format!("pattern convention {}", context);
        if !language.is_empty() {
            query = format!("{} lang-{}", query, language);
        }
        if !project.is_empty() {
            query = format!("{} {}", query, project);
        }

        match self.engine.scheduler.api_search(&query, 10) {
            Ok(results) => {
                let items: Vec<serde_json::Value> = results
                    .into_iter()
                    .filter(|(_, sim, _, payload)| {
                        if *sim < 0.05 {
                            return false;
                        }
                        payload.labels.contains(&"pattern".to_string())
                            || payload.labels.contains(&"convention".to_string())
                            || payload.content.contains("[pattern]")
                    })
                    .take(10)
                    .map(|(id, sim, _, payload)| {
                        let mut structured = serde_json::json!({
                            "id": id,
                            "pattern": "",
                            "labels": payload.labels,
                            "similarity": (sim * 100.0).round() / 100.0,
                        });
                        let content = &payload.content;
                        let mut rule = String::new();
                        let mut when_val = String::new();
                        let mut steps_val = String::new();
                        let mut example_val = String::new();
                        let mut pitfalls_val = String::new();
                        for part in content.split(" | ") {
                            let part = part.trim();
                            if let Some(stripped) = part.strip_prefix("rule: ") {
                                rule = stripped.to_string();
                            } else if let Some(stripped) = part.strip_prefix("when: ") {
                                when_val = stripped.to_string();
                            } else if let Some(stripped) = part.strip_prefix("steps: ") {
                                steps_val = stripped.to_string();
                            } else if let Some(stripped) = part.strip_prefix("example: ") {
                                example_val = stripped.to_string();
                            } else if let Some(stripped) = part.strip_prefix("pitfalls: ") {
                                pitfalls_val = stripped.to_string();
                            }
                        }
                        if rule.is_empty() {
                            let raw: Vec<&str> = content
                                .split(" | ")
                                .filter(|p| {
                                    !p.starts_with("lang:")
                                        && !p.starts_with("project:")
                                        && !p.starts_with("[pattern]")
                                        && !p.starts_with("when:")
                                        && !p.starts_with("steps:")
                                        && !p.starts_with("example:")
                                        && !p.starts_with("pitfalls:")
                                })
                                .collect();
                            rule = raw.first().unwrap_or(&"").to_string();
                        }
                        structured["pattern"] = serde_json::json!(rule);
                        if !when_val.is_empty() {
                            structured["when"] = serde_json::json!(when_val);
                        }
                        if !steps_val.is_empty() {
                            structured["steps"] = serde_json::json!(steps_val);
                        }
                        if !example_val.is_empty() {
                            structured["example"] = serde_json::json!(example_val);
                        }
                        if !pitfalls_val.is_empty() {
                            structured["pitfalls"] = serde_json::json!(pitfalls_val);
                        }
                        structured
                    })
                    .collect();
                self.smrp_ok("pattern_recall", serde_json::json!({"patterns": items, "count": items.len(), "context": context}))
            }
            Err(e) => self.smrp_err("pattern_recall", 500, &e),
        }
    }

    pub(in crate::engine::mcp) fn tool_decision_record(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let title = args["title"].as_str().unwrap_or("");
        let chosen = args["chosen"].as_str().unwrap_or("");
        let rationale = args["rationale"].as_str().unwrap_or("");
        if title.is_empty() || chosen.is_empty() || rationale.is_empty() {
            return self.smrp_err(
                "decision_record",
                400,
                "title, chosen, and rationale are required",
            );
        }
        let alternatives = args["alternatives"].as_str().unwrap_or("");
        let project = args["project"].as_str().unwrap_or("");

        let mut content_parts = vec!["[decision]".to_string()];
        content_parts.push(format!("title: {}", title));
        content_parts.push(format!("chosen: {}", chosen));
        if !alternatives.is_empty() {
            content_parts.push(format!("rejected: {}", alternatives));
        }
        content_parts.push(format!("rationale: {}", rationale));
        if !project.is_empty() {
            content_parts.push(format!("project: {}", project));
        }
        let content = content_parts.join(" | ");

        let mut labels = vec!["decision".to_string(), "architecture".to_string()];
        if !project.is_empty() {
            labels.push(sanitize_label(project));
        }

        self.create_echo(
            "decision_record",
            &content,
            labels,
            serde_json::json!({"title": title, "chosen": chosen}),
        )
    }

    pub(in crate::engine::mcp) fn tool_bug_memory(
        &self,
        args: &serde_json::Value,
    ) -> serde_json::Value {
        let symptoms = args["symptoms"].as_str().unwrap_or("");
        let root_cause = args["root_cause"].as_str().unwrap_or("");
        let fix = args["fix"].as_str().unwrap_or("");
        if symptoms.is_empty() || root_cause.is_empty() || fix.is_empty() {
            return self.smrp_err(
                "bug_memory",
                400,
                "symptoms, root_cause, and fix are required",
            );
        }
        let module = args["module"].as_str().unwrap_or("");
        let project = args["project"].as_str().unwrap_or("");

        let mut content_parts = vec!["[bug]".to_string()];
        content_parts.push(format!("symptoms: {}", symptoms));
        content_parts.push(format!("root_cause: {}", root_cause));
        content_parts.push(format!("fix: {}", fix));
        if !module.is_empty() {
            content_parts.push(format!("module: {}", module));
        }
        if !project.is_empty() {
            content_parts.push(format!("project: {}", project));
        }
        let content = content_parts.join(" | ");

        let mut labels = vec!["bug".to_string(), "fix".to_string()];
        if !module.is_empty() {
            labels.push(sanitize_label(module));
        }
        if !project.is_empty() {
            labels.push(sanitize_label(project));
        }

        self.create_echo(
            "bug_memory",
            &content,
            labels,
            serde_json::json!({"symptoms": symptoms}),
        )
    }
}
