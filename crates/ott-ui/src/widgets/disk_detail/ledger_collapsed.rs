//! DF3 collapsed-`SMART UNAVAILABLE` story — the `Unavailable`
//! snapshot branch of the ledger column ([`super::ledger`]).
//!
//! The DF2 §3.2 redesign: the r2's 99px hollow-LED box + install hint
//! (misleading whenever `udisksd` runs — the real gap is usually this
//! build's missing client) is gone. The column now leads with what
//! *is* live and demotes SMART to one calm honest line:
//!
//! 1. one compact status row — `SMART UNAVAILABLE · <word> · <why>` —
//!    under the section header rule (dim `INK_SUB`; red discipline
//!    holds: no `#c40606` here, the hero chip carries the only red
//!    SMART story);
//! 2. the `LIVE SYSFS INVENTORY` ledger (the r2 sdb story's
//!    live half — sysfs stays readable while SMART is down);
//! 3. a live I/O summary row — the 60 s ring's newest rates — when the
//!    ring carries samples (per-field degrade: an empty ring simply
//!    drops the row, never a blank).
//!
//! Split out of `ledger.rs` for the line budget; the resolvers and the
//! other two stories stay there.

use eframe::egui::{Align2, Pos2, Rect, Stroke};
use ott_core::{DiskIoSample, SmartHealth};

use crate::{format, theme};

use super::ledger::{paint_kv_row, reason_hint, sysfs_inventory_rows, HEADER_RULE_Y};
use super::{label_node, reason_word, DiskDetailView};

/// Compact status row baseline below the section header rule.
const STATUS_DY: f32 = 24.0;
/// Live-sysfs-inventory lead: title baseline below the section header
/// rule (the promoted lead of the DF3 column), then the rule drop +
/// fixed-pitch row rhythm (the r2 inventory grammar, DD6).
const INV_TITLE_DY: f32 = 64.0;
const INV_RULE_DY: f32 = 8.0;
const INV_ROW_LEAD: f32 = 24.0;
/// QW8b/N8: natural inventory row pitch (the r2 rhythm) — the floor of the
/// stretch.
pub(super) const INV_PITCH: f32 = 32.0;
const INV_RULE_DY2: f32 = 12.0;
/// Live I/O summary row lead below the last inventory rule.
const IO_ROW_DY: f32 = 28.0;
/// QW8b/N8: ceiling of the inventory pitch stretch — twice the natural
/// rhythm (the M4 ladder's slack grammar): a tall column closes its dead
/// charcoal band instead of stranding the story above empty space, but
/// the spec rows never turn into air.
pub(super) const INV_PITCH_MAX: f32 = 64.0;
const INV_TITLE: &str = "LIVE SYSFS INVENTORY";

/// The collapsed column's natural content bottom below the section header
/// rule (QW8b/N8: the stretch's reference — inventory block + the optional
/// I/O summary row; DD4: the sub-view scroll extent anchors here).
pub(super) fn inventory_natural(rows: usize, has_io: bool) -> f32 {
    let inv_rule = INV_TITLE_DY + INV_RULE_DY;
    let mut bottom =
        inv_rule + INV_ROW_LEAD + rows.saturating_sub(1) as f32 * INV_PITCH + INV_RULE_DY2;
    if has_io {
        bottom += IO_ROW_DY + 8.0;
    }
    bottom
}

/// QW8b/N8: the inventory row pitch for `rows` rows whose natural block
/// bottom sits `natural` below the header rule in a `col_h`-tall column —
/// the natural [`INV_PITCH`], stretched (capped at [`INV_PITCH_MAX`]) when
/// the column carries slack; exact fit, overflow or no rows → natural.
pub(super) fn inv_pitch(natural: f32, col_h: f32, rows: usize) -> f32 {
    let slack = col_h - natural;
    if rows == 0 || slack <= 0.0 {
        return INV_PITCH;
    }
    (INV_PITCH + slack / rows as f32).min(INV_PITCH_MAX)
}

/// The one compact status row (DF2 §3.2a): `SMART UNAVAILABLE ·
/// <reason word> · <one-line why>` — the calm honest line that
/// replaces the r2's hollow-LED box + install hint, truthful about
/// *which* gap (build vs daemon vs drive). Total for every snapshot
/// (empty for an available one; the dispatcher never calls it then,
/// but the resolver stays pure and total).
pub(super) fn status_line(view: &DiskDetailView<'_>) -> String {
    match view.smart.status {
        SmartHealth::Unavailable(reason) => format!(
            "SMART UNAVAILABLE · {} · {}",
            reason_word(reason),
            reason_hint(reason)
        ),
        _ => String::new(),
    }
}

