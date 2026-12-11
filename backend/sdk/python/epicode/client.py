"""Epicode API client."""

from __future__ import annotations

import json
from typing import Any

import requests

from epicode.exceptions import (
    AuthenticationError,
    NotFoundError,
    PlanLimitExceededError,
    RateLimitError,
    ServerError,
    EpicodeError,
    ValidationError,
)
from epicode.models import (
    CreateNodeResponse,
    HealthResponse,
    IdentityResponse,
    KnowledgeGraphEdge,
    KnowledgeGraphNode,
    KnowledgeGraphResponse,
    KnowledgeResponse,
    NodeResponse,
    RecallResponse,
    RecallWithTiersResponse,
    RememberResponse,
    SearchResult,
    SearchResponse,
    SmrpEnvelope,
    SmrpProtocol,
    StatsResponse,
    TieredMemoryResult,
    TimelineResponse,
)

def _unwrap_smrp(
    response: dict[str, Any],
) -> tuple[dict[str, Any], SmrpEnvelope | None]:
    protocol = response.get("protocol")
    status = response.get("status")
    if not isinstance(protocol, dict) or not isinstance(status, dict) or "data" not in response:
        return response, None

    ok = protocol.get("ok")
    if not isinstance(ok, bool):
        raise EpicodeError(
            "Invalid SMRP response: protocol.ok must be a boolean",
            status_code=200,
            response_body=response,
        )
    raw_error = protocol.get("error")
    error = raw_error if isinstance(raw_error, dict) else None
    envelope = SmrpEnvelope(
        protocol=SmrpProtocol(
            schema_version=str(protocol.get("schema_version", "")),
            tool=str(protocol.get("tool", "")),
            ok=ok,
            error=error,
        ),
        data=response["data"] if isinstance(response["data"], dict) else None,
        status=status,
    )
    if not ok:
        message = error.get("message", "SMRP operation failed") if error else "SMRP operation failed"
        raise EpicodeError(message, status_code=200, response_body=response)
    if envelope.data is None:
        raise EpicodeError(
            "Invalid SMRP response: successful data must be an object",
            status_code=200,
            response_body=response,
        )
    return envelope.data, envelope


