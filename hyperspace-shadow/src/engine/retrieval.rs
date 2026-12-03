//! Geometry-reading retrieval (v0.2) — the thing epicode's 3D space never
//! had ("三条检索路径从不读空间坐标", 11-08 report). Here the space IS the
//! index:
//!
//! * **as_of slice** — bitemporal snapshot as a hyperplane cut, with Zep
//!   shadow semantics (`Validity::BelievedStale` inside the
//!   [expired, invalidated) band).
//! * **era neighborhood** — cells whose cores sit within `tol` w-units of a
//!   query stratum (era browsing).
//! * **Space-PPR** — Personalized PageRank over the vertex-sharing graph,
//!   seeded by label match × era proximity, damped 0.15/0.85 with epicode's
//!   fusion constants (0.6·ppr + 0.4·seed). Because sharing is era-quantized
//!   (T1′), diffusion is naturally band-local: rank flows within a
//!   (topic, era) stratum and leaks across eras only through genuine
//!   cross-era dockings.
//!
//! The search itself is the main repo's `epicode::domain::space4_search`:
//! the S1 verdict was measured on this ranking, so the backend ships the very
//! same function and this module is the bench-facing wrapper around it. (M6
//! had paraphrased it into the backend and drifted — fusion weights swapped,
//! off-label frontier cells returned, LIFO frontier: 2.15 of 5 top-5 overlap
//! with this ranking on the 109 real S1 queries.)
//!
//! All signals are geometric — no embeddings involved. This is a NEW
//! retrieval channel complementary to HNSW/BM25, not a replacement.

use epicode::domain::geo4::valid_at;
use epicode::domain::space4::{PentaId, Pentachoron, Space4};

pub use crate::engine::space4::Validity;
pub use epicode::domain::space4_search::{
    search as search_cells, Hit, ERA_BETA, FUSION_PPR, PPR_FRONTIER, PPR_ITER, PPR_SEED,
    STALE_SEED_FACTOR,
};

/// Bitemporal validity of a cell at compressed time `w`; `None` = not valid
/// (not yet, or invalidated).
pub fn validity_at(p: &Pentachoron, w: f64) -> Option<Validity> {
    if !valid_at(p.w_from, p.w_to, w) {
        return None;
    }
    match p.w_expired {
        Some(e) if w >= e => Some(Validity::BelievedStale),
        _ => Some(Validity::True),
    }
}

/// as_of slice with shadow flags (small-scale convenience API; the hot path
/// is `Space4::snapshot_valid`).
pub fn slice_with_validity(space: &Space4, as_of_secs: i64) -> Vec<(PentaId, Validity)> {
    space
        .snapshot_valid(&[], as_of_secs)
        .into_iter()
        .map(|s| (s.id, s.validity))
        .collect()
}

/// Era neighborhood: cells with |core.w − w| ≤ tol.
pub fn era_neighborhood(space: &Space4, w: f64, tol: f64) -> Vec<PentaId> {
    let mut ids: Vec<PentaId> = space
        .all_ids()
        .into_iter()
        .filter(|id| (space.get(*id).unwrap().core.w - w).abs() <= tol)
        .collect();
    ids.sort_unstable();
    ids
}

#[derive(Clone, Debug)]
pub struct Query {
    pub labels: Vec<String>,
    pub as_of_secs: i64,
    pub k: usize,
}

/// The 4D search: slice → seed → Space-PPR → fusion, straight from the main
/// repo (`epicode::domain::space4_search::search`, which also touches the
/// returned hits — retrieval feeds the lifecycle).
pub fn search(space: &Space4, q: &Query) -> Vec<Hit> {
    search_cells(space, &q.labels, q.as_of_secs, q.k)
}
