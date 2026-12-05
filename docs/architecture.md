# Architecture

Epicode is a spatial AI memory system that stores memories as regular tetrahedrons in continuous 3D space. This document describes the system architecture, including data flow, spatial model, and concurrency model.

## Overview

Epicode processes incoming memories through a pipeline of security checks, embedding computation, spatial placement, and background maintenance. The system is designed to give AI agents persistent, cross-session memory capabilities with automatic relationship extraction and semantic search.

## Data Flow

The following diagram illustrates how a memory flows through the system from ingestion to retrieval:

```mermaid
flowchart LR
    A[AI Agent] -->|POST /api/v1/remember| B[Security Middleware<br/>API Key + Rate Limit + Energy]
    B --> C[GatewayCenter]
    C --> D[Embedding ONNX bge-m3 1024-dim]
    C --> E[LLM Classification]
    C --> F[Spatial Placement]
    D & E & F --> G[Space<br/>Tetrahedron + Auto-merge]
    G --> H[Knowledge Graph]
    H --> I[Scheduler]
    I -->|periodic| J[Auto-pulse]
    I -->|periodic| K[Auto-link]
    I -->|periodic| L[Dedup]
    I -->|periodic| M[Dream cycle]
    H --> N[Search/Recall/Ask API]
    N --> A
```

```text
AI Agent → POST /api/v1/remember → Security Middleware (API Key + Rate Limit + Energy Check)
    → GatewayCenter (Embedding → LLM Classification → Spatial Placement)
    → New Tetrahedron placed into Space (Auto-merge nearby vertices → Natural clustering)
    → Knowledge Graph updated
    → Scheduler runs periodically: Auto-pulse / Auto-link / Deduplication / Dream cycle
```

### Ingestion Path

1. **Security Middleware** validates the API key, enforces rate limits, and checks the user's energy balance.
2. **GatewayCenter** computes an embedding vector for the content, classifies it via LLM, and determines spatial placement.
3. **Space** receives the new tetrahedron and automatically merges nearby vertices, forming natural clusters (polyhedra).
4. **Knowledge Graph** is updated with newly extracted relationships.

### Background Maintenance

The scheduler periodically runs the following tasks:

- **Auto-pulse** — propagates activation signals through the topology to strengthen frequently accessed memories.
- **Auto-link** — discovers and creates new relationships between semantically similar memories.
- **Deduplication** — identifies and merges duplicate or near-duplicate memories.
- **Dream cycle** — consolidates memories and prunes weak connections during low-activity periods.

## Spatial Model

Memories are stored as **regular tetrahedrons** (uniform edge length 1.0) in a continuous 3D space. This geometric representation enables natural clustering and topological operations.

### Tetrahedron Clustering

Tetrahedrons that share vertices naturally cluster into polyhedra. This physical clustering provides:

- **Implicit grouping** — memories with shared concepts are spatially adjacent.
- **Efficient traversal** — navigating from one memory to related memories is a local graph operation.
- **Structural stability** — the rigid geometry of tetrahedrons resists arbitrary distortion.

### Central Hollow Cylinder

A central hollow cylinder acts as the system hub, organized into six layers:

| Layer | Purpose |
|-------|---------|
| **Instinct** | Reflexive responses, hard-coded patterns, survival-level behaviors |
| **Relation** | Connected entities and knowledge graph structure |
| **Cognition** | Reasoning, inference, and dynamic thought processes |
| **Service** | Operational utilities, tool execution, and external integrations |
| **Cycle** | Proactive and recurring activity |
| **Identity** | Self-model, persistent preferences, and long-term personality |

Ports on the first five layers connect to external polyhedron clusters via a **star topology**; the Identity layer currently has no Ports. A seed tetrahedron can share a Port vertex geometrically. When an existing cluster is too far away, reseeding creates an explicit logical Port-to-tetra entry edge instead of moving or distorting its geometry. Pulses traverse either kind of edge. The logical edge is rebuilt in stable cluster order when the engine loads, so a distant cluster remains reachable after restart without claiming that it physically touches the cylinder.

### Pulse Propagation

Activation signals (pulses) travel through the topology in a defined path:

```
Instinct layer port → External polyhedron cluster → Same port returns
```

This cyclic propagation ensures that activation spreads through related memories while maintaining a predictable flow pattern. Pulses strengthen connections along their path, implementing a form of Hebbian learning. Edges are only created when similarity exceeds 0.2, preventing BFS-scan artifacts from consuming the per-node edge budget.

### The Fourth Dimension: Time

