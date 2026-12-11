const DEFAULT_BASE_URL = "http://localhost:8080/api/v1";

export class EpicodeError extends Error {
  constructor(
    public readonly status: number,
    public readonly statusText: string,
    public readonly body: unknown
  ) {
    super(`Epicode API error ${status}: ${statusText}`);
    this.name = "EpicodeError";
  }
}

export interface SmrpError {
  code: number | string;
  message: string;
  retryable?: boolean;
  retry_after_ms?: number;
}

export interface SmrpProtocol {
  schema_version: string;
  tool: string;
  ok: boolean;
  error: SmrpError | null;
}

export interface SmrpStatus {
  identity?: Record<string, unknown>;
  space?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface SmrpEnvelope<T = Record<string, unknown>> {
  protocol: SmrpProtocol;
  data: T | null;
  status: SmrpStatus;
}

export interface HealthResponse {
  status: string;
  version: string;
  success: boolean;
}

export interface RememberRequest {
  content: string;
  labels?: string[];
}

export interface RememberResponse {
  success: boolean;
  id: string;
  labels: string[];
  smrp?: SmrpEnvelope;
}

export interface SearchResult {
  id: string;
  content: string;
  labels: string[];
  similarity: number;
  tier?: string;
  source?: string[];
  timestamp?: number;
  metrics?: Record<string, unknown>;
  topology?: Record<string, unknown> | null;
  matched_by?: string[];
}

export type SearchMode = "default" | "hybrid" | "exact" | "semantic" | "space4";

export interface SearchRequest {
  query: string;
  limit?: number;
  offset?: number;
  labels?: string[];
  min_importance?: number;
  project?: string;
  since_days?: number;
  mode?: SearchMode;
  strict_filter?: boolean;
}

export type SearchOptions = Omit<SearchRequest, "query">;

export interface SearchResponse {
  success: boolean;
  results: SearchResult[];
  total: number;
  offset?: number;
  limit?: number;
  tiers?: Record<string, SearchResult[]>;
  score_notes?: Record<string, unknown>;
  smrp?: SmrpEnvelope;
}

export interface RecallRequest {
  query: string;
  depth?: number;
}

export interface RecallResponse {
  success: boolean;
  query: string;
  seed_count: number;
  total_fragments: number;
  associated_count: number;
  memory_file: string;
  smrp?: SmrpEnvelope;
}

export interface CreateNodeRequest {
  content: string;
  labels?: string[];
  timestamp?: string;
}

export interface CreateNodeResponse {
  success: boolean;
  id: string;
}

export interface GetNodeResponse {
  success: boolean;
  id: string;
  content: string;
  labels: string[];
}

export interface KnowledgeRequest {
  id: number;
}

/** `POST /v1/knowledge`: relations `[{target, type, strength}]` of one memory. */
export interface KnowledgeResponse {
  success: boolean;
  id: string;
  relations: unknown[];
  /** @deprecated not returned by the server; always {}. */
  details: unknown;
  count: number;
  smrp?: SmrpEnvelope;
}

export interface StatsResponse {
  success: boolean;
  user_id: string;
  plan: string;
  memories_used: number;
  max_memories: number;
  tetra_count: number;
  clusters: unknown[];
}

export interface TimelineEvent {
  [key: string]: unknown;
}

export interface TimelineResponse {
  success: boolean;
  events: TimelineEvent[];
  total: number;
}
/**
 * One memory from `POST /v1/recall` `data.tiers`. `tier` is the 1-based index of
 * `tier_name` in primary, contextual, experiential, hub.
 * @deprecated fields `kg_associations` / `spatial_coords` are not returned by
 * the server and stay empty/zero; use `knowledge()` for relations.
 */
export interface TieredMemoryResult {
  id: string;
  content: string;
  tier: number;
  similarity: number;
  /** @deprecated not returned by the server; always empty. */
  kg_associations: unknown[];
  /** @deprecated not returned by the server; always [0, 0, 0]. */
  spatial_coords: [number, number, number];
  tier_name: string;
  labels: string[];
  source: string[];
  metrics?: Record<string, unknown>;
  topology?: Record<string, unknown>;
}

export interface RecallWithTiersResponse {
  success: boolean;
  query: string;
  tiers: TieredMemoryResult[][];
  total_results: number;
  /** @deprecated not returned by the server; always empty. */
  knowledge_graph_edges: unknown[];
  smrp?: SmrpEnvelope;
}

/** `GET` / `PUT /v1/identity`: the account's name — the only identity Epicode keeps. */
export interface IdentityResponse {
  success: boolean;
  confirmed: boolean;
  name: string | null;
  smrp?: SmrpEnvelope;
}

/** Node of the 1-hop relation graph; label/content/coords/tier are not returned by the server. */
export interface KnowledgeGraphNode {
  id: string;
  label: string;
  content: string;
  x: number;
  y: number;
  z: number;
  tier: number;
}

export interface KnowledgeGraphEdge {
  source: string;
  target: string;
  relation: string;
  strength: number;
}

export interface KnowledgeGraphResponse {
  success: boolean;
  node_id: string;
  nodes: KnowledgeGraphNode[];
  edges: KnowledgeGraphEdge[];
  /** @deprecated not returned by the server; always empty. */
  clusters: unknown[];
  smrp?: SmrpEnvelope;
}

export interface RegisterRequest {
  user_id: string;
  plan?: string;
}

export interface RegisterResponse {
  success: boolean;
  user_id: string;
  api_key: string;
  plan: string;
  max_memories: number;
}

export interface AdminUsersResponse {
  success: boolean;
  total_users: number;
  active_engines: number;
}

export interface AdminStatsResponse {
  success: boolean;
  total_users: number;
  active_engines: number;
  max_users: number;
}

async function request<T>(
  baseUrl: string,
  path: string,
  method: string,
  body?: unknown,
  headers?: Record<string, string>,
  query?: Record<string, string>
): Promise<T> {
  let url = `${baseUrl}${path}`;
  if (query) {
    const params = new URLSearchParams(query).toString();
    if (params) {
      url += `?${params}`;
    }
  }
  const init: RequestInit = {
    method,
    headers: {
      "Content-Type": "application/json",
      ...headers,
    },
  };
  if (body !== undefined) {
    init.body = JSON.stringify(body);
  }
  let response: Response;
  try {
    response = await fetch(url, init);
  } catch (err) {
    throw new EpicodeError(0, "Network error", err);
  }
  let data: unknown;
  try {
    data = await response.json();
  } catch {
    data = null;
  }
  if (!response.ok) {
    throw new EpicodeError(response.status, response.statusText, data);
  }
  return data as T;
}

/** Strip trailing slashes without a regex (avoids polynomial backtracking). */
function trimTrailingSlashes(url: string): string {
  let end = url.length;
  while (end > 0 && url[end - 1] === "/") end--;
  return url.slice(0, end);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isSmrpEnvelope(
  value: unknown
): value is SmrpEnvelope<Record<string, unknown>> {
  return (
    isRecord(value) &&
    isRecord(value.protocol) &&
    typeof value.protocol.ok === "boolean" &&
    "data" in value &&
    isRecord(value.status)
  );
}

function unwrapSmrpResponse(response: unknown): {
  data: Record<string, unknown>;
  smrp?: SmrpEnvelope<Record<string, unknown>>;
} {
  if (isSmrpEnvelope(response)) {
    if (!response.protocol.ok) {
      throw new EpicodeError(
        200,
        response.protocol.error?.message ?? "SMRP operation failed",
        response
      );
    }
    if (!isRecord(response.data)) {
      throw new EpicodeError(
        200,
        "Invalid SMRP response: successful data must be an object",
        response
      );
    }
    return { data: response.data, smrp: response };
  }
  if (!isRecord(response)) {
    throw new EpicodeError(0, "Invalid Epicode API response", response);
  }
  return { data: response };
}

function stringList(value: unknown): string[] {
  return Array.isArray(value)
    ? value.filter((item): item is string => typeof item === "string")
    : [];
}

function identityName(data: Record<string, unknown>): string | null {
  return isRecord(data.identity) && typeof data.identity.name === "string"
    ? data.identity.name
    : null;
}

function searchResult(value: unknown): SearchResult | undefined {
  if (!isRecord(value)) {
    return undefined;
  }
  const id = value.id;
  const metrics = isRecord(value.metrics) ? value.metrics : undefined;
  const topology = isRecord(value.topology) ? value.topology : undefined;
  return {
    id: typeof id === "string" || typeof id === "number" ? String(id) : "",
    content: typeof value.content === "string" ? value.content : "",
    labels: stringList(value.labels),
    similarity: typeof value.similarity === "number" ? value.similarity : 0,
    tier: typeof value.tier === "string" ? value.tier : undefined,
    source: stringList(value.source),
    timestamp: typeof value.timestamp === "number" ? value.timestamp : undefined,
    metrics,
    topology,
    matched_by: stringList(value.matched_by),
  };
}

/**
 * High-level client for the Epicode API.
 *
 * Epicode is not just a vector database. It stores memories in a 4D space
 * with automatic knowledge graph extraction. SMRP (Structured Memory
 * Response Protocol) returns tiered, contextual memories with retrieval
 * provenance. The only identity an account keeps is its name.
 */
export class EpicodeClient {
  private readonly apiKey: string;
  private readonly baseUrl: string;
  private readonly mcpUrl: string;

  /** Recall tier names; `TieredMemoryResult.tier` is the 1-based index. */
  static readonly RECALL_TIERS = ["primary", "contextual", "experiential", "hub"] as const;

  /**
   * @param mcpUrl MCP JSON-RPC endpoint for the tools without a REST route
   *   (contextSave, feedback, restoreMemory). Defaults to the base URL with a
   *   trailing `/v1` replaced by `/mcp` (https://host/api/v1 -> https://host/api/mcp).
   */
  constructor(apiKey: string, baseUrl?: string, mcpUrl?: string) {
    this.apiKey = apiKey;
    this.baseUrl = trimTrailingSlashes(baseUrl ?? DEFAULT_BASE_URL);
    this.mcpUrl =
      mcpUrl ??
      `${this.baseUrl.endsWith("/v1") ? this.baseUrl.slice(0, -3) : this.baseUrl}/mcp`;
  }

  private authHeaders(): Record<string, string> {
    return { "X-API-Key": this.apiKey };
  }

  /**
   * Call one MCP tool via JSON-RPC `tools/call`; returns its SMRP envelope.
   * Arguments left as `undefined` are not sent.
   */
  private async mcpCall(
    tool: string,
    args: Record<string, unknown>
  ): Promise<unknown> {
    const sent = Object.fromEntries(
      Object.entries(args).filter(([, value]) => value !== undefined)
    );
    const body = await request<unknown>(
      this.mcpUrl,
      "",
      "POST",
      {
        jsonrpc: "2.0",
        id: 1,
        method: "tools/call",
        params: { name: tool, arguments: sent },
      },
      this.authHeaders()
    );
    if (!isRecord(body)) {
      throw new EpicodeError(0, "Invalid MCP response", body);
    }
    if (isRecord(body.error)) {
      throw new EpicodeError(
        200,
        typeof body.error.message === "string" ? body.error.message : "MCP error",
        body
      );
    }
    const result = body.result;
    if (!isRecord(result)) {
      throw new EpicodeError(0, "Invalid MCP response: missing result", body);
    }
    if (isRecord(result.structuredContent)) {
      return result.structuredContent;
    }
    const content = Array.isArray(result.content) ? result.content[0] : undefined;
    if (isRecord(content) && typeof content.text === "string") {
      try {
        return JSON.parse(content.text);
      } catch {
        // fall through
      }
    }
    throw new EpicodeError(0, "Invalid MCP response: unparseable content", body);
  }

  health(): Promise<HealthResponse> {
    return request<HealthResponse>(this.baseUrl, "/health", "GET");
  }

  async remember(content: string, labels?: string[]): Promise<RememberResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      "/remember",
      "POST",
      { content, labels },
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      id:
        typeof data.id === "string" || typeof data.id === "number"
          ? String(data.id)
          : "",
      labels: stringList(data.labels),
      smrp,
    };
  }

