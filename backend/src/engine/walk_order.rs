//! The order a walk visits things in is part of the answer: a neighbour takes
//! the score of the first path that reaches it, and an expansion budget with
//! a cap goes to whoever is walked first. The shipped orders are the ones the
//! answers were measured with — walking the strongest link first re-ranked
//! 137 of 149 real hybrid queries (the 3.2.0 replay gate). The alternatives
//! stay one environment variable away so a deployment can switch to one and
//! measure; none of them changes the default. Each variable is read once per
//! process: a walk must not change its order halfway through.

use std::ffi::OsStr;
use std::sync::OnceLock;

/// Which link of a node is walked first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkOrder {
    /// The order the relation table keeps: the same on every start.
    Stored,
    /// Highest strength first, ties by node id.
    StrongestFirst,
}

/// Which seed spends the recall expansion budget first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedOrder {
    /// Last one pushed, first one popped: the lowest-ranked seed.
    Stack,
    /// The best-inherited one, ties by node id.
    BestFirst,
}

/// Order of the links the recall expansion walks (`EPICODE_RECALL_LINK_ORDER`).
pub fn recall_links() -> LinkOrder {
    static CACHE: OnceLock<LinkOrder> = OnceLock::new();
    *CACHE
        .get_or_init(|| parse_link_order(std::env::var_os("EPICODE_RECALL_LINK_ORDER").as_deref()))
}

/// Order of the links the multi-hop walk behind hybrid search walks
/// (`EPICODE_GRAPH_LINK_ORDER`).
pub fn graph_links() -> LinkOrder {
    static CACHE: OnceLock<LinkOrder> = OnceLock::new();
    *CACHE.get_or_init(|| parse_link_order(std::env::var_os("EPICODE_GRAPH_LINK_ORDER").as_deref()))
}

/// Order the recall expansion picks its seeds in (`EPICODE_RECALL_SEED_ORDER`).
pub fn recall_seeds() -> SeedOrder {
    static CACHE: OnceLock<SeedOrder> = OnceLock::new();
    *CACHE
        .get_or_init(|| parse_seed_order(std::env::var_os("EPICODE_RECALL_SEED_ORDER").as_deref()))
}

fn parse_link_order(raw: Option<&OsStr>) -> LinkOrder {
    match raw {
        Some(v)
            if v.to_str()
                .is_some_and(|v| v.eq_ignore_ascii_case("strongest")) =>
        {
            LinkOrder::StrongestFirst
        }
        _ => LinkOrder::Stored,
    }
}

fn parse_seed_order(raw: Option<&OsStr>) -> SeedOrder {
    match raw {
        Some(v) if v.to_str().is_some_and(|v| v.eq_ignore_ascii_case("rank")) => {
            SeedOrder::BestFirst
        }
        _ => SeedOrder::Stack,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_reads_only_its_own_value() {
        assert_eq!(parse_link_order(None), LinkOrder::Stored);
        assert_eq!(
            parse_link_order(Some(OsStr::new("strongest"))),
            LinkOrder::StrongestFirst
        );
        assert_eq!(
            parse_link_order(Some(OsStr::new("Strongest"))),
            LinkOrder::StrongestFirst
        );
        assert_eq!(
            parse_link_order(Some(OsStr::new("strong"))),
            LinkOrder::Stored
        );
        assert_eq!(parse_seed_order(None), SeedOrder::Stack);
        assert_eq!(
            parse_seed_order(Some(OsStr::new("rank"))),
            SeedOrder::BestFirst
        );
        assert_eq!(
            parse_seed_order(Some(OsStr::new("stack"))),
            SeedOrder::Stack
        );
    }
}
