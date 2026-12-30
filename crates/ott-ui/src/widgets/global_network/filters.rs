//! GN3 filter composition (split out of [`super`] for the line budget):
//! the ledger filter — the process facet that drives the dim-not-hide
//! semantics (E15 §1.2). NC7 declutter retired the proto / state / country
//! facets with their filter band — the toolbar pills are the surface's
//! only filter now.

use crate::widgets::global_network::LedgerRow;

/// The ledger filter (E15 §1.2): the process-group facet; `None` = ALL.
/// (NC7: the proto / state / country facets are retired — the pills are
/// the only filter the surface offers.)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetFilters {
    /// Process-group name filter (the pill row).
    pub process: Option<String>,
}

impl NetFilters {
    /// Whether the filter is set (drives the dim-not-hide semantics + the
    /// `N of M rows` meta).
    pub fn is_active(&self) -> bool {
        self.process.is_some()
    }

    /// Whether `row` passes the filter.
    pub fn matches(&self, row: &LedgerRow) -> bool {
        self.process
            .as_ref()
            .is_none_or(|p| row.proc_group() == p.as_str())
    }

    /// The caption tail for the ledger header (`filter: discord`).
    pub fn describe(&self) -> Option<String> {
        self.process.as_ref().map(|p| format!("filter: {p}"))
    }
}
