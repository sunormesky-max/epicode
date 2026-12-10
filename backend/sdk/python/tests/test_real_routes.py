"""SDK methods whose payloads mirror the real backend handlers.

Payloads mirror backend/src/bin/cloud/*.rs and the MCP handlers;
backend/tests/sdk_contract.rs checks every SDK route and MCP tool against the
live tables so these cannot drift silently.
"""

from __future__ import annotations

import sys
from pathlib import Path
from typing import Any

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from epicode import EpicodeClient, EpicodeError


def smrp(data: dict[str, Any], tool: str = "memory_recall") -> dict[str, Any]:
    return {
        "protocol": {"schema_version": "1.0", "tool": tool, "ok": True, "error": None},
        "data": data,
        "status": {"identity": {"name": "Ada"}, "space": {"memories": 1}},
    }


def capture(monkeypatch: pytest.MonkeyPatch, client: EpicodeClient, response: dict[str, Any]):
    calls: list[tuple[str, str, dict[str, Any]]] = []

    def fake_request(method: str, path: str, **kwargs: Any) -> dict[str, Any]:
        calls.append((method, path, kwargs))
        return response

    monkeypatch.setattr(client, "_request", fake_request)
    return calls


def test_identity_reads_and_sets_the_name(monkeypatch: pytest.MonkeyPatch) -> None:
    client = EpicodeClient("key")
    calls = capture(monkeypatch, client, smrp({"confirmed": False, "identity": None}, "identity"))
    r = client.identity()
    assert calls == [("GET", "/identity", {})]
    assert r.success and not r.confirmed and r.name is None

    calls = capture(monkeypatch, client, smrp({"identity": {"name": "Ada"}}, "identity_update"))
    r = client.set_identity("Ada")
    assert calls == [("PUT", "/identity", {"json": {"name": "Ada"}})]
    assert r.success and r.confirmed and r.name == "Ada"


def test_recall_with_tiers_uses_recall_route_and_real_tiers(monkeypatch: pytest.MonkeyPatch) -> None:
    client = EpicodeClient("key")
    item = {"id": 3, "content": "uses parking_lot", "labels": ["rust"], "tier": "primary",
            "source": ["vector"], "similarity": 0.91, "metrics": {"importance": 0.5}}
    calls = capture(
        monkeypatch,
        client,
        smrp(
            {
                "query": "rust locks",
                "depth": 2,
                "tiers": {"primary": [item], "contextual": [], "experiential": [], "hub": [dict(item, id=4, tier="hub")]},
            }
        ),
    )
    r = client.recall_with_tiers("rust locks")
    assert calls == [("POST", "/recall", {"json": {"query": "rust locks", "depth": 2}})]
    assert [len(t) for t in r.tiers] == [1, 0, 0, 1]
    assert r.tiers[0][0].id == "3" and r.tiers[0][0].tier == 1 and r.tiers[0][0].tier_name == "primary"
    assert r.tiers[3][0].tier == 4 and r.tiers[3][0].labels == ["rust"]
    assert r.total_results == 2 and r.smrp is not None


def test_forget_delete_and_graph_export_hit_real_routes(monkeypatch: pytest.MonkeyPatch) -> None:
    client = EpicodeClient("key")
    calls = capture(monkeypatch, client, smrp({"id": 9, "forgotten": True, "valid_to": 1}, "forget_memory"))
    assert client.forget(9) == {"id": 9, "forgotten": True, "valid_to": 1}
    assert calls == [("POST", "/memories/9/forget", {})]

    calls = capture(
        monkeypatch,
        client,
        smrp({"status": "deleted", "id": 9, "mode": "purge", "relations_removed": 2}, "memory_delete"),
    )
    assert client.delete("9")["relations_removed"] == 2
    assert calls == [("DELETE", "/memories/9", {})]

    calls = capture(monkeypatch, client, smrp({"nodes": [], "edges": [], "truncated": False}, "graph_export"))
    assert client.graph_export(limit=0)["truncated"] is False
    assert calls == [("GET", "/graph/export", {"params": {"limit": 0}})]


def test_knowledge_sends_integer_id_and_unwraps(monkeypatch: pytest.MonkeyPatch) -> None:
    client = EpicodeClient("key")
    calls = capture(
        monkeypatch,
        client,
        smrp({"id": 7, "relations": [{"target": 9, "type": "Semantic", "strength": 0.8}], "count": 1},
             "knowledge_relations"),
    )
    k = client.knowledge("7")
    assert calls == [("POST", "/knowledge", {"json": {"id": 7}})]
    assert k.success and k.count == 1 and k.relations[0]["target"] == 9

    g = client.knowledge_graph(7)
    assert calls[-1] == ("POST", "/knowledge", {"json": {"id": 7}})
    assert [n.id for n in g.nodes] == ["7", "9"]
    assert g.edges[0].source == "7" and g.edges[0].target == "9"
    assert g.edges[0].relation == "Semantic" and g.edges[0].strength == 0.8