  async search(
    query: string,
    limitOrOptions?: number | SearchOptions,
    offset?: number
  ): Promise<SearchResponse> {
    const options: SearchOptions =
      typeof limitOrOptions === "number"
        ? { limit: limitOrOptions, offset }
        : limitOrOptions ?? {};
    const response = await request<unknown>(
      this.baseUrl,
      "/search",
      "POST",
      { query, ...options },
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    const results = Array.isArray(data.results)
      ? data.results
          .map(searchResult)
          .filter((item): item is SearchResult => item !== undefined)
      : [];
    const tiers: Record<string, SearchResult[]> = {};
    if (isRecord(data.tiers)) {
      for (const [name, items] of Object.entries(data.tiers)) {
        if (Array.isArray(items)) {
          tiers[name] = items
            .map(searchResult)
            .filter((item): item is SearchResult => item !== undefined);
        }
      }
    }
    const total =
      typeof data.total_found === "number"
        ? data.total_found
        : typeof data.total === "number"
          ? data.total
          : typeof data.count === "number"
            ? data.count
            : 0;
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      results,
      total,
      offset:
        typeof data.offset === "number" ? data.offset : options.offset ?? 0,
      limit: typeof data.limit === "number" ? data.limit : options.limit ?? 0,
      tiers,
      score_notes: isRecord(data.score_notes) ? data.score_notes : {},
      smrp,
    };
  }

