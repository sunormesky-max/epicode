//! S4 M5a/M10 (#398): the in-process Space4 mirror.
//!
//! Dial `space4_enabled = "mirror"`: the 3D `Space` stays the system of
//! record (placement, search, KG, storage untouched — zero hot-path change),
//! while every successful create is projected into a same-process
//! [`Space4`]; `mode=space4` is opt-in only. Dial `"live"` (the v2.15 default
//! once the account graduated) additionally makes this mirror the account's
//! default retrieval channel. Unlike the external S1 shadow (a separate
//! binary re-reading SQLite every 6h), this mirror lives next to the engine,
//! so the M6 retrieval channel can read it with zero cross-process sync.
//!
//! Lifecycle: built by replaying all tetrahedrons once, in the benchmark
//! harness's replay order — by each record's time anchor, then by id (3k cells
//! < 1s at ~4400 cells/s) — then incrementally fed creates,
//! removals and label changes (a relabel re-projects the cell — labels
//! decide layer/band, so a stale cell would be retrievable by its old labels
//! only). Content-only updates need no mirror write: payloads are resolved
//! from the 3D record at search time. Relocations that do not change labels
//! self-heal on the next restart replay (documented deviation).

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use parking_lot::Mutex;

use crate::domain::space::Space;
use crate::domain::space4::{CellPayload, PentaId, Rng, Space4, SpaceStats};
use crate::domain::tetra::{MemoryPayload, TetraId, Tetrahedron};

/// Seed of the placement RNG at replay — the S1 bench's own, so that the
/// mirror and the bench grow the same space from the same records.
pub const REPLAY_SEED: u64 = 0xBE4C;

/// A record's time anchor — where its cell sits on `w`: the story time
/// (`valid_from`) when the record carries one, its write time otherwise.
/// Also the first key of the replay order below.
fn time_anchor(data: &MemoryPayload) -> i64 {
    crate::engine::storage::normalized_valid_from(data.timestamp, data.valid_from)
}

/// Project a production payload into the 4D cell payload. Layer resolves
/// through the authoritative `CylinderLayer::from_labels` at insert time
/// (inside Space4), matching the 3D placement's own routing.
fn project_payload(data: &MemoryPayload) -> CellPayload {
    CellPayload {
        labels: data.labels.clone(),
        importance: data.importance,
        valid_from: time_anchor(data),
        valid_until: data.valid_to,
        expired_at: data.expired_at,
        layer: None,
    }
}

fn project(t: &Tetrahedron) -> CellPayload {
    project_payload(&t.data)
}

pub struct Space4Mirror {
    space: Space4,
    rng: Mutex<Rng>,
    /// 3D tetra id → 4D cell id (every mirrored cell; replay rebuilds it).
    ids: Mutex<HashMap<TetraId, PentaId>>,
    /// `space4_enabled == "live"`: the account's default retrieval channel.
    live: AtomicBool,
}

impl Space4Mirror {
    /// Build by replaying the whole 3D space the way the S1 bench rebuilds
    /// its own: by each record's time anchor ([`time_anchor`]), then by id,
    /// under [`REPLAY_SEED`]. The bench sorts its export by the same key —
    /// the export's `timestamp` field is the anchor — so on the same records
    /// this mirror *is* the space the verdict was measured on. (Sorting by
    /// the raw write time agreed with it only while no record carried a
    /// `valid_from` of its own.) The order is part of the ranking — a cell
    /// docks onto the same-label, same-era cells already present — and
    /// `Space::all_tetrahedrons` iterates a HashMap, whose order changes
    /// from process to process: replaying it as-is rebuilt a different graph
    /// on every restart.
    pub fn build(space: &Space, kappa: f64, t0_secs: i64) -> Self {
        let mirror = Space4Mirror {
            space: Space4::new(kappa, t0_secs),
            rng: Mutex::new(Rng::new(REPLAY_SEED)),
            ids: Mutex::new(HashMap::new()),
            live: AtomicBool::new(false),
        };
        let mut tetras = space.all_tetrahedrons();
        tetras.sort_by(|a, b| {
            time_anchor(&a.data)
                .cmp(&time_anchor(&b.data))
                .then(a.id.cmp(&b.id))
        });
        let mut rng = mirror.rng.lock();
        for t in &tetras {
            if let Some(pid) = mirror.space.create_full(project(t), &mut rng) {
                mirror.ids.lock().insert(t.id, pid);
            }
        }
        drop(rng);
        let mirrored = mirror.ids.lock().len();
        let skipped = tetras.len() - mirrored;
        if skipped > 0 {
            tracing::warn!(
                "[S4-mirror] replay: {} of {} cells rejected by the 4D guards",
                skipped,
                tetras.len()
            );
        }
        tracing::info!(
            "[S4-mirror] replayed {} cells (κ={}, t0={})",
            mirrored,
            kappa,
            t0_secs
        );
        mirror
    }

