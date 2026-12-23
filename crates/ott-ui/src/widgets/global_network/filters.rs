//! GN3 filter composition (split out of [`super`] for the line budget):
//! the composed ledger filters — process / proto / state / country facets
//! that AND together and drive the dim-not-hide semantics (E15 §1.2).

use ott_core::Proto;

use crate::widgets::global_network::{state_token, LedgerRow};

/// The composed ledger filters (E15 §1.2: country/state as first-class
/// filter tokens). `None` = ALL for each facet; facets compose with AND.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetFilters {
    /// Process-group name filter (the pill row).
    pub process: Option<String>,
    /// Transport protocol filter.
    pub proto: Option<Proto>,
    /// State display-token filter (`EST`/`LISTEN`/`UDP`/`T-WAIT`).
    pub state: Option<String>,
    /// Country-label filter (`US`/`LOCAL`/`—`).
    pub cc: Option<String>,
}

impl NetFilters {
    /// Whether any facet is set (drives the dim-not-hide semantics + the
    /// `N of M rows` meta).
    pub fn is_active(&self) -> bool {
        self.process.is_some() || self.proto.is_some() || self.state.is_some() || self.cc.is_some()
    }

    /// Whether `row` passes every active facet.
    pub fn matches(&self, row: &LedgerRow) -> bool {
        self.process
            .as_ref()
            .is_none_or(|p| row.proc_group() == p.as_str())
            && self.proto.is_none_or(|p| row.row.proto == p)
            && self
                .state
                .as_ref()
                .is_none_or(|t| state_token(row.row.state) == t.as_str())
            && self.cc.as_ref().is_none_or(|c| row.cc == *c)
    }

    /// The caption tail for the ledger header (`filter: discord · udp`).
    pub fn describe(&self) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(p) = &self.process {
            parts.push(p.clone());
        }
        if let Some(p) = self.proto {
            parts.push(match p {
                Proto::Tcp => "tcp".to_owned(),
                Proto::Udp => "udp".to_owned(),
            });
        }
        if let Some(t) = &self.state {
            parts.push(t.to_lowercase());
        }
        if let Some(c) = &self.cc {
            parts.push(c.to_lowercase());
        }
        if parts.is_empty() {
            None
        } else {
            Some(format!("filter: {}", parts.join(" · ")))
        }
    }
}
