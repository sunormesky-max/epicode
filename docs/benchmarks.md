# Benchmarks

This document consolidates all performance benchmarks for Epicode, combining data from the live deployment at [epicode.cn/benchmarks](https://epicode.cn/#/benchmarks) with detailed measurements from the backend benchmark report.

The tables from "Test Environment" through "Detailed Benchmark Report" are the May 2026 report, kept as measured; the model named there (all-mpnet-base-v2, 768-dim) has since been replaced by bge-m3 (1024-dim). The dated sections that follow carry the current measurements. The early reports name mechanisms that v3.0 removed — the dream-cycle tool, energy accounting, emotion, pulse, DecisionCenter; where they occur in a measured table they are left as recorded.

## Test Environment

| Component | Live Deployment | Benchmark Report |
|-----------|----------------|------------------|
| Server | 2 vCPU / 4GB RAM | 4 vCPU / 8GB RAM, SSD |
| Embedding Model | ONNX Runtime (in-process) | all-mpnet-base-v2, 768-dim, 415MB ONNX |
| Storage Engine | SQLite + HNSW index | SQLite + HNSW index |
| Runtime | Rust / Tokio Async | Rust 1.85, release profile (LTO fat, opt-level 3) |
| Date | — | 2026-05-22 |

## API Latency (ms)

Measured from the live deployment:

| Operation | P50 | P95 | P99 |
|-----------|-----|-----|-----|
| `remember` | 45 | 120 | 280 |
| `search` | 38 | 95 | 210 |
| `recall` | 120 | 350 | 680 |
| `timeline` | 12 | 28 | 55 |
| `graph/export` | 85 | 240 | 520 |
| `stats` | 8 | 18 | 35 |

## Throughput vs. Data Volume

Live deployment QPS at various memory counts:

| Memory Count | QPS | P50 Latency |
|--------------|-----|-------------|
| 100 | 85 | 42ms |
| 1,000 | 78 | 47ms |
| 10,000 | 65 | 58ms |
| 50,000 | 52 | 68ms |
| 100,000 | 41 | 82ms |

## Embedding Batch Performance

| Batch Size | Throughput (embed/s) | Latency |
|------------|----------------------|---------|
| 1 | 12 | 42ms |
| 10 | 85 | 58ms |
| 50 | 240 | 105ms |
| 100 | 350 | 145ms |

## Knowledge Graph Scalability (ms)

| Graph Nodes | Graph Build | Search | Recall |
|-------------|-------------|--------|--------|
| 100 | 50 | 15 | 60 |
| 1,000 | 350 | 30 | 140 |
| 10,000 | 2,800 | 78 | 580 |
| 50,000 | 8,500 | 145 | 1,200 |

---

## Detailed Benchmark Report

The following sections contain measurements from the controlled backend benchmark test environment (4 vCPU, 8GB RAM).

### Create Performance

| Memory Count | Total Time | Avg Latency | P95 | Max | Throughput |
|--------------|------------|-------------|-----|-----|------------|
| 200 | 5.1s | 25ms | 47ms | 55ms | 39/s |
| 500 | 23.6s | 47ms | 49ms | 56ms | 21/s |
| 1,000 | 51.7s | 51ms | 54ms | 63ms | 19/s |

**Bottleneck:** ONNX embedding inference (~30ms) + SQLite write (~20ms).

### Search Performance

| Memory Count | Query Count | Total Time | Avg Latency | P95 | Max |
|--------------|-------------|------------|-------------|-----|-----|
| 200 | 100 | 482ms | 4.6ms | 46ms | 47ms |
| 500 | 250 | 658ms | 2.1ms | 1ms | 49ms |
| 1,000 | 500 | 1,249ms | 2.2ms | 2ms | 57ms |

Search latency remains stable at ~2ms even at 1,000 memories, demonstrating the O(log n) scalability of the HNSW index.

### Search Quality

| Memory Count | Avg Similarity | Max Similarity | >0.5 Hit Rate |
|--------------|----------------|----------------|---------------|
| 200 | 0.617 | 0.820 | 100% (500/500) |
| 500 | 0.621 | 0.820 | 100% (1,250/1,250) |
| 1,000 | 0.622 | 0.830 | 100% (2,500/2,500) |

`avg_sim=0.62` indicates that the top search result has an average cosine similarity of 62% with the query.

### Other Operations

| Operation | 200 memories | 500 memories | 1,000 memories |
|-----------|--------------|--------------|----------------|
| Recall | 47ms | 54ms | 62ms |
| Dream cycle | Insufficient energy | 7ms (68 connections) | 17ms (71 connections) |
| ctx_load | 0ms | 0ms | 4ms → 14ms |
| DB size | 664KB | 4.5MB | 9.3MB |

### Tetrahedron Spatial Structure

| Memory Count | Vertex Count | Sharing Rate | Cluster Count |
|--------------|--------------|--------------|---------------|
| 200 | 19 | 94% | 1 |
| 500 | 16 | 99% | 1 |
| 1,000 | 16 | 99% | 1 |

The extremely high vertex sharing rate demonstrates effective physical clustering. However, all memories form a single cluster; fission was not triggered in these benchmarks.

---

## 4D Retrieval vs the Previous Default (S1 verdict, 2026-12-01)

The 4D channel (`space4`: text→label bridge → era-proximal seeds → spatial PPR over the vertex-sharing graph) is the account default on epicode.cn since v2.15.3, and in any deployment started with `EPICODE_SPACE4_LIVE=1`; hybrid fills only the tail. Before graduating it, the 4D ranking was compared against the previous production default on one production account (~3.1k memories) with the production engine.

**L2 — time-anchored synthetic queries.** Queries are generated from a memory's own labels with an explicit time anchor ("before X", "around era Y"); relevance is the time-anchored ideal ranking; metric is nDCG. Five sampling seeds, n = 200 each, bootstrap CIs:

| seed | 7 | 11 | 23 | 37 | 51 |
|------|---|----|----|----|----|
| Δ nDCG (4D − hybrid) | +0.036 | +0.131 | +0.138 | +0.112 | +0.105 |

Mean ≈ +0.10, 5/5 significant; the weakest seed's lower bound is +0.006. The gain concentrates in era-sensitive queries — the whole point of the time axis.

**L1 — real queries, blind judges.** 109 real queries from the account's recall log, top-5 from both systems shown anonymised (α/β, hash-randomised) to three independent LLM judges who never saw each other's verdicts. Majority preference: **4D 74 : 28** (no majority 7), two-sided sign test **p = 6e-6**, inter-judge agreement 89.9–97.2%. This is an LLM-judged comparison, not a human one; it is recorded as such.

**The shipped ranking is the measured one.** Two things had to be aligned for that to be true, both found by replaying the 109 real queries on the released binaries against the harness's own ranking. (1) *The ranking function*: v2.15.0 and v2.15.1 shipped a paraphrased port that had drifted from the harness's (fusion weights swapped, off-label diffusion neighbours returned as hits); v2.15.2 made it one function (`domain::space4_search`) that both sides call. (2) *How the space is built*: a 4D cell docks onto the same-label, same-era cells already present, so the replay order is part of the ranking. The in-process mirror replayed records in hash-map order — a different order on every restart — while the harness replays them in one fixed order (by each record's time anchor, then id); v2.15.3 gave the mirror the harness's order and seed. The graduation switch stayed off until both were fixed, so the account default on epicode.cn never ran a drifted ranking. The released v2.15.3 was then replayed on the same 109 real queries and compared with the harness's ranking, and timed in-process:

| released binary, against the November artifact | top-5 hits carrying a bridged label | top-5 ids inside the harness's hit set | same order as the harness | top-1 identical |
|---|---|---|---|---|
| v2.15.1 | 81% | 60% | — | — |
| v2.15.2 | 100% | 77% | 35 / 106 | 58 / 106 |
| v2.15.3 | 100% | 87% | 40 / 106 | 62 / 106 |
| **v2.15.3, against the harness rebuilt on its own corpus** | **100%** | **100%** | **103 / 103** | **103 / 103** |
| **v2.15.4, same check, same result** | **100%** | **100%** | **103 / 103** | **103 / 103** |
| **v2.15.6, queries bridged by the word rule (v2.15.5)** | **100%** | **100%** | **102 / 102** | **102 / 102** |

The first three rows compare with the November artifact, which was measured on a 2026-11-15 export of the account. The next two compare with the same harness rebuilt on the corpus the released binary actually runs on — and there the shipped ranking is the harness's, query for query; six more queries are empty on both sides once quarantined and superseded records are filtered. The distance to the November artifact is corpus drift, not code drift: between the export and this replay the account changed (69 records quarantined, 144 importance changes, 9 superseded, 5 archived, 1 added), and the unchanged harness, rerun on today's corpus, reproduces only 40 of its own earlier 109 lists. The last row replays v2.15.6 (2026-12-05) against the same harness with the queries bridged by the word rule that v2.15.5 introduced: no list differs, 7 queries are empty on both sides.

Latency on the same 109 real queries (one account of ~3.1k memories, localhost, one client, wall-clock including HTTP), measured on v2.15.6 on 2026-12-05:

| mode | p50 | p90 | what runs |
|---|------|------|------|
| `space4` | 2 ms | 4 ms | the 4D ranking alone; no model call |
| default | 10 ms | 20–23 ms | 51 queries answered by the 4D fast path alone (3 / 5 ms), 58 with a Hybrid backfill (17 / 22 ms) |
| `hybrid`, first run after a restart | 187 ms | 266 ms | every query pays its embedding the first time its text is seen |
| `hybrid`, query embedding cached | 32 ms | 42 ms | the previous default: rerank / boost pipeline |

The query embedding is cached per text (1,000 entries, no expiry), so the first search for a new text costs the model — about 0.15–0.25 s here — and later ones do not. The default reads the same on a cold and on a warm run because its fast path needs no embedding and only its backfilled pages do. On v2.15.6 one query of the 109 took about 1.5 s in `hybrid` and in the backfilled default: its best similarity is below 0.30, which calls for the LLM rerank, and that call ran into its 1.5 s timeout with the configured model; after five such timeouts the rerank was skipped until an LLM call succeeded, and the same query then answered in under 40 ms (#429). Since v2.15.9 the rerank has its own breaker — after two failed attempts in a row it is skipped for a minute, then for five minutes, then for half an hour at most, with one probe let through when each cool-down ends — so such a query costs the timeout at most twice per cool-down period. The budget itself is `EPICODE_RERANK_TIMEOUT_MS` (default 1500).

The latency figures first published here for v2.15.3 and v2.15.4 (default 6 / 73 ms and 4 / 13 ms, `hybrid` 26 ms / 82 ms) are withdrawn. The backend journal places both probes inside a window in which the embedding model's breaker had switched it off at startup (the runs at 01:55–01:58 and 03:08–03:09 on 2026-12-04, after trips at 01:54 and 03:07), so they measured keyword-only retrieval.

The account default had two defects of its own, found by this replay and fixed in v2.15.4 (#421). The backfill was decided against the over-fetched k, so it ran on almost every query — the 51 queries whose 4D page was full answered in about 150 ms where `space4` takes 2 ms; they now answer in 3–4 ms. And when 4D and the base search both came back empty the default returned nothing where the previous default had answered (2 of the 109 queries, each leaving a knowledge-gap note behind); it now falls through to the full Hybrid pipeline, so the recall floor is the pre-4D one.

**The label bridge matched substrings until v2.15.4; v2.15.5 matches words.** The bridge maps a query to the labels it mentions, and any occurrence used to count. Common English words therefore hit short labels — `digital` → `git`, `email` → `ai`, `build` → `ui`, `staging` → `agi`, `loops` → `ops` — and because the 4D page was not empty, the account default returned those cells: on the production account, five of six such mixed queries answered with a page of off-topic memories. An ASCII label now has to stand at its letter/digit ends (punctuation, a space, CJK text or the end of the query all delimit it); a label of at least four characters ending in a letter may continue with a number or a regular inflection (`python3`, `user2`, `databases`, `deployed`, `archiving`); non-ASCII labels are unchanged. On the verdict's own harness — same bench, same November export — 107 of the 108 queries that still bridge return the identical top-10. The one that changes had been bridged to `system` by `systemd` and returned ten architecture memories; it now returns the `action-outcome` records it asks for. One more query was bridged only by a hash fragment (`b1d26b1a` → `D2`) and now goes to hybrid. On the L2 sets the new rule only removes spurious labels. The verdict above was measured with the substring rule; this is the one known difference between it and what ships.

**κ is on a plateau from 1 upward, and L2 does not see the coupling (M10, 2026-12-05).** κ couples the time axis into the metric (`dκ² = |Δxyz|² + (κ·Δw)²`) and scales the era term of the placement anchor's score. The verdict was measured at κ = 1 only. The bench's `--kappa` flag rebuilt the November export at other values and ran the four L2 seeds (200 time-anchored queries each; paired bootstrap over the 800):

| κ | 0 | 0.25 | 0.5 | 0.75 | 1 | 1.5 – 8 |
|---|---|---|---|---|---|---|
| L2 nDCG@10, mean of 4 seeds | 0.4347 | 0.3909 | 0.4240 | 0.4279 | 0.4291 | 0.4291 |
| Δ against κ = 1 [CI95] | +0.006 [−0.005, +0.016] | −0.038 [−0.051, −0.026] | −0.005 [−0.015, +0.004] | −0.001 [−0.013, +0.011] | — | 0 |

From κ = 1 upward the docking graph is the same graph — the vertex-sharing digest is identical at 1, 1.5, 2, 4 and 8 — so no higher value can change a ranking; below 1 it comes apart, significantly so at 0.25. κ = 1 stays. Two things this adds to the honest notes below. The κ = 0 space — the metric collapsed onto xyz: 3,261 shared vertices and 2,763 clusters, against 736 and 2,454 — scores the same as κ = 1. What L2 rewards in the 4D channel is the time axis in retrieval (the `as_of` slice and the era-proximal seeds), not the κ-coupled docking, over a sharing graph this sparse (1,512 edges for 3,119 cells). And whether real queries (L1) depend on κ was not measured; that takes the blind judges.

**Honest notes.** Single account, so "wait for more data" was not an option and multi-seed replay plus real-query judging replaced it. An earlier figure of "Δ ≈ +0.14" was measured with a shadow engine and is superseded by the production-engine recheck above (switching engines changed 4D results on 73/109 queries). Recovering the ≈0.035 lost on time-anchored nDCG is open tuning work (port-seeding jitter, the anchor's port-distance term). One property to know: the ranking is deterministic for a given corpus and replay order, but not stable across corpus edits. Near-tied seeds — same labels, same era — are ordered by PPR over a placement that any earlier edit can shift, so the same question can come back in a different order once memories change and the space is rebuilt. The verdict is a statement about the ranking's quality in distribution, which is what the multi-seed design measures.

---

## Embedding: What a Batch Costs the Model (2026-12-05)

The embedding model (bge-m3, in-process ONNX on CPU) sits behind one session lock, so whatever holds it holds every search. On the production host (4 vCPU, 2 cores / 4 threads) it costs about 3–5 ms per token: a short query 0.1–0.3 s, a full-length 768-token text 2–4 s.

The library fill used to embed up to 16 texts of up to 2,000 characters in one `session.run`, with consecutive windows overlapping by 8 rows. The cost of a window was unbounded and sat against a fixed 60 s watchdog. Measured on that host with a scratch bench against the real model, one batch of 17 texts:

| | before v2.15.6 | v2.15.6 |
|---|---|---|
| median library chunk heads (546 tokens each) | 69.9 s in two lock holds of about 45 s and 22 s | 40.2 s in 17 holds of about 2.4 s |
| the heaviest heads (1,238–1,358 tokens) | 60.1 s → timeout, nothing embedded | 59.2 s, 17 vectors, holds of about 3.5 s |
| one 2,000-character Chinese text (about 1,470 tokens) | 6.4–7.4 s | 3.5 s |

The number that matters is the longest single hold, because a search waits for it: 45–60 s before, which is longer than the 30 s single-inference watchdog. In the four days after the move to this host that produced 194 batch timeouts and 74 breaker trips — 24 of them on the last day — each trip five minutes of keyword-only search. Since v2.15.6 (#427) an input is cut at 768 tokens, the whole 2,000-character cap for English prose, and a window never costs more than one full-length text. The bench itself is not in the repository.

---

## MCP End-to-End Test

A realistic coding session was simulated with 26 requests covering a full workflow: new session → work → save → end → new session → load.

**Results:** Total time 1,844ms, average 71ms/request, 0 errors, 1 slow request (439ms `context_observe`).

### Tool Invocation Breakdown

| Tool | Calls | Status |
|------|-------|--------|
| `ctx_load` | 2 | 0 → 15 memories, correctly classified |
| `memory_create` | 3 | Normal |
| `pattern_learn` | 2 | Normal |
| `decision_record` | 2 | Normal |
| `bug_memory` | 2 | Normal after fix (label validation bug resolved) |
| `context_observe` | 2 | Created 5 + 3 auto-extracted memories |
| `memory_search` | 3 | SQLite 0.76, ONNX bug 0.63, embedding 0.44 |
| `pattern_recall` | 2 | Returned 3 patterns each |
| `memory_recall` | 1 | 7-section classified output |
| `space_stats` | 1 | 14 tetra, 16 vertex, energy 874 |
| Dream cycle (tool removed in v3.0) | 1 | 39 connections, central tetra id=6 |
| `session_summary` | 1 | Normal |
| `memory_list` | 1 | 14 items |
| `concepts` | 1 | 0 (concept prototype not yet generated) |

### Search Quality Details

| Query | Similarity | Assessment |
|-------|------------|------------|
| "SQLite database storage configuration" | 0.76 | Precise hit |
| "bug fix ONNX token type" | 0.63 | Precise hit |
| "embedding vector model dimension" | 0.44 | Weak semantic generalization |

### Core Engine Validation

- **Vertex sharing:** 14 tetra / 16 vertex (81% sharing rate)
- **Dream cycle:** 39 knowledge connections, 14 tetra strong cluster
- **Recall:** associated_count=4, emotion PAD analysis normal
- **Relevance dual-dimension:** [label_sim, embedding_sim] both active
- **HNSW:** Seed 10, expanded to all 14 memories

---

## Memory Enhancement Capability Assessment

### Enhancement Mechanisms

| Mechanism | Status | Effect |
|-----------|--------|--------|
| ONNX 768-dim vector search | Verified | Core semantic matching |
| HNSW approximate nearest neighbor | Verified | O(log n), 2ms at 1,000 items |
| Knowledge graph relations | Verified | 71 connections formed in the May run |
| Label index | Verified | Fallback when no vector available |
| Vertex sharing clustering | Verified | 99% sharing rate |
| `context_observe` | Defective | Creates duplicate memories |

### Enhancement Magnitude Estimates

| Scenario | No-Memory Baseline | With Epicode | Improvement |
|----------|-------------------|--------------|-------------|
| Exact fact recall | 0% | 82% hit rate | +82 points |
| Project decision trace | 0% | 62% avg_sim | +62 points |
| Pattern / convention retrieval | 0% | 100% >0.5 | +50 points |
| Cross-session context | 0% | ctx_load available | Qualitative leap |
| Bug pattern avoidance | 0% | 63% sim | +63 points |
| Pure semantic generalization | 0% | 44% sim | +20 points |

**Summary:** Exact match +60–80 points, semantic generalization +20–30 points, overall +40–60 points.

---

## Hardware Requirements

### Minimum Configuration

| Component | Minimum | Recommended | Notes |
|-----------|---------|-------------|-------|
| RAM | 2GB | 4GB | Model 415MB + runtime 200MB + data |
| CPU | 2 cores | 4 cores | ONNX single-thread ~30ms, classifier 4 threads |
| Disk | 1GB | 5GB | Model + DB (~100MB per 10k memories) + backups |
| GPU | Not required | — | CPU inference is sufficient |

### Cloud Server Assessment (4 vCPU, 7.5GB)

Fully adequate. Expected to handle 50,000 memories smoothly. The 415MB model consumes only 5.5% of 7.5GB RAM, leaving ample headroom.

---

## Database Growth Trends

| Memory Count | DB Size | Avg per Memory |
|--------------|---------|----------------|
| 200 | 664KB | 3.3KB |
| 500 | 4.5MB | 9.2KB |
| 1,000 | 9.3MB | 9.5KB |

**Projections:**

| Memory Count | Estimated DB Size |
|--------------|-------------------|
| 10,000 | ~100MB |
| 50,000 | ~500MB |
| 100,000 | ~1GB |

---

## Known Issues

Recorded with the May 2026 report and kept for the record. Since then memory aging and low-quality eviction were implemented (derived importance decay and quarantine, see [Architecture](architecture.md)), and v3.0 removed the energy accounting and the unused decision module, so items 1 and 7 no longer apply.

### Critical

1. **Energy cap too low:** `DEFAULT_MAX_ENERGY=1000` with `CREATE_COST=10` allows only 100 consecutive creations. With tick replenishment at 8/tick, steady-state is 24 creations/minute. Recommendation: raise to 10,000 or scale proportionally.

### High

2. **context_observe noise:** The same sentence (e.g., "decided to use Redis") is extracted as decision, bug, and pattern simultaneously. The matching rules in `extract_decisions`, `extract_bugs`, and `extract_patterns` overlap.

3. **No memory aging / eviction:** Low-quality auto-extracted memories persist indefinitely, gradually diluting search precision. LRU or quality-score-based eviction is needed.

4. **Single cluster issue:** All memories cluster into one cluster. The fission threshold (`entropy >= 0.3`) should theoretically trigger (avg_sim=0.45 → entropy=0.55), but fission was not observed in benchmarks. The `auto_fission` trigger condition needs review.

### Medium

5. **concepts returns 0:** `KnowledgeGraph.update_concepts` is never called. The concept prototype feature is missing.

6. **Weak semantic search:** Pure semantic queries achieve only 0.44 similarity. The 768-dim model is better than 384-dim, but coverage is insufficient without query expansion.

7. **DecisionCenter not wired:** `decision.rs` exists but is not connected to the scheduler tick loop.

---

## Unit Test Coverage

```
test result: ok. 178 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

Coverage areas: vector (14), mcp (18), space (20+), scheduler, gateway, knowledge, dream, pulse, dynamics, reasoning, emotion, security, crypto, storage, user_manager.

## Related Documentation

- [Architecture](architecture.md) — How the spatial model enables these performance characteristics.
- [Configuration](configuration.md) — Hardware and environment tuning.