Since v2.15 retrieval can run over a **4D space** maintained next to the 3D one. It is the account default on epicode.cn and in any deployment started with `EPICODE_SPACE4_LIVE=1`; without that switch the default stays hybrid. Every memory keeps its semantic position `xyz` and gains a time coordinate `w = log₂(1 + days since the space's birth t₀)`: one unit of `w` is one doubling of age (Weber–Fechner resolution), so "last week" and "last month" are different eras while the 3D topology stays untouched. Distances use the anisotropic metric `dκ² = |Δxyz|² + (κ·Δw)²`; at `κ = 0` it degenerates exactly onto the 3D space, which is how the rollout started losslessly. The graduated default is `κ = 1`.

- **Cells** — regular 5-cells (pentachora) replace tetrahedra. Same-orientation cells share exactly 0, 1 or 5 vertices (theorem T1′), so "shares a vertex" remains an all-or-nothing cluster edge.
- **Addresses** — topics live in the hub's six layers, eras in `w`-bands; a cluster's home is a (layer, band) crossing of a 6×W port lattice.
- **Retrieval (`space4`)** — query text → label bridge (longest-first match against the account's label vocabulary; ASCII labels match as whole words, with a number or a regular inflection allowed after a long one — `python3`, `databases` — so `digital` does not reach `git` nor `email` `ai`) → the slice valid at `as_of` → era-proximal seeds → personalized PageRank over the vertex-sharing graph → fusion `0.6·ppr + 0.4·seed`. Only label seeds are hits: diffusion re-ranks what the labels picked out and never promotes an off-label cell. The ranking is one function (`domain::space4_search`) that the backend and the benchmark harness share. The **account default** ranks by space4 and lets hybrid fill only the tail, so recall never drops below the pre-4D floor; a query that bridges to no label goes straight to hybrid. Every explicit mode (`hybrid`, `exact`, `semantic`, `graph`, `auto`, `fusion`, `space4`) stays available.
- **Lifecycle** — the 3D space remains the system of record; the 4D mirror is rebuilt from it on start and follows creates, label changes and removals in-process. `space_stats` reports the structural census (era purity, cluster sharing).

Evidence: the S1 verdict on the [Benchmarks](benchmarks.md) page — multi-seed time-anchored nDCG and a comparison by three blind LLM judges on real queries.

## Neural Architecture

Epicode implements a complete neuroscience-inspired architecture mapping brain regions to computational modules. All mechanisms below are in production (v2.7.0, November 2026).

### Hippocampus: Memory Core

**CA3 Auto-associative Memory (PPR)** — The Personalized PageRank equation `rank = 0.15·seed + 0.85·M·rank` is mathematically identical to the Successor Representation (Stachenfeld et al. 2017), which describes how hippocampal place cells encode predictive relationships. Graph-mode search uses this for associative recall. Directed traversal respects relation type: symmetric relations (SimilarTo, Contradicts) flow both ways; directional relations (Precedes, Contains) only forward — giving temporal mass a "what comes next" successor semantics.

**Dentate Gyrus (Pattern Separation)** — `engine/sparse_code.rs`: deterministic random projection (SplitMix64 weights, zero storage) to 256 dimensions, then Winner-Take-All top-16 bitmap (6.25% sparsity, matching biological DG). This separates paraphrases (cosine 0.94, rejected) from true duplicates (cosine 0.999, accepted) in the Mem0 dedup gate — preventing same-topic statements from being incorrectly superseded.

**Entorhinal Cortex (Grid Codes)** — `engine/spectral.rs`: top-32 eigenvectors of the knowledge graph transition matrix, computed via power iteration with Gram-Schmidt deflation. Different eigenvalues correspond to different spatial resolution scales, directly analogous to grid cell firing at multiple scales. Spectral retrieval reconstructs approximate PPR for ANY seed without BFS — the entire graph is covered, not just the 3-hop neighborhood.

**Subiculum (Systems Consolidation)** — Dream Phase 4.5 (`corticalization`): clusters ≥4 tetrahedra are summarized into knowledge cards and sedimented into the Library layer. This is the sleep consolidation analog: hippocampal memories replay during sleep and consolidate into neocortex. Theme knowledge survives even if individual member memories are later quarantined.

**Free Association (memory_wander)** — `engine/wander.rs`: a clue-driven greedy random walk over the knowledge graph. Where `memory_recall` is query-driven fan-out retrieval (one seed explodes into a ranked list), wander follows **one** locally-most-interesting edge per step and emits an explainable associative chain A→B→C→… — every hop records the edge type, strength, and a reason. Four depth tiers: shallow (3 hops, τ0.1 — "what immediately comes to mind"), medium (8 hops), deep (16 hops, cross-domain), free (agent-chosen steps up to 64). Sampling is softmax over edge strength × strategy weight at a temperature that scales with depth — the divergence knob, isomorphic to LLM sampling. Strategies define "interesting": `novel` prefers cold low-access memories (surprise), `temporal` walks Precedes timelines forward (successor semantics), `contradict` walks Contradicts tension, `era` prefers hops that move exactly one log₂ time band (Δw≈±1, w computed from payload timestamps — walking the geological strata of a topic; the zero-4D-dependency port of the hyperspace EraJump finding). Traversal reuses the directed relation view of PPR (symmetric relations bidirectional, directional relations forward-only), forbids immediate backtracking, allows a single loop-relapse, and reports `dead_end` / `loop_closed` / `max_steps` as the stopping cause. When a region exhausts, **era-jumps** first (same-topic memory exactly one time band away, no graph edge required — edge type `EraJump`, budget 2 under the era strategy) and then **spectral far-jumps** project the current node onto the SR grid codes and teleport the chain to a distant unvisited region (edge type `FarJump`, budget shallow 0 / medium 1 / deep 2 / free 2, cap 4) — association never starves as long as the budget lasts. Dream Phase 4.6 (**associative replay**) closes the loop: each cycle, up to 2 high-salience seeds are deterministically wandered along their strongest edges (3 hops, τ0) and the walked edges are reinforced — the hippocampal sleep-replay analog, Hebbian consolidation of associative pathways that were used while awake.

### Synaptic Plasticity

**Recall-Gated Strengthening** — Every retrieval hit feeds `access_count` and `last_reviewed_ts`, which in turn feed the derived importance curve. This matches selective consolidation theory (Lindsey & Litwin-Kumar 2024, eLife): memories that are recalled are strengthened; unused memories decay. The flush cycle (every 10 ticks) also feeds mass, giving retrieved memories physical weight that resists spatial eviction.

**Competitive Reinforcement** — When an edge is reinforced, sibling edges sharing the same endpoint are competitively decayed (×0.99). Winning "trunk roads" steal weight from idle neighbors. Combined with uniform decay (×0.9995/cycle) and degree-cap LRU eviction (weakest edge replaced by stronger newcomer at 50 edges/node), the knowledge graph implements use-it-or-lose-it dynamics.

### Forgetting Curve

**Derived Importance** — Importance is never written back for time decay; it is derived at read time:

```
R(t) = (base + ln(access_count)·0.3) · 0.98^(days_since_last_review)
```

- `base` changes only on semantic events (creation grading, cold-review KEEP, supersede, quarantine)
- Review (retrieval) resets the decay cadence — the spacing effect
- Access history amplifies stability via logarithmic bonus
- Floor deadlock fixed: quarantine eligibility checks the derived value (unclamped); retrieval scoring clamps to the constitutional floor (0.3) — "demote without retrieval-removal"

### Constitutional Law

**Importance Floor (0.3)** — All live-memory automatic demotion paths respect a floor of 0.3. "Memories can be demoted, but not removed from retrieval." Explicit forgetting (user action, TTL expiry) is the only path below the floor (to 0.01).

**Memory Sanctity** — No hard deletion. Superseded memories are demoted and tombstoned; quarantined memories are labeled and demoted. The archive table (`tetrahedrons_archive`) preserves rows that leave the main table.

### CJK Entity Extraction

Chinese content produces zero entities with ASCII-only pattern matching (PascalCase, snake_case). Epicode extracts stopchar-filtered adjacent CJK-pair bigrams (frequency-ranked, capped at 24/memory) — enabling SameEntity edges and concept prototypes for the predominantly Chinese production corpus.

### Performance Scaling

| Optimization | Impact |
|---|---|
| Placement O(27k) | 1.8× write throughput (tetra_grid neighborhood query replaces full-layer scan; lightweight metadata replaces full clone) |
| Entropy sampling cap | O(K²) → O(64²) per cluster; tick bomb defused |
| Single HNSW build | Startup index build deduplicated via version guard |
| Scoring signal diet | 8 orthogonal channels (was 20+ collinear); entity/label decollineared; recency removed (693-day half-life dead signal) |

## Concurrency Model

Epicode uses a hybrid concurrency model combining Rust's ownership system with async runtime primitives.

### Domain State Locking

Core domain structures use interior mutability via `RwLock`:

- **Space** — the 3D tetrahedron container.
- **Cylinder** — the central hollow cylinder hub.
- **KnowledgeGraph** — the relationship graph.

Read-heavy operations (search, recall, stats) acquire read locks. Write operations (remember, update, delete) acquire write locks. This design maximizes read parallelism while serializing writes.

### Search Read Path

BM25 document frequencies and tokenized documents are cached against a per-space searchable-memory revision. Inserts, deletes, and content or alias edits invalidate the cache; warm HNSW and label-index searches fetch only candidate memories by ID rather than cloning the full space. The existing bounded no-candidate fallback and exact-mode full fallback remain in place. Scoring, filters, and SMRP payloads are unchanged. The mode-aware path (`SearchMode`) is what the scheduler calls for every explicit mode and for the account default; `space4` honours the same bitemporal, superseded and caller filters as the other channels.

### Event-Driven Communication

Engine subsystems communicate asynchronously through a `broadcast::EventBus`:

- Events are fire-and-forget broadcasts to all interested subscribers.
- Subsystems react to events independently without blocking the publisher.
- This decouples the ingestion pipeline from background maintenance tasks.

### Background Tasks

Long-running and periodic work is executed via `tokio::task`:

- The scheduler loop sequences pulse, fission, dream, eviction, and persistence maintenance.
- Cloud startup atomically claims one scheduler loop per user, and `SchedulerCenter` rejects duplicate loop starts. Scheduler cycles use single-flight admission; full cognitive cycles run on the blocking pool, and if a cycle outlives its interval, later ticks are skipped rather than queued.
- Self-driving selects `Explore` signals before applying its three-signal cycle limit, leaving other pending signal types available to external consumers.
- The async loop remains available for events and shutdown while a full cognitive cycle is running.
- CPU-intensive work (ONNX embedding inference) runs on dedicated threads to avoid blocking the async executor.

**Embedding budget.** One embedding covers the first 768 tokens of a text. That is the whole 2,000-character cap for English prose (about 730 tokens), so nothing changes for typical text; it only binds where a character carries more than English does — 2,000 Chinese characters are about 1,470 tokens, and 10% of the library's paper chunks exceed the cap in their first 2,000 characters. bge-m3 costs about 3–5 ms per token on a four-vCPU server: a full-length text takes 2–4 s, a short query 0.1–0.3 s. Batch embedding (library fill, batch-ingest prewarm) therefore runs in windows bounded by padded tokens — never more than one full-length text per `session.run` — so a search never waits behind a background batch for longer than one long text's own inference. Vectors stored before v2.15.6 for texts longer than 768 tokens were computed from the longer prefix and are kept as they are.

### Graph and Library Persistence

Each user's knowledge graph is stored with that user's memory database. Incremental edge changes are coalesced by directed edge and relation type, then saved transactionally with the current concept snapshot. Bulk relation decay uses a full graph snapshot so changed strengths are not lost when no edge is removed.

Concept snapshots persist the full unique tetra membership; `member_count` is derived from that set. Older databases did not persist membership IDs, so startup rebuilds their derived prototypes from stored tetra labels when those memories load successfully. This may regenerate concept labels/IDs, but does not alter memory records or relations. Older standalone graph snapshots cannot be repaired until a full tetra-label snapshot is supplied, so their unknown counts are preserved rather than silently undercounted.

The Cloud L1 library database is stored as `library.db` in the configured data directory. Its shared HNSW graph is persisted as a snapshot in the library's own metadata table (connections and entry point only; the vectors stay with the chunks), and startup loads that snapshot and inserts only the chunks added since it was written. A full rebuild from persisted chunk embeddings happens only when no snapshot exists or it is unusable, and the result is saved immediately. Cloud startup fails if the persistent library cannot be opened; it does not accept writes into a volatile in-memory substitute.

## Related Documentation

- [API Reference](api-reference.md) — HTTP endpoints and MCP tools.
- [MCP Protocol](mcp-protocol.md) — Model Context Protocol integration details.
- [Configuration](configuration.md) — Environment variables and deployment settings.
- [Development Guide](development.md) — Local setup, testing, debugging.
- [Deployment Guide](deployment.md) — Production deployment, TLS, monitoring.

## Legacy Compatibility

Epicode was previously named Tetramem. The following legacy artifacts are preserved for backward compatibility and will be removed in a future major release (2.0):

| Artifact | Location | Status |
|----------|----------|--------|
| `tetramem.db` database filename | `backend/src/engine/storage.rs` | Renamed to `epicode.db` in v2.0; migration script provided at release |
| `TETRAMEM_*` environment variable prefix | Multiple `env_var()` helpers | Accepted as fallback; `EPICODE_*` preferred |
| `tetramem-sdk` package name | README deprecation notice only | Already renamed to `epicode-sdk` |

**Migration path (planned for v2.0)**:
1. Backend auto-detects `tetramem.db` and renames to `epicode.db` on startup
2. `TETRAMEM_*` env vars emit deprecation warning, still accepted
3. v2.1 removes `TETRAMEM_*` fallback entirely
