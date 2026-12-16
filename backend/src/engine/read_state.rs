//! Two pieces of read state reach into later answers. A search adds to the
//! per-session access count of its best hit, and that count is worth up to
//! 0.1 in the score of every later search — so which memories seed a recall
//! depends on what was asked earlier in the session. A graph walk
//! strengthens the links it went through, and the recall expansion scores a
//! neighbour by the strength of the link it came over. Both laws stay as
//! they are; each is one environment variable away from its control, so a
//! deployment can measure what the state is worth before a law is changed.
//! Unset, nothing changes. Each variable is read once per process.

use std::ffi::OsStr;
use std::sync::OnceLock;

/// Whether the session access counts count in the score of the recall seeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedAccess {
    /// The shipped scoring: a memory this session kept returning scores higher.
    Counted,
    /// Scored as if nothing had been read yet in this session.
    Ignored,
}

/// Whether a graph walk strengthens the links it went through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reinforce {
    /// The shipped law: a walked link gains a quarter of what it lacks.
    On,
    /// The walk leaves the link strengths as they were.
    Off,
}

/// Session access counts in the recall seeds (`EPICODE_RECALL_SEED_ACCESS`).
pub fn recall_seed_access() -> SeedAccess {
    static CACHE: OnceLock<SeedAccess> = OnceLock::new();
    *CACHE.get_or_init(|| {
        parse_seed_access(std::env::var_os("EPICODE_RECALL_SEED_ACCESS").as_deref())
    })
}

/// Reinforcement of walked links (`EPICODE_GRAPH_REINFORCE`).
pub fn graph_reinforce() -> Reinforce {
    static CACHE: OnceLock<Reinforce> = OnceLock::new();
    *CACHE.get_or_init(|| parse_reinforce(std::env::var_os("EPICODE_GRAPH_REINFORCE").as_deref()))
}

fn parse_seed_access(raw: Option<&OsStr>) -> SeedAccess {
    match raw {
        Some(v) if v.to_str().is_some_and(|v| v.eq_ignore_ascii_case("ignore")) => {
            SeedAccess::Ignored
        }
        _ => SeedAccess::Counted,
    }
}

fn parse_reinforce(raw: Option<&OsStr>) -> Reinforce {
    match raw {
        Some(v) if v.to_str().is_some_and(|v| v.eq_ignore_ascii_case("off")) => Reinforce::Off,
        _ => Reinforce::On,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_reads_only_its_own_value() {
        assert_eq!(parse_seed_access(None), SeedAccess::Counted);
        assert_eq!(
            parse_seed_access(Some(OsStr::new("ignore"))),
            SeedAccess::Ignored
        );
        assert_eq!(
            parse_seed_access(Some(OsStr::new("Ignore"))),
            SeedAccess::Ignored
        );
        assert_eq!(
            parse_seed_access(Some(OsStr::new("counted"))),
            SeedAccess::Counted
        );
        assert_eq!(parse_reinforce(None), Reinforce::On);
        assert_eq!(parse_reinforce(Some(OsStr::new("off"))), Reinforce::Off);
        assert_eq!(parse_reinforce(Some(OsStr::new("Off"))), Reinforce::Off);
        assert_eq!(parse_reinforce(Some(OsStr::new("on"))), Reinforce::On);
    }
}
