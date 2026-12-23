//! F2 (round-3) + M4: the network middle bar as a crisp v1-faithful single
//! line — a left-anchored metadata flow (`eth0` identity, then `LINK` speed ·
//! operstate, the `SESSION ∧ tx · ∨ rx` totals and the compact `PEAK` run,
//! each split by a clean `#4D4D4D` vertical divider) and the live `∧ UP` /
//! `∨ DN` pair right-anchored (v1). Every label and value rides the uniform
//! [`theme::LABEL_SIZE`] scale, differentiated only by weight and ink (never
//! mixed font sizes); the chevrons are drawn polylines carrying the same
//! up/down grammar everywhere (`SESSION`, `PEAK`, the live pair). Cramped
//! widths collapse in visual-flow order — `LINK` drops first, then `SESSION`,
//! then `PEAK` — while `eth0` + the live pair remain the floor of the bar.

use eframe::egui::{self, accesskit, Align2, Color32, FontId, Pos2, Rect, Stroke};

use crate::{format, theme};

use super::NetworkState;

/// Content left margin inside the legend row.
const LEFT_MARGIN: f32 = 8.0;
/// Gap between two adjacent groups; the `#4D4D4D` divider rides its midpoint.
/// M4 spacing hierarchy: `DOT_GAP` (inside a value run) < `CAP_GAP` (caption
/// ↔ its run) < `GROUP_GAP` (divider channel), so each divider rides a
/// breathing channel strictly wider than any in-run whitespace and the group
/// boundaries never blur into the runs they separate.
pub(super) const GROUP_GAP: f32 = 18.0;
/// Minimum whitespace kept between the left metadata block and the live pair.
const MIN_SEP: f32 = GROUP_GAP;
/// Symmetric vertical inset of a group divider inside the row.
pub(super) const DIVIDER_INSET: f32 = 8.0;
/// Chevron icon width (v1 `keyboard_arrow_up/down`, drawn as a polyline).
const CHEV_W: f32 = 8.0;
/// Gap between a drawn chevron and the text it marks.
const CHEV_TEXT_GAP: f32 = 4.0;
/// Gap between a caption word (`UP`/`DN`) and its value run.
const WORD_GAP: f32 = 4.0;
/// Gap between a group caption (`LINK`/`SESSION`/`PEAK`) and the run it marks.
pub(super) const CAP_GAP: f32 = 8.0;
/// Space around the `·` separator inside a value run.
pub(super) const DOT_GAP: f32 = 6.0;

/// Width-collapse decision (F2 + M4): which metadata groups still fit the
/// row. `LINK` drops first, then `SESSION`, then `PEAK` — the collapse walks
/// the visual flow left to right; `eth0` + the live pair are the floor and
/// never drop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegendFit {
    pub show_session: bool,
    pub show_link: bool,
    pub show_peak: bool,
}

/// Pure fit test for [`paint`]: the left metadata block (iface + the shown
/// groups, split by [`GROUP_GAP`] gaps) plus a [`MIN_SEP`] separation plus the
/// right-anchored live block must fit the available span. `meta` carries the
/// `[LINK, SESSION, PEAK]` widths in display order — which is also the
/// collapse order: each step down drops the next group in the visual flow, so
/// a dropped group's channel never crowds the dividers that remain.
pub fn legend_fit(available: f32, iface_w: f32, meta: [f32; 3], live_w: f32) -> LegendFit {
    let live_block = live_w + GROUP_GAP; // the UP │ DN divider gap
    let left_w = |show: [bool; 3]| {
        let mut w = iface_w;
        for (on, gw) in show.iter().zip(meta) {
            if *on {
                w += gw + GROUP_GAP;
            }
        }
        w
    };
    let fits = |w: f32| w + MIN_SEP + live_block <= available;
    if fits(left_w([true, true, true])) {
        LegendFit {
            show_session: true,
            show_link: true,
            show_peak: true,
        }
    } else if fits(left_w([false, true, true])) {
        LegendFit {
            show_session: true,
            show_link: false,
            show_peak: true,
        }
    } else if fits(left_w([false, false, true])) {
        LegendFit {
            show_session: false,
            show_link: false,
            show_peak: true,
        }
    } else {
        LegendFit {
            show_session: false,
            show_link: false,
            show_peak: false,
        }
    }
}

