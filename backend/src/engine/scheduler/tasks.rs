use super::*;

impl SchedulerCenter {
    /// P5: 突触修剪 — 平均度数88.5过高致PPR同质化, 每节点保留strength top-K关系
    pub(in crate::engine::scheduler) fn synaptic_pruning(&self) -> usize {
        const MAX_DEGREE: usize = 50;
        let mut pruned = 0;
        // 获取每节点的关系, 按strength排序, 弱于top-K的删除
        let all = self.knowledge.relation_count();
        if all == 0 {
            return 0;
        }

        // 采样检查度数过高的节点
        let tetras = self.space.all_tetras_meta();
        for t in tetras.iter().step_by(50).take(20) {
            // 每50条检查1条, 共20个采样
            let rels = self.knowledge.query_relations(t.id);
            if rels.len() > MAX_DEGREE {
                // 按strength排序, 弱的标记删除
                let mut sorted: Vec<_> = rels.iter().map(|(tid, _rt, s)| (*tid, *s)).collect();
                sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                for (tid, _) in sorted.iter().skip(MAX_DEGREE) {
                    self.knowledge.remove_relation(
                        t.id,
                        *tid,
                        crate::engine::knowledge::RelationType::SimilarTo,
                    );
                    pruned += 1;
                }
            }
        }
        if pruned > 0 {
            tracing::info!(
                "[P5] pruned {} weak synapses (degree cap {})",
                pruned,
                MAX_DEGREE
            );
        }
        pruned
    }

    pub(in crate::engine::scheduler) fn persist_tetra(&self, id: TetraId) {
        let ctx = crate::engine::janitor::JanitorCtx {
            space: &self.space,
            storage: &self.storage,
            knowledge: &self.knowledge,
            gateway: &self.gateway,
        };
        crate::engine::janitor::mark_dirty_persist(&ctx, id);
    }

    /// Deprioritize a memory WITHOUT deleting it (constitution §4.5 — memories are sacred).
    /// Adds "quarantine" label, sets valid_to, floors importance/mass, and persists.
    /// Replaces the former purge_tetra path used by evict/governor.
    pub(in crate::engine::scheduler) fn supersede_tetra(&self, id: TetraId) {
        if let Some(tetra) = self.space.get_tetrahedron(id) {
            let old_labels = tetra.data.labels.clone();
            let mut data = tetra.data.clone();
            if !data.labels.iter().any(|l| l == "quarantine") {
                data.labels.push("quarantine".to_string());
            }
            let now = chrono::Utc::now().timestamp();
            data.valid_to = Some(now);
            data.importance = data
                .importance
                .min(crate::engine::governor::IMPORTANCE_FLOOR); // O-A
            let new_labels = data.labels.clone();
            if let Err(e) = self.space.patch_payload(id, &tetra.data, data) {
                tracing::warn!("[Scheduler] update_payload {} failed: {}", id, e);
            }
            if let Err(e) = self.space.update_mass(id, 0.05) {
                tracing::warn!("[Scheduler] update_mass {} failed: {}", id, e);
            }
            let _ = self.space.update_validity(id, Some(now));
            self.gateway
                .update_label_index(id, &old_labels, &new_labels);
        }
        self.persist_tetra(id);
        tracing::info!(
            "[Supersede] tetra {} deprioritized (quarantine label, NO deletion)",
            id
        );
    }

    pub(in crate::engine::scheduler) fn purge_tetra(&self, id: TetraId) {
        let labels = self
            .space
            .get_tetrahedron(id)
            .map(|t| t.data.labels.clone());
        if let Err(e) = self.space.remove_tetrahedron(id) {
            tracing::debug!("purge_tetra {}: space already removed: {}", id, e);
        }
        if let Err(e) = self.storage.delete_tetra(id) {
            tracing::warn!("purge_tetra {}: storage delete failed: {}", id, e);
        }
        self.knowledge.remove_relations_for(id);
        if let Some(ref lbls) = labels {
            self.gateway.on_tetra_removed(id, lbls);
        } else {
            self.gateway.remove_from_hnsw(id);
            self.gateway.remove_from_content_hash(id);
        }
        let _ = self
            .tx
            .send(crate::engine::bus::EngineEvent::TetrahedronRemoved(id));
        tracing::info!(
            "[Purge] tetra {} fully cleaned (space+storage+KG+HNSW+index)",
            id
        );
    }

    /// 节拍计数跨重启存活: 巩固/隔离按 tick 的固定倍数触发, 重启不清零。
    pub(in crate::engine::scheduler) fn save_tick_state(&self) {
        let tick = self.tick_count.load(Ordering::SeqCst);
        let dream = self.last_dream_tick.load(Ordering::SeqCst);
        let fission = self.last_fission_tick.load(Ordering::SeqCst);
        let body = format!("{tick},{dream},{fission}");
        if let Err(e) = self.storage.save_kv("scheduler_tick", &body) {
            tracing::warn!("[Scheduler] save tick failed: {}", e);
        }
    }