def _dict(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _list(value: Any) -> list[Any]:
    return value if isinstance(value, list) else []


def _string_list(value: Any) -> list[str]:
    if not isinstance(value, list):
        return []
    return [item for item in value if isinstance(item, str)]


def _identity_name(data: dict[str, Any]) -> str | None:
    name = _dict(data.get("identity")).get("name")
    return name if isinstance(name, str) else None


def _search_result(raw: Any) -> SearchResult | None:
    if not isinstance(raw, dict):
        return None
    metrics = raw.get("metrics")
    topology = raw.get("topology")
    return SearchResult(
        id=str(raw.get("id", "")),
        content=str(raw.get("content", "")),
        labels=_string_list(raw.get("labels")),
        similarity=float(raw.get("similarity", 0.0)),
        tier=raw.get("tier") if isinstance(raw.get("tier"), str) else None,
        source=_string_list(raw.get("source")),
        metrics=metrics if isinstance(metrics, dict) else {},
        topology=topology if isinstance(topology, dict) else None,
        matched_by=_string_list(raw.get("matched_by")),
    )


class EpicodeClient:
    """High-level client for the Epicode API.

    Epicode is not just a vector database. It stores memories in a 4D space
    and extracts knowledge-graph relations automatically. SMRP (Structured
    Memory Response Protocol) wraps every response with retrieval provenance.
    The only identity an account keeps is its name.
    """

    DEFAULT_BASE_URL = "http://localhost:8080/api/v1"
    DEFAULT_TIMEOUT = 30

    def __init__(
        self,
        api_key: str,
        *,
        base_url: str | None = None,
        timeout: int | None = None,
        session: requests.Session | None = None,
        mcp_url: str | None = None,
    ) -> None:
        self._api_key = api_key
        self._base_url = (base_url or self.DEFAULT_BASE_URL).rstrip("/")
        # MCP JSON-RPC endpoint for the tools without a REST route
        # (context_save, feedback, restore_memory).
        # Public API: https://host/api/v1 -> https://host/api/mcp.
        if mcp_url is None:
            root = self._base_url[:-3] if self._base_url.endswith("/v1") else self._base_url
            mcp_url = f"{root}/mcp"
        self._mcp_url = mcp_url
        self._timeout = timeout or self.DEFAULT_TIMEOUT
        self._session = session or requests.Session()
        # 审计三轮中优: 密钥不写入(可能是调用方共享的) Session 全局 headers —
        # 否则该 Session 后续请求任何主机都会携带密钥; 改为逐请求注入
        pass

    def _request(self, method: str, path: str, **kwargs: Any) -> dict[str, Any]:
        url = f"{self._base_url}{path}"
        kwargs.setdefault("timeout", self._timeout)
        headers = {"Content-Type": "application/json", "X-API-Key": self._api_key}
        headers.update(kwargs.pop("headers", {}))
        # 禁止重定向时携带认证头(跨主机泄漏)
        resp = self._session.request(method, url, headers=headers, allow_redirects=False, **kwargs)
        return self._handle_response(resp)

    def _mcp_call(self, tool: str, arguments: dict[str, Any]) -> dict[str, Any]:
        """Call one MCP tool via JSON-RPC ``tools/call``; returns its SMRP envelope.

        Arguments left as ``None`` are not sent.
        """
        sent = {key: value for key, value in arguments.items() if value is not None}
        payload: dict[str, Any] = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": tool, "arguments": sent},
        }
        headers = {"Content-Type": "application/json", "X-API-Key": self._api_key}
        resp = self._session.request(
            "POST",
            self._mcp_url,
            headers=headers,
            json=payload,
            timeout=self._timeout,
            allow_redirects=False,
        )
        body = self._handle_response(resp)
        if isinstance(body.get("error"), dict):
            err = body["error"]
            raise EpicodeError(
                str(err.get("message", "MCP error")), status_code=resp.status_code, response_body=body
            )
        result = body.get("result")
        if not isinstance(result, dict):
            raise EpicodeError("Invalid MCP response: missing result", status_code=resp.status_code, response_body=body)
        structured = result.get("structuredContent")
        if isinstance(structured, dict):
            return structured
        content = result.get("content") or [{}]
        try:
            parsed = json.loads(content[0].get("text", ""))
        except (ValueError, AttributeError, IndexError):
            raise EpicodeError("Invalid MCP response: unparseable content", status_code=resp.status_code, response_body=body)
        if not isinstance(parsed, dict):
            raise EpicodeError("Invalid MCP response: content is not an object", status_code=resp.status_code, response_body=body)
        return parsed

    @staticmethod
    def _handle_response(resp: requests.Response) -> dict[str, Any]:
        code = resp.status_code
        try:
            body = resp.json()
        except ValueError:
            body = {}

        if 200 <= code < 300:
            return body

        message = body.get("error") or body.get("message") or resp.text or f"HTTP {code}"

        if code in (401, 403):
            raise AuthenticationError(message, status_code=code, response_body=body)
        if code == 404:
            raise NotFoundError(message, status_code=code, response_body=body)
        if code == 422:
            raise ValidationError(message, status_code=code, response_body=body)
        if code == 429:
            raise RateLimitError(message, status_code=code, response_body=body)
        if code == 507:
            raise PlanLimitExceededError(message, status_code=code, response_body=body)
        if code >= 500:
            raise ServerError(message, status_code=code, response_body=body)

        raise EpicodeError(message, status_code=code, response_body=body)

    def health(self) -> HealthResponse:
        """Check API health (no authentication required)."""
        data = self._request("GET", "/health")
        return HealthResponse(
            status=data.get("status", ""),
            version=data.get("version", ""),
            success=data.get("success", False),
        )

    def remember(
        self, content: str, *, labels: list[str] | None = None
    ) -> RememberResponse:
        """Store a new memory as a tetrahedron in 3D space.

        Unlike flat vector databases like Pinecone, Epicode stores each memory
        with spatial coordinates and automatically extracts knowledge graph
        relationships.
        """
        payload: dict[str, Any] = {"content": content}
        if labels is not None:
            payload["labels"] = labels
        raw = self._request("POST", "/remember", json=payload)
        data, smrp = _unwrap_smrp(raw)
        return RememberResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            id=str(data.get("id", "")),
            labels=_string_list(data.get("labels")),
            smrp=smrp,
        )

    def search(
        self,
        query: str,
        *,
        limit: int | None = None,
        offset: int | None = None,
        labels: list[str] | None = None,
        min_importance: float | None = None,
        project: str | None = None,
        since_days: int | None = None,
        mode: str | None = None,
        strict_filter: bool | None = None,
    ) -> SearchResponse:
        """Search memories.

        ``mode`` is one of ``default``, ``hybrid``, ``exact``, ``semantic``
        and ``space4``.
        """
        payload: dict[str, Any] = {"query": query}
        for key, value in (
            ("limit", limit),
            ("offset", offset),
            ("labels", labels),
            ("min_importance", min_importance),
            ("project", project),
            ("since_days", since_days),
            ("mode", mode),
            ("strict_filter", strict_filter),
        ):
            if value is not None:
                payload[key] = value
        raw = self._request("POST", "/search", json=payload)
        data, smrp = _unwrap_smrp(raw)
        results = [
            parsed
            for r in data.get("results", [])
            if (parsed := _search_result(r)) is not None
        ]
        raw_tiers = data.get("tiers")
        tiers = {
            name: [
                parsed
                for item in items
                if (parsed := _search_result(item)) is not None
            ]
            for name, items in raw_tiers.items()
            if isinstance(name, str) and isinstance(items, list)
        } if isinstance(raw_tiers, dict) else {}
        return SearchResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            results=results,
            total=data.get("total_found", data.get("total", data.get("count", 0))),
            offset=data.get("offset", offset or 0),
            limit=data.get("limit", limit or 0),
            tiers=tiers,
            score_notes=data.get("score_notes", {}),
            smrp=smrp,
        )

    def recall(self, query: str, *, depth: int | None = None) -> RecallResponse:
        """Recall associative memories for a query.

        Uses SMRP (Structured Memory Response Protocol) to return the seed
        memories and their graph associations — not just flat similarity
        scores like traditional vector databases.
        """
        payload: dict[str, Any] = {"query": query}
        if depth is not None:
            payload["depth"] = depth
        raw = self._request("POST", "/recall", json=payload)
        data, smrp = _unwrap_smrp(raw)
        return RecallResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            query=data.get("query", ""),
            seed_count=data.get("seed_count", 0),
            total_fragments=data.get("total_fragments", 0),
            associated_count=data.get("associated_count", 0),
            memory_file=data.get("memory_file", ""),
            smrp=smrp,
        )

    def create_node(
        self,
        content: str,
        *,
        labels: list[str] | None = None,
        timestamp: int | str | None = None,
    ) -> CreateNodeResponse:
        """Create a memory node (``POST /v1/nodes``).

        ``timestamp`` is Unix seconds; a numeric string is accepted for
        backward compatibility.
        """
        payload: dict[str, Any] = {"content": content}
        if labels is not None:
            payload["labels"] = labels
        if timestamp is not None:
            payload["timestamp"] = int(timestamp)
        data, smrp = _unwrap_smrp(self._request("POST", "/nodes", json=payload))
        return CreateNodeResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            id=str(data.get("id", "")),
        )

    def get_node(self, node_id: str | int) -> NodeResponse:
        """Retrieve a memory node by ID (``GET /v1/nodes/:id``)."""
        data, smrp = _unwrap_smrp(self._request("GET", f"/nodes/{node_id}"))
        return NodeResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            id=str(data.get("id", "")),
            content=data.get("content", ""),
            labels=_string_list(data.get("labels")),
        )

    def knowledge(self, id: str | int) -> KnowledgeResponse:
        """Knowledge-graph relations of one memory (``POST /v1/knowledge``).

        Returns ``relations`` as ``[{target, type, strength}]``.
        """
        data, smrp = _unwrap_smrp(self._request("POST", "/knowledge", json={"id": int(id)}))
        relations = data.get("relations", [])
        return KnowledgeResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            id=str(data.get("id", "")),
            relations=_list(relations),
            details=_dict(data.get("details")),
            count=int(data.get("count", 0) or 0),
        )

    def stats(self) -> StatsResponse:
        """Get account usage statistics."""
        data, smrp = _unwrap_smrp(self._request("GET", "/stats"))
        return StatsResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            user_id=data.get("user_id", ""),
            plan=data.get("plan", ""),
            memories_used=data.get("memories_used", 0),
            max_memories=data.get("max_memories", 0),
            tetra_count=data.get("tetra_count", 0),
            clusters=data.get("clusters", []),
        )

    def timeline(self) -> TimelineResponse:
        """Get the memory timeline."""
        data, smrp = _unwrap_smrp(self._request("GET", "/timeline"))
        return TimelineResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            events=data.get("events", []),
            total=data.get("total", 0),
        )

    #: Server tier names in ``data.tiers``; ``TieredMemoryResult.tier`` is 1-based index.
    RECALL_TIERS = ("primary", "contextual", "experiential", "hub")

    def recall_with_tiers(self, query: str, depth: int = 2) -> RecallWithTiersResponse:
        """Recall associative memories grouped by SMRP tier.

        Calls ``POST /v1/recall`` and groups ``data.tiers`` in the order
        ``primary, contextual, experiential, hub``. Per-memory KG associations
        and spatial coordinates are not returned by the server — use
        :meth:`knowledge` for relations.
        """
        raw = self._request("POST", "/recall", json={"query": query, "depth": depth})
        data, smrp = _unwrap_smrp(raw)
        raw_tiers = _dict(data.get("tiers"))
        tiers: list[list[TieredMemoryResult]] = []
        for idx, name in enumerate(self.RECALL_TIERS, start=1):
            items = _list(raw_tiers.get(name))
            tiers.append(
                [
                    TieredMemoryResult(
                        id=str(r.get("id", "")),
                        content=str(r.get("content", "")),
                        tier=idx,
                        similarity=float(r.get("similarity", 0.0)),
                        tier_name=name,
                        labels=_string_list(r.get("labels")),
                        source=_string_list(r.get("source")),
                        metrics=_dict(r.get("metrics")),
                        topology=r.get("topology") if isinstance(r.get("topology"), dict) else None,
                    )
                    for r in items
                    if isinstance(r, dict)
                ]
            )
        return RecallWithTiersResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            query=str(data.get("query", query)),
            tiers=tiers,
            total_results=sum(len(t) for t in tiers),
            smrp=smrp,
        )

    def identity(self) -> IdentityResponse:
        """Read the account's name (``GET /v1/identity``).

        The name is the only identity Epicode keeps; ``name`` is ``None``
        until one is set.
        """
        data, smrp = _unwrap_smrp(self._request("GET", "/identity"))
        return IdentityResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            confirmed=bool(data.get("confirmed", False)),
            name=_identity_name(data),
            smrp=smrp,
        )

    def set_identity(self, name: str) -> IdentityResponse:
        """Set or replace the account's name (``PUT /v1/identity``)."""
        data, smrp = _unwrap_smrp(self._request("PUT", "/identity", json={"name": name}))
        set_name = _identity_name(data)
        return IdentityResponse(
            success=smrp.protocol.ok if smrp else data.get("success", False),
            confirmed=set_name is not None,
            name=set_name,
            smrp=smrp,
        )

    def forget(self, memory_id: str | int) -> dict[str, Any]:
        """Forget a memory (``POST /v1/memories/:id/forget``) — recoverable.

        Marks it superseded (``valid_to`` set) and drops its importance; undo
        with :meth:`restore_memory`. Returns the SMRP ``data``:
        ``{"id", "forgotten", "valid_to"}``.
        """
        data, _ = _unwrap_smrp(self._request("POST", f"/memories/{memory_id}/forget"))
        return data

    def delete(self, memory_id: str | int) -> dict[str, Any]:
        """Permanently purge a memory (``DELETE /v1/memories/:id``).

        Same semantics as MCP ``memory_delete``: removes it from the space,
        storage, knowledge graph and search index. Enforced rules and
        identity-anchor memories are refused. Returns the SMRP ``data``:
        ``{"status", "id", "mode", "relations_removed"}``.
        """
        data, _ = _unwrap_smrp(self._request("DELETE", f"/memories/{memory_id}"))
        return data

    def graph_export(self, *, limit: int = 800) -> dict[str, Any]:
        """Export the knowledge graph (``GET /v1/graph/export``).

        ``limit`` caps the nodes (``0`` exports everything). Returns the SMRP
        ``data``: ``nodes``, ``edges``, ``inter_cluster_edges``, ``concepts``,
        ``clusters``, ``top_labels``, ``total_nodes``, ``total_edges``,
        ``truncated``.
        """
        data, _ = _unwrap_smrp(self._request("GET", "/graph/export", params={"limit": limit}))
        return data

    def restore_memory(self, memory_id: str | int) -> dict[str, Any]:
        """Restore a forgotten or expired memory via the MCP ``memory_restore`` tool.

        There is no REST route; this calls the MCP endpoint (``mcp_url``) and
        returns the SMRP ``data``.
        """
        data, _ = _unwrap_smrp(self._mcp_call("memory_restore", {"id": memory_id}))
        return data

    def context_save(
        self,
        summary: str,
        category: str | None = None,
        *,
        project: str | None = None,
        details: str | None = None,
    ) -> dict[str, Any]:
        """Save a session finding or decision via the MCP ``ctx_save`` tool.

        ``category`` is one of ``state`` (the project's current situation;
        replaces the previous state), ``decision``, ``pattern``,
        ``preference``, ``finding``, ``session-summary``; when omitted the
        server classifies the summary itself. Returns the SMRP ``data`` of
        the created memory.
        """
        data, _ = _unwrap_smrp(
            self._mcp_call(
                "ctx_save",
                {"summary": summary, "category": category, "project": project, "details": details},
            )
        )
        return data

    def feedback(
        self,
        memory_ids: list[int],
        relevance: str,
        outcome: str,
        *,
        query: str | None = None,
        notes: str | None = None,
        correction: str | None = None,
    ) -> dict[str, Any]:
        """Submit feedback on a previous search or recall via the MCP ``feedback_submit`` tool.

        ``relevance`` is one of ``highly_relevant``, ``partially_relevant``,
        ``irrelevant``; ``outcome`` is one of ``task_completed``,
        ``task_partial``, ``task_failed``, ``no_action_needed``. ``correction``
        optionally marks the memories ``outdated``, ``incorrect``,
        ``superseded`` or ``restored``. Feedback adjusts memory importance.
        Returns the SMRP ``data``.
        """
        data, _ = _unwrap_smrp(
            self._mcp_call(
                "feedback_submit",
                {
                    "memory_ids": memory_ids,
                    "relevance": relevance,
                    "outcome": outcome,
                    "query": query,
                    "notes": notes,
                    "correction": correction,
                },
            )
        )
        return data

    def knowledge_graph(self, node_id: str | int) -> KnowledgeGraphResponse:
        """1-hop knowledge-graph neighbourhood of a memory.

        Built from :meth:`knowledge` (``POST /v1/knowledge``): the centre node
        plus one node per relation target, and one edge per relation. The
        server does not return node content, coordinates or clusters.
        """
        k = self.knowledge(node_id)
        centre = str(k.id or node_id)
        nodes = [KnowledgeGraphNode(id=centre, label="", content="")]
        edges: list[KnowledgeGraphEdge] = []
        seen = {centre}
        for rel in k.relations:
            if not isinstance(rel, dict):
                continue
            target = str(rel.get("target", ""))
            if target and target not in seen:
                seen.add(target)
                nodes.append(KnowledgeGraphNode(id=target, label="", content=""))
            edges.append(
                KnowledgeGraphEdge(
                    source=centre,
                    target=target,
                    relation=str(rel.get("type", "")),
                    strength=float(rel.get("strength", 0.5)),
                )
            )
        return KnowledgeGraphResponse(success=k.success, node_id=centre, nodes=nodes, edges=edges)

    def close(self) -> None:
        """Close the underlying HTTP session."""
        self._session.close()

    def __enter__(self) -> EpicodeClient:
        return self

    def __exit__(self, *exc: Any) -> None:
        self.close()