    /// Mirror one successful 3D create. Returns the 4D cell id.
    pub fn mirror_create(&self, t: &Tetrahedron) -> Option<PentaId> {
        let mut rng = self.rng.lock();
        let pid = self.space.create_full(project(t), &mut rng)?;
        drop(rng);
        self.ids.lock().insert(t.id, pid);
        Some(pid)
    }

    /// Mirror a removal (forget/tombstone sweep). Unknown ids are ignored.
    pub fn mirror_remove(&self, tetra_id: TetraId) -> bool {
        match self.ids.lock().remove(&tetra_id) {
            Some(pid) => self.space.remove_penta(pid),
            None => false,
        }
    }

    /// Mirror a label change: drop the old cell and re-project the payload
    /// under its new labels (M10 — keeps the live channel retrievable by the
    /// labels a memory carries now, not the ones it was created with).
    pub fn mirror_relabel(&self, tetra_id: TetraId, payload: &MemoryPayload) -> Option<PentaId> {
        self.mirror_remove(tetra_id);
        let mut rng = self.rng.lock();
        let pid = self.space.create_full(project_payload(payload), &mut rng)?;
        drop(rng);
        self.ids.lock().insert(tetra_id, pid);
        Some(pid)
    }

    /// Register a recall for retention stretching (M6 ranking hook).
    pub fn touch(&self, tetra_id: TetraId) {
        if let Some(&pid) = self.ids.lock().get(&tetra_id) {
            self.space.touch(pid);
        }
    }

    /// The 4D cell mirroring a 3D tetra, if any.
    pub fn penta_of(&self, tetra_id: TetraId) -> Option<PentaId> {
        self.ids.lock().get(&tetra_id).copied()
    }

    /// S4 M6: the 4D retrieval channel, ranked by
    /// [`domain::space4_search::search`](crate::domain::space4_search::search)
    /// — the same function the S1 shadow bench runs, so the shipped ranking
    /// and the validated one cannot drift apart. Touches returned cells
    /// (recall feeds retention stretch). Returns (tetra_id, score) — callers
    /// resolve payloads from the 3D space (the system of record).
    pub fn search_labels(
        &self,
        q_labels: &[String],
        as_of_secs: i64,
        k: usize,
    ) -> Vec<(TetraId, f64)> {
        let hits = crate::domain::space4_search::search(&self.space, q_labels, as_of_secs, k);
        // the id map runs 3D → 4D (one cell per record); a handful of hits
        // makes the reverse lookup a short scan
        let ids = self.ids.lock();
        hits.into_iter()
            .filter_map(|h| {
                let tetra = ids
                    .iter()
                    .find(|(_, pid)| **pid == h.id)
                    .map(|(tid, _)| *tid)?;
                Some((tetra, h.score))
            })
            .collect()
    }

    /// Structural stats (T1′ census, era purity — the S2 readout basis).
    pub fn stats(&self) -> SpaceStats {
        self.space.stats()
    }

    /// Direct handle for the M6 retrieval channel.
    pub fn space(&self) -> &Space4 {
        &self.space
    }

