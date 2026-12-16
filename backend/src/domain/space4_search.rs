//! Geometry-reading retrieval — the 4D search behind the S1 verdict
//! (#369), and the single implementation of it: the in-process
//! [`Space4Mirror`](crate::engine::space4_mirror::Space4Mirror) and the
//! external shadow bench both call [`search`]. The thing epicode's 3D space
//! never had ("三条检索路径从不读空间坐标", 11-08 report): here the space IS
//! the index.
//!
//! * **as_of slice** — bitemporal snapshot as a hyperplane cut, with Zep
//!   shadow semantics (`Validity::BelievedStale` inside the
//!   [expired, invalidated) band).
//! * **Space-PPR** — Personalized PageRank over the vertex-sharing graph,
//!   seeded by label match × era proximity, damped 0.15/0.85 and fused
//!   `w·ppr_norm + (1−w)·seed_norm` (the KG graph mode's convention;
//!   `w` = [`FUSION_PPR`] unless the account dial `space4_ppr` sets it).
//!   Only seed cells come back: diffusion re-ranks what the labels picked
//!   out, it never promotes an off-label cell. Because sharing is
//!   era-quantized (T1′), diffusion is naturally band-local: rank flows
//!   within a (topic, era) stratum and leaks across eras only through
//!   genuine cross-era dockings.
//!
//! All signals are geometric — no embeddings involved. A pure read over
//! `Space4` and the time axis (law layer); the only write is the recall
//! touch on the returned cells. M6 ported this from the shadow by
//! paraphrase and drifted on three points (fusion weights swapped,
//! off-label frontier cells returned, LIFO instead of BFS): against the 109
//! real S1 queries the shipped ranking then overlapped the shadow's on only
//! 2.15 of its top 5.

use std::cmp::Ordering;
use std::collections::{HashMap, VecDeque};

use super::geo4::w_of_unix_secs;
use super::space4::{PentaId, SnapshotCell, Space4, Validity};

/// PPR damping seed weight (epicode: rank = 0.15·seed + 0.85·M·rank).
pub const PPR_SEED: f64 = 0.15;
/// PPR iterations (epicode PPR_ITER = 15).
pub const PPR_ITER: usize = 15;
/// BFS frontier cap for the diffusion subgraph. 800 is the S1 shadow's value;
/// the 2000 an earlier comment referred to was the old graph-mode diffusion,
/// which left with v3.0.0.
pub const PPR_FRONTIER: usize = 800;
/// Final fusion weight of the normalized PPR rank; the seed takes the rest.
pub const FUSION_PPR: f64 = 0.6;
/// Era proximity falloff: exp(−ERA_BETA·|Δw|) — one era ≈ ⅛ the weight.
pub const ERA_BETA: f64 = 2.0;
/// Shadow-band demotion: a BelievedStale cell seeds at half weight (v0.3).
/// The halving acts on the seed value itself, so the PPR injection, the rank
/// it carries through diffusion and the seed term of the fusion all halve
/// together — an uncertain memory stays visible but no longer competes on
/// equal terms with a memory known to be true.
pub const STALE_SEED_FACTOR: f64 = 0.5;

#[derive(Clone, Debug)]
pub struct Hit {
    pub id: PentaId,
    pub score: f64,
    pub ppr: f64,
    pub seed: f64,
    pub validity: Validity,
}

/// Seed score from a snapshot cell: label overlap × era proximity.
/// Pure geometry — importance/embeddings deliberately excluded.
fn seed_score(s: &SnapshotCell, q_labels_len: usize, w_q: f64) -> f64 {
    if s.label_overlap == 0 || q_labels_len == 0 {
        return 0.0;
    }
    let overlap = s.label_overlap as f64 / q_labels_len.max(s.labels_len) as f64;
    let era = (-(s.core_w - w_q).abs() * ERA_BETA).exp();
    overlap * era
}

/// Final fusion over the frontier maxima: `w_ppr·ppr_norm + rest·seed_norm`.
fn fuse(w_ppr: f64, ppr: f64, ppr_max: f64, seed: f64, seed_max: f64) -> f64 {
    w_ppr * (ppr / ppr_max) + (1.0 - w_ppr) * (seed / seed_max)
}