/// The live I/O summary row (DF2 §3.2c): the 60 s ring's newest
/// read/write rates in the I/O band's `NOW <rate>/s` grammar. `None`
/// when the ring is empty — per-field degrade, never a blank row.
pub(super) fn io_summary_line(io: &[DiskIoSample]) -> Option<String> {
    let last = io.last()?;
    Some(format!(
        "LIVE I/O · READ {}/s · WRITE {}/s",
        format::format_rate_bytes(last.read_bps.max(0.0)),
        format::format_rate_bytes(last.write_bps.max(0.0)),
    ))
}

/// The collapsed `SMART UNAVAILABLE` story: one calm status row + the
/// live sysfs inventory + (when the ring carries samples) the live I/O
/// summary — DF2 §3.2: lead with what's live, demote SMART to a line.
pub(super) fn paint_collapsed(ui: &mut egui::Ui, rect: Rect, view: &DiskDetailView<'_>) {
    let painter = ui.painter();
    let ctx = ui.ctx();
    let header_rule = rect.min.y + HEADER_RULE_Y;
    // The one compact honest status row (the DF3 replacement for the
    // r2's hollow-LED box + install hint).
    let status = status_line(view);
    label_node(ctx, &status);
    painter.text(
        Pos2::new(rect.min.x, header_rule + STATUS_DY),
        Align2::LEFT_CENTER,
        &status,
        theme::exo(theme::LABEL_SIZE),
        theme::INK_SUB,
    );
    // QW8b/N8: the inventory pitch absorbs the column's slack (capped) so
    // the sysfs ledger fills the column down to its bottom instead of
    // stranding a dead charcoal band under `MODEL (SYSFS)`.
    let rows = sysfs_inventory_rows(view.disk);
    let io_line = io_summary_line(view.io);
    let natural = inventory_natural(rows.len(), io_line.is_some());
    let pitch = inv_pitch(natural, rect.height() - HEADER_RULE_Y, rows.len());
    // The live sysfs inventory leads the column (the r2 sdb story's
    // live half: sysfs stays readable while SMART is down).
    let inv_bottom = paint_sysfs_inventory(painter, rect, header_rule, view, pitch);
    // The live I/O summary row when the 60 s ring carries samples
    // (per-field degrade: an empty ring drops the row, never a blank).
    if let Some(line) = io_line {
        label_node(ctx, &line);
        painter.text(
            Pos2::new(rect.min.x, inv_bottom + IO_ROW_DY),
            Align2::LEFT_CENTER,
            &line,
            theme::exo(theme::LABEL_SIZE),
            theme::INK_SUB,
        );
    }
}

/// The `LIVE SYSFS INVENTORY` ledger below the status row:
/// title + rule + fixed-pitch rows (the r2 inventory grammar, DD6; the
/// pitch is the caller-resolved QW8b/N8 stretch). Returns the column's
/// bottom edge (the last row rule) for the I/O summary row that may
/// follow.
fn paint_sysfs_inventory(
    painter: &egui::Painter,
    rect: Rect,
    header_rule: f32,
    view: &DiskDetailView<'_>,
    pitch: f32,
) -> f32 {
    let ctx = painter.ctx();
    let inv_cy = header_rule + INV_TITLE_DY;
    label_node(ctx, INV_TITLE);
    painter.text(
        Pos2::new(rect.min.x, inv_cy),
        Align2::LEFT_CENTER,
        INV_TITLE,
        theme::exo_bold(theme::TAG_SIZE),
        theme::INK_DIM,
    );
    let rule = inv_cy + INV_RULE_DY;
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rule,
        Stroke::new(1.0, theme::HAIRLINE),
    );
    // DD6: fixed-pitch baselines off the inventory rule (see
    // [`super::ledger::row_cys`]) — the old accumulation stretched the
    // rows and pushed `REMOVABLE`/`MODEL` off the column.
    let rows = sysfs_inventory_rows(view.disk);
    let cys = super::ledger::row_cys(rule, INV_ROW_LEAD, pitch, rows.len());
    for (row, &cy) in rows.iter().zip(&cys) {
        paint_kv_row(painter, rect, cy, row, INV_RULE_DY2);
    }
    cys.last().map_or(rule, |&cy| cy + INV_RULE_DY2)
}
