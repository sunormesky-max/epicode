"""Epicode SDK data models."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any


@dataclass(frozen=True)
class HealthResponse:
    status: str
    version: str
    success: bool


@dataclass(frozen=True)
class SmrpProtocol:
    schema_version: str
    tool: str
    ok: bool
    error: dict[str, Any] | None = None


@dataclass(frozen=True)
class SmrpEnvelope:
    protocol: SmrpProtocol
    data: dict[str, Any] | None
    status: dict[str, Any]


@dataclass(frozen=True)
class RememberResponse:
    success: bool
    id: str
    labels: list[str] = field(default_factory=list)
    smrp: SmrpEnvelope | None = None


@dataclass(frozen=True)
class SearchResult:
    id: str
    content: str
    labels: list[str] = field(default_factory=list)
    similarity: float = 0.0
    tier: str | None = None
    source: list[str] = field(default_factory=list)
    metrics: dict[str, Any] = field(default_factory=dict)
    topology: dict[str, Any] | None = None
    matched_by: list[str] = field(default_factory=list)


@dataclass(frozen=True)
class SearchResponse:
    success: bool
    results: list[SearchResult] = field(default_factory=list)
    total: int = 0
    offset: int = 0
    limit: int = 0
    tiers: dict[str, list[SearchResult]] = field(default_factory=dict)
    score_notes: dict[str, Any] = field(default_factory=dict)
    smrp: SmrpEnvelope | None = None


@dataclass(frozen=True)
class RecallResponse:
    success: bool
    query: str = ""
    seed_count: int = 0
    total_fragments: int = 0
    associated_count: int = 0
    memory_file: str = ""
    smrp: SmrpEnvelope | None = None


@dataclass(frozen=True)
class IdentityResponse:
    """``GET`` / ``PUT /v1/identity``: the account's name.

    The name is the only identity Epicode keeps. ``name`` is ``None`` until
    one is set (``confirmed`` is then ``False``).
    """

    success: bool
    confirmed: bool = False
    name: str | None = None
    smrp: SmrpEnvelope | None = None


@dataclass(frozen=True)
class CreateNodeResponse:
    success: bool
    id: str


@dataclass(frozen=True)
class NodeResponse:
    success: bool
    id: str
    content: str
    labels: list[str] = field(default_factory=list)


@dataclass(frozen=True)
class KnowledgeResponse:
    """``POST /v1/knowledge``: relations ``[{target, type, strength}]`` of one memory.

    ``details`` is deprecated (not returned) and stays empty.
    """
    success: bool
    id: str
    relations: list[Any] = field(default_factory=list)
    details: dict[str, Any] = field(default_factory=dict)
    count: int = 0


@dataclass(frozen=True)
class StatsResponse:
    success: bool
    user_id: str = ""
    plan: str = ""
    memories_used: int = 0
    max_memories: int = 0
    tetra_count: int = 0
    clusters: list[Any] = field(default_factory=list)


@dataclass(frozen=True)
class TimelineResponse:
    success: bool
    events: list[dict[str, Any]] = field(default_factory=list)
    total: int = 0


@dataclass(frozen=True)
class RegisterResponse:
    success: bool
    user_id: str
    api_key: str
    plan: str
    max_memories: int


@dataclass(frozen=True)
class AdminUsersResponse:
    success: bool
    total_users: int = 0
    active_engines: int = 0


@dataclass(frozen=True)
class AdminStatsResponse:
    success: bool
    total_users: int = 0
    active_engines: int = 0
    max_users: int = 0


@dataclass(frozen=True)
class TieredMemoryResult:
    """One memory from ``POST /v1/recall`` ``data.tiers``.

    ``tier`` is the 1-based position of ``tier_name`` in
    ``primary, contextual, experiential, hub``.
    ``kg_associations`` and ``spatial_coords`` are deprecated: the server does
    not return per-memory associations or coordinates (use
    ``EpicodeClient.knowledge`` for relations); they stay empty/zero.
    """
    id: str
    content: str
    tier: int
    similarity: float = 0.0
    kg_associations: list[dict[str, Any]] = field(default_factory=list)
    spatial_coords: tuple[float, float, float] = (0.0, 0.0, 0.0)
    tier_name: str = ""
    labels: list[str] = field(default_factory=list)
    source: list[str] = field(default_factory=list)
    metrics: dict[str, Any] = field(default_factory=dict)
    topology: dict[str, Any] | None = None


@dataclass(frozen=True)
class RecallWithTiersResponse:
    """Tiered recall built from the SMRP ``POST /v1/recall`` response.

    ``knowledge_graph_edges`` is deprecated (not returned by the server) and
    stays empty.
    """
    success: bool
    query: str = ""
    tiers: list[list[TieredMemoryResult]] = field(default_factory=list)
    total_results: int = 0
    knowledge_graph_edges: list[dict[str, Any]] = field(default_factory=list)
    smrp: SmrpEnvelope | None = None


@dataclass(frozen=True)
class KnowledgeGraphNode:
    """A node in the 1-hop relation graph around a memory.

    ``label``, ``content``, ``x``/``y``/``z`` and ``tier`` are not returned by
    ``POST /v1/knowledge`` and stay at their defaults.
    """
    id: str
    label: str
    content: str
    x: float = 0.0
    y: float = 0.0
    z: float = 0.0
    tier: int = 1


@dataclass(frozen=True)
class KnowledgeGraphEdge:
    """A knowledge-graph relation (``relation`` is the server's relation type)."""
    source: str
    target: str
    relation: str
    strength: float = 0.5


@dataclass(frozen=True)
class KnowledgeGraphResponse:
    """1-hop relation graph built from ``POST /v1/knowledge``.

    ``clusters`` is deprecated (not returned) and stays empty.
    """
    success: bool
    node_id: str = ""
    nodes: list[KnowledgeGraphNode] = field(default_factory=list)
    edges: list[KnowledgeGraphEdge] = field(default_factory=list)
    clusters: list[dict[str, Any]] = field(default_factory=list)
    smrp: SmrpEnvelope | None = None
