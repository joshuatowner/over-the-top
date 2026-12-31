//! FU5 visualization painters: the Option A hued sunburst (FU3 — the
//! approved muted branch-hue exception via [`palette`]; every other
//! surface stays monochrome) and the squarified treemap inside the framed
//! viz body (the FU4 frame owns everything around it). Both painters share
//! one cell model ([`VizData`]): the current node's size-desc children
//! with positive size (boundary stubs excluded — `NO SIZE = NO AREA`; the
//! ledger chip carries their story) plus the subdivision branch (the
//! largest kid that owns sized children), which the treemap's depth-2
//! blocks draw.
//!
//! Interaction parity: every cell is a click target routed through
//! [`FileUsageState::drill_into_deep`], so the breadcrumb + ledger re-root
//! exactly like a ledger row click; hover highlights the cell and shows a
//! sharp monochrome tooltip readout. `#c40606` never fires in this feature
//! (the r2 palette note — no ≥90% / critical / firing state here).

pub mod palette;
pub mod sunburst;
pub mod treemap;
pub(crate) mod treemap_tree;

#[cfg(test)]
mod sunburst_other_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod treemap_tests;

use eframe::egui::{self, Align2, Pos2, Rect, Stroke, StrokeKind};

use ott_core::NodeFlags;

use crate::{
    theme,
    widgets::{file_usage::ledger, processes},
};

use super::{gb1, FileUsageState, VizMode};

/// One drawable block of either painter (the arena's node projection).
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    /// Arena index of the node.
    pub idx: u32,
    /// Component name (the ledger grammar).
    pub name: String,
    /// Inclusive subtree size in bytes.
    pub bytes: u64,
    /// Subtree file count.
    pub files: u64,
    /// Subtree directory count (this node included).
    pub dirs: u64,
    /// Unreadable entries inside the subtree (the `1 SKIPPED` chip source).
    pub skipped: u32,
    /// Luminance rank inside its group (0 = white, see [`super::rank_color`]).
    pub rank: usize,
}

/// The subdivision branch: the largest kid that owns sized children, plus
/// its own sized children (ring 2 / the depth-2 blocks).
#[derive(Debug, Clone, PartialEq)]
pub struct Subdivision {
    /// Arena index of the subdivided node.
    pub idx: u32,
    /// Its component name.
    pub name: String,
    /// Its sized children, size-descending (ranks within the branch).
    pub kids: Vec<Cell>,
}

/// The shared painter input over [`FileUsageState`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VizData {
    /// Sized children of the current node, size-descending.
    pub kids: Vec<Cell>,
    /// The subdivision branch, when one exists.
    pub sub: Option<Subdivision>,
    /// Upper-cased names of the mount-boundary stubs (footnote story).
    pub boundaries: Vec<String>,
}

/// The degenerate body note: no sized children (scanning before the first
/// `DirFinished`, an empty dir, or boundary-only coverage).
pub const NO_DATA: &str = "— NO SIZED ENTRIES —";

/// Builds the shared painter input: sized children + subdivision branch +
/// boundary names (all derived, never hardcoded).
pub fn data(state: &FileUsageState) -> VizData {
    let all: Vec<u32> = state.children();
    let sized: Vec<u32> = all
        .iter()
        .copied()
        .filter(|&i| size_of(state, i) > 0)
        .collect();
    let boundaries: Vec<String> = all
        .iter()
        .copied()
        .filter(|&i| {
            state
                .node(i)
                .is_some_and(|n| n.flags.contains(NodeFlags::MOUNT_BOUNDARY))
        })
        .map(|i| {
            state
                .node(i)
                .map(|n| n.name.to_uppercase())
                .unwrap_or_default()
        })
        .collect();
    let sub_idx = sized
        .iter()
        .copied()
        .find(|&i| !sized_kids(state, i).is_empty());
    let kids = sized
        .iter()
        .enumerate()
        .map(|(r, &i)| cell_of(state, i, r))
        .collect();
    let sub = sub_idx.map(|t| {
        let ks = sized_kids(state, t);
        Subdivision {
            idx: t,
            name: state.node(t).map(|n| n.name.clone()).unwrap_or_default(),
            kids: ks
                .iter()
                .enumerate()
                .map(|(r, &i)| cell_of(state, i, r))
                .collect(),
        }
    });
    VizData {
        kids,
        sub,
        boundaries,
    }
}

/// Node size (`0` for missing/stub nodes).
fn size_of(state: &FileUsageState, idx: u32) -> u64 {
    state.node(idx).map(|n| n.size_bytes).unwrap_or(0)
}

