# Epicode API Reference (static mirror)

> Mirror of https://epicode.cn/#/docs for fetch-only visitors. Updated 2026-12-09 (v3.0). Human page may add newer endpoints; llms.txt lists the canonical summary.

Public API base URL: `https://epicode.cn/api`. Authenticated endpoints accept an `X-API-Key` header or the HttpOnly `epicode_session` cookie; if both are sent, they must belong to the same account. JSON request bodies use `Content-Type: application/json`. The console uses the cookie; external API clients can use the key returned once at registration. Rate limits per plan: Free 60 req/min, Pro 300, Enterprise 1000.

## Auth
- POST /register {user_id, password, plan?} — create account; invite code (X-Invite-Code header) or admin gated. Returns {success, user_id, api_key, plan, max_memories}.
- POST /v1/login {user_id, password} — sets the HttpOnly, Secure, SameSite=Strict `epicode_session` cookie. Returns {success, user_id, plan, max_memories}; the JSON body does not contain an API key.
- POST /v1/logout — clears the session cookie.
- GET /v1/api-key, POST /v1/api-key/reveal, POST /v1/api-key/reset — show (masked), reveal once, or rotate the API key of the signed-in account.

## Memory
- POST /v1/remember {content, labels?: string[]} — store a memory (auto embedding + classification + spatial placement).
- POST /v1/search {query, mode?, limit?, offset?, labels?, min_importance?, project?, since_days?, as_of?} — search. `mode` omitted = the account default (v2.15: the 4D channel ranks, hybrid fills only the tail). Explicit modes: `exact` (BM25 for identifiers and known phrases), `semantic` (vector), `hybrid` (vector+BM25 with the rerank pipeline), `space4` (pure 4D geometric retrieval — empty when the query bridges to no label). Results carry a `source` array with the channels that produced them.
- POST /v1/recall {query, depth?} — deep recall (semantic + knowledge-graph relations), returned as SMRP tiers.
- GET /v1/memories/:id — fetch one memory.
- PUT /v1/memories/:id {content} — update.
- POST /v1/memories/:id/forget — recoverable forget (restore with MCP `memory_restore`).
- DELETE /v1/memories/:id — permanent purge (same as MCP `memory_delete`); enforced rules and identity anchors are refused with 403.
- POST /v1/memories/batch-delete, POST /v1/memories/bulk-quarantine, POST /v1/memories/bulk-restore — bulk maintenance.
- GET /v1/memories/noise-stats, GET /v1/memories/noise-candidates — noise accounting.
- POST /v1/memories/contradictions, POST /v1/memories/contradictions/resolve, POST /v1/memories/contradictions/archive — contradiction queue.
- POST /v1/nodes {content, labels?, timestamp?}, GET /v1/nodes/:id — create and read a memory node.
- POST /v1/knowledge {id} — knowledge-graph relations of one memory.
- Listing: there is no REST list endpoint; use MCP `memory` operation `list` or POST /v1/search.
- GET /v1/timeline — memory timeline.

## Identity
- GET /v1/identity — `{confirmed, identity: {name} | null}`.
- PUT /v1/identity {name} and POST /v1/identity/confirm {name} — set or replace the account's name (equivalent). The name is the only identity an account keeps; no endpoint is gated on it.

## Projects and rules
- GET /v1/projects, POST /v1/projects/switch, GET /v1/projects/current — project isolation.
- POST /v1/rules/learn, GET /v1/rules/list, GET /v1/rules/audit, DELETE /v1/rules/:id — enforced-rule lifecycle.

## MCP (for agents)
- POST /mcp — the catalog is 7 MCP tools covering 30 operations: memory, identity, context, pattern, workspace, space, system. A call picks the operation with `operation` and passes the rest to it: `{"name":"memory","arguments":{"operation":"search","query":"…"}}`. Each tool's `operation` description lists its operations with their params; `tools/list` is authoritative. The flat names (memory_search, …) stay callable but are no longer listed.

## SMRP
- GET /v1/smrp — canonical SMRP 1.0 specification for structured memory responses. SMRP is independent of MCP/REST transport.

## Stats
- GET /v1/stats — space statistics (memories, clusters, tetrahedra, api calls).
- GET /v1/graph/export, GET /v1/graph/analysis, GET /v1/kg/quality — knowledge-graph export, analysis and quality.
- GET /stats/public — public aggregate stats, no auth.
- GET /health — liveness, no auth.

## Sub-accounts
- GET /v1/subaccounts, POST /v1/subaccounts/create, POST /v1/subaccounts/:user_id/revoke, PATCH /v1/subaccounts/:user_id/role, PATCH /v1/subaccounts/:user_id/permissions; GET/PUT /v1/settings.
- Main accounts manage sub-accounts via console (#/dashboard/accounts).

## Example
curl -X POST https://epicode.cn/api/v1/remember \
  -H "Content-Type: application/json" \
  -H "X-API-Key: tm-your-key" \
  -d '{"content": "User prefers dark mode", "labels": ["preference"]}'
