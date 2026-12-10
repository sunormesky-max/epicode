# Integration Examples

Epicode includes runnable examples under `examples/`.

## 🌟 Featured Example: AI Agent with Persistent Memory

**`examples/python/ai_agent_memory.py`** — Two sessions of an assistant with memory

This is our flagship example demonstrating what Epicode adds on top of a vector store:
- **Spatial placement** — memories are placed in a 4D space and cluster with related ones
- **Structured recall with SMRP tiers** — not flat vectors, but tiered, associative context
- **Knowledge graph** — automatic relationship extraction
- **Recoverable forgetting** — forget a memory and restore it
- **Cross-session continuity** — save session context, feed back on results

```bash
cd examples/python
pip install epicode-sdk
python ai_agent_memory.py
```

## Quick Start Examples

| Path | Runtime | What it shows |
| --- | --- | --- |
| `examples/curl/quickstart.sh` | curl | health, remember, search, recall |
| `examples/node/basic-memory.mjs` | Node.js 18+ | minimal memory workflow with built-in `fetch` |
| `examples/python/basic_memory.py` | Python 3 | minimal memory workflow with stdlib `urllib` |

## SDK Differentiation

The official SDKs wrap more than remember/search:

```python
from epicode import EpicodeClient

client = EpicodeClient("your-api-key")

# Tiered recall with SMRP (POST /v1/recall) — grouped primary/contextual/experiential/hub
result = client.recall_with_tiers("project context", depth=2)
for tier in result.tiers:
    for m in tier:
        print(m.tier_name, m.id, m.similarity, m.source)

# Name the memory space — the only identity an account keeps
client.set_identity("MyAssistant")

# 1-hop knowledge graph around a memory (POST /v1/knowledge)
kg = client.knowledge_graph(42)
print([(e.target, e.relation, e.strength) for e in kg.edges])

# Recoverable removal, then undo
client.forget(43)
client.restore_memory(43)
```

## Why Epicode vs. a plain vector store?

| Feature | Plain vector store | Epicode |
|---------|----------|---------|
| Storage | Flat vectors | Tetrahedrons in a 4D space (semantic + time) |
| Search | Similarity | SMRP tiered results + associative recall |
| Relationships | Manual | Automatic knowledge graph |
| Time | Timestamp filter | Time as geometry; `as_of` for "what was true then" |
| Maintenance | Manual cleanup | Background decay, governance and quarantine |

## Shared assumptions

All examples use the same public API shape:

- base URL defaults to `http://127.0.0.1:8080/api/v1` (local HTTP only; public deployments require a TLS proxy)
- authentication uses `X-API-Key`
- requests are standard JSON over HTTP

## Official SDKs

- `backend/sdk/python` — Python SDK with SMRP tier support
- `backend/sdk/typescript` — TypeScript SDK

Those SDKs are best when you want a reusable client library instead of a single script.