/// The 4D search: slice → seed → Space-PPR → fusion, ranked by score
/// (ties by cell id) and cut to `k`. Touches (registers recall for) the
/// returned hits — retrieval feeds the lifecycle. An empty `q_labels`, or
/// one that matches no cell in the slice, yields no hits: the channel is
/// pure 4D, and backfilling is the caller's policy.
pub fn search(space: &Space4, q_labels: &[String], as_of_secs: i64, k: usize) -> Vec<Hit> {
    let w_q = w_of_unix_secs(as_of_secs, space.t0_secs);
    let w_ppr = space.fusion_ppr();

    // 1) one-lock snapshot slice → seeds (label overlap × era proximity)
    let snap = space.snapshot_valid(q_labels, as_of_secs);
    let mut seeds: HashMap<PentaId, f64> = HashMap::new();
    let mut validity: HashMap<PentaId, Validity> = HashMap::new();
    for s in &snap {
        let score = seed_score(s, q_labels.len(), w_q);
        if score > 0.0 {
            // v0.3 影子带降权：BelievedStale 种子 ×0.5，注入与融合同步减半
            let score = if s.validity == Validity::BelievedStale {
                score * STALE_SEED_FACTOR
            } else {
                score
            };
            seeds.insert(s.id, score);
            validity.insert(s.id, s.validity);
        }
    }
    if seeds.is_empty() {
        return Vec::new();
    }

    // 2) bounded BFS over the sharing graph from the seeds (FIFO, neighbours
    //    in id order — the frontier cut at PPR_FRONTIER is deterministic)
    let adj_all = space.sharing_adjacency_cached();
    let mut seen: Vec<PentaId> = Vec::new();
    let mut seen_set: HashMap<PentaId, bool> = HashMap::new();
    let mut roots: Vec<PentaId> = seeds.keys().copied().collect();
    roots.sort_unstable();
    let mut queue: VecDeque<PentaId> = roots.iter().copied().collect();
    for &s in &roots {
        seen_set.insert(s, true);
    }
    while let Some(cur) = queue.pop_front() {
        seen.push(cur);
        if seen.len() >= PPR_FRONTIER {
            break;
        }
        if let Some(nbrs) = adj_all.get(&cur) {
            let mut sorted: Vec<(PentaId, f64)> = nbrs.clone();
            sorted.sort_by_key(|(n, _)| *n);
            for (n, _) in sorted {
                if !seen_set.get(&n).copied().unwrap_or(false) {
                    seen_set.insert(n, true);
                    queue.push_back(n);
                }
            }
        }
    }
    // adjacency restricted to the frontier, indexed in cell-id order: the
    // sources are the cells the BFS popped; a source's neighbours are the
    // frontier cells it shares a vertex with
    let mut order: Vec<PentaId> = seen_set
        .keys()
        .copied()
        .chain(seeds.keys().copied())
        .collect();
    order.sort_unstable();
    order.dedup();
    let at: HashMap<PentaId, usize> = order.iter().enumerate().map(|(i, &id)| (id, i)).collect();
    let mut sources: Vec<usize> = seen.iter().map(|id| at[id]).collect();
    sources.sort_unstable();
    let edges: Vec<Vec<(usize, f64)>> = sources
        .iter()
        .map(|&a| {
            let mut filt: Vec<(usize, f64)> = adj_all
                .get(&order[a])
                .into_iter()
                .flatten()
                .filter_map(|(b, w)| at.get(b).map(|&j| (j, *w)))
                .collect();
            filt.sort_by_key(|(j, _)| *j);
            filt
        })
        .collect();

    // 3) power iteration: rank = 0.15·seed + 0.85·Mᵀ·rank (row-normalized M).
    //    Both loops walk the frontier in cell-id order, never in HashMap
    //    order: a floating-point sum depends on the order it is made in, a
    //    HashMap's order is reseeded per table, and two cells whose ranks are
    //    equal by construction then traded places from one call to the next
    //    — "ties by cell id" below never got to decide (#468).
    let seed_of: Vec<f64> = order
        .iter()
        .map(|id| seeds.get(id).copied().unwrap_or(0.0))
        .collect();
    let mut rank: Vec<f64> = seed_of.clone();
    for _ in 0..PPR_ITER {
        let mut next: Vec<f64> = seed_of.iter().map(|s| PPR_SEED * s).collect();
        for (&src, nbrs) in sources.iter().zip(&edges) {
            let r = rank[src];
            if r <= 0.0 || nbrs.is_empty() {
                continue;
            }
            let wsum: f64 = nbrs.iter().map(|(_, w)| *w).sum();
            for &(dst, w) in nbrs {
                next[dst] += (1.0 - PPR_SEED) * r * (w / wsum);
            }
        }
        rank = next;
    }

    // 4) fusion + top-k: seeds only — the frontier cells that diffusion
    //    reached without a label relation carry rank but are not hits
    let ppr_max = rank.iter().cloned().fold(0.0_f64, f64::max).max(1e-12);
    let seed_max = seeds.values().cloned().fold(0.0_f64, f64::max).max(1e-12);
    let mut hits: Vec<Hit> = order
        .iter()
        .enumerate()
        .filter(|(i, _)| seed_of[*i] > 0.0)
        .map(|(i, &id)| {
            let s = seed_of[i];
            Hit {
                id,
                score: fuse(w_ppr, rank[i], ppr_max, s, seed_max),
                ppr: rank[i],
                seed: s,
                validity: validity.get(&id).copied().unwrap_or(Validity::True),
            }
        })
        .collect();
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(Ordering::Equal)
            .then(a.id.cmp(&b.id))
    });
    hits.truncate(k);

    // retrieval feeds lifecycle: register recalls
    for h in &hits {
        space.touch(h.id);
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::geo4::{canonical_offsets, Vec4};
    use crate::domain::space4::CellPayload;

    const T0: i64 = 1_767_225_600; // 2026-01-01T00:00:00Z
    const DAY: i64 = 86_400;

    fn cell(labels: &[&str], day: i64) -> CellPayload {
        CellPayload::new(
            &labels.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            1.0,
            T0 + day * DAY,
            None,
        )
    }

    /// A core at (x, 0, 0) in the era of `day`.
    fn core(x: f64, day: i64) -> Vec4 {
        Vec4::new(x, 0.0, 0.0, w_of_unix_secs(T0 + day * DAY, T0))
    }

    fn ids(hits: &[Hit]) -> Vec<PentaId> {
        hits.iter().map(|h| h.id).collect()
    }

    #[test]
    fn diffusion_never_promotes_an_off_label_cell() {
        // an off-label cell docked onto the seed (one shared vertex) receives
        // rank, but only seeds are hits
        let s = Space4::new(1.0, T0);
        let a = core(0.0, 10);
        let o = canonical_offsets();
        let kg = s.insert_penta(a, cell(&["kg"], 10)).unwrap().0;
        let (off, shared) = s
            .insert_penta(a + (o[1] - o[0]), cell(&["other"], 10))
            .unwrap();
        assert_eq!(shared, 1, "the off-label cell docks onto the seed");

        let hits = search(&s, &["kg".to_string()], T0 + 11 * DAY, 5);
        assert_eq!(ids(&hits), vec![kg], "{hits:?}");
        assert!(
            (hits[0].score - 1.0).abs() < 1e-12,
            "the lone seed tops both maxima: {hits:?}"
        );
        assert_eq!(hits[0].validity, Validity::True);
        assert_eq!(s.get(kg).unwrap().access_count, 1, "a hit is touched");
        assert_eq!(
            s.get(off).unwrap().access_count,
            0,
            "an off-label neighbour is not"
        );
    }

    #[test]
    fn fusion_weights_ppr_over_seed() {
        assert!((fuse(FUSION_PPR, 1.0, 1.0, 0.0, 1.0) - FUSION_PPR).abs() < 1e-12);
        assert!((fuse(FUSION_PPR, 0.0, 1.0, 1.0, 1.0) - (1.0 - FUSION_PPR)).abs() < 1e-12);
        // the dial's two ends: seed alone, diffusion alone
        assert_eq!(fuse(0.0, 1.0, 1.0, 0.0, 1.0), 0.0);
        assert_eq!(fuse(0.0, 0.0, 1.0, 1.0, 1.0), 1.0);
        assert_eq!(fuse(1.0, 1.0, 1.0, 0.0, 1.0), 1.0);
        assert_eq!(fuse(1.0, 0.0, 1.0, 1.0, 1.0), 0.0);
    }

    #[test]
    fn the_dial_trades_seed_order_for_diffusion_order() {
        // a lone cell from the era nearest the query has the top seed; five
        // same-label cells from an earlier era, docked so that every pair of
        // them shares a vertex, carry far more diffusion rank. The five are a
        // clique, not a star, and three of them have equal diffusion ranks,
        // so the test asks for the set, not for one cell of it.
        let s = Space4::new(1.0, T0);
        assert_eq!(
            s.fusion_ppr(),
            FUSION_PPR,
            "the shipped weight is the default"
        );
        let lone = s.insert_penta(core(0.0, 11), cell(&["kg"], 11)).unwrap().0;
        let o = canonical_offsets();
        let hub = core(50.0, 10);
        let mut ring = vec![s.insert_penta(hub, cell(&["kg"], 10)).unwrap().0];
        for i in 1..5 {
            ring.push(
                s.insert_penta(hub + (o[i] - o[0]), cell(&["kg"], 10))
                    .unwrap()
                    .0,
            );
        }
        let adjacency = s.sharing_adjacency_cached();
        for id in &ring {
            assert_eq!(
                adjacency[id].len(),
                4,
                "every cell of the ring shares a vertex with each of the others"
            );
        }
        let mut ring_sorted = ring.clone();
        ring_sorted.sort_unstable();
        let q = ["kg".to_string()];
        let as_of = T0 + 12 * DAY;

        let top_five = |hits: &[Hit]| {
            let mut top: Vec<PentaId> = ids(hits)[..5].to_vec();
            top.sort_unstable();
            top
        };

        s.set_fusion_ppr(0.0);
        let hits = search(&s, &q, as_of, 10);
        let lone_hit = hits.iter().find(|h| h.id == lone).unwrap();
        let ring_hit = hits.iter().find(|h| h.id == ring[0]).unwrap();
        assert!(lone_hit.seed > ring_hit.seed, "{hits:?}");
        assert!(ring_hit.ppr > lone_hit.ppr, "{hits:?}");
        assert_eq!(ids(&hits)[0], lone, "weight 0 ranks by seed alone");

        s.set_fusion_ppr(1.0);
        let hits = search(&s, &q, as_of, 10);
        assert_eq!(
            top_five(&hits),
            ring_sorted,
            "weight 1 ranks by diffusion alone: {hits:?}"
        );
        assert_eq!(ids(&hits)[5], lone, "{hits:?}");

        s.set_fusion_ppr(FUSION_PPR);
        let hits = search(&s, &q, as_of, 10);
        assert_eq!(
            top_five(&hits),
            ring_sorted,
            "the default lets diffusion lead: {hits:?}"
        );
    }

    #[test]
    fn the_dial_is_clamped() {
        let s = Space4::new(1.0, T0);
        s.set_fusion_ppr(7.0);
        assert_eq!(s.fusion_ppr(), 1.0);
        s.set_fusion_ppr(-1.0);
        assert_eq!(s.fusion_ppr(), 0.0);
        s.set_fusion_ppr(f64::NAN);
        assert_eq!(s.fusion_ppr(), FUSION_PPR, "NaN restores the default");
    }

    #[test]
    fn tied_cells_keep_one_order_across_calls() {
        // the dial test's ring: five same-label cells, every pair sharing a
        // vertex. The hub and the two cells docked along the offsets without
        // a time component sit on one time coordinate: same seed, same
        // neighbourhood, diffusion ranks equal by construction — as
        // floating-point sums, only when every call adds the same terms in
        // the same order. Walked in HashMap order they differed in the last
        // bit from call to call and traded places (#468).
        let s = Space4::new(1.0, T0);
        let o = canonical_offsets();
        let hub = core(50.0, 10);
        let mut ring = vec![s.insert_penta(hub, cell(&["kg"], 10)).unwrap().0];
        for i in 1..5 {
            ring.push(
                s.insert_penta(hub + (o[i] - o[0]), cell(&["kg"], 10))
                    .unwrap()
                    .0,
            );
        }
        ring.sort_unstable();
        s.set_fusion_ppr(1.0);
        let q = ["kg".to_string()];
        let mut tied_ranks: Vec<u64> = Vec::new();
        for _ in 0..200 {
            let hits = search(&s, &q, T0 + 12 * DAY, 10);
            assert_eq!(
                ids(&hits),
                ring,
                "ranked by diffusion alone, ties by cell id: {hits:?}"
            );
            assert!(
                hits[0].seed == hits[1].seed && hits[1].seed == hits[2].seed,
                "the first three share one time coordinate: {hits:?}"
            );
            assert!(
                hits[2].ppr > hits[3].ppr && hits[3].ppr > hits[4].ppr,
                "the two cells off that coordinate rank below: {hits:?}"
            );
            tied_ranks.extend(hits[..3].iter().map(|h| h.ppr.to_bits()));
        }
        assert!(
            tied_ranks.iter().all(|b| *b == tied_ranks[0]),
            "the tied ranks are equal bit for bit, call after call"
        );
    }

    #[test]
    fn unbridged_queries_return_nothing() {
        let s = Space4::new(1.0, T0);
        s.insert_penta(core(0.0, 10), cell(&["kg"], 10)).unwrap();
        let as_of = T0 + 11 * DAY;
        assert!(
            search(&s, &[], as_of, 5).is_empty(),
            "no labels bridge nothing"
        );
        assert!(
            search(&s, &["ai".to_string()], as_of, 5).is_empty(),
            "an off-vocabulary label bridges nothing"
        );
    }

    #[test]
    fn as_of_slices_before_ranking() {
        let s = Space4::new(1.0, T0);
        let early = s
            .insert_penta(core(0.0, 10), cell(&["deploy"], 10))
            .unwrap()
            .0;
        let late = s
            .insert_penta(core(50.0, 300), cell(&["deploy"], 300))
            .unwrap()
            .0;
        let ids_at = |as_of: i64| ids(&search(&s, &["deploy".to_string()], as_of, 5));
        assert_eq!(
            ids_at(T0 + 12 * DAY),
            vec![early],
            "the late cell does not exist yet"
        );
        let now = ids_at(T0 + 301 * DAY);
        assert_eq!(
            now,
            vec![late, early],
            "era proximity ranks the late era on top"
        );
    }

    #[test]
    fn stale_seeds_carry_half_weight() {
        let s = Space4::new(1.0, T0);
        let fresh = s.insert_penta(core(0.0, 10), cell(&["kg"], 10)).unwrap().0;
        let mut ceased = cell(&["kg"], 10);
        ceased.expired_at = Some(T0 + 10 * DAY + 3_600);
        let stale = s.insert_penta(core(50.0, 10), ceased).unwrap().0;

        let hits = search(&s, &["kg".to_string()], T0 + 11 * DAY, 5);
        assert_eq!(
            ids(&hits),
            vec![fresh, stale],
            "the fresh seed outranks the stale one"
        );
        assert_eq!(hits[0].validity, Validity::True);
        assert_eq!(hits[1].validity, Validity::BelievedStale);
        assert!(
            (hits[0].seed - 2.0 * hits[1].seed).abs() < 1e-12,
            "{hits:?}"
        );
    }

    #[test]
    fn k_cuts_after_ranking() {
        let s = Space4::new(1.0, T0);
        let mut placed = Vec::new();
        for i in 0..4 {
            placed.push(
                s.insert_penta(core(50.0 * i as f64, 10), cell(&["kg"], 10))
                    .unwrap()
                    .0,
            );
        }
        let hits = search(&s, &["kg".to_string()], T0 + 11 * DAY, 2);
        assert_eq!(hits.len(), 2);
        placed.sort_unstable();
        assert_eq!(ids(&hits), placed[..2], "equal scores tie-break by cell id");
    }
}
