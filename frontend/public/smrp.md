# SMRP — Structured Memory Response Protocol 1.0

> Static summary of the canonical specification at https://epicode.cn/api/v1/smrp. SMRP defines memory-response semantics and is independent of transport.

## Envelope

REST endpoints return the SMRP object directly. MCP `tools/call` places its JSON serialization in `result.content[0].text`; parse that text to obtain the SMRP object.

```json
{
  "protocol": {
    "schema_version": "1.0",
    "tool": "memory_search",
    "ok": true,
    "error": null
  },
  "data": {},
  "status": {
    "identity": { "name": "Alice", "system": "Epicode" },
    "space": { "memories": 521 }
  }
}
```

`protocol` identifies the producing tool and success/error state. Successful responses carry a tool-specific `data` object; error responses set `protocol.ok` to false and may set `data` to null. The current Epicode implementation includes `status.identity` (`name` once the account is named, plus `system`) and `status.space.memories`.

## Memory items

Memory items use numeric IDs and carry a retrieval role (`tier`) and provenance (`source`). `topology` and `metrics` are optional when the implementation has those values.

```json
{
  "id": 714,
  "content": "…",
  "labels": ["documentation", "architecture"],
  "timestamp": 1781840244,
  "tier": "primary",
  "source": ["vector"],
  "similarity": 0.87,
  "metrics": {
    "importance": 1.9,
    "mass": 1.05,
    "memory_type": "security",
    "valid": true
  }
}
```

### Tiers in the current Epicode implementation

- `experiential`: an experience-class label (such as `ops`, `feedback`, `decision`, `incident`, or `review`) takes precedence over similarity.
- `primary`: direct search similarity is at least `0.3`; in recall, direct relevance is greater than zero without an association hit.
- `contextual`: below the direct-search threshold, or association-only recall.
- `hub`: recall results with both direct and association relevance greater than zero. Search responses currently include an empty `hub` bucket.

For exact search, `source` includes `bm25`; hybrid search uses `hybrid`; semantic search uses `vector`; the account-default 4D ranking reports `space4`. Recall reports `vector`, `kg`, or both according to its direct/association relevance signals. Search results may also include `matched_by` and mode-specific `score_notes.base`.

## Tool data

- `POST /api/v1/search` and MCP `memory_search` return `tiers`, a flat `results` list, counts, and score notes.
- `POST /api/v1/recall` and MCP `memory_recall` return `tiers`, original `sections`, relevance counts, and `clusters_touched`.
- `POST /api/v1/remember` and MCP `memory_create` return creation status, intake/classification, deduplication, and placement details.

See the canonical specification for normative fields and conformance levels.
