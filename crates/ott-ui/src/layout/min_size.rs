//! M1: the structural per-panel minimum sizes — the legibility floors behind
//! the [`super::active_panels`] gate (split out of `mod.rs` for the
//! line-budget prep; re-exported as [`super::panel_min_size`]).

use super::Panel;

/// M1: the authoritative structural minimum for each panel — the pixel floor
/// at which the widget renders legibly with zero crushed text or smushed
/// chrome (`refactor/research/real_shape_renders/SHAPE_CONSTRAINTS.md` §8,
/// read from the real painters in `widgets/`). Below the floor the failure
/// modes are silent disappearances (header-only matrix, legend-only dotflow,
/// title-only badges, empty strip, smudged dial) — the [`super::active_panels`]
/// gate drops those rects, so a crushed widget can never reach a painter.
/// V3 (`min-size-visual-audit`): Memory/PingWeb/Processes/Gpu are raised to
/// the V2 audit's viewable minima (`min_size_audit/REPORT.md`) — the old
/// floors passed structurally but rendered unreadably; CPU/Network/Disk stay.
pub fn panel_min_size(panel: Panel) -> egui::Vec2 {
    match panel {
        // §1: the readout drops under 15px and the dial smudges below 150×150.
        Panel::Cpu => egui::vec2(150.0, 150.0),
        // §2 (V3): 32×109 ellipsized the tag to `...` and collided the SWAP
        // sub-header; 190×140 seats the tag rule + swap band + ≥3 RAM rows.
        Panel::Memory => egui::vec2(190.0, 140.0),
        // §3: the Alt 2 badge block stays inside the guardrails at ≥301px
        // wide; lanes need lane_h > 2px ⇒ content h > 44 ⇒ rect h > 68.
        Panel::Network => egui::vec2(301.0, 68.0),
        // §4 (V3): 44×96 collapsed the hexagons and collided both column
        // titles; 180×180 aligns with the B2 `PING_MIN_HEIGHT_PX` gate.
        Panel::PingWeb => egui::vec2(180.0, 180.0),
        // §5 (V3): 150px width computes the name band to zero (fixed columns
        // ≈ 175px); 280 keeps ≥100px of names; height stays 150 (the 2400×600
        // ledger strip emits at 3c/150px).
        Panel::Processes => egui::vec2(280.0, 150.0),
        // §6: the 140px Voronoi chart gate (`CHART_MIN_PX`) plus the honest
        // 615px composite width (chart div + divider + 434px list).
        Panel::Disk => egui::vec2(615.0, 140.0),
        // §7 (V3): 30×44 left a lone 2px bar and an ellipsized tag; 160×80
        // seats the tag, ~14 bars on the 10px pitch and a ~56px bar strip.
        Panel::Gpu => egui::vec2(160.0, 80.0),
        // §8 (BA5): the r2 horizon card's identity + rate row stays legible
        // down to 280px (the BA3 guards drop the AC/ETA/chip slots below
        // that, never the identity); 100px = the 46px header band plus a
        // readable 54px horizon floor (2 lattice cells).
        Panel::Battery => egui::vec2(280.0, 100.0),
        // §9 (GN6): the embedded lens keeps the `GLOBAL NET` tag + the live
        // count readout + the pop-out trigger legible down to 300px (the
        // embedded guards drop the filter caption below that, never the
        // tag); 130px = the 28px identity band plus a 90px dot-matrix lens
        // body floor plus the 12px frame padding (3 lattice cells).
        Panel::GlobalNet => egui::vec2(300.0, 130.0),
    }
}

/// M1: the gate predicate — `true` when `rect` clears `panel`'s
/// [`panel_min_size`] floor on both axes.
pub(super) fn meets_panel_min_size(panel: Panel, rect: egui::Rect) -> bool {
    let min = panel_min_size(panel);
    rect.width() >= min.x && rect.height() >= min.y
}
