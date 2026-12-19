//! How often each MCP tool has been called on this account. Tool names and
//! counts only — no ids, no arguments, no text — so the totals can be read
//! back by whoever owns the account (`space stats`) without carrying anything
//! about what was asked. Counted in memory while the engine is loaded; the
//! stored totals are the starting point of the next start.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::registry::TOOLS;

/// One counter per registered tool, in registry order.
pub struct CallCounts {
    counts: [AtomicU64; TOOLS.len()],
    dirty: AtomicBool,
}

impl CallCounts {
    pub fn new() -> Self {
        Self {
            counts: std::array::from_fn(|_| AtomicU64::new(0)),
            dirty: AtomicBool::new(false),
        }
    }

    /// Count one call of `tool`. A name that is not in the registry is not a
    /// tool call and is ignored.
    pub fn record(&self, tool: &str) {
        if let Some(i) = TOOLS.iter().position(|t| t.name == tool) {
            self.counts[i].fetch_add(1, Ordering::Relaxed);
            self.dirty.store(true, Ordering::Relaxed);
        }
    }

    /// The tools that were called at least once, with their totals.
    pub fn snapshot(&self) -> serde_json::Value {
        let mut out = serde_json::Map::new();
        for (tool, count) in TOOLS.iter().zip(self.counts.iter()) {
            let n = count.load(Ordering::Relaxed);
            if n > 0 {
                out.insert(tool.name.to_string(), serde_json::json!(n));
            }
        }
        serde_json::Value::Object(out)
    }

    pub fn total(&self) -> u64 {
        self.counts.iter().map(|c| c.load(Ordering::Relaxed)).sum()
    }

    /// Take stored totals as the starting point. Anything that is not a known
    /// tool with a whole number is skipped; a broken value leaves the counters
    /// as they were.
    pub fn load(&self, stored: &str) {
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(stored)
        else {
            return;
        };
        for (name, n) in map {
            let Some(i) = TOOLS.iter().position(|t| t.name == name) else {
                continue;
            };
            let Some(n) = n.as_u64() else {
                continue;
            };
            self.counts[i].store(n, Ordering::Relaxed);
        }
    }

    /// Whether counts changed since the last write.
    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::Relaxed)
    }

    /// Called after the totals reached the store.
    pub fn clear_dirty(&self) {
        self.dirty.store(false, Ordering::Relaxed);
    }
}

impl Default for CallCounts {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_calls_per_tool_and_ignores_unknown_names() {
        let c = CallCounts::new();
        assert!(!c.is_dirty());
        c.record("memory_search");
        c.record("memory_search");
        c.record("ctx_load");
        c.record("no_such_tool");
        assert_eq!(
            c.snapshot(),
            serde_json::json!({"memory_search": 2, "ctx_load": 1})
        );
        assert_eq!(c.total(), 3);
        assert!(c.is_dirty());
        c.clear_dirty();
        assert!(!c.is_dirty());
    }

    #[test]
    fn stored_totals_are_the_starting_point_and_junk_is_skipped() {
        let c = CallCounts::new();
        c.load(
            r#"{"memory_search": 7, "gone_tool": 3, "ctx_load": -1, "space_stats": "x", "concepts": 1.5}"#,
        );
        c.record("memory_search");
        assert_eq!(
            c.snapshot(),
            serde_json::json!({"memory_search": 8}),
            "only a known tool with a whole number is taken"
        );

        let d = CallCounts::new();
        d.record("space_stats");
        d.load("not json");
        d.load("[1,2]");
        assert_eq!(d.snapshot(), serde_json::json!({"space_stats": 1}));
    }
}
