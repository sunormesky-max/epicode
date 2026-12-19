# API Reference

This document describes the core HTTP endpoints and MCP tools exposed by the Epicode memory system. For the complete OpenAPI specification, see `backend/docs/openapi.yaml`.

> **MCP catalog (v3.0).** `tools/list` advertises 7 MCP tools covering 30 operations: call a tool with `operation` plus that operation's params, e.g. `memory(operation="search", query="...")` or `context(operation="load", project="my-service")`. The flat names used throughout this document (`memory_search`, `ctx_save`, …) are those operations and remain callable; they are no longer listed. `EPICODE_MCP_CATALOG=full` restores the flat listing. See [mcp-protocol.md](mcp-protocol.md) for the tool table.

## Base URL

Online deployments typically expose endpoints under the `/api/v1` public prefix. The Epicode backend itself serves the same endpoints under `/v1` directly; the included Nginx reverse proxy strips `/api` before forwarding traffic. Local deployments may also call the backend directly at `http://localhost:9111` using the `/v1` paths.

## Account Authorization

Cloud subaccounts use their role template or an explicit custom permission list. An empty custom list grants no permissions. Private memory reads require `memory_read`; memory and context writes require `memory_write`; deletion, forgetting, restore and the destructive-operation preview/confirmation require `memory_delete`. Editing a subaccount's grants is reserved for its main account, even when a custom grant list includes `permission_edit`.

`POST /v1/operations/dry-run` issues a random, five-minute confirmation token bound to the authenticated account, operation and exact ordered target ID list. Bulk endpoints reject a token when the operation or IDs differ. `/v1/operations/confirm` uses the operation and IDs saved in the token. A matching token is consumed once, and protected targets are checked again before execution. Clients must request a new preview after expiry or consumption.

## Core Endpoints

| Method | Path | Description |
|--------|------|-------------|
| `POST` | `/remember` | Store a new memory. Accepts `content`, optional `labels` and an optional `timestamp` (Unix seconds; the "story time" the memory is about). Computes embeddings and places the memory in the 4D space. |
| `POST` | `/ingest/batch` | Store up to 64 memories in one request (`{items: [{content, labels?}]}`). |
| `POST` | `/search` | Search memories with exact, semantic, hybrid or 4D ranking. Supports filters and `offset`/`limit` pagination. |
| `POST` | `/recall` | Deep recall. Combines semantic search with knowledge-graph expansion and returns SMRP tiers. |
| `GET` | `/memories/:id` | Fetch one memory. |
| `PUT` | `/memories/:id` | Update a memory's content. |
| `POST` | `/memories/:id/forget` | Recoverable forget: the memory is marked superseded. |
| `DELETE` | `/memories/:id` | Permanent purge. Enforced rules and identity anchors are refused. |
| `POST` | `/nodes` | Create a memory node (`{content, labels?, timestamp?}`). |
| `GET` | `/nodes/:id` | Read a memory node. |
| `POST` | `/knowledge` | Relations of one memory (`{id}`). |
| `GET` | `/identity` | The account's name: `{confirmed, identity: {name} or null}`. |
| `PUT` | `/identity` | Set or replace the account's name (`{name}`); `POST /identity/confirm` is equivalent. |
| `GET` | `/stats` | Space statistics: memory count, clusters, API call counters. |
| `GET` | `/timeline` | Memory timeline. |
| `GET` | `/graph/export`, `/graph/analysis` | Knowledge-graph export and analysis. |
| `GET` | `/health` | Health check endpoint. Returns system status and basic liveness information. |
| `GET` | `/smrp` | Fetch the canonical SMRP 1.0 specification (public, no authentication). |

### Example: Store a Memory

```bash
curl -X POST https://epicode.cn/api/v1/remember \
  -H "Content-Type: application/json" \
  -H "X-API-Key: your-api-key" \
  -d '{"content": "Epicode is a spatial AI memory system", "labels": ["project", "ai"]}'
```

The `mode` property accepts `hybrid` (vector + BM25 with the rerank pipeline), `exact` (BM25 token match), `semantic` (vector), and `space4` (pure 4D geometric retrieval — empty when the query bridges to no label). Omitting it uses the account default: on epicode.cn, 4D ranking with hybrid filling only the tail; elsewhere hybrid. REST and MCP search use the same mode routing.

REST search defaults to 20 results; native MCP `memory_search` defaults to 10. Both support up to 200 results and use `offset` for pagination.

### Example: Search Memories

```bash
curl -X POST https://epicode.cn/api/v1/search \
  -H "Content-Type: application/json" \
  -H "X-API-Key: your-api-key" \
  -d '{"query": "AI memory"}'
```

### Example: Graph Analysis

```bash
curl -H "X-API-Key: your-api-key" \
  https://epicode.cn/api/v1/graph/analysis
```

## MCP Tools

Epicode exposes tools through the Model Context Protocol (MCP). The live `tools/list` response is authoritative because the catalog changes over time. Any MCP-compatible agent can discover and invoke the available tools without custom integration.

The production HTTP endpoint is `POST https://epicode.cn/api/mcp` with `X-API-Key`; the backend route is `POST /mcp`. The response/request limit is 1 MiB. See [MCP Protocol](mcp-protocol.md) for the optional TCP, local stdio, and Python bridge differences.

```bash
curl -X POST https://epicode.cn/api/mcp \
  -H "Content-Type: application/json" \
  -H "X-API-Key: your-api-key" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```

The sections below list the 30 operations by the tool that owns them.

### `memory` — Memory Lifecycle

