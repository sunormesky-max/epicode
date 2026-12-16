# Configuration

This document describes the environment variables required to configure and deploy Epicode.

## Authentication Keys

These keys control access to the Epicode API and administrative functions.

| Variable | Required | Description |
|----------|----------|-------------|
| `EPICODE_ADMIN_KEY` | Cloud only | Administrator key for cloud deployments. Grants access to system-level operations such as user management, quota overrides, and maintenance tasks. `TETRAMEM_ADMIN_KEY` is accepted as a fallback; a known placeholder such as `replace-me` makes the backend refuse to start. |
| `EPICODE_MASTER_KEY` | Cloud only | Master encryption key (32 bytes, base64) that protects stored credentials with AES-256-GCM. `TETRAMEM_MASTER_KEY` is accepted as a fallback; when neither is set, encryption is disabled. |
| `LLM_API_KEY` | Recommended | API key for your LLM provider. Used for content classification, rerank, and memory improve. Supports any OpenAI-compatible endpoint via `LLM_API_BASE` and `LLM_MODEL`. When it is missing or a call fails, only that one feature degrades. |
| `LLM_API_BASE` | No | OpenAI-compatible API base URL for the LLM provider. Defaults to DeepSeek. |
| `LLM_MODEL` | No | Model name for the LLM provider. Defaults to `deepseek-chat`. |
| `DEEPSEEK_API_KEY` | Legacy | Fallback if `LLM_API_KEY` is not set (deprecated — prefer `LLM_API_KEY`). |

`EPICODE_API_KEY` is not a server variable: the Python bridge, the examples and the SDKs read it on the client side to fill the `X-API-Key` header of every request.

## Infrastructure Settings

These variables configure the underlying infrastructure connections.

| Variable | Required | Default | Description |
|----------|----------|---------|-------------|
| `EPICODE_LISTEN_ADDR` | No | `127.0.0.1:9111` | Address and port the cloud backend binds. Set to `0.0.0.0:9111` for Docker or Kubernetes. `TETRAMEM_LISTEN_ADDR` is accepted as a fallback. |
| `TETRAMEM_DATA_DIR` | No | `data` | Directory holding the per-user SQLite databases, ONNX models and backups. Put it on a persistent volume. |

## Retrieval and Catalog Switches

| Variable | Default | Description |
|----------|---------|-------------|
| `EPICODE_SPACE4_LIVE` | unset | Set to `1` to make the 4D channel the default retrieval channel for every account of the deployment (hybrid search still fills the tail, and a query that bridges to no label goes straight to hybrid). It runs once per account database: an account on `off` or `mirror` moves to `live` and κ moves from the degenerate `0.0` to the validated `1.0`; an explicit choice made afterwards sticks. Unset, the account default stays hybrid and nothing about retrieval changes. |
| `EPICODE_MCP_CATALOG` | `compact` | `compact` advertises 7 MCP tools in `tools/list` (30 operations selected with `operation`); `full` restores the flat 30-tool listing. Flat tool names stay callable either way. |
| `EPICODE_RERANK_TIMEOUT_MS` | `1500` | Per-call budget in milliseconds of the LLM rerank that hybrid search tries when the best similarity is below 0.30 (clamped to 100–10000). The rerank has its own breaker: after two failed attempts in a row it is skipped for a minute, then for five minutes, then for half an hour at most, with one probe let through when each cool-down ends, and one success resets it. A reasoning model that needs longer than the budget is skipped that way instead of costing every low-similarity search the full timeout. |
| `EPICODE_RECALL_SEED_ORDER` | unset | Order the recall operation spends its expansion budget (80 links) in. Unset, the seed ranked last is expanded first and the best-ranked seed may never be. `rank` expands the best-scoring seed first, then always the next best (ties by memory id). It changes the recall answer; measure it on your own queries (the `recall` channel of the replay comparison) before relying on it. |
| `EPICODE_RECALL_LINK_ORDER` | unset | Order the links of one memory are walked in during that expansion. Unset, the stored order of the relation table (the same on every start). `strongest` walks the highest-strength link first, ties by memory id. It changes the recall answer. |
| `EPICODE_GRAPH_LINK_ORDER` | unset | Same question for the graph walk (one to three hops) that extends a hybrid search: a neighbour takes the score of the first path that reaches it. Unset, the stored order; `strongest` walks the highest-strength link first. It changes the order of a hybrid search — on the 149 queries of the release replay it re-ranked 137. |
| `EPICODE_RECALL_SEED_ACCESS` | unset | Whether the per-session access counts count in the score of the recall seeds. Every search adds to the count of its best hit and that count is worth up to 0.1 in later searches, so which memories seed a recall depends on what was asked earlier since the process started. Unset, the counts count. `ignore` scores the seeds as if nothing had been read yet (a read still counts for later searches). It changes the recall answer. |
| `EPICODE_GRAPH_REINFORCE` | unset | Whether the graph walk behind a search strengthens the links it went through (a walked link gains a quarter of what it lacks, and the other links at its first end lose one percent). The recall expansion scores a neighbour by the strength of its link, so those strengths are part of later recall answers. Unset, the walk reinforces. `off` leaves the strengths as they were; the reinforcement an explicit `feedback_submit` asks for is not affected. It changes the recall answer and the tail of a hybrid search. |

## Usage Notes

### Local Development

The local `epicode-mcp` stdio binary needs no configuration: it serves a single user from a local data directory. To run the cloud binary locally, set an admin key and (optionally) an LLM key:

```bash
export EPICODE_ADMIN_KEY=$(openssl rand -base64 32)
export LLM_API_KEY=your-llm-provider-key
cargo run --bin epicode-cloud
```

### Cloud Deployment

For cloud deployments, all authentication keys should be configured. The `EPICODE_MASTER_KEY` and `EPICODE_ADMIN_KEY` should be strong, randomly generated secrets stored in a secure vault. Example `.env` file:

```bash
LLM_API_KEY=replace-me
EPICODE_ADMIN_KEY=replace-me
EPICODE_MASTER_KEY=replace-me
EPICODE_LISTEN_ADDR=0.0.0.0:9111
```

### Key Rotation

- Rotate the API key of an account from the console or with `POST /v1/api-key/reset` if it was exposed to client-side applications.
- `EPICODE_MASTER_KEY` and `EPICODE_ADMIN_KEY` should be rotated immediately if compromised.
- `LLM_API_KEY` rotation depends on your LLM provider's account policy.

## Related Documentation

- [Deployment Guide](deployment.md) — Full deployment instructions for Docker, Kubernetes, and bare-metal.
- [API Reference](api-reference.md) — How to use the API keys in requests.
