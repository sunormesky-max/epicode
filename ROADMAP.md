# Epicode Roadmap

This roadmap describes the direction of the Epicode project. Items closer to the top are more likely to land in the next few releases.

## v3.0 — the prune (December 2026)

Production showed that only the core was used: the memory tools (write, search, recall) and the 4D retrieval. v3.0 removes what had grown around that core and keeps it small:

- [x] Remove the cognition layers: dual-loop cognition, L0 drive signals, the five-step identity ritual, skills, the library, the wander and ask endpoints, the stream.
- [x] Keep the knowledge graph; remove the graph/auto/fusion search modes (4D ranking is the account default, hybrid fills the tail).
- [x] Identity is a name: set or change it at any time, nothing is gated on it.
- [x] 7 MCP tools over 30 operations; flat tool names stay callable.
- [x] One table for the MCP tools: a tool is one row, and the catalog, its family, dispatch, the permission and the annotations all read that row.
- [x] Drop the unused Redis service from the deployment assets and make the backend read the documented `EPICODE_*` variable names.
- [x] Move the research code out of the main branch, into a separate private repository: the S1 shadow engine (`hyperspace-shadow`) and the July open-source modules (`legacy/`). What they proved is already in the 4D channel.

## Spatial Memory Algorithm Research (completed November 2026)

All items from the seven-dimension deep research roadmap landed in production (v2.2.0 → v2.7.0, 34 PRs). v3.0 later removed the pulse noise gate (P0), spectral grid codes (P3-2) and dream corticalization (P3-3) together with the features that used them; the rest is in production:

- [x] **P0**: PPR plasticity writeback, trunk-road reinforcement, mass decay loop, constitutional floor, conclusions-not-coordinates, edge strength upgrade (#323)
- [x] **P1**: Session-temporal Precedes chain + directed PPR (Successor Representation semantics), competitive reinforcement, reversible fission, layer clamping, Port reconciliation, multi-path link candidates, derived importance R(t)=(base+ln(access)·0.3)·0.98^review_days (#324, #325, #327, #342)
- [x] **P2**: Placement O(27k) (1.8× write), entropy sampling cap, single HNSW build, CJK entity extraction, scoring signal diet (8 orthogonal channels) (#329, #339, #345)
- [x] **P3-1 Dentate Gyrus**: Sparse-code pattern separation gates Mem0 supersede (#351)
- [x] **S4**: 4D retrieval (`space4`) graduated to the account default (#398)

## Near term (next 1–2 releases)

- [x] Fix `context_observe` duplicate-memory extraction caused by overlapping decision/bug/pattern rules.
- [x] Add memory aging / eviction based on quality score or LRU to prevent low-quality auto-extracted memories from diluting search.
- [x] Improve CI with dependency caching and frontend/backend matrix coverage.
- [x] Retrieval answers keep one order across restarts: equal scores order by id and relation walks have a fixed order (#480).
- [x] The diffusion weight of the 4D channel is an account dial (the shipped 0.6 stays the default), so it can be weighed without a rebuild.
- [x] A rule marked outdated, superseded or quarantined is no longer served as a hard constraint (#483).
- [x] Knowledge saved through the context tools is loadable and gives an agent the current picture: one current state, the decisions in force, the hard constraints (#469–#475).
- [x] A word match no longer retires saved knowledge or rules in force (#488).
- [x] The 4D diffusion adds in cell-id order, and the three walk orders are switches whose default is the shipped walk (#490).
- [x] Add dashboard screenshots to README (#409).
- [ ] Add a demo GIF to README.

## Medium term (3–6 months)

- [x] Multi-tenant isolation hardening for the Cloud deployment.
- [x] Support additional embedding providers (OpenAI, local Ollama) beyond ONNX and HTTP fallback.
- [x] Investigate and fix the single-cluster / fission trigger issue observed in benchmarks.
- [x] Add concept prototype generation in the knowledge graph.
- [ ] A ruler for ranking changes: the offline quality regression set and the walk switches exist (December 2026); the public benchmark and a corpus of real usage are still to build.

## Long term (6+ months)

- [ ] Distributed deployment support with replicated state. (the uncompiled cluster draft left with the legacy archive; this starts over if it is picked up)
- [ ] Web-based model management and embedding fine-tuning UI.
- [ ] Migration path from v1 to future storage formats.

## Memory OS — where it goes next

Epicode ships SMRP tiers with provenance, hybrid BM25/HNSW retrieval with 4D ranking as the account default, a knowledge graph, bi-temporal fields on memories, and a maintenance loop that demotes instead of hard-deleting. The next work is correctness and agent context economics—not another vector stack.

Tracking issue: [#170 Memory roadmap (Mem0 / Zep / Letta / HippoRAG)](https://github.com/sunormesky-max/epicode/issues/170).

The direction stays on the two parts that are hard to copy: the spatial memory core (store, recall, decay, promote) and the central scheduler. Ranking changes wait for the ruler above, so that each one is measured before it ships:

- [ ] Decide with measurements whether diffusion (the PageRank term of the 4D channel) earns its share, now that its weight is a dial.
- [ ] Weigh the access-count and edge-reinforcement boosts: they are why a recall answer follows the request history (#504).
- [ ] One decay rule for retrieval and consolidation alike.
- [ ] Deterministic placement: the same records give the same space. (Persisting placement is not on the list.)
- [ ] A deeper time axis.
- [ ] Cluster growth and spatial locality.

Done on the way:

- [x] Knowledge saved through the context tools is durable: the maintenance cycle neither decays it nor retires it for being old and unretrieved
- [x] Saving an entry no longer copies the project name it declares onto neighbouring memories
- [x] Consolidation: exclude `enforced` memories from Phase 2 merges and Phase 3 links; Phase 2 supersedes require healthy 1024-dim vectors and never fall back to Jaccard when vectors are absent, stale, or degraded
- [x] Knowledge: make concept membership / `member_count` idempotent — persist unique member IDs, reconcile full snapshots, and rebuild legacy SQLite prototypes from tetra labels ([PR #228](https://github.com/sunormesky-max/epicode/pull/228)).
- [x] Memory: `memory_improve` preserves complete validated content and refreshes embeddings, hashes, and HNSW indexes while protecting enforced memories.

## How to influence the roadmap

- Open a [Discussion](https://github.com/sunormesky-max/epicode/discussions) to propose a new item.
- Comment on an existing item if it affects your use case.
- Pick up an issue labeled [`good first issue`](https://github.com/sunormesky-max/epicode/labels/good%20first%20issue) or [`help wanted`](https://github.com/sunormesky-max/epicode/labels/help%20wanted).