/// The bar's uniform type set (F2): one [`theme::LABEL_SIZE`] size for every
/// label and value — `bold` for the identity, the captions and the live data,
/// regular for the quiet metadata values. Weight + ink do the hierarchy, not
/// font size.
struct BarFonts {
    bold: FontId,
    regular: FontId,
}

impl BarFonts {
    fn new() -> Self {
        Self {
            bold: theme::exo_bold(theme::LABEL_SIZE),
            regular: theme::exo(theme::LABEL_SIZE),
        }
    }
}

/// Borrowed paint context for the bar's runs (keeps the group painters under
/// the argument lint); `cy` is the single row center line every run rides.
struct Bar<'a> {
    ctx: &'a egui::Context,
    painter: &'a egui::Painter,
    cy: f32,
    fonts: &'a BarFonts,
}

impl Bar<'_> {
    /// Left-aligned text at the row center; returns the galley advance.
    fn text(&self, x: f32, s: &str, font: &FontId, color: Color32) -> f32 {
        let w = measure(self.ctx, font.clone(), s);
        self.painter.text(
            Pos2::new(x, self.cy),
            Align2::LEFT_CENTER,
            s,
            font.clone(),
            color,
        );
        w
    }

    /// Drawn chevron (v1 `keyboard_arrow_up/down` polyline, Exo ships no
    /// `∧` glyphs) + advance; `up` flips the apex. The polyline is symmetric
    /// about `cy` (±3px), the same optical center line the galley-centered Exo
    /// caps and `·` ink ride (their ink centers sit ≤0.4px off `cy` at the
    /// 12px [`theme::LABEL_SIZE`]), so drawn icons and glyphs read on one line.
    fn chevron(&self, x: f32, up: bool, color: Color32) -> f32 {
        let dir = if up { 1.0 } else { -1.0 };
        let points = vec![
            Pos2::new(x, self.cy + dir * 3.0),
            Pos2::new(x + CHEV_W / 2.0, self.cy - dir * 3.0),
            Pos2::new(x + CHEV_W, self.cy + dir * 3.0),
        ];
        self.painter
            .add(egui::epaint::Shape::line(points, Stroke::new(1.5, color)));
        CHEV_W + CHEV_TEXT_GAP
    }

    /// The bold white interface identity (`eth0`).
    fn iface(&self, x: f32, iface: &str) -> f32 {
        self.text(x, iface, &self.fonts.bold, theme::INK_PRIMARY)
    }

    /// The `SESSION` totals run `SESSION ∧ tx · ∨ rx`: bold sub caption, then
    /// the exact drawn chevron grammar `PEAK` and the live pair carry — up
    /// chevron on TX, down chevron on RX, `∧ <tx> · ∨ <rx>` — regular sub
    /// values and the dim `·` separator between the two chevroned runs.
    fn session(&self, x: f32, tx: &str, rx: &str) -> f32 {
        let x0 = x;
        let mut x = x + self.text(x, "SESSION", &self.fonts.bold, theme::INK_SUB) + CAP_GAP;
        x += self.chevron(x, true, theme::INK_SUB);
        x += self.text(x, tx, &self.fonts.regular, theme::INK_SUB);
        x += DOT_GAP;
        x += self.text(x, "·", &self.fonts.regular, theme::INK_DIM);
        x += DOT_GAP;
        x += self.chevron(x, false, theme::INK_SUB);
        x += self.text(x, rx, &self.fonts.regular, theme::INK_SUB);
        x - x0
    }

    /// The `LINK` run: bold sub caption + regular sub speed, then `· state`
    /// when the operational state is known.
    fn link(&self, x: f32, speed: &str, state: &str) -> f32 {
        let x0 = x;
        let mut x = x + self.text(x, "LINK", &self.fonts.bold, theme::INK_SUB) + CAP_GAP;
        x += self.text(x, speed, &self.fonts.regular, theme::INK_SUB);
        if !state.is_empty() {
            x += DOT_GAP;
            x += self.text(x, "·", &self.fonts.regular, theme::INK_DIM);
            x += DOT_GAP;
            x += self.text(x, state, &self.fonts.regular, theme::INK_SUB);
        }
        x - x0
    }

    /// The compact peak run `PEAK ∧ a · ∨ b`: bold sub caption, regular sub
    /// values, sub chevrons, dim `·` separator (the faintest chrome ink).
    fn peak(&self, x: f32, a: &str, b: &str) -> f32 {
        let x0 = x;
        let mut x = x + self.text(x, "PEAK", &self.fonts.bold, theme::INK_SUB) + CAP_GAP;
        x += self.chevron(x, true, theme::INK_SUB);
        x += self.text(x, a, &self.fonts.regular, theme::INK_SUB);
        x += DOT_GAP;
        x += self.text(x, "·", &self.fonts.regular, theme::INK_DIM);
        x += DOT_GAP;
        x += self.chevron(x, false, theme::INK_SUB);
        x += self.text(x, b, &self.fonts.regular, theme::INK_SUB);
        x - x0
    }

    /// One live run `∧ UP <value>` / `∨ DN <value>`: sub chevron + sub bold
    /// word carrying the bold white live value.
    fn live(&self, x: f32, word: &str, value: &str, up: bool) -> f32 {
        let x0 = x;
        let mut x = x + self.chevron(x, up, theme::INK_SUB);
        x += self.text(x, word, &self.fonts.bold, theme::INK_SUB);
        x += WORD_GAP;
        x += self.text(x, value, &self.fonts.bold, theme::INK_PRIMARY);
        x - x0
    }
}

