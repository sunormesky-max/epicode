use std::time::Duration;

use super::*;

impl SchedulerCenter {
    /// 维护循环。每个节拍处理事件并跑一次 [`Self::maintenance_tick`]。节奏由
    /// horizon 调节(空间安静时拉长间隔, 有写入时回到基础间隔)。
    pub async fn run(self: Arc<Self>, mut rx: broadcast::Receiver<EngineEvent>) {
        let Some(_loop_permit) = self.loop_gate.try_acquire() else {
            tracing::warn!("[Scheduler] duplicate loop start ignored");
            return;
        };

        loop {
            // 先克隆 interval 值再 drop 读锁，避免 select! 分支持锁跨整个 sleep 周期
            let plan = self.horizon.lock().plan();
            tracing::debug!(
                "[Horizon] phase={} sleep_ms={} pressure={:.2}",
                plan.phase.as_str(),
                plan.sleep_ms,
                plan.pressure
            );
            let tick_interval = Duration::from_millis(plan.sleep_ms);
            tokio::select! {
                _ = tokio::time::sleep(tick_interval) => {
                    let Some(_cycle_permit) = self.cycle_gate.try_acquire() else {
                        self.layers.record_deferred(RunLayer::Routine);
                        let missed = {
                            let mut h = self.horizon.lock();
                            h.note_defer();
                            h.missed_beats()
                        };
                        tracing::debug!(
                            "[Horizon] tick deferred (missed_beats={}); previous cycle still running",
                            missed
                        );
                        continue;
                    };
                    self.maintenance_tick();
                }
                event = rx.recv() => {
                    let _timer = self.layers.time(RunLayer::Reflex);
                    match event {
                        Ok(EngineEvent::Shutdown) => {
                            tracing::info!("[Scheduler] shutdown, persisting state");
                            self.auto_save();
                            break;
                        }
                        Ok(EngineEvent::TetrahedronCreated(_)) => {
                            self.horizon.lock().note_stimulus(0.4);
                            if self.tick_count.load(Ordering::SeqCst).is_multiple_of(3) {
                                self.auto_save();
                            }
                        }
                        Ok(EngineEvent::TetrahedronRemoved(id)) => {
                            tracing::debug!("[Scheduler] purged({})", id);
                        }
                        Err(broadcast::error::RecvError::Closed) => {
                            tracing::info!("[Scheduler] event bus closed, persisting state");
                            self.auto_save();
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// 一个维护 tick: 每 5 次裂变/合并 + 保存 + 检索计数落盘 + 工具调用计数落盘;
    /// 每 50 次一个巩固周期; 每 200 次低质量隔离。
    pub(in crate::engine::scheduler) fn maintenance_tick(&self) {
        let _timer = self.layers.time(RunLayer::Routine);
        let count = self.tick_count.fetch_add(1, Ordering::SeqCst);
        if count.is_multiple_of(5) {
            let snap = self.build_snapshot();
            self.auto_fission(&snap);
            self.auto_save();
            self.flush_access_counts();
            self.flush_tool_calls();
        }
        if count.is_multiple_of(50) && count > 0 {
            self.auto_dream();
        }
        if count.is_multiple_of(200) && count > 0 {
            let snap = self.build_snapshot();
            self.evict_low_quality(&snap);
        }
    }

    /// 巩固周期(名字沿用 auto_dream): governor 评估(衰减/墓碑/矛盾边)、
    /// 高频记忆的重要性加成、反馈记录聚合, 以及条件触发的整理周期
    /// (质量衰减/垃圾隔离/重复合并/相似对建边)。
    pub(in crate::engine::scheduler) fn auto_dream(&self) {
        let _timer = self.layers.time(RunLayer::Consolidation);
        let tick = self.tick_count.load(Ordering::SeqCst);
        let last = self.last_dream_tick.load(Ordering::SeqCst);

        let ctx = crate::engine::auto_pipeline::AutoPipelineCtx {
            tick,
            space: &self.space,
            knowledge: &self.knowledge,
            gateway: &self.gateway,
            storage: &self.storage,
        };

        let purge = |id: TetraId| {
            self.persist_tetra(id);
        };

        // D5: 热标签传入governor(个体化遗忘)
        let hot_labels: Vec<(String, u32)> = self
            .gateway
            .search_metrics()
            .top_labels
            .into_iter()
            .take(20)
            .collect();
        let gov = crate::engine::governor::LifecycleGovernor::evaluate_with_hot_labels(
            &self.space,
            &self.knowledge,
            &hot_labels,
        );
        // S3修复: evaluate 修改的记忆持久化 (session/bridge supersede + decay)
        for mid in &gov.mutated_ids {
            if let Some(t) = self.space.get_tetrahedron(*mid) {
                let _ = self.storage.upsert_tetra(&t);
            }
        }

        // Tiered consolidation: boost importance of recurrent memories
        if !gov.recurrent_ids.is_empty() {
            for &rid in &gov.recurrent_ids {
                if let Some(tetra) = self.space.get_tetrahedron(rid) {
                    let count = tetra.data.access_count;
                    let boost = match count {
                        3..=5 => 0.1,
                        6..=10 => 0.2,
                        _ => 0.3,
                    };
                    let old_imp = tetra.data.importance;
                    // 字段级:锁内基于当前值加成,不整包写回
                    if let Err(e) = self.space.apply_ops(
                        rid,
                        &[crate::domain::ops::MemoryOp::AddImportance {
                            delta: boost,
                            max: 3.5,
                        }],
                    ) {
                        tracing::warn!("[Scheduler] tiered boost {} failed: {}", rid, e);
                    }
                    // S3修复: 升级持久化
                    if let Some(t2) = self.space.get_tetrahedron(rid) {
                        let _ = self.storage.upsert_tetra(&t2);
                    }
                    tracing::info!(
                        "[Governor] tiered boost #{}: importance {:.2} -> {:.2} (access_count={})",
                        rid,
                        old_imp,
                        old_imp + boost,
                        count
                    );
                }
            }
        }

        // Feedback aggregation: incremental, only process new feedback records
        {
            let feedback_mems = self.gateway.list_by_labels(&["feedback"], 100);
            let (mut processed_ids, should_full) = {
                let cache = self.feedback_agg_cache.lock();
                match &*cache {
                    Some((last_count, last_time, ids)) => {
                        let needs_full = feedback_mems.len() > *last_count + 50
                            || last_time.elapsed() > std::time::Duration::from_secs(600);
                        (ids.clone(), needs_full)
                    }
                    None => (HashSet::new(), true),
                }
            };

            let new_feedbacks: Vec<_> = if should_full {
                feedback_mems.iter().collect()
            } else {
                feedback_mems
                    .iter()
                    .filter(|(id, _)| !processed_ids.contains(id))
                    .collect()
            };

            if !new_feedbacks.is_empty() {
                let mut feedback_scores: std::collections::HashMap<u64, f64> =
                    std::collections::HashMap::new();
                for &(fid, p) in &new_feedbacks {
                    let lower = p.content.to_lowercase();
                    let relevance = if lower.contains("highly_relevant") {
                        0.1
                    } else if lower.contains("partially_relevant") {
                        0.03
                    } else {
                        -0.05
                    };
                    let outcome = if lower.contains("task_completed") {
                        0.15
                    } else if lower.contains("task_failed") {
                        -0.1
                    } else {
                        0.0
                    };
                    let correction = if lower.contains("correction: outdated")
                        || lower.contains("correction: incorrect")
                    {
                        -0.3
                    } else {
                        0.0
                    };
                    let delta = relevance + outcome + correction;
                    let ids_start = lower.find("affected_ids:");
                    if let Some(start) = ids_start {
                        let bracket_start = lower[start..].find('[');
                        let bracket_end = lower[start..].find(']');
                        if let (Some(bs), Some(be)) = (bracket_start, bracket_end) {
                            let ids_str = &lower[start + bs + 1..start + be];
                            for id_str in ids_str.split(',') {
                                if let Ok(id) = id_str.trim().parse::<u64>() {
                                    *feedback_scores.entry(id).or_insert(0.0) += delta;
                                }
                            }
                        }
                    }
                    processed_ids.insert(*fid);
                }

                let mut aggregated = 0usize;
                for (id, total_delta) in &feedback_scores {
                    if total_delta.abs() < 0.01 {
                        continue;
                    }
                    if let Some(tetra) = self.space.get_tetrahedron(*id) {
                        let mut data = tetra.data.clone();
                        let old_imp = data.importance;
                        let adj = (*total_delta * 0.3).clamp(-0.5, 0.5);
                        data.importance = (data.importance + adj)
                            .clamp(crate::engine::governor::IMPORTANCE_FLOOR, 5.0);
                        if let Err(e) = self.space.patch_payload(*id, &tetra.data, data) {
                            tracing::warn!("[Scheduler] update_payload {} failed: {}", *id, e);
                        }
                        let _ = self.storage.update_importance(*id, adj);
                        aggregated += 1;
                        tracing::info!(
                            "[Feedback-Agg] #{} delta={:.2} adj={:.3} importance {:.2}->{:.2}",
                            id,
                            total_delta,
                            adj,
                            old_imp,
                            old_imp + adj
                        );
                    }
                }
                if aggregated > 0 || !new_feedbacks.is_empty() {
                    tracing::info!(
                        "[Feedback-Agg] {} new records, {} adjustments (total processed: {})",
                        new_feedbacks.len(),
                        aggregated,
                        processed_ids.len()
                    );
                }
            }
            *self.feedback_agg_cache.lock() = Some((
                feedback_mems.len(),
                std::time::Instant::now(),
                processed_ids,
            ));
        }

        if gov.should_consolidate || gov.should_archive || gov.should_merge {
            if let Some(result) = crate::engine::auto_pipeline::auto_dream(&ctx, last, &purge) {
                self.last_dream_tick.store(tick, Ordering::SeqCst);
                let decayed = self.gateway.decay_relations();
                if !gov.recurrent_ids.is_empty() {
                    crate::engine::governor::LifecycleGovernor::reset_access_counts(
                        &self.space,
                        &gov.recurrent_ids,
                    );
                }

                // Governor merge — actually merge duplicate candidates
                let mut gov_merged = 0usize;
                if gov.should_merge {
                    let candidates =
                        crate::engine::governor::LifecycleGovernor::find_merge_candidates(
                            &self.space,
                        );
                    gov_merged = crate::engine::governor::LifecycleGovernor::execute_merges(
                        &self.space,
                        &candidates,
                    );
                    for c in &candidates {
                        self.persist_tetra(c.keep_id);
                        self.persist_tetra(c.remove_id);
                    }
                }

                tracing::info!(
                    "auto_dream(tick={}): consolidated={}, connections={}, merged={}, evicted={}, decayed={}, recurrent={}, gov_merged={}",
                    tick,
                    result.report.memories_consolidated,
                    result.report.connections_formed,
                    result.report.duplicates_merged,
                    result.report.junk_evicted,
                    decayed,
                    gov.recurrent_ids.len(),
                    gov_merged,
                );
            }
        }

        // Save health snapshot every consolidation cycle
        {
            let stats = self.gateway.stats();
            let feedback_mems = self.gateway.list_by_labels(&["feedback"], 50);
            let all_mems = self.gateway.list_nodes();
            let avg_imp = if !all_mems.is_empty() {
                all_mems.iter().map(|(_, p)| p.importance).sum::<f64>() / all_mems.len() as f64
            } else {
                0.0
            };
            let enforced = self.gateway.get_enforced_patterns().len();
            let _ = self.storage.save_health_snapshot(
                stats.tetra_count as i64,
                stats.clusters as i64,
                feedback_mems.len() as i64,
                avg_imp,
                enforced as i64,
            );
        }
    }

    pub(in crate::engine::scheduler) fn auto_fission(&self, snap: &TickSnapshot) {
        let ctx = crate::engine::auto_pipeline::AutoPipelineCtx {
            tick: snap.tick,
            space: &self.space,
            knowledge: &self.knowledge,
            gateway: &self.gateway,
            storage: &self.storage,
        };

        let last_fission = self.last_fission_tick.load(Ordering::SeqCst);
        let last_merge = self.last_merge_pairs.lock().clone();

        let outcome = crate::engine::auto_pipeline::auto_fission(
            &ctx,
            &snap.clusters,
            &snap.labels_map,
            &snap.core_map,
            last_fission,
            &last_merge,
        );
        if outcome.did_fission {
            self.last_fission_tick.store(snap.tick, Ordering::SeqCst);
        }
        if let Some(new_merge) = outcome.merge_pairs {
            *self.last_merge_pairs.lock() = new_merge;
        }
    }
}
