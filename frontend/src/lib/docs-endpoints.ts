/**
 * API 文档端点清单 — Docs 页面与站内搜索(site-search)共用的单一数据源。
 * 每一条都必须是后端已注册的路由(backend/tests/consistency.rs 守护)。
 */
export interface Endpoint {
  method: string;
  path: string;
  descKey: string;
  auth: boolean;
  body?: string;
  response?: string;
}

export const API_SECTIONS: { titleKey: string; descKey: string; endpoints: Endpoint[] }[] = [
  {
    titleKey: 'docs.section.auth.title',
    descKey: 'docs.section.auth.desc',
    endpoints: [
      {
        method: 'POST', path: '/register', descKey: 'docs.section.auth.ep1.desc',
        auth: false,
        body: '{ "user_id": "alice", "password": "secret" }',
        response: '{ "success": true, "user_id": "alice", "api_key": "tm-...", "plan": "Free" }',
      },
      {
        method: 'POST', path: '/v1/login', descKey: 'docs.section.auth.ep2.desc',
        auth: false,
        body: '{ "user_id": "alice", "password": "secret" }',
        response: 'JSON: { "success": true, "user_id": "alice", "plan": "Free", "max_memories": 100 }\nSet-Cookie: epicode_session=<HttpOnly; Secure; SameSite=Strict>',
      },
      {
        method: 'POST', path: '/v1/logout', descKey: 'docs.section.auth.ep3.desc',
        auth: true,
        response: '{ "success": true }',
      },
    ],
  },
  {
    titleKey: 'docs.section.memory.title',
    descKey: 'docs.section.memory.desc',
    endpoints: [
      {
        method: 'POST', path: '/v1/remember', descKey: 'docs.section.memory.ep1.desc',
        auth: true,
        body: '{ "content": "用户偏好深色模式", "labels": ["preference"] }',
        response: '{ "protocol": {"ok": true, "schema_version": "1.0"}, "data": {"status": "created", "id": 42, "placement": {"layer": "cognitive", "has_port": true}}, "status": {...} }',
      },
      {
        method: 'POST', path: '/v1/search', descKey: 'docs.section.memory.ep2.desc',
        auth: true,
        body: '{ "query": "用户偏好", "limit": 10, "mode": "default" }',
        response: '{ "results": [{ "id": 42, "content": "...", "similarity": 0.87, "tier": "primary", "matched_by": ["space4"] }], "tiers": {}, "score_notes": { "base": "..." } }',
      },
      {
        method: 'POST', path: '/v1/recall', descKey: 'docs.section.memory.ep3.desc',
        auth: true,
        body: '{ "query": "用户偏好", "depth": 2 }',
        response: '{ "query": "...", "tiers": { "primary": [], "hub": [], "experiential": [], "contextual": [] }, "sections": { "general": [] } }',
      },
      {
        method: 'GET', path: '/v1/timeline', descKey: 'docs.section.memory.ep6.desc',
        auth: true,
        body: '?limit=20&offset=0',
        response: '{ "success": true, "total": 365, "events": [...] }',
      },
      {
        method: 'DELETE', path: '/v1/memories/:id', descKey: 'docs.section.memory.ep7.desc',
        auth: true,
        response: '{ "status": "deleted", "id": 42, "mode": "purge", "relations_removed": 3 }',
      },
      {
        method: 'POST', path: '/v1/memories/:id/forget', descKey: 'docs.section.memory.epForget.desc',
        auth: true,
        response: '{ "id": 42, "valid_to": 1786970000, ... }',
      },
      {
        method: 'POST', path: '/v1/memories/batch-delete', descKey: 'docs.section.memory.ep8.desc',
        auth: true,
        body: '{ "ids": [1, 2, 3] }',
        response: '{ "deleted": [1, 2, 3], "deleted_count": 3, "mode": "purge", "failed": [], "failed_count": 0 }',
      },
    ],
  },
  {
    titleKey: 'docs.section.stats.title',
    descKey: 'docs.section.stats.desc',
    endpoints: [
      {
        method: 'GET', path: '/v1/stats', descKey: 'docs.section.stats.ep1.desc',
        auth: true,
        response: '{ "memories_used": 454, "clusters": 48, "tetra_count": 454, "plan": "Enterprise", "identity": { "name": "Alice" } }',
      },
      {
        method: 'GET', path: '/v1/graph/export', descKey: 'docs.section.stats.ep2.desc',
        auth: true,
        response: '{ "nodes": [...], "edges": [...], "clusters": [...], "total_nodes": 365 }',
      },
      {
        method: 'GET', path: '/v1/graph/analysis', descKey: 'docs.section.stats.ep3.desc',
        auth: true,
        response: '{ "cluster_count": 48, "concept_count": 12, "total_memories": 454 }',
      },
      {
        method: 'POST', path: '/v1/knowledge', descKey: 'docs.section.stats.ep4.desc',
        auth: true,
        body: '{ "id": 42 }',
        response: '{ "success": true, "id": 42, "relations": 5, "details": [...] }',
      },
    ],
  },
  {
    titleKey: 'docs.section.protocol.title',
    descKey: 'docs.section.protocol.desc',
    endpoints: [
      {
        method: 'GET', path: '/v1/smrp', descKey: 'docs.section.protocol.ep1.desc',
        auth: false,
        response: 'text/html; charset=utf-8 — canonical SMRP 1.0 specification',
      },
    ],
  },
  {
    titleKey: 'docs.section.identity.title',
    descKey: 'docs.section.identity.desc',
    endpoints: [
      {
        method: 'GET', path: '/v1/identity', descKey: 'docs.section.identity.ep1.desc',
        auth: true,
        response: '{ "confirmed": true, "identity": { "name": "Alice" } }',
      },
      {
        method: 'PUT', path: '/v1/identity', descKey: 'docs.section.identity.ep3.desc',
        auth: true,
        body: '{ "name": "Alice" }',
        response: '{ "identity": { "name": "Alice" } }',
      },
      {
        method: 'POST', path: '/v1/identity/confirm', descKey: 'docs.section.identity.ep2.desc',
        auth: true,
        body: '{ "name": "Alice" }',
        response: '{ "identity": { "name": "Alice" } }',
      },
    ],
  },
  {
    titleKey: 'docs.section.subaccount.title',
    descKey: 'docs.section.subaccount.desc',
    endpoints: [
      {
        method: 'GET', path: '/v1/subaccounts', descKey: 'docs.section.subaccount.ep1.desc',
        auth: true,
        response: '{ "subaccounts": [{ "user_id": "bob", "role": "developer", "memories_used": 12 }], "total": 1 }',
      },
      {
        method: 'POST', path: '/v1/subaccounts/create', descKey: 'docs.section.subaccount.ep2.desc',
        auth: true,
        body: '{ "user_id": "bob", "password": "secret", "role": "developer" }',
        response: '{ "message": "Sub-account created" }',
      },
      {
        method: 'POST', path: '/v1/subaccounts/:user_id/revoke', descKey: 'docs.section.subaccount.ep3.desc',
        auth: true,
        response: '{ "message": "Sub-account revoked" }',
      },
    ],
  },
  {
    titleKey: 'docs.section.mcp.title',
    descKey: 'docs.section.mcp.desc',
    endpoints: [
      {
        method: 'POST', path: '/mcp', descKey: 'docs.section.mcp.ep1.desc',
        auth: true,
        body: '{ "jsonrpc": "2.0", "method": "tools/call", "params": { "name": "memory", "arguments": { "operation": "search", "query": "..." } }, "id": 1 }',
        response: '{ "jsonrpc": "2.0", "id": 1, "result": { "content": [{ "type": "text", "text": "{...}" }] } }',
      },
      {
        method: 'POST', path: '/mcp', descKey: 'docs.section.mcp.ep2.desc',
        auth: true,
        body: '{ "jsonrpc": "2.0", "method": "tools/call", "params": { "name": "system", "arguments": { "operation": "feedback", "memory_ids": [1,2], "relevance": "highly_relevant", "outcome": "task_completed" } }, "id": 5 }',
        response: '{ "result": { "content": [{ "type": "text", "text": "Feedback submitted successfully." }] } }',
      },
    ],
  },
];

/** 端点在文档页的稳定锚点 id(同一路径如 POST /mcp 有多个用途,按描述 key 区分) */
export function endpointAnchor(ep: Pick<Endpoint, 'descKey'>): string {
  return 'ep-' + ep.descKey.replace(/^docs\.section\./, '').replace(/\.desc$/, '').replace(/\./g, '-');
}