/// Sized children of `parent`, size-descending with a name tiebreak (the
/// ledger order restricted to positive sizes).
pub fn sized_kids(state: &FileUsageState, parent: u32) -> Vec<u32> {
    let mut kids: Vec<u32> = (0..state.arena().len() as u32)
        .filter(|&i| {
            state
                .node(i)
                .is_some_and(|n| n.parent == parent && i != parent && n.size_bytes > 0)
        })
        .collect();
    kids.sort_by(|&a, &b| {
        let (sa, sb) = (size_of(state, a), size_of(state, b));
        sb.cmp(&sa)
            .then_with(|| name_of(state, a).cmp(&name_of(state, b)))
    });
    kids
}

/// Node name (`""` when missing).
fn name_of(state: &FileUsageState, idx: u32) -> String {
    state.node(idx).map(|n| n.name.clone()).unwrap_or_default()
}

/// One arena node projected onto a [`Cell`] at `rank`.
fn cell_of(state: &FileUsageState, idx: u32, rank: usize) -> Cell {
    let n = state.node(idx);
    Cell {
        idx,
        name: n.map(|n| n.name.clone()).unwrap_or_default(),
        bytes: n.map(|n| n.size_bytes).unwrap_or(0),
        files: n.map(|n| n.file_count).unwrap_or(0),
        dirs: n.map(|n| n.dir_count).unwrap_or(0),
        skipped: n.map(|n| n.skipped).unwrap_or(0),
        rank,
    }
}

/// The tooltip readout for one cell: upper-cased name over the GB + count
/// meta (the ledger's [`ledger::row_meta`] grammar).
pub fn tooltip_lines(state: &FileUsageState, idx: u32) -> Vec<String> {
    match state.node(idx) {
        Some(n) => vec![
            n.name.to_uppercase(),
            format!("{} GB · {}", gb1(n.size_bytes), ledger::row_meta(n)),
        ],
        None => vec!["—".to_owned()],
    }
}

/// Sharp monochrome tooltip: a 1px-framed [`theme::BG`] box anchored at the
/// pointer, clamped into `bounds`; the first line is the bright name, the
/// rest dim meta (rectilinear, never a rounded native window).
pub fn paint_tooltip(ui: &mut egui::Ui, bounds: Rect, pos: Pos2, lines: &[String]) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let name_font = theme::exo(theme::TAG_SIZE);
    let meta_font = theme::exo(theme::MICRO_SIZE);
    let mut w: f32 = 0.0;
    for (i, line) in lines.iter().enumerate() {
        let font = if i == 0 {
            name_font.clone()
        } else {
            meta_font.clone()
        };
        w = w.max(processes::measure(ctx, font, line));
    }
    let bw = w + 16.0;
    let bh = lines.len() as f32 * 13.0 + 10.0;
    let mut min = pos + egui::vec2(14.0, 14.0);
    min.x = min.x.min(bounds.max.x - bw - 2.0).max(bounds.min.x + 2.0);
    min.y = min.y.min(bounds.max.y - bh - 2.0).max(bounds.min.y + 2.0);
    let box_rect = Rect::from_min_size(min, egui::vec2(bw, bh));
    painter.rect_filled(box_rect, theme::RADIUS_SHARP, theme::BG);
    painter.rect_stroke(
        box_rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, theme::INK_DIM),
        StrokeKind::Middle,
    );
    let mut y = box_rect.min.y + 5.0;
    for (i, line) in lines.iter().enumerate() {
        let (font, ink) = if i == 0 {
            (name_font.clone(), theme::PRIMARY)
        } else {
            (meta_font.clone(), theme::INK_SUB)
        };
        super::label_node(ctx, line);
        painter.text(
            Pos2::new(box_rect.min.x + 8.0, y + 6.0),
            Align2::LEFT_CENTER,
            line,
            font,
            ink,
        );
        y += 13.0;
    }
}

/// The centered dim degenerate note (no sized entries).
pub fn paint_no_data(ui: &mut egui::Ui, rect: Rect) {
    let ctx = ui.ctx();
    super::label_node(ctx, NO_DATA);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        NO_DATA,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
}

/// The FU1 config depths the two viz painters read (FU4: the app layer
/// builds this from `Config`'s effective accessors, so a hand-built config
/// stays inside its clamp band).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VizDepths {
    /// Sunburst ring depth.
    pub sunburst: usize,
    /// Treemap nesting depth.
    pub treemap: usize,
}

/// Renders the viz body for the current mode. The narrow-viewport drop
/// guard leaves the framed body empty rather than drawing a crushed
/// graphic. `depths` carries the FU1 config depths: the sunburst ring
/// layout reads `depths.sunburst`, the FU4 nested treemap reads
/// `depths.treemap`.
pub fn paint(ui: &mut egui::Ui, rect: Rect, state: &mut FileUsageState, depths: VizDepths) {
    if rect.width() < 80.0 || rect.height() < 80.0 {
        return;
    }
    match state.mode() {
        VizMode::Sunburst => sunburst::paint(ui, rect, state, depths.sunburst),
        VizMode::Treemap => treemap::paint(ui, rect, state, depths.treemap),
    }
}
