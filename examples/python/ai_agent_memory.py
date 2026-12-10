#!/usr/bin/env python3
"""
================================================================================
                    AI Agent with Persistent Memory
                         Epicode End-to-End Example
================================================================================

Flat vector databases store memories as isolated points. Epicode stores them
in a tetrahedral space with a time axis: related memories share vertices and
cluster together, a knowledge graph records how they relate, and a background
maintenance loop keeps the space healthy.

This example follows "Aurora", an AI assistant, through two sessions:
  1. Session 1 — remember preferences and facts
  2. Search with two modes and compare what each one returns
  3. Recall with SMRP tiers — the associative context around a query
  4. Knowledge graph — the relations Epicode extracted on its own
  5. Forget and restore a memory — recoverable removal
  6. Session 2 — save context, send feedback, read the space's name

Run this example:
    export EPICODE_API_KEY="your-api-key"
    export EPICODE_BASE_URL="http://127.0.0.1:8080/api/v1"  # local HTTP; use HTTPS for a public endpoint
    python ai_agent_memory.py

================================================================================
"""

import os
import sys

from epicode import EpicodeClient

API_KEY = os.environ.get("EPICODE_API_KEY")
BASE_URL = os.environ.get("EPICODE_BASE_URL", "http://127.0.0.1:8080/api/v1")

if not API_KEY:
    print("❌ Set EPICODE_API_KEY before running this example.")
    sys.exit(1)


def banner(title: str, emoji: str = "✨") -> None:
    """Print a section banner."""
    print(f"\n{'=' * 70}")
    print(f"  {emoji}  {title}")
    print(f"{'=' * 70}")


def show(items, limit: int = 3) -> None:
    for item in items[:limit]:
        print(f"     • [{item.id}] {item.content[:70]}  (labels={item.labels})")


client = EpicodeClient(API_KEY, base_url=BASE_URL)

banner("AI Agent with Persistent Memory — Epicode Demo", "🧠")

# ---------------------------------------------------------------------------
# Step 1: Session 1 — write memories
# ---------------------------------------------------------------------------
banner("Step 1: Remember — writing memories", "📝")
memories = [
    ("The user prefers Ethiopian Yirgacheffe, brewed with a V60", ["preference", "coffee"]),
    ("The user discovered pour-over coffee during a trip to Portland", ["experience", "coffee"]),
    ("Maya, the user's friend, introduced them to pour-over methods", ["people", "coffee"]),
    ("The standup moved to 10:30 — decision from the March planning week", ["team", "decision"]),
]
created = []
for content, labels in memories:
    result = client.remember(content, labels=labels)
    print(f"  ✅ [{result.id}] {content[:60]}")
    created.append(result.id)

# ---------------------------------------------------------------------------
# Step 2: Search with two modes
# ---------------------------------------------------------------------------
banner("Step 2: Search — two modes, two answers", "🔎")
query = "how does the user brew coffee"
for mode in ("semantic", "exact"):
    hits = client.search(query, limit=3, mode=mode).results
    print(f"\n  mode={mode}  ({len(hits)} hits)")
    for hit in hits:
        print(f"     • [{hit.id}] sim={hit.similarity:.2f} tier={hit.tier} source={hit.source}  {hit.content[:50]}")
print(
    "\n  semantic finds the brewing method even though the words differ;\n"
    "  exact (BM25) only matches memories that literally contain the query words."
)

# ---------------------------------------------------------------------------
# Step 3: Recall with SMRP tiers
# ---------------------------------------------------------------------------
banner("Step 3: Recall — associative context in SMRP tiers", "🧩")
recall = client.recall_with_tiers(query)
print(f"  grouped into {len(recall.tiers)} tiers (primary, contextual, experiential, hub):")
for group in recall.tiers:
    if group:
        print(f"\n  {group[0].tier_name}:")
        show(group)

# ---------------------------------------------------------------------------
# Step 4: Knowledge graph
# ---------------------------------------------------------------------------
banner("Step 4: Knowledge graph — relations extracted automatically", "🕸️")
for memory_id in created[:2]:
    relations = client.knowledge(memory_id).relations
    print(f"\n  memory {memory_id} → {len(relations)} relation(s)")
    for rel in relations[:3]:
        print(f"     • → {rel.get('target')}  ({rel.get('type')}, strength {rel.get('strength')})")

# ---------------------------------------------------------------------------
# Step 5: Forget and restore
# ---------------------------------------------------------------------------
banner("Step 5: Forget and restore — recoverable removal", "♻️")
target = created[3]
client.forget(target)
print(f"  🌫️  forgot memory {target} (marked superseded; nothing is deleted)")
client.restore_memory(target)
print(f"  ♻️  restored memory {target}")

# ---------------------------------------------------------------------------
# Step 6: Session 2 — context, feedback and the space's name
# ---------------------------------------------------------------------------
banner("Step 6: Session 2 — context, feedback and a name", "🔮")
saved = client.context_save("Aurora demo: remember → search → recall → knowledge → forget", "session-summary")
print(f"  💾 saved the session context as memory {saved.get('id')}")
if recall.tiers and recall.tiers[0]:
    client.feedback([int(m.id) for m in recall.tiers[0]], "highly_relevant", "task_completed", query=query)
    print("  📈 sent feedback on the recall results (raises their importance)")
name = client.identity().name or "not named yet"
print(f"  🪞 the space is called '{name}' — set or change it with client.set_identity('...')")

stats = client.stats()
print(f"\n  space: {stats.memories_used}/{stats.max_memories} memories")
client.close()

banner("Done", "✅")
print(
    "\n  ✅ Wrote memories and let Epicode place them in the space\n"
    "  ✅ Compared two search modes\n"
    "  ✅ Recalled associative context grouped by SMRP tier\n"
    "  ✅ Read the relations of the knowledge graph\n"
    "  ✅ Forgot and restored a memory\n"
    "  ✅ Saved session context, sent feedback, read the space's name"
)