    /// Build from the storage meta dials installed by S4 M3:
    /// `space4_enabled` `"mirror"` (opt-in channel) or `"live"` (account
    /// default channel) → Some (replayed, `live` flag set accordingly),
    /// anything else → None. κ comes from `space4_kappa`; the graduated
    /// default is 1.0 (the S1-validated coupling). The fusion weight of the
    /// diffusion rank comes from `space4_ppr` (unset or unparsable → the
    /// shipped [`FUSION_PPR`](crate::domain::space4_search::FUSION_PPR)).
    pub fn from_storage_dials(
        storage: &crate::engine::storage::StorageManager,
        space: &Space,
    ) -> Option<Arc<Self>> {
        let enabled = storage.get_meta("space4_enabled").unwrap_or_default();
        if enabled != "mirror" && enabled != "live" {
            return None;
        }
        let kappa: f64 = storage
            .get_meta("space4_kappa")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1.0);
        let fusion_ppr = storage
            .get_meta("space4_ppr")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(crate::domain::space4_search::FUSION_PPR);
        let t0: i64 = storage
            .get_meta("space_t0_secs")
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| {
                // No anchor yet (empty space): defer to the first write's
                // lazy anchoring — t0 = now keeps w ≈ 0 until then.
                chrono::Utc::now().timestamp()
            });
        let mirror = Self::build(space, kappa, t0);
        mirror.set_fusion_ppr(fusion_ppr);
        mirror.set_live(enabled == "live");
        tracing::info!(
            "[S4-mirror] dial={} ({} channel, ppr={})",
            enabled,
            if mirror.live() { "default" } else { "opt-in" },
            mirror.fusion_ppr()
        );
        Some(Arc::new(mirror))
    }

    /// Is this mirror the account's default retrieval channel?
    pub fn live(&self) -> bool {
        self.live.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_live(&self, on: bool) {
        self.live.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// The fusion weight of the diffusion rank in this mirror's searches
    /// (the rest goes to label overlap × era proximity).
    pub fn fusion_ppr(&self) -> f64 {
        self.space.fusion_ppr()
    }

    /// Set it on the running mirror — the next search is ranked with it.
    pub fn set_fusion_ppr(&self, weight: f64) {
        self.space.set_fusion_ppr(weight);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tetra::MemoryPayload;
    use crate::domain::vertex::Point3;

    const T0: i64 = 1_767_225_600;

    fn tetra(id: u64, labels: &[&str], day: i64) -> Tetrahedron {
        Tetrahedron {
            id,
            vertex_ids: [0; 4],
            core: Point3::new(id as f64, 0.0, 0.0),
            data: MemoryPayload {
                content: format!("mem-{id}"),
                content_hash: id * 97,
                labels: labels.iter().map(|s| s.to_string()).collect(),
                timestamp: T0 + day * 86_400,
                aliases: vec![],
                embedding: vec![],
                importance: 1.0,
                enforced: false,
                rationale: None,
                access_count: 0,
                memory_type: None,
                identity_stamp: None,
                source_agent: None,
                valid_from: 0,
                valid_to: None,
                last_reviewed_ts: None,
                expired_at: None,
                invalidated_at: None,
                memory_class: None,
            },
            mass: 1.0,
        }
    }

    fn seeded_space() -> Space {
        let space = Space::new();
        for i in 0..6u64 {
            let t = tetra(i, &["kg", &format!("topic-{i}")], 10);
            let pos = Tetrahedron::compute_vertices(t.core);
            space.add_tetrahedron(&t, &pos).unwrap();
        }
        space
    }

    #[test]
    fn replay_then_mirror_create_and_remove() {
        let space = seeded_space();
        let mirror = Space4Mirror::build(&space, 1.0, T0);
        let st = mirror.stats();
        assert_eq!(st.pentas, 6, "all replayed cells land");
        // Same-topic same-era cells dock into clusters; the 7% orphan
        // diversity seed may split the chain — structural invariants only.
        assert!(st.clusters >= 1 && st.clusters <= 6);
        assert!(
            st.largest_cluster >= 2,
            "anchored placement docks same-topic cells: {:?}",
            st
        );
        // T1′ support holds on replayed production shapes.
        for k in st.pair_sharing_hist.keys() {
            assert!(matches!(k, 0 | 1 | 5), "T1′ violated: share {k}");
        }

        // Incremental create mirrors and maps.
        let t7 = tetra(7, &["kg"], 10);
        let pid7 = mirror.mirror_create(&t7).expect("mirror create lands");
        assert_eq!(mirror.penta_of(7), Some(pid7));
        assert_eq!(mirror.stats().pentas, 7);

        // Touch + remove round-trip.
        mirror.touch(7);
        assert!(mirror.mirror_remove(7));
        assert_eq!(mirror.penta_of(7), None);
        assert_eq!(mirror.stats().pentas, 6);
        assert!(!mirror.mirror_remove(7), "second remove is a no-op");
    }

    #[test]
    fn kappa_zero_mirror_is_degenerate_safe() {
        // κ = 0 collapses the metric onto xyz — the mirror must still build
        // and never panic (guards all operate in the degenerate metric).
        let space = seeded_space();
        let mirror = Space4Mirror::build(&space, 0.0, T0);
        assert_eq!(mirror.stats().pentas, 6);
    }

    #[test]
    fn handle_exposes_engine_for_m6() {
        let mirror = Space4Mirror::build(&seeded_space(), 1.0, T0);
        let snap = mirror
            .space()
            .snapshot_valid(&["kg".to_string()], T0 + 11 * 86_400);
        assert_eq!(snap.len(), 6, "all cells valid at day 11 (no expiry set)");
    }

    #[test]
    fn m6_search_labels_ranks_topic_and_maps_back() {
        // A space with two topics in two eras; query the old era of "kg".
        let space = Space::new();
        for i in 0..3u64 {
            let t = tetra(i, &["kg", &format!("k-{i}")], 10);
            let pos = Tetrahedron::compute_vertices(t.core);
            space.add_tetrahedron(&t, &pos).unwrap();
        }
        for i in 10..12u64 {
            let t = tetra(i, &["ai", &format!("a-{i}")], 200);
            let pos = Tetrahedron::compute_vertices(t.core);
            space.add_tetrahedron(&t, &pos).unwrap();
        }
        let mirror = Space4Mirror::build(&space, 1.0, T0);

        // as_of near day 10: kg-topic cells must outrank the far-era ai ones.
        let hits = mirror.search_labels(&["kg".to_string()], T0 + 12 * 86_400, 5);
        assert!(!hits.is_empty(), "bridged labels must retrieve");
        assert!(
            hits.iter().all(|(id, _)| *id < 3),
            "era proximity must rank the kg era on top: {hits:?}"
        );
        // Recall registration fires (access counts grow).
        assert!(
            mirror
                .space()
                .get(mirror.penta_of(hits[0].0).unwrap())
                .map(|p| p.access_count >= 1)
                .unwrap_or(false),
            "search touches its hits"
        );
    }

    #[test]
    fn relabel_reprojects_the_cell_under_its_new_labels() {
        let space = seeded_space();
        let mirror = Space4Mirror::build(&space, 1.0, T0);
        let as_of = T0 + 12 * 86_400;

        for id in [3u64, 4] {
            let payload = tetra(id, &["ai"], 10).data;
            let pid = mirror.mirror_relabel(id, &payload).expect("relabel lands");
            assert_eq!(mirror.penta_of(id), Some(pid));
        }
        assert_eq!(mirror.stats().pentas, 6, "one cell out, one cell in");

        let hits = mirror.search_labels(&["ai".to_string()], as_of, 5);
        assert!(
            hits.iter().any(|(id, _)| *id == 3 || *id == 4),
            "findable by the new label: {hits:?}"
        );
        let old = mirror.search_labels(&["topic-3".to_string()], as_of, 5);
        assert!(
            old.iter().all(|(id, _)| *id != 3),
            "not by the label it dropped: {old:?}"
        );
    }

    #[test]
    fn replay_is_the_bench_build() {
        // Four labels, five eras each, two same-era cells per (label, era):
        // creation order is id order, but write-history order interleaves the
        // labels. A third of the records carries a story time (`valid_from`)
        // earlier than its write time, so the bench's key — time anchor, then
        // id — is not the raw write order. The S1 bench replays by that key
        // under its own seed — the mirror must grow the very same space.
        const VOCAB: [&str; 4] = ["kg", "ai", "ops", "data"];
        let space = Space::new();
        for i in 0..40i64 {
            let day = 10 + (i % 10) / 2 * 100;
            let labels = [VOCAB[(i / 10) as usize]];
            let mut t = tetra(i as u64, &labels, day);
            if i % 3 == 0 {
                t.data.valid_from = T0 + (day - 50) * 86_400;
            }
            let pos = Tetrahedron::compute_vertices(t.core);
            space.add_tetrahedron(&t, &pos).unwrap();
        }

        // the fixture must tell the bench's key apart from the write order
        let replay_ids = |key: fn(&Tetrahedron) -> i64| {
            let mut rows = space.all_tetrahedrons();
            rows.sort_by(|a, b| key(a).cmp(&key(b)).then(a.id.cmp(&b.id)));
            rows.iter().map(|t| t.id).collect::<Vec<TetraId>>()
        };
        assert_ne!(
            replay_ids(|t| t.data.timestamp),
            replay_ids(|t| time_anchor(&t.data))
        );

        // the bench's rebuild, inlined: its key, the bench seed
        let mut rows = space.all_tetrahedrons();
        rows.sort_by(|a, b| {
            time_anchor(&a.data)
                .cmp(&time_anchor(&b.data))
                .then(a.id.cmp(&b.id))
        });
        let bench = Space4::new(1.0, T0);
        let mut rng = Rng::new(REPLAY_SEED);
        let mut bench_tetra = HashMap::new();
        for t in &rows {
            if let Some(pid) = bench.create_full(project(t), &mut rng) {
                bench_tetra.insert(pid, t.id);
            }
        }

        let mirror = Space4Mirror::build(&space, 1.0, T0);
        assert!(
            mirror.stats().largest_cluster >= 2,
            "same-era same-label cells dock: {:?}",
            mirror.stats()
        );
        assert_eq!(
            mirror.space().sharing_adjacency(),
            bench.sharing_adjacency(),
            "same records, same order, same seed = same docking graph"
        );
        let as_of = T0 + 500 * 86_400;
        for label in VOCAB {
            let q = [label.to_string()];
            let want: Vec<(TetraId, f64)> =
                crate::domain::space4_search::search(&bench, &q, as_of, 8)
                    .into_iter()
                    .map(|h| (bench_tetra[&h.id], h.score))
                    .collect();
            assert_eq!(mirror.search_labels(&q, as_of, 8), want, "label {label}");
        }
    }

    #[test]
    fn storage_dials_off_mirror_live() {
        let dir = std::env::temp_dir().join(format!("epicode-s4-dials-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let storage = crate::engine::storage::StorageManager::new(&dir).unwrap();
        let space = seeded_space();

        storage.set_meta("space4_enabled", "off").unwrap();
        assert!(Space4Mirror::from_storage_dials(&storage, &space).is_none());
        storage.set_meta("space4_enabled", "bogus").unwrap();
        assert!(Space4Mirror::from_storage_dials(&storage, &space).is_none());

        storage.set_meta("space4_enabled", "mirror").unwrap();
        let opt_in = Space4Mirror::from_storage_dials(&storage, &space).expect("mirror dial");
        assert!(!opt_in.live(), "mirror is the opt-in channel only");
        assert_eq!(opt_in.stats().pentas, 6);

        storage.set_meta("space4_enabled", "live").unwrap();
        storage.set_meta("space4_kappa", "1.0").unwrap();
        let live = Space4Mirror::from_storage_dials(&storage, &space).expect("live dial");
        assert!(live.live(), "live is the account default channel");
        assert_eq!(live.stats().pentas, 6);
        assert_eq!(
            live.fusion_ppr(),
            crate::domain::space4_search::FUSION_PPR,
            "no dial installed: the shipped weight"
        );

        // the diffusion dial is read on build, and an unparsable one falls back
        storage.set_meta("space4_ppr", "0.25").unwrap();
        let dialled = Space4Mirror::from_storage_dials(&storage, &space).expect("live dial");
        assert_eq!(dialled.fusion_ppr(), 0.25);
        dialled.set_fusion_ppr(0.0);
        assert_eq!(dialled.fusion_ppr(), 0.0, "the running mirror takes it");
        storage.set_meta("space4_ppr", "off").unwrap();
        let fallback = Space4Mirror::from_storage_dials(&storage, &space).expect("live dial");
        assert_eq!(
            fallback.fusion_ppr(),
            crate::domain::space4_search::FUSION_PPR
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m6_bridge_extracts_labels_from_free_text() {
        use std::collections::HashMap;
        let mut idx: HashMap<String, Vec<TetraId>> = HashMap::new();
        for lab in ["kg", "ai", "deploy", "identity-boundary", "数据库"] {
            idx.insert(lab.to_string(), vec![1]);
        }
        let q1 = crate::engine::search_engine::bridge_query_labels(
            "how did the kg deploy go",
            &Mutex::new(idx.clone()),
        );
        assert!(q1.contains(&"kg".to_string()) && q1.contains(&"deploy".to_string()));
        let q2 =
            crate::engine::search_engine::bridge_query_labels("数据库迁移方案", &Mutex::new(idx));
        assert!(
            q2.contains(&"数据库".to_string()),
            "CJK substring match works"
        );
        let q3 = crate::engine::search_engine::bridge_query_labels(
            "nothing matches here",
            &Mutex::new(HashMap::new()),
        );
        assert!(q3.is_empty(), "empty vocabulary bridges to nothing");
    }

    #[test]
    fn ascii_labels_bridge_on_word_boundaries() {
        use std::collections::HashMap;
        let vocab = [
            "ai",
            "go",
            "git",
            "ml",
            "ui",
            "web",
            "system",
            "python",
            "user",
            "database",
            "deploy",
            "archive",
            "business",
            "priority",
            "test",
            "v5",
            "#6056",
            "action:12",
            "数据库",
        ];
        let index = Mutex::new(
            vocab
                .iter()
                .map(|l| (l.to_string(), vec![1 as TetraId]))
                .collect::<HashMap<_, _>>(),
        );
        let bridged = |q: &str| crate::engine::search_engine::bridge_query_labels(q, &index);
        let only = |q: &str, lab: &str| assert_eq!(bridged(q), vec![lab.to_string()], "{q:?}");

        // A word of its own, in any case, also right next to CJK text.
        only("AI 发展", "ai");
        only("部署git", "git");
        only("Python3 环境", "python");

        // Inside another word: no. The substring rule bridged every one of
        // these, and the 4D channel answered with a page of off-topic cells.
        for (q, lab) in [
            ("digital 签名", "git"),
            ("email 发不出去", "ai"),
            ("build 失败", "ui"),
            ("html 解析", "ml"),
            ("going to deploy", "go"),
            ("systemd 重启", "system"),
            ("web3 钱包", "web"),
            ("uid 冲突", "ui"),
        ] {
            assert!(
                !bridged(q).contains(&lab.to_string()),
                "{q:?} must not bridge {lab:?}: {:?}",
                bridged(q)
            );
        }

        // A long label keeps its regular inflections and a trailing number.
        only("python3 怎么装", "python");
        only("user2 看不到", "user");
        only("databases 迁移", "database");
        only("deployed 在 5 月", "deploy");
        only("正在 deploying", "deploy");
        only("testers 反馈", "test");
        only("archived 记录", "archive");
        only("archiving 流程", "archive");
        only("businesses 纾困", "business");
        only("所有 priorities", "priority");
        // but not a derivation
        assert!(bridged("deployment 上线").is_empty());

        // A label that ends in a digit is whole-word only at that end.
        assert_eq!(bridged("v50 和 v5"), vec!["v5".to_string()]);
        assert!(bridged("issue#60561").is_empty());
        only("#6056 修了吗", "#6056");
        assert!(bridged("action:120").is_empty());
        only("action:12 进展", "action:12");

        // Non-ASCII labels keep the substring rule.
        only("数据库迁移方案", "数据库");
    }
}