    /// 启动时恢复节拍计数(Engine 构造时调用)。
    pub fn restore_tick_state(&self) {
        if let Some(s) = self.storage.load_kv("scheduler_tick") {
            let parts: Vec<&str> = s.split(',').collect();
            if parts.len() >= 2 {
                if let (Ok(tick), Ok(dream)) = (parts[0].parse::<u64>(), parts[1].parse::<u64>()) {
                    self.tick_count.store(tick, Ordering::SeqCst);
                    self.last_dream_tick.store(dream, Ordering::SeqCst);
                    if let Some(Ok(f)) = parts.get(2).map(|p| p.parse::<u64>()) {
                        self.last_fission_tick.store(f, Ordering::SeqCst);
                    }
                    tracing::info!("[Scheduler] restored tick={tick} dream={dream}");
                }
            }
        }
    }

    pub(in crate::engine::scheduler) fn auto_save(&self) {
        // 空间维护: 轻量版(突触修剪 + 过期记忆归档 + 脏记忆落盘)
        let _ = self.synaptic_pruning();
        // 2026-09-22审计接线: 过期记忆归档(此前archive_stale_superseded从未被调用, 最后归档停在8/16)
        if let Ok(moved) = self.storage.archive_stale_superseded(30) {
            if moved > 0 {
                tracing::info!(
                    "[scheduler] archive_stale_superseded moved {} tetras",
                    moved
                );
            }
        }
        self.save_tick_state();
        let ctx = crate::engine::janitor::JanitorCtx {
            space: &self.space,
            storage: &self.storage,
            knowledge: &self.knowledge,
            gateway: &self.gateway,
        };
        crate::engine::janitor::auto_save(&ctx);
    }

    /// Periodic flush of buffered access_count totals to Space + storage.
    /// Replaces the former per-search-result write (which held the Space write-lock per result).
    pub(in crate::engine::scheduler) fn flush_access_counts(&self) {
        let snapshot = self.gateway.access_counts_snapshot();
        // 先更新内存中的 payload，收集需要持久化的 (id, count) 对
        let mut dirty_updates: Vec<(TetraId, u32)> = Vec::new();
        for (id, session_delta) in &snapshot {
            if let Some(tetra) = self.space.get_tetrahedron(*id) {
                // session_delta 是本次进程的增量；真正的累计值 = DB历史值 + 增量
                // 修复倒退bug：原直接写 session_delta 覆盖了重启前的历史值
                let cumulative = tetra.data.access_count.saturating_add(*session_delta);
                if tetra.data.access_count != cumulative {
                    // M2修复:用单字段更新,避免 clone 整个 payload(含 8KB embedding)
                    if let Err(e) = self.space.update_access_count(*id, cumulative) {
                        tracing::warn!("[Scheduler] update_access_count {} failed: {}", id, e);
                    }
                    // 突破3: 遗忘曲线 — 被搜索命中的记忆更新复习时间,重置衰减节拍
                    let now = chrono::Utc::now().timestamp();
                    let _ = self.space.update_last_reviewed(*id, now);
                    // 探索回路闭合(滋养侧): 命中喂质量, 对抗整理周期 ×0.98 衰减——
                    // 检索到的记忆保重, 检索不到的缓慢失重落底被隔离。
                    let _ = self.space.update_mass(*id, 0.02);
                    dirty_updates.push((*id, cumulative));
                }
            }
        }
        // 批量写入 DB — 单事务一次锁
        if !dirty_updates.is_empty() {
            if let Err(e) = self.storage.batch_update_access_counts(&dirty_updates) {
                tracing::warn!(
                    "[Scheduler] batch_update_access_counts failed ({} ids): {}",
                    dirty_updates.len(),
                    e
                );
            }
        }
        // 清空 session 计数器（已合并到 DB 值）
        self.gateway.reset_session_access_counts();
    }

    pub(in crate::engine::scheduler) fn evict_low_quality(&self, snap: &TickSnapshot) {
        let ctx = crate::engine::auto_pipeline::AutoPipelineCtx {
            tick: snap.tick,
            space: &self.space,
            knowledge: &self.knowledge,
            gateway: &self.gateway,
            storage: &self.storage,
        };
        let purge = |id: TetraId| {
            self.supersede_tetra(id);
        };
        crate::engine::auto_pipeline::evict_low_quality(&ctx, &snap.tetras, &purge);
    }
}
