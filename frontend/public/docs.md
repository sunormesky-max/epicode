# Epicode API Reference (static mirror)

> Mirror of https://epicode.cn/#/docs for fetch-only visitors. Updated 2026-12-02 (v2.15). Human page may add newer endpoints; llms.txt lists the canonical summary.

Public API base URL: `https://epicode.cn/api`. Authenticated endpoints accept an `X-API-Key` header or the HttpOnly `epicode_session` cookie; if both are sent, they must belong to the same account. JSON request bodies use `Content-Type: application/json`. The console uses the cookie; external API clients can use the key returned once at registration. Rate limits per plan: Free 60 req/min, Pro 300, Enterprise 1000.

## Auth
- POST /register {user_id, password, plan?} — create account; invite code (X-Invite-Code header) or admin gated. Returns {success, user_id, api_key, plan, max_memories}.
- POST /v1/login {user_id, password} — sets the HttpOnly, Secure, SameSite=Strict `epicode_session` cookie. Returns {success, user_id, plan, max_memories}; the JSON body does not contain an API key.
- POST /v1/logout — clears the session cookie.

## Memory
- POST /v1/remember {content, labels?: string[]} — store a memory (auto embedding + classification + spatial placement). ~0.4ms write.
- POST /v1/search {query, mode?, limit?, offset?, labels?, min_importance?, project?, since_days?, as_of?} — search. `mode` omitted = the account default (v2.15: the 4D channel ranks, hybrid fills only the tail). Explicit modes: `exact` (BM25 for identifiers and known phrases), `semantic` (vector), `graph` (hybrid-search seeds expanded with KG-PPR), `hybrid` (vector+BM25 with the rerank pipeline), `auto` (routes temporal/aggregation queries to graph+PPR and other queries to semantic), `fusion` (combines semantic and graph+PPR rankings), `space4` (pure 4D geometric retrieval — empty when the query bridges to no label). Results carry a `source` array with the channels that produced them.
- POST /v1/recall {query} — deep recall (semantic + knowledge-graph relations).
- GET /v1/memories/:id — fetch one memory.
- PUT /v1/memories/:id — update.
- POST /v1/memories/:id/forget — recoverable forget (restore with MCP `memory_restore`).
- DELETE /v1/memories/:id — permanent purge (same as MCP `memory_delete`); enforced rules and identity anchors are refused with 403.
- Listing: there is no REST list endpoint; use MCP `memory_list` or POST /v1/search.
- GET /v1/timeline — memory timeline.
- POST /v1/stream/ticket — authenticated request that returns a short-lived, single-use stream ticket (`expires_in: 120`).
- SSE GET /v1/stream?ticket=YOUR_ONE_USE_TICKET — live cognitive stream (energy, emotion, cognitive_status, drive signals). Request a fresh ticket for every reconnect. Never put a long-lived API key in a URL.

## L0 Drive
- GET /v1/drive/inbox — SMRP envelope; `data` contains unacknowledged `signals`, `stats`, and `empty_reason`. Inbox includes pending and delivered signals and a `retryable` flag. Memory-backed signals add `grounding` with source memory IDs/revisions, timestamps, rule reason, freshness deadline, and uncertainty flags; no confidence score is invented.
- POST /v1/drive/ack {drive_id, executed, outcome, reflection?} — acknowledge and provide execution feedback. Requires an active primary executor registered with POST /v1/runtime/register; POST /v1/runtime/heartbeat revives an expired binding.
- GET /v1/runtime/status — inspect the executor binding and lease.
- POST /v1/runtime/unregister — remove the current account's executor binding.
- Runtime register/status/heartbeat/unregister return an SMRP envelope when the account's engine is loaded and raw JSON otherwise; heartbeat reports `success: false` when no binding exists.
- MCP `drive_inbox` and `drive_ack` use the same argument and signal fields. `drive_inbox` defaults to a limit of 50.
- With an executor E2E public key registered, REST/MCP inbox and SSE encrypt descriptions and grounding as `description_e2e` and `grounding_e2e`, setting their plaintext fields to null. High/Critical acknowledgements also require E2E enabled on the binding.
- SSE drive events are a projection containing newly enqueued signals. Browser EventSource clients must first mint a one-use ticket; see the stream endpoints above.
- Drive signals are proposals, not authorization. Acknowledgement records an outcome; obtain explicit user confirmation before external, destructive, or high-impact operations. `ENABLE_COGNITIVE=1` enables the operator-wide cognitive loop; unregistering the executor revokes acknowledgement rights but does not stop proposal generation. There is no per-account proposal pause in the current API.

## Identity (required before memory tools on a fresh account)
- POST /v1/identity/step {step, value} then POST /v1/identity/finalize — first-time ritual (REST mirror of MCP `identity_step` / `identity_finalize`).
- POST /v1/identity/confirm — confirm an existing identity.

## MCP (for agents)
- POST /mcp — the catalog is 13 family tools covering 70 operations: memory, action, task, skill, identity, drive, context, worker, pattern, workspace, library, space, system. A call picks the operation with `operation` and passes the rest to it: `{"name":"memory","arguments":{"operation":"search","query":"…"}}`. Each family's `operation` description lists its operations with their params; `tools/list` is authoritative. Identity ritual required; see llms.txt for the setup flow. The flat names (memory_search, …) stay callable but are no longer listed.
- Executor manual (canonical onboarding + full tool checklist): returned by the handshake (`system(operation="handshake")`) as `system_skill.content`, also via `skill_get("epicode-system")`.

## SMRP and skills
- GET /v1/smrp — canonical SMRP 1.0 specification for structured memory responses. SMRP is independent of MCP/REST transport; skills are a separate API/tool family.
- GET /v1/skills/explore — public skill marketplace listing.
- Skill tools via MCP: the `skill` family — `skill(operation="get", name)`, `skill(operation="execute", query)`, `skill(operation="feedback", skill_id, helpful)`, `skill(operation="sync")`, `skill(operation="auto_extract")`.

## Stats
- GET /v1/stats — space statistics (memories, clusters, energy, tetrahedra, api calls).
- GET /stats/public — public aggregate stats, no auth.
- GET /health — liveness, no auth.

## Sub-accounts
- Main accounts manage sub-accounts via console (#/dashboard/accounts) and MCP admin tools.

## Example
curl -X POST https://epicode.cn/api/v1/remember \
  -H "Content-Type: application/json" \
  -H "X-API-Key: tm-your-key" \
  -d '{"content": "User prefers dark mode", "labels": ["preference"]}'
