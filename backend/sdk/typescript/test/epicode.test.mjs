import assert from "node:assert/strict";
import { test } from "node:test";

import { EpicodeClient, EpicodeError } from "../dist/epicode.js";

const envelope = (data, ok = true, tool = "memory_search") => ({
  protocol: {
    schema_version: "1.0",
    tool,
    ok,
    error: ok ? null : { code: 400, message: "query rejected" },
  },
  data: ok ? data : null,
  status: { identity: { name: "Ada" }, space: { memories: 1 } },
});

async function withFetch(mockFetch, run) {
  const previousFetch = globalThis.fetch;
  globalThis.fetch = mockFetch;
  try {
    await run();
  } finally {
    globalThis.fetch = previousFetch;
  }
}

test("search unwraps SMRP and preserves retrieval context", async () => {
  const body = envelope({
    query: "deployment",
    results: [
      {
        id: 7,
        content: "Deployed v2",
        labels: ["ops"],
        similarity: 0.82,
        tier: "experiential",
        source: ["vector", "bm25"],
      },
    ],
    tiers: { experiential: [] },
    total_found: 1,
    offset: 5,
    limit: 10,
  });

  await withFetch(async (url, init) => {
    assert.equal(url, "https://example.test/api/v1/search");
    assert.equal(init.headers["X-API-Key"], "key");
    assert.deepEqual(JSON.parse(init.body), {
      query: "deployment",
      limit: 10,
      offset: 5,
      mode: "space4",
    });
    return new Response(JSON.stringify(body), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    });
  }, async () => {
    const client = new EpicodeClient("key", "https://example.test/api/v1");
    const result = await client.search("deployment", {
      limit: 10,
      offset: 5,
      mode: "space4",
    });
    assert.equal(result.success, true);
    assert.equal(result.total, 1);
    assert.equal(result.results[0].id, "7");
    assert.equal(result.results[0].tier, "experiential");
    assert.deepEqual(result.results[0].source, ["vector", "bm25"]);
    assert.equal(result.smrp.data.query, "deployment");
  });
});

test("remember and recall unwrap current SMRP payloads", async () => {
  const responses = [
    envelope({ id: 12, status: "created", labels: ["ops"] }, true, "memory_create"),
    envelope({
      query: "deployment",
      depth: 2,
      seed_count: 1,
      associated_count: 1,
      total_fragments: 2,
      tiers: { primary: [], contextual: [] },
    }, true, "memory_recall"),
  ];
  const requestBodies = [];

  await withFetch(async (_url, init) => {
    requestBodies.push(JSON.parse(init.body));
    return new Response(JSON.stringify(responses.shift()), { status: 200 });
  }, async () => {
    const client = new EpicodeClient("key", "https://example.test/api/v1");
    const remembered = await client.remember("Deployed v2", ["ops"]);
    const recall = await client.recall("deployment", 2);
    assert.equal(remembered.id, "12");
    assert.equal(remembered.smrp.protocol.tool, "memory_create");
    assert.equal(recall.seed_count, 1);
    assert.equal(recall.associated_count, 1);
  });

  assert.deepEqual(requestBodies, [
    { content: "Deployed v2", labels: ["ops"] },
    { query: "deployment", depth: 2 },
  ]);
});

test("SMRP tool errors throw instead of becoming false success", async () => {
  const body = envelope({}, false);
  await withFetch(async () => new Response(JSON.stringify(body), { status: 200 }), async () => {
    const client = new EpicodeClient("key", "https://example.test/api/v1");
    await assert.rejects(client.search("invalid"), (error) => {
      assert.ok(error instanceof EpicodeError);
      assert.equal(error.status, 200);
      assert.equal(error.message, "Epicode API error 200: query rejected");
      return true;
    });
  });
});

