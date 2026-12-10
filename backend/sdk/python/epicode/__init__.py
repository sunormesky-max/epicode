"""Epicode SDK – Python client library."""

from epicode.client import EpicodeClient
from epicode.admin import EpicodeAdmin
from epicode.exceptions import (
    AuthenticationError,
    EpicodeError,
    NotFoundError,
    PlanLimitExceededError,
    RateLimitError,
    ServerError,
    ValidationError,
)
from epicode.models import (
    AdminStatsResponse,
    AdminUsersResponse,
    CreateNodeResponse,
    HealthResponse,
    IdentityResponse,
    KnowledgeResponse,
    RecallResponse,
    RecallWithTiersResponse,
    RegisterResponse,
    RememberResponse,
    SearchResult,
    SearchResponse,
    SmrpEnvelope,
    SmrpProtocol,
    StatsResponse,
    TimelineResponse,
    TieredMemoryResult,
)

__version__ = "2.15.9"  # x-release-please-version
__all__ = [
    "EpicodeClient",
    "EpicodeAdmin",
    "EpicodeError",
    "AuthenticationError",
    "NotFoundError",
    "PlanLimitExceededError",
    "RateLimitError",
    "ServerError",
    "ValidationError",
    "AdminStatsResponse",
    "AdminUsersResponse",
    "CreateNodeResponse",
    "HealthResponse",
    "IdentityResponse",
    "KnowledgeResponse",
    "RecallResponse",
    "RecallWithTiersResponse",
    "RegisterResponse",
    "RememberResponse",
    "SearchResult",
    "SearchResponse",
    "SmrpEnvelope",
    "SmrpProtocol",
    "StatsResponse",
    "TimelineResponse",
    "TieredMemoryResult",
]