def test_timeline_get_node_create_node_unwrap_smrp(monkeypatch: pytest.MonkeyPatch) -> None:
    client = EpicodeClient("key")
    capture(monkeypatch, client, smrp({"events": [{"id": 1}], "total": 1}, "timeline"))
    assert client.timeline().total == 1
    capture(monkeypatch, client, smrp({"id": 5, "content": "x", "labels": ["a"]}, "memory_get"))
    n = client.get_node(5)
    assert n.success and n.id == "5" and n.labels == ["a"]
    calls = capture(monkeypatch, client, smrp({"id": 6}, "node_create"))
    c = client.create_node("x", timestamp="1792030000")
    assert calls[0][2] == {"json": {"content": "x", "timestamp": 1792030000}}
    assert c.success and c.id == "6"


class FakeResp:
    def __init__(self, body: dict[str, Any], status: int = 200) -> None:
        self.status_code = status
        self._body = body
        self.text = ""

    def json(self) -> dict[str, Any]:
        return self._body


class FakeSession:
    def __init__(self, body: dict[str, Any]) -> None:
        self.body = body
        self.calls: list[tuple[str, str, dict[str, Any]]] = []

    def request(self, method: str, url: str, **kwargs: Any) -> FakeResp:
        self.calls.append((method, url, kwargs))
        return FakeResp(self.body)


def test_mcp_tools_without_rest_route() -> None:
    envelopes = {
        "memory_restore": smrp({"id": 9, "restored": True}, "memory_restore"),
        "ctx_save": smrp({"id": 11, "content": "[decision] | chose sqlite"}, "ctx_save"),
        "feedback_submit": smrp({"adjusted": 2}, "feedback_submit"),
    }

    class Session(FakeSession):
        def request(self, method: str, url: str, **kwargs: Any) -> FakeResp:
            self.calls.append((method, url, kwargs))
            name = kwargs["json"]["params"]["name"]
            return FakeResp({"jsonrpc": "2.0", "id": 1, "result": {"structuredContent": envelopes[name], "content": []}})

    client = EpicodeClient("key", base_url="https://epicode.cn/api/v1", session=Session({}))  # type: ignore[arg-type]
    assert client.restore_memory(9)["restored"] is True
    client.context_save("chose sqlite", "decision", project="epicode")
    client.feedback([3, 4], "highly_relevant", "task_completed", query="embedded db")

    assert all(method == "POST" and url == "https://epicode.cn/api/mcp" for method, url, _ in client._session.calls)  # type: ignore[attr-defined]
    assert [kwargs["json"] for _, _, kwargs in client._session.calls] == [  # type: ignore[attr-defined]
        {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
         "params": {"name": "memory_restore", "arguments": {"id": 9}}},
        {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
         "params": {"name": "ctx_save", "arguments": {"summary": "chose sqlite", "category": "decision", "project": "epicode"}}},
        {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
         "params": {"name": "feedback_submit", "arguments": {"memory_ids": [3, 4], "relevance": "highly_relevant",
                                                             "outcome": "task_completed", "query": "embedded db"}}},
    ]
    assert client._session.calls[0][2]["headers"]["X-API-Key"] == "key"  # type: ignore[attr-defined]


def test_mcp_jsonrpc_error_raises() -> None:
    session = FakeSession({"jsonrpc": "2.0", "id": 1, "error": {"code": -32602, "message": "bad"}})
    client = EpicodeClient("key", session=session)  # type: ignore[arg-type]
    with pytest.raises(EpicodeError):
        client.restore_memory(9)
    assert session.calls[0][1] == "http://localhost:8080/api/mcp"


def test_admin_routes_live_at_api_root() -> None:
    from epicode import EpicodeAdmin

    session = FakeSession({"success": True, "total_users": 2, "active_engines": 1})
    admin = EpicodeAdmin("ak", base_url="https://epicode.cn/api/v1", session=session)  # type: ignore[arg-type]
    admin.list_users()
    assert session.calls[0][1] == "https://epicode.cn/api/admin/users"
    assert session.calls[0][2]["headers"]["X-Admin-Key"] == "ak"