| Operation | Description |
|------|-------------|
| `create` (`memory_create`) | Store a new memory; similar memories cluster together automatically. |
| `search` (`memory_search`) | Ranked search with pagination and `default`, `hybrid`, `exact`, `semantic` and `space4` modes. |
| `recall` (`memory_recall`) | Search and expand through knowledge-graph associations; returns SMRP tiers. |
| `get` (`memory_get`) | Retrieve a memory by ID. |
| `list` (`memory_list`) | List memories with label filtering and pagination. |
| `update` (`memory_update`) | Update content, labels or aliases by ID; the ID, relations and cluster topology are preserved. |
| `delete` (`memory_delete`) | Permanently purge a memory — same semantics as REST `DELETE /v1/memories/:id`. |
| `forget` (`memory_forget`) | Mark a memory superseded and drop its importance; recoverable. |
| `restore` (`memory_restore`) | Restore a superseded or expired memory. |
| `export` (`memory_export`) | Export memories as JSON, filtered by labels, project or memory class. |
| `improve` (`memory_improve`) | Rewrite low-quality memories (short or unlabelled) with the LLM. |

### `identity` — The Account's Name

| Operation | Description |
|------|-------------|
| `confirm` (`identity_confirm`) | Set or replace the account's name — the only identity Epicode keeps. Nothing is gated on it. |

### `context` — Working Context

| Operation | Description |
|------|-------------|
| `load` (`ctx_load`) | Load project context for the current coding session. Saved knowledge that has expired or been replaced is left out; enforced rules that name another project are not injected. Entries too old to speak for the project any more — session summaries, and decisions or patterns that were not saved as knowledge — come back flagged `stale` and cut to a short head in the lists, and are left out of the assembled narrative. |
| `save` (`ctx_save`) | Save a finding or decision from the current session as durable knowledge. `category=state` stores the project's current situation (what it is, what is next, what must not be touched) and replaces the previous state; `ctx_load` returns it first as `current_state`. |
| `observe` (`context_observe`) | Send recent dialogue; the system extracts and stores memories, deduplicating against existing ones. |

### `pattern` — Enforced Patterns

| Operation | Description |
|------|-------------|
| `learn` (`pattern_learn`) | Store a pattern or convention; `enforced=true` makes it a hard constraint. |
| `recall` (`pattern_recall`) | Recall the patterns that apply to the task at hand. |

### `workspace` — Projects and Sessions

| Operation | Description |
|------|-------------|
| `projects` (`project_list`) | List the projects that have memories, largest first, each with the number of live memories in its scope. |
| `sessions` (`session_list`) | List recent session summaries. Summaries that gave way are left out; ones a week old or more are flagged `stale` and cut to a short head. |
| `session_summary` (`session_summary`) | Record what a session accomplished and what to do next. |

### `space` — Read-only Views of the Space

| Operation | Description |
|------|-------------|
| `stats` (`space_stats`) | Memory count, vertex count and clusters of the space, plus `tool_calls`: how often each tool has been called on this account (names and counts only). |
| `concepts` (`concepts`) | Concept prototypes discovered by the knowledge graph. |
| `relations` (`knowledge_relations`) | Relations of one memory. |
| `kg_quality` (`kg_quality`) | Relation density, orphan rate, average strength and cluster connectivity. |

### `system` — Governance and Diagnostics

| Operation | Description |
|------|-------------|
| `rules` (`enforced_rules`) | The hard constraints marked with `enforced=true`. |
| `bug` (`bug_memory`) | Record a bug pattern and its fix. |
| `decision` (`decision_record`) | Record a design decision with its rationale. |
| `feedback` (`feedback_submit`) | Feedback on a previous search or recall; adjusts memory importance. |
| `embedding_diagnostic` (`embedding_diagnostic`) | Detect stale embeddings that are excluded from vector search. |
| `embedding_migrate` (`embedding_migrate`) | Re-embed every memory with the current model (heavy). |

## SMRP Structured Response

SMRP (Structured Memory Response Protocol) is the transport-independent response schema used by memory REST endpoints and MCP memory tools. REST returns the SMRP object directly. Native MCP returns the same object in `result.structuredContent` and preserves its JSON serialization in `result.content[0].text` for existing clients. Tool-level SMRP failures also set MCP `isError: true`; JSON-RPC protocol errors remain in the top-level `error` field. See the canonical [SMRP specification](../backend/docs/smrp-spec.html).

### Response Envelope Structure

```json
{
  "protocol": {
    "schema_version": "1.0",
    "tool": "memory_search",
    "ok": true,
    "error": null
  },
  "data": {},
  "status": {}
}
```

### Field Descriptions

| Field | Description |
|-------|-------------|
| `protocol.schema_version` | Version of the SMRP schema used for this response. |
| `protocol.tool` | Name of the MCP tool that produced this response. |
| `protocol.ok` | Boolean indicating whether the operation succeeded. |
| `protocol.error` | `null` on success; `{code, message}` on an SMRP tool error. |
| `data` | Tool-specific payload. Search returns tiers, flat results, and score notes; create returns intake, classification, dedup, and placement data. |
| `status` | Current backend identity and space summary (`identity.name`, `space.memories`) in Epicode responses. |

Memory items use `tier` as the role of a result in the current retrieval response and `source` as retrieval provenance (including `bm25` for exact mode). `topology` is optional.

## Related Documentation

- [Architecture](architecture.md) — System design and data flow.
- [MCP Protocol](mcp-protocol.md) — Detailed MCP and SMRP protocol documentation.
- [Configuration](configuration.md) — Authentication and environment setup.