/// One crisp `#4D4D4D` group divider: a vertical line inset symmetrically
/// inside the row at `x`.
fn divider(painter: &egui::Painter, x: f32, row: Rect) {
    painter.vline(
        x,
        row.min.y + DIVIDER_INSET..=row.max.y - DIVIDER_INSET,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
}

/// Paint the bar: the metadata flow left-anchored (iface, then the shown
/// LINK / SESSION / PEAK groups split by dividers) and the live UP/DN pair
/// right-anchored (v1). Pre-sample (no interface yet) the live block alone
/// rides the row, right-anchored.
pub fn paint(ctx: &egui::Context, painter: &egui::Painter, row: Rect, state: &NetworkState) {
    let (up, down) = state.rates();
    let up_value = format::format_rate(up) + "/s";
    let dn_value = format::format_rate(down) + "/s";
    label_node(ctx, &format!("UP {up_value}"));
    label_node(ctx, &format!("DN {dn_value}"));

    let fonts = BarFonts::new();
    let bar = Bar {
        ctx,
        painter,
        cy: row.center().y,
        fonts: &fonts,
    };
    let available = row.width() - 2.0 * LEFT_MARGIN;
    let up_w = live_width(ctx, &fonts, "UP", &up_value);
    let dn_w = live_width(ctx, &fonts, "DN", &dn_value);

    // Right-anchored live pair with the v1 UP │ DN divider; shared by the
    // pre-sample and post-sample paths.
    let paint_live = |bar: &Bar, painter: &egui::Painter| {
        let dn_x = row.max.x - LEFT_MARGIN - dn_w;
        let up_x = dn_x - GROUP_GAP - up_w;
        bar.live(up_x, "UP", &up_value, true);
        divider(painter, up_x + up_w + GROUP_GAP / 2.0, row);
        bar.live(dn_x, "DN", &dn_value, false);
    };

    let iface = state.interface();
    if iface.is_empty() {
        // No samples yet: the live block alone, right-anchored — the bar's
        // shape stays visible from the first frame.
        paint_live(&bar, painter);
        return;
    }

    let (peak_up, peak_down) = state.peaks();
    let peak_up_s = format::format_rate(peak_up) + "/s";
    let peak_down_s = format::format_rate(peak_down) + "/s";
    let (rx, tx) = state.session_totals();
    let rx_s = format::format_total_bytes(rx);
    let tx_s = format::format_total_bytes(tx);
    let (speed, oper) = state.link_info();
    let speed_s = match speed {
        Some(mbps) => format::format_link_speed(mbps),
        None => "UNAVAILABLE".to_string(),
    };
    let state_s = oper.unwrap_or("");

    let iface_w = measure(ctx, fonts.bold.clone(), iface);
    let meta = [
        link_width(ctx, &fonts, &speed_s, state_s),
        session_width(ctx, &fonts, &tx_s, &rx_s),
        peak_width(ctx, &fonts, &peak_up_s, &peak_down_s),
    ];
    let fit = legend_fit(available, iface_w, meta, up_w + dn_w);

    label_node(ctx, iface);
    if fit.show_link {
        label_node(ctx, &format!("LINK {speed_s} · {state_s}"));
    }
    if fit.show_session {
        label_node(ctx, &format!("SESSION ∧ {tx_s} · ∨ {rx_s}"));
    }
    if fit.show_peak {
        label_node(ctx, &format!("PEAK ∧ {peak_up_s} · ∨ {peak_down_s}"));
    }

    // Left-anchored metadata flow in visual order `eth0 │ LINK │ SESSION │
    // PEAK`: iface hugs the left margin, then each shown group is preceded by
    // a divider + gap (the divider splits the gap midpoint, v1 grammar). The
    // cursor only advances past a group when a later group follows, so the
    // leftover slack stays open all the way to the live pair.
    let mut x = row.min.x + LEFT_MARGIN + bar.iface(row.min.x + LEFT_MARGIN, iface);
    if fit.show_link {
        x += GROUP_GAP;
        divider(painter, x - GROUP_GAP / 2.0, row);
        bar.link(x, &speed_s, state_s);
        if fit.show_session || fit.show_peak {
            x += meta[0];
        }
    }
    if fit.show_session {
        x += GROUP_GAP;
        divider(painter, x - GROUP_GAP / 2.0, row);
        bar.session(x, &tx_s, &rx_s);
        if fit.show_peak {
            x += meta[1];
        }
    }
    if fit.show_peak {
        x += GROUP_GAP;
        divider(painter, x - GROUP_GAP / 2.0, row);
        bar.peak(x, &peak_up_s, &peak_down_s);
    }

    paint_live(&bar, painter);
}

/// Galley width of the `SESSION` run `SESSION ∧ tx · ∨ rx`.
fn session_width(ctx: &egui::Context, fonts: &BarFonts, tx: &str, rx: &str) -> f32 {
    measure(ctx, fonts.bold.clone(), "SESSION")
        + CAP_GAP
        + CHEV_W
        + CHEV_TEXT_GAP
        + measure(ctx, fonts.regular.clone(), tx)
        + DOT_GAP
        + measure(ctx, fonts.regular.clone(), "·")
        + DOT_GAP
        + CHEV_W
        + CHEV_TEXT_GAP
        + measure(ctx, fonts.regular.clone(), rx)
}

/// Galley width of the `LINK` run `LINK speed · state`.
fn link_width(ctx: &egui::Context, fonts: &BarFonts, speed: &str, state: &str) -> f32 {
    let mut w = measure(ctx, fonts.bold.clone(), "LINK")
        + CAP_GAP
        + measure(ctx, fonts.regular.clone(), speed);
    if !state.is_empty() {
        w += DOT_GAP
            + measure(ctx, fonts.regular.clone(), "·")
            + DOT_GAP
            + measure(ctx, fonts.regular.clone(), state);
    }
    w
}

/// Galley width of the compact peak run `PEAK ∧ a · ∨ b`.
fn peak_width(ctx: &egui::Context, fonts: &BarFonts, a: &str, b: &str) -> f32 {
    measure(ctx, fonts.bold.clone(), "PEAK")
        + CAP_GAP
        + CHEV_W
        + CHEV_TEXT_GAP
        + measure(ctx, fonts.regular.clone(), a)
        + DOT_GAP
        + measure(ctx, fonts.regular.clone(), "·")
        + DOT_GAP
        + CHEV_W
        + CHEV_TEXT_GAP
        + measure(ctx, fonts.regular.clone(), b)
}

/// Galley width of one live run `∧ <word> <value>`.
fn live_width(ctx: &egui::Context, fonts: &BarFonts, word: &str, value: &str) -> f32 {
    CHEV_W
        + CHEV_TEXT_GAP
        + measure(ctx, fonts.bold.clone(), word)
        + WORD_GAP
        + measure(ctx, fonts.bold.clone(), value)
}

/// Register a painter-only string as an `accesskit::Role::Label` node.
fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("network_label", text)), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_label(text);
    });
}

/// Measure `text` in `font` (galley width in points).
fn measure(ctx: &egui::Context, font: FontId, text: &str) -> f32 {
    ctx.fonts_mut(|f| {
        let galley = f.layout_job(egui::text::LayoutJob::simple(
            text.to_owned(),
            font,
            theme::PRIMARY,
            f32::INFINITY,
        ));
        galley.rect.width()
    })
}
