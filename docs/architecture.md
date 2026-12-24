# Architecture

Epicode is a spatial AI memory system that stores memories as regular 5-cells in a continuous space with three semantic axes and one log₂-compressed time axis. This document describes the system architecture, including data flow, spatial model, maintenance, and concurrency model.

## Overview

Epicode processes incoming memories through a pipeline of security checks, embedding computation, spatial placement, and background maintenance. The system is designed to give AI agents persistent, cross-session memory capabilities with automatic relationship extraction and semantic search. v3.0 keeps this core and removes the cognition layers that had grown on top of it (dual-loop cognition, L0 drive signals, the identity ritual, skills, the library): the memory tools are the whole interface.

## Data Flow

The following diagram illustrates how a memory flows through the system from ingestion to retrieval:

```mermaid
flowchart LR
    A[AI Agent] -->|POST /api/v1/remember| B[Security Middleware<br/>API Key + Rate Limit]
    B --> C[GatewayCenter]
    C --> D[Embedding ONNX bge-m3 1024-dim]
    C --> E[LLM Classification]
    C --> F[Spatial Placement]
    D & E & F --> G[Space<br/>5-cell + Auto-merge]
    G --> H[Knowledge Graph]
    H --> I[Scheduler]
    I -->|periodic| J[Fission / Merge]
    I -->|periodic| K[Decay / Contradiction governance]
    I -->|periodic| L[Low-quality quarantine]
    H --> N[Search / Recall API]
    N --> A
```

```text
AI Agent → POST /api/v1/remember → Security Middleware (API Key + Rate Limit)
    → GatewayCenter (Embedding → LLM Classification → Spatial Placement)
    → New 5-cell placed into Space (Auto-merge nearby vertices → Natural clustering)
    → Knowledge Graph updated
    → Scheduler runs periodically: Fission / Merge / Decay / Quarantine
```

### Ingestion Path

1. **Security Middleware** validates the API key and enforces rate limits.
2. **GatewayCenter** computes an embedding vector for the content, classifies it via LLM (skipped when the caller supplies labels), and determines spatial placement.
3. **Space** receives the new cell and automatically merges nearby vertices, forming natural clusters (polyhedra).
4. **Knowledge Graph** is updated with newly extracted relationships.

### Background Maintenance

The scheduler periodically runs the following tasks. Its cadence is set by **Horizon**: a fixed base tick that stretches when the space is quiet and returns to the base interval when something is written.

- **Cluster fission and merge** — a cluster whose labels have become too mixed is split; two clusters that are close and label-similar are merged.
- **Consolidation cycle** — decay of old, unaccessed memories, tombstones, and contradiction edges between contradicting pairs.
- **Low-quality quarantine** — short, low-importance, never-accessed memories are labelled and demoted.
- **Persistence** — periodic saves and a flush of the retrieval counters.

## Spatial Model

Memories are stored as **regular cells** (uniform edge length 1.0) in a continuous space. This geometric representation enables natural clustering and topological operations.

### Clustering

Cells that share vertices naturally cluster into polyhedra. This physical clustering provides:

- **Implicit grouping** — memories with shared concepts are spatially adjacent.
- **Efficient traversal** — navigating from one memory to related memories is a local graph operation.
- **Structural stability** — the rigid geometry resists arbitrary distortion.

### Central Hollow Cylinder

A central hollow cylinder acts as the system hub, organized into six layers:

| Layer | Purpose |
|-------|---------|
| **Instinct** | Reflexive responses, hard-coded patterns, survival-level behaviors |
| **Relation** | Connected entities and knowledge graph structure |
| **Cognition** | Reasoning, inference, and dynamic thought processes |
| **Service** | Operational utilities, tool execution, and external integrations |
| **Cycle** | Proactive and recurring activity |
| **Identity** | Who the account is: its name and self-related memories |

Ports on the first five layers connect to external polyhedron clusters via a **star topology**; the Identity layer currently has no Ports. A seed tetrahedron can share a Port vertex geometrically. When an existing cluster is too far away, reseeding creates an explicit logical Port-to-tetra entry edge instead of moving or distorting its geometry. The logical edge is rebuilt in stable cluster order when the engine loads, so a distant cluster remains reachable after restart without claiming that it physically touches the cylinder.