  async recall(query: string, depth?: number): Promise<RecallResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      "/recall",
      "POST",
      { query, depth },
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      query: typeof data.query === "string" ? data.query : "",
      seed_count: typeof data.seed_count === "number" ? data.seed_count : 0,
      total_fragments:
        typeof data.total_fragments === "number" ? data.total_fragments : 0,
      associated_count:
        typeof data.associated_count === "number" ? data.associated_count : 0,
      memory_file:
        typeof data.memory_file === "string" ? data.memory_file : "",
      smrp,
    };
  }

  /** Create a memory node (`POST /v1/nodes`); `timestamp` is Unix seconds. */
  async createNode(
    content: string,
    labels?: string[],
    timestamp?: number | string
  ): Promise<CreateNodeResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      "/nodes",
      "POST",
      {
        content,
        labels,
        timestamp: timestamp === undefined ? undefined : Number(timestamp),
      },
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      id: data.id === undefined ? "" : String(data.id),
    };
  }

  /** Get a memory node (`GET /v1/nodes/:id`). */
  async getNode(id: string | number): Promise<GetNodeResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      `/nodes/${encodeURIComponent(String(id))}`,
      "GET",
      undefined,
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      id: data.id === undefined ? "" : String(data.id),
      content: typeof data.content === "string" ? data.content : "",
      labels: stringList(data.labels),
    };
  }

  /** Knowledge-graph relations of one memory (`POST /v1/knowledge`). */
  async knowledge(id: string | number): Promise<KnowledgeResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      "/knowledge",
      "POST",
      { id: Number(id) },
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      id: data.id === undefined ? "" : String(data.id),
      relations: Array.isArray(data.relations) ? data.relations : [],
      details: isRecord(data.details) ? data.details : {},
      count: typeof data.count === "number" ? data.count : 0,
      smrp,
    };
  }

  async stats(): Promise<StatsResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      "/stats",
      "GET",
      undefined,
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    return { ...(data as unknown as StatsResponse), success: smrp?.protocol.ok ?? data.success === true };
  }

  async timeline(): Promise<TimelineResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      "/timeline",
      "GET",
      undefined,
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      events: Array.isArray(data.events) ? (data.events as TimelineEvent[]) : [],
      total: typeof data.total === "number" ? data.total : 0,
    };
  }

  /**
   * Recall associative memories grouped by SMRP tier (`POST /v1/recall`).
   * Groups `data.tiers` as primary, contextual, experiential, hub. Per-memory
   * KG associations / coordinates are not returned; use `knowledge()`.
   */
  async recallWithTiers(
    query: string,
    depth = 2
  ): Promise<RecallWithTiersResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      "/recall",
      "POST",
      { query, depth },
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    const rawTiers = isRecord(data.tiers) ? data.tiers : {};
    const tiers = EpicodeClient.RECALL_TIERS.map((name, i) => {
      const items = Array.isArray(rawTiers[name]) ? (rawTiers[name] as unknown[]) : [];
      return items.filter(isRecord).map(
        (r): TieredMemoryResult => ({
          id: r.id === undefined ? "" : String(r.id),
          content: typeof r.content === "string" ? r.content : "",
          tier: i + 1,
          similarity: typeof r.similarity === "number" ? r.similarity : 0,
          kg_associations: [],
          spatial_coords: [0, 0, 0],
          tier_name: name,
          labels: stringList(r.labels),
          source: stringList(r.source),
          metrics: isRecord(r.metrics) ? r.metrics : undefined,
          topology: isRecord(r.topology) ? r.topology : undefined,
        })
      );
    });
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      query: typeof data.query === "string" ? data.query : query,
      tiers,
      total_results: tiers.reduce((n, t) => n + t.length, 0),
      knowledge_graph_edges: [],
      smrp,
    };
  }

  /** Read the account's name (`GET /v1/identity`); `name` is null until one is set. */
  async identity(): Promise<IdentityResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      "/identity",
      "GET",
      undefined,
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      confirmed: data.confirmed === true,
      name: identityName(data),
      smrp,
    };
  }

  /** Set or replace the account's name (`PUT /v1/identity`). */
  async setIdentity(name: string): Promise<IdentityResponse> {
    const response = await request<unknown>(
      this.baseUrl,
      "/identity",
      "PUT",
      { name },
      this.authHeaders()
    );
    const { data, smrp } = unwrapSmrpResponse(response);
    const setName = identityName(data);
    return {
      success: smrp?.protocol.ok ?? data.success === true,
      confirmed: setName !== null,
      name: setName,
      smrp,
    };
  }

  /**
   * Forget a memory (`POST /v1/memories/:id/forget`) — recoverable: marks it
   * superseded and drops its importance. Undo with `restoreMemory()`.
   * Returns the SMRP data: `{id, forgotten, valid_to}`.
   */
  async forget(id: string | number): Promise<Record<string, unknown>> {
    const response = await request<unknown>(
      this.baseUrl,
      `/memories/${encodeURIComponent(String(id))}/forget`,
      "POST",
      undefined,
      this.authHeaders()
    );
    return unwrapSmrpResponse(response).data;
  }

  /**
   * Permanently purge a memory (`DELETE /v1/memories/:id`) — same semantics as
   * MCP `memory_delete`. Enforced rules and identity-anchor memories are
   * refused. Returns the SMRP data: `{status, id, mode, relations_removed}`.
   */
  async delete(id: string | number): Promise<Record<string, unknown>> {
    const response = await request<unknown>(
      this.baseUrl,
      `/memories/${encodeURIComponent(String(id))}`,
      "DELETE",
      undefined,
      this.authHeaders()
    );
    return unwrapSmrpResponse(response).data;
  }

  /**
   * Export the knowledge graph (`GET /v1/graph/export`); `limit: 0` exports
   * everything. Returns the SMRP data: `nodes`, `edges`, `clusters`,
   * `concepts`, `total_nodes`, `total_edges`, `truncated`.
   */
  async graphExport(limit = 800): Promise<Record<string, unknown>> {
    const response = await request<unknown>(
      this.baseUrl,
      "/graph/export",
      "GET",
      undefined,
      this.authHeaders(),
      { limit: String(limit) }
    );
    return unwrapSmrpResponse(response).data;
  }

  /** Restore a forgotten or expired memory via the MCP `memory_restore` tool (no REST route). */
  async restoreMemory(id: string | number): Promise<Record<string, unknown>> {
    const response = await this.mcpCall("memory_restore", { id: Number(id) });
    return unwrapSmrpResponse(response).data;
  }

  /**
   * Save a session finding or decision via the MCP `ctx_save` tool.
   * `category` is one of state (the project's current situation; replaces
   * the previous state), decision, pattern, preference, finding,
   * session-summary; when omitted the server classifies the summary itself.
   */
  async contextSave(
    summary: string,
    category?: string,
    options?: { project?: string; details?: string }
  ): Promise<Record<string, unknown>> {
    const { project, details } = options ?? {};
    const response = await this.mcpCall("ctx_save", { summary, category, project, details });
    return unwrapSmrpResponse(response).data;
  }

  /**
   * Submit feedback on a previous search or recall via the MCP
   * `feedback_submit` tool; it adjusts memory importance. `relevance` is one
   * of highly_relevant, partially_relevant, irrelevant; `outcome` is one of
   * task_completed, task_partial, task_failed, no_action_needed; `correction`
   * optionally marks the memories outdated, incorrect, superseded or restored.
   */
  async feedback(
    memoryIds: number[],
    relevance: string,
    outcome: string,
    options?: { query?: string; notes?: string; correction?: string }
  ): Promise<Record<string, unknown>> {
    const { query, notes, correction } = options ?? {};
    const response = await this.mcpCall("feedback_submit", {
      memory_ids: memoryIds,
      relevance,
      outcome,
      query,
      notes,
      correction,
    });
    return unwrapSmrpResponse(response).data;
  }

  /**
   * 1-hop knowledge-graph neighbourhood of a memory, built from `knowledge()`
   * (`POST /v1/knowledge`). Node content, coordinates and clusters are not
   * returned by the server.
   */
  async knowledgeGraph(nodeId: string | number): Promise<KnowledgeGraphResponse> {
    const k = await this.knowledge(nodeId);
    const centre = k.id || String(nodeId);
    const node = (id: string): KnowledgeGraphNode => ({
      id, label: "", content: "", x: 0, y: 0, z: 0, tier: 1,
    });
    const nodes = [node(centre)];
    const seen = new Set([centre]);
    const edges: KnowledgeGraphEdge[] = [];
    for (const rel of k.relations) {
      if (!isRecord(rel)) continue;
      const target = rel.target === undefined ? "" : String(rel.target);
      if (target && !seen.has(target)) {
        seen.add(target);
        nodes.push(node(target));
      }
      edges.push({
        source: centre,
        target,
        relation: typeof rel.type === "string" ? rel.type : "",
        strength: typeof rel.strength === "number" ? rel.strength : 0.5,
      });
    }
    return { success: k.success, node_id: centre, nodes, edges, clusters: [], smrp: k.smrp };
  }
}

export class EpicodeAdmin {
  private readonly adminKey: string;
  /** Admin/registration routes live at the API root (/api/register, /api/admin/*). */
  private readonly rootUrl: string;

  constructor(adminKey: string, baseUrl?: string) {
    this.adminKey = adminKey;
    const base = trimTrailingSlashes(baseUrl ?? DEFAULT_BASE_URL);
    this.rootUrl = base.endsWith("/v1") ? base.slice(0, -3) : base;
  }

  private authHeaders(): Record<string, string> {
    return { "X-Admin-Key": this.adminKey };
  }

  register(userId: string, plan?: string): Promise<RegisterResponse> {
    return request<RegisterResponse>(
      this.rootUrl,
      "/register",
      "POST",
      { user_id: userId, plan },
      this.authHeaders()
    );
  }

  users(): Promise<AdminUsersResponse> {
    return request<AdminUsersResponse>(
      this.rootUrl,
      "/admin/users",
      "GET",
      undefined,
      this.authHeaders()
    );
  }

  stats(): Promise<AdminStatsResponse> {
    return request<AdminStatsResponse>(
      this.rootUrl,
      "/admin/stats",
      "GET",
      undefined,
      this.authHeaders()
    );
  }
}