// --- Methods whose payloads mirror the real backend handlers. Shapes mirror the
// real handlers; backend/tests/sdk_contract.rs checks every SDK route and MCP tool exists.
function recorder(responseFor) {
  const calls = [];
  const fetch = async (url, init) => {
    const body = init.body ? JSON.parse(init.body) : undefined;
    calls.push({ url, method: init.method, body, headers: init.headers });
    return new Response(JSON.stringify(responseFor(url, init)), {
      status: 200,
      headers: { "Content-Type": "application/json" },
    });
  };
  return { calls, fetch };
}

test("identity reads and sets the account name", async () => {
  const r = recorder((_url, init) =>
    init.method === "PUT"
      ? envelope({ identity: { name: "Ada" } }, true, "identity_update")
      : envelope({ confirmed: false, identity: null }, true, "identity")
  );
  await withFetch(r.fetch, async () => {
    const c = new EpicodeClient("key", "https://x.test/api/v1");
    const before = await c.identity();
    assert.equal(r.calls[0].url, "https://x.test/api/v1/identity");
    assert.equal(r.calls[0].method, "GET");
    assert.equal(before.confirmed, false);
    assert.equal(before.name, null);
    const after = await c.setIdentity("Ada");
    assert.equal(r.calls[1].method, "PUT");
    assert.deepEqual(r.calls[1].body, { name: "Ada" });
    assert.equal(after.confirmed, true);
    assert.equal(after.name, "Ada");
  });
});

test("recallWithTiers uses /recall and real SMRP tiers", async () => {
  const item = { id: 3, content: "c", labels: ["rust"], source: ["vector"], similarity: 0.9 };
  const r = recorder(() =>
    envelope(
      { query: "q", tiers: { primary: [item], contextual: [], experiential: [], hub: [{ ...item, id: 4 }] } },
      true,
      "memory_recall"
    )
  );
  await withFetch(r.fetch, async () => {
    const res = await new EpicodeClient("key", "https://x.test/api/v1").recallWithTiers("q");
    assert.equal(r.calls[0].url, "https://x.test/api/v1/recall");
    assert.deepEqual(r.calls[0].body, { query: "q", depth: 2 });
    assert.deepEqual(res.tiers.map((t) => t.length), [1, 0, 0, 1]);
    assert.equal(res.tiers[0][0].id, "3");
    assert.equal(res.tiers[3][0].tier, 4);
    assert.equal(res.tiers[3][0].tier_name, "hub");
    assert.equal(res.total_results, 2);
  });
});

test("forget, delete and graphExport hit the real routes", async () => {
  const r = recorder((url, init) => {
    if (url.endsWith("/forget")) return envelope({ id: 9, forgotten: true, valid_to: 1 }, true, "forget_memory");
    if (init.method === "DELETE") {
      return envelope({ status: "deleted", id: 9, mode: "purge", relations_removed: 2 }, true, "memory_delete");
    }
    return envelope({ nodes: [], edges: [], truncated: false }, true, "graph_export");
  });
  await withFetch(r.fetch, async () => {
    const c = new EpicodeClient("key", "https://x.test/api/v1");
    assert.deepEqual(await c.forget(9), { id: 9, forgotten: true, valid_to: 1 });
    assert.equal((await c.delete("9")).relations_removed, 2);
    assert.equal((await c.graphExport(0)).truncated, false);
    assert.deepEqual(
      r.calls.map((k) => `${k.method} ${k.url}`),
      [
        "POST https://x.test/api/v1/memories/9/forget",
        "DELETE https://x.test/api/v1/memories/9",
        "GET https://x.test/api/v1/graph/export?limit=0",
      ]
    );
  });
});

test("knowledge sends numeric id; knowledgeGraph builds edges from relations", async () => {
  const r = recorder(() =>
    envelope({ id: 7, relations: [{ target: 9, type: "Semantic", strength: 0.8 }], count: 1 }, true, "knowledge_relations")
  );
  await withFetch(r.fetch, async () => {
    const c = new EpicodeClient("key", "https://x.test/api/v1");
    const k = await c.knowledge("7");
    assert.deepEqual(r.calls[0].body, { id: 7 });
    assert.equal(k.count, 1);
    const g = await c.knowledgeGraph(7);
    assert.equal(r.calls[1].url, "https://x.test/api/v1/knowledge");
    assert.deepEqual(g.nodes.map((n) => n.id), ["7", "9"]);
    assert.deepEqual(g.edges[0], { source: "7", target: "9", relation: "Semantic", strength: 0.8 });
  });
});