### The Fourth Dimension: Time

Since v2.15 retrieval can run over a **4D space** maintained next to the 3D one. It is the account default on epicode.cn and in any deployment started with `EPICODE_SPACE4_LIVE=1`; without that switch the default stays hybrid. Every memory keeps its semantic position `xyz` and gains a time coordinate `w = log₂(1 + days since the space's birth t₀)`: one unit of `w` is one doubling of age (Weber–Fechner resolution), so "last week" and "last month" are different eras while the 3D topology stays untouched. Distances use the anisotropic metric `dκ² = |Δxyz|² + (κ·Δw)²`; at `κ = 0` it degenerates exactly onto the 3D space, which is how the rollout started losslessly. The graduated default is `κ = 1`.

- **Cells** — regular 5-cells (pentachora) replace tetrahedra. Same-orientation cells share exactly 0, 1 or 5 vertices (theorem T1′), so "shares a vertex" remains an all-or-nothing cluster edge.
- **Addresses** — topics live in the hub's six layers, eras in `w`-bands; a cluster's home is a (layer, band) crossing of a 6×W port lattice.
- **Retrieval (`space4`)** — query text → label bridge (longest-first match against the account's label vocabulary; ASCII labels match as whole words, with a number or a regular inflection allowed after a long one — `python3`, `databases` — so `digital` does not reach `git` nor `email` `ai`) → the slice valid at `as_of` → era-proximal seeds → personalized PageRank over the vertex-sharing graph → blend `w·ppr + (1−w)·seed`, where `w` is the account dial `space4_ppr` (shipped at 0.6; at 0 the ranking is label overlap × era proximity alone, so diffusion can be weighed without switching the channel off). Only label seeds are hits: diffusion re-ranks what the labels picked out and never promotes an off-label cell. The ranking is one function (`domain::space4_search`) that the backend and the benchmark harness share. The **account default** ranks by space4 and lets hybrid fill only the tail, so recall never drops below the pre-4D floor; a query that bridges to no label goes straight to hybrid. The explicit modes `hybrid`, `exact`, `semantic` and `space4` stay available.
- **Lifecycle** — the 3D space remains the system of record; the 4D mirror is rebuilt from it on start and follows creates, label changes and removals in-process.

Evidence: the S1 verdict on the [Benchmarks](benchmarks.md) page — multi-seed time-anchored nDCG and a comparison by three blind LLM judges on real queries.

## Memory Dynamics

### Pattern Separation (Dentate Gyrus)

`engine/sparse_code.rs`: deterministic random projection (SplitMix64 weights, zero storage) to 256 dimensions, then Winner-Take-All top-16 bitmap. This separates paraphrases (rejected) from true duplicates (accepted) in the write-time dedup gate — preventing same-topic statements from being incorrectly superseded.

### Category-aware Supersede

`engine/governor.rs`: a new memory supersedes an old one only above a similarity threshold that depends on the memory class — 0.92 for knowledge, 0.985 for dialogue, where consecutive turns are naturally near-identical. A single threshold once collapsed a LongMemEval pilot's 628 writes down to 86.

### Recall-Gated Strengthening

Every retrieval hit feeds `access_count` and `last_reviewed_ts`, which in turn feed the derived importance curve: memories that are recalled are strengthened; unused memories decay.

### Competitive Reinforcement

When an edge is reinforced, sibling edges sharing the same endpoint are competitively decayed. Winning "trunk roads" steal weight from idle neighbors, so the knowledge graph implements use-it-or-lose-it dynamics.

### Forgetting Curve

**Derived Importance** — Importance is never written back for time decay; it is derived at read time:

```
R(t) = (base + ln(access_count)·0.3) · 0.98^(days_since_last_review)
```

- `base` changes only on semantic events (creation grading, supersede, quarantine)
- Review (retrieval) resets the decay cadence — the spacing effect
- Access history amplifies stability via the logarithmic bonus
- Lifecycle checks read the derived value (unclamped); retrieval scoring clamps to the constitutional floor (0.3) — "demote without retrieval-removal"

### Importance Floor

All automatic demotion paths of live memories respect a floor of 0.3. "Memories can be demoted, but not removed from retrieval." Explicit forgetting (user action, TTL expiry) is the only path below the floor (to 0.01), and it always sets a `valid_to`.

### No Automatic Hard Deletion

Maintenance paths only demote and tombstone: superseded memories keep their row with a `valid_to`, quarantined memories are labelled and demoted, and rows that leave the memory space through maintenance are preserved in `tetrahedrons_archive` rather than hard-deleted. Only an explicit delete (`DELETE /v1/memories/:id`, MCP `memory` operation `delete`) removes a memory from the space, the knowledge graph and the search index, and it refuses enforced rules and identity anchors.

### What Reads Leave Out

A current search, a recall and the walks over relations behind them do not return a memory that carries the quarantine or the superseded label, or that has a valid end (reached or still ahead). One rule decides it, and the walks carry it: such a memory is not entered, so it takes no answer slot, spends no expansion slot, and no edge to it is reinforced. A recall takes its seeds from the first visible hits of the base search. A search with an as-of time asks instead whether the memory was valid at that moment; quarantine stays out either way. The list and the timeline hide the same memories by default and show them on request.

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

- **Space** — the tetrahedron container.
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

- The scheduler loop sequences fission, merge, the consolidation cycle, quarantine, and persistence.
- Cloud startup atomically claims one scheduler loop per user, and `SchedulerCenter` rejects duplicate loop starts. Scheduler cycles use single-flight admission; a consolidation cycle runs on the blocking pool, and if a cycle outlives its interval, later ticks are skipped rather than queued.
- The async loop remains available for events and shutdown while a consolidation cycle is running.
- CPU-intensive work (ONNX embedding inference) runs on dedicated threads to avoid blocking the async executor.

**Embedding budget.** One embedding covers the first 768 tokens of a text. That is the whole 2,000-character cap for English prose (about 730 tokens), so nothing changes for typical text; it only binds where a character carries more than English does — 2,000 Chinese characters are about 1,470 tokens. bge-m3 costs about 3–5 ms per token on a four-vCPU server: a full-length text takes 2–4 s, a short query 0.1–0.3 s. Batch embedding (batch-ingest prewarm) therefore runs in windows bounded by padded tokens — never more than one full-length text per `session.run` — so a search never waits behind a background batch for longer than one long text's own inference. Vectors stored before v2.15.6 for texts longer than 768 tokens were computed from the longer prefix and are kept as they are.

### Graph Persistence

Each user's knowledge graph is stored with that user's memory database. Incremental edge changes are coalesced by directed edge and relation type, then saved transactionally with the current concept snapshot. Bulk relation decay uses a full graph snapshot so changed strengths are not lost when no edge is removed.

Concept snapshots persist the full unique tetra membership; `member_count` is derived from that set. Older databases did not persist membership IDs, so startup rebuilds their derived prototypes from stored tetra labels when those memories load successfully. This may regenerate concept labels/IDs, but does not alter memory records or relations.

## Related Documentation

- [API Reference](api-reference.md) — HTTP endpoints and MCP tools.
- [MCP Protocol](mcp-protocol.md) — Model Context Protocol integration details.
- [Configuration](configuration.md) — Environment variables and deployment settings.
- [Development Guide](development.md) — Local setup, testing, debugging.
- [Deployment Guide](deployment.md) — Production deployment, TLS, monitoring.

## Legacy Naming

Epicode was previously named Tetramem. The old names are kept where renaming would break deployments:

| Artifact | Location | Status |
|----------|----------|--------|
| `tetramem.db` database filename | `backend/src/engine/storage.rs` | Kept; every deployment's data directory already uses it |
| `TETRAMEM_*` environment variable prefix | `backend/src` | `EPICODE_ADMIN_KEY`, `EPICODE_MASTER_KEY` and `EPICODE_LISTEN_ADDR` are read first and the `TETRAMEM_*` names stay as fallbacks; older settings keep their `TETRAMEM_*` names |
| `tm-` API key prefix | issued keys | Kept |
| `tetramem-sdk` package name | README deprecation notice only | Renamed to `epicode-sdk` |