test("timeline/getNode/createNode unwrap SMRP; timestamp is numeric", async () => {
  const r = recorder((url) =>
    url.endsWith("/timeline")
      ? envelope({ events: [{ id: 1 }], total: 1 }, true, "timeline")
      : url.endsWith("/nodes")
        ? envelope({ id: 6 }, true, "node_create")
        : envelope({ id: 5, content: "x", labels: ["a"] }, true, "memory_get")
  );
  await withFetch(r.fetch, async () => {
    const c = new EpicodeClient("key", "https://x.test/api/v1");
    assert.equal((await c.timeline()).total, 1);
    const n = await c.getNode(5);
    assert.equal(n.id, "5");
    assert.deepEqual(n.labels, ["a"]);
    const created = await c.createNode("x", undefined, "1792030000");
    assert.equal(r.calls[2].body.timestamp, 1792030000);
    assert.equal(created.id, "6");
  });
});

test("tools without a REST route go through MCP under their live tool names", async () => {
  const envelopes = {
    memory_restore: envelope({ id: 9, restored: true }, true, "memory_restore"),
    ctx_save: envelope({ id: 11, content: "[decision] | chose sqlite" }, true, "ctx_save"),
    feedback_submit: envelope({ adjusted: 2 }, true, "feedback_submit"),
  };
  const r = recorder((_url, init) => {
    const { name } = JSON.parse(init.body).params;
    return { jsonrpc: "2.0", id: 1, result: { structuredContent: envelopes[name], content: [] } };
  });
  await withFetch(r.fetch, async () => {
    const c = new EpicodeClient("key", "https://epicode.cn/api/v1");
    assert.equal((await c.restoreMemory(9)).restored, true);
    await c.contextSave("chose sqlite", "decision", { project: "epicode" });
    await c.feedback([3, 4], "highly_relevant", "task_completed", { query: "embedded db" });
    assert.deepEqual(r.calls.map((k) => k.url), [
      "https://epicode.cn/api/mcp",
      "https://epicode.cn/api/mcp",
      "https://epicode.cn/api/mcp",
    ]);
    assert.equal(r.calls[0].headers["X-API-Key"], "key");
    assert.deepEqual(
      r.calls.map((k) => k.body),
      [
        { jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: "memory_restore", arguments: { id: 9 } } },
        {
          jsonrpc: "2.0",
          id: 1,
          method: "tools/call",
          params: {
            name: "ctx_save",
            arguments: { summary: "chose sqlite", category: "decision", project: "epicode" },
          },
        },
        {
          jsonrpc: "2.0",
          id: 1,
          method: "tools/call",
          params: {
            name: "feedback_submit",
            arguments: {
              memory_ids: [3, 4],
              relevance: "highly_relevant",
              outcome: "task_completed",
              query: "embedded db",
            },
          },
        },
      ]
    );
  });
});

test("MCP JSON-RPC error throws", async () => {
  const r = recorder(() => ({ jsonrpc: "2.0", id: 1, error: { code: -32602, message: "bad" } }));
  await withFetch(r.fetch, async () => {
    await assert.rejects(new EpicodeClient("key").restoreMemory(9), EpicodeError);
    assert.equal(r.calls[0].url, "http://localhost:8080/api/mcp");
  });
});

test("admin routes live at the API root", async () => {
  const r = recorder(() => ({ success: true, total_users: 2, active_engines: 1 }));
  const { EpicodeAdmin } = await import("../dist/epicode.js");
  await withFetch(r.fetch, async () => {
    await new EpicodeAdmin("ak", "https://epicode.cn/api/v1").users();
    assert.equal(r.calls[0].url, "https://epicode.cn/api/admin/users");
    assert.equal(r.calls[0].headers["X-Admin-Key"], "ak");
  });
});
