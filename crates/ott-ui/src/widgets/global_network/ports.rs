//! UN5: the PORTS tab body — the census strip + search card + grouped
//! ledger over the [`PortsView`](ott_core::net_ports::PortsView) (NP3
//! §1/§4, SYNTHESIS §1: "what is this machine bound on, and who owns
//! it?").
//!
//! Contract (the NP3 §0 iron rules + §5 collapse grammar):
//!
//! - **Zero new collectors:** the view is a pure lens over the shipped
//!   socket rows — this painter adds no I/O of its own.
//! - **`EXPOSED` = bind scope only:** every bind chip states the bind
//!   scope (`LOCAL` / `BIND: ALL IFACES` / `BIND: <iface>` / `MULTICAST`
//!   / `LINK-LOCAL` / `BOUND`), never a reachability verdict — firewall
//!   state is unreadable unprivileged, and the pinned footnote says so.
//! - **UDP honesty:** unconnected UDP rows read `UDP · UNCONN`, never
//!   `LISTENING` (the type system already forbids it; the paint follows).
//! - **Ownership honesty:** unresolved rows render the platform-shaped
//!   `owner_token` degrade (`— (uid 0)` …) in dim ink — never a fabricated
//!   process name (Q4: the census's `PARTIAL-OWNERSHIP` chip is retired).
//! - **Search (NP3 §1.5):** the query matches port / process / address,
//!   case-insensitive; an empty result is the honest `NO LISTENER` zero.
//! - **Framed, scrollable ledger body (QW8b/M3 + U1):** the grouped rows
//!   live in a real vertical scroll viewport under the pinned column header
//!   (the silent row break is retired), with `#444` side borders and dim
//!   filler rules ruling a short census's remaining height.
//! - **Display-only:** zero kill / elevation affordances anywhere (E15
//!   §4); monochrome discipline — `#c40606` never fires in this lane.

use eframe::egui::{self, Align2, Margin, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::net_ports::{owner_token, Exposure, PortGroup, PortsView, RowLabel};

use crate::{
    theme,
    widgets::{
        detail_shell::{chip_rect, paint_annunciator_chip, ChipTone},
        global_network::{label_node, GlobalNetworkState},
        processes,
    },
};

/// Census strip height (`N SOCKETS · …` + exposure chips).
pub const CENSUS_H: f32 = 34.0;
/// Search card height (caption + box).
pub const SEARCH_H: f32 = 46.0;
/// Ledger column-header row height.
pub const COLS_H: f32 = 20.0;
/// Group-row pitch.
pub const ROW_PITCH: f32 = 26.0;
/// Pinned bind-scope footnote height.
pub const FOOT_H: f32 = 20.0;
/// Gap between the stacked sections.
pub const SECTION_GAP: f32 = 8.0;
/// The scroll viewport's stable id salt (`Id::unique` hashes
/// deterministically, so the scroll offset survives sample swaps).
pub const ROWS_SCROLL_ID: &str = "gn_ports_rows";
/// Row text inset.
const ROW_PAD_X: f32 = 12.0;
/// Search box width.
const SEARCH_W: f32 = 360.0;
/// Column offsets inside a ledger row (from the row's left inset):
/// STATE · LOCAL ADDR · BIND SCOPE chip · OWNER · CLASS chip (the last
/// flows after the owner cell, clamped to the row's right edge).
const COL_STATE: f32 = 0.0;
const COL_ADDR: f32 = 100.0;
const COL_BIND: f32 = 310.0;
const COL_OWNER: f32 = 530.0;

/// The NP3 §1.2/§4 bind-scope chip wording — **bind scope only**, never a
/// reachability verdict (firewall state unreadable unprivileged).
pub fn exposure_label(exposure: &Exposure) -> String {
    match exposure {
        Exposure::Loopback => "LOCAL".to_owned(),
        Exposure::Wildcard => "BIND: ALL IFACES".to_owned(),
        Exposure::Iface(name) => format!("BIND: {name}"),
        Exposure::Multicast => "MULTICAST".to_owned(),
        Exposure::LinkLocal => "LINK-LOCAL".to_owned(),
        Exposure::Other => "BOUND".to_owned(),
    }
}

/// The honest state token (NP3 §4 rule 3): `LISTEN` / `UDP · UNCONN`.
pub fn state_label(member: &ott_core::net_ports::PortMember) -> &'static str {
    match member.label() {
        RowLabel::Listening => "LISTEN",
        RowLabel::UdpUnconn => "UDP · UNCONN",
    }
}

/// The address display: v6 binds carry brackets (`[::]:8443`), v4 the plain
/// `addr:port` form; a `::ffff:` bind renders its embedded v4 with the row's
/// own family (the NP3 §4 rule 6 grammar — the classifier unwraps).
pub fn addr_token(member: &ott_core::net_ports::PortMember) -> String {
    let v6 = member.row.laddr.is_ipv6();
    let full = member.row.laddr.to_string();
    let addr = match full.strip_prefix("::ffff:") {
        Some(v4) => v4.to_owned(),
        None => full,
    };
    if v6 {
        format!("[{addr}]:{}", member.row.lport)
    } else {
        format!("{addr}:{}", member.row.lport)
    }
}

/// The owner cell (NP3 §4's degrade chain, via the shipped [`owner_token`]);
/// a multiplicity group names its first member and the extra sockets
/// (`sshd (812) · uid 0  +1 more`) — never silently deduped or fabricated.
pub fn owner_cell(group: &PortGroup) -> String {
    let first = owner_token(&group.members[0].row);
    match group.members.len() {
        1 => first,
        n => format!("{first}  +{} more", n - 1),
    }
}

/// The NP3 §1.5 search contract: the query matches `lport`, the process name
/// and the local address, case-insensitive; an empty query matches every
/// group. Pure — unit-testable without a context.
pub fn group_matches(group: &PortGroup, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    group.members.iter().any(|m| {
        m.row.lport.to_string().contains(&query)
            || m.row.laddr.to_string().to_lowercase().contains(&query)
            || m.row
                .proc_name
                .as_deref()
                .is_some_and(|name| name.to_lowercase().contains(&query))
    })
}

/// The IANA class chip label (NP3 §1.3 — a static dim label, never an alarm).
fn class_label(class: ott_core::net_ports::PortClass) -> &'static str {
    match class {
        ott_core::net_ports::PortClass::WellKnown => "WELL-KNOWN",
        ott_core::net_ports::PortClass::Registered => "REGISTERED",
        ott_core::net_ports::PortClass::Dynamic => "DYNAMIC",
    }
}

/// Renders the PORTS tab body into `rect`: census strip → search card →
/// grouped ledger (or the honest `NO LISTENER` zero) → the pinned
/// bind-scope footnote. `view` is the per-frame [`PortsView`](ott_core::net_ports::PortsView);
/// the query rides the shared [`GlobalNetworkState`].
pub fn render_ports_tab(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut GlobalNetworkState,
    view: &PortsView,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    paint_census_strip(ui, rect, view);
    let search = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.min.y + CENSUS_H),
        Vec2::new(rect.width(), SEARCH_H),
    );
    paint_search_card(ui, search, state);
    let ledger = Rect::from_min_max(
        Pos2::new(rect.min.x, search.max.y + SECTION_GAP),
        Pos2::new(rect.max.x, rect.max.y - FOOT_H),
    );
    let query = state.ports_query().to_owned();
    paint_ledger(ui, ledger, view, &query);
    paint_footnote(ui, rect);
}

/// The census strip: `N SOCKETS · N TCP LISTEN · N UDP UNCONN` + the
/// exposure-class census chips (non-zero classes only) + the shipped
/// ownership caveat annunciator.
fn paint_census_strip(ui: &mut egui::Ui, rect: Rect, view: &PortsView) {
    let ctx = ui.ctx();
    // The `CENSUS_H` band at the top of the tab body; the line and chips
    // ride the strip's center, never the whole body's.
    let strip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), CENSUS_H));
    let census = &view.census;
    let census_line = format!(
        "{} SOCKETS · {} TCP LISTEN · {} UDP UNCONN",
        census.total(),
        census.tcp_listeners,
        census.udp_unconn
    );
    label_node(ctx, &census_line);
    ui.painter().text(
        Pos2::new(strip.min.x + ROW_PAD_X, strip.center().y),
        Align2::LEFT_CENTER,
        &census_line,
        theme::exo(theme::TAG_SIZE),
        theme::INK_PRIMARY,
    );
    // Exposure census chips (non-zero classes, ledger order) right-anchored.
    let mut chips: Vec<(String, ChipTone)> = Vec::new();
    if let Some(chip) = coverage_chip(census.coverage, census.resolved, census.total()) {
        chips.push(chip);
    }
    for (label, count) in exposure_census(view) {
        chips.push((format!("{label} {count}"), ChipTone::Quiet));
    }
    let mut x = strip.max.x - ROW_PAD_X;
    for (label, tone) in chips.into_iter().rev() {
        let w = chip_rect(ctx, Pos2::ZERO, &label, false).width();
        let rect =
            Rect::from_min_size(Pos2::new(x - w, strip.center().y - 9.0), Vec2::new(w, 18.0));
        paint_annunciator_chip(ui.painter(), rect, &label, tone, false);
        x -= w + 8.0;
    }
    ui.painter().hline(
        (strip.min.x)..=(strip.max.x),
        strip.max.y,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
}

/// The ownership chip (dim, never red); `None` on an empty census or the
/// Q4-retired partial sample (the row-level `owner_token` tells it).
fn coverage_chip(
    coverage: ott_core::OwnerCoverage,
    resolved: usize,
    total: usize,
) -> Option<(String, ChipTone)> {
    if total == 0 {
        return None;
    }
    Some(match coverage {
        ott_core::OwnerCoverage::Full => (format!("OWNERSHIP {resolved}/{total}"), ChipTone::Live),
        ott_core::OwnerCoverage::Partial => return None,
        ott_core::OwnerCoverage::None => {
            (format!("NO-OWNERSHIP {resolved}/{total}"), ChipTone::Quiet)
        }
    })
}

/// The per-class bind-scope census (non-zero classes, ledger order).
fn exposure_census(view: &PortsView) -> Vec<(&'static str, usize)> {
    let mut counts: [usize; 6] = [0; 6];
    for group in &view.groups {
        for member in &group.members {
            let slot = match &member.exposure {
                Exposure::Loopback => 0,
                Exposure::Wildcard => 1,
                Exposure::Iface(_) => 2,
                Exposure::Multicast => 3,
                Exposure::LinkLocal => 4,
                Exposure::Other => 5,
            };
            counts[slot] += 1;
        }
    }
    const LABELS: [&str; 6] = [
        "LOCAL",
        "ALL IFACES",
        "IFACE",
        "MULTICAST",
        "LINK-LOCAL",
        "BOUND",
    ];
    LABELS
        .iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .map(|(label, count)| (*label, count))
        .collect()
}

/// The search card: `SEARCH` caption + the real [`egui::TextEdit`] query.
fn paint_search_card(ui: &mut egui::Ui, rect: Rect, state: &mut GlobalNetworkState) {
    let (ctx, layer) = (ui.ctx(), ui.layer_id()); // F4a: the child rides the host's layer.
    label_node(ctx, "SEARCH");
    ui.painter().text(
        Pos2::new(rect.min.x + ROW_PAD_X, rect.center().y),
        Align2::LEFT_CENTER,
        "SEARCH",
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
    let box_rect = Rect::from_min_size(
        Pos2::new(rect.min.x + ROW_PAD_X + 64.0, rect.center().y - 12.0),
        Vec2::new(SEARCH_W, 24.0),
    );
    let mut child = egui::Ui::new(
        ctx.clone(),
        egui::Id::unique("ports_search_box"),
        egui::UiBuilder::new().layer_id(layer).max_rect(box_rect),
    );
    child.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, theme::SECONDARY);
    child.add(
        egui::TextEdit::singleline(state.ports_query_mut())
            .font(theme::exo(theme::LABEL_SIZE))
            .hint_text("port · process · address"),
    );
}

/// QW8b/M3: y positions of the dim filler rules that let the ledger body
/// take its remaining height — one per row pitch below the last drawn row,
/// down to the body bottom (the processes-tray filler grammar, uncapped).
pub fn ledger_fill_rule_ys(body: Rect, rows_drawn: usize) -> Vec<f32> {
    let mut ys = Vec::new();
    let mut y = body.min.y + COLS_H + rows_drawn as f32 * ROW_PITCH;
    while y <= body.max.y - 0.5 {
        ys.push(y);
        y += ROW_PITCH;
    }
    ys
}

/// The grouped ledger: column headers + one row per `(proto, lport)` group
/// passing the search; an empty search result is the honest `NO LISTENER`
/// zero. U1: the rows scroll under the pinned header (QW8b/M3 framed body).
fn paint_ledger(ui: &mut egui::Ui, rect: Rect, view: &PortsView, query: &str) {
    if rect.height() < COLS_H + ROW_PITCH {
        return;
    }
    let ctx = ui.ctx();
    let painter = ui.painter();
    // The frame: side borders run the whole body, closing the panel.
    let side = Stroke::new(1.0, theme::SECONDARY);
    painter.vline(rect.min.x + 0.5, rect.min.y..=rect.max.y, side);
    painter.vline(rect.max.x - 0.5, rect.min.y..=rect.max.y, side);
    let x0 = rect.min.x + ROW_PAD_X;
    let head_font = theme::exo(theme::CAP_SIZE);
    for (x, head) in [
        (COL_STATE, "STATE"),
        (COL_ADDR, "LOCAL ADDR"),
        (COL_BIND, "BIND SCOPE"),
        (COL_OWNER, "OWNER"),
    ] {
        label_node(ctx, head);
        painter.text(
            Pos2::new(x0 + x, rect.min.y + 8.0),
            Align2::LEFT_CENTER,
            head,
            head_font.clone(),
            theme::INK_SUB,
        );
    }
    painter.hline(
        (rect.min.x)..=(rect.max.x),
        rect.min.y + COLS_H,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
    let matched: Vec<&PortGroup> = view
        .groups
        .iter()
        .filter(|g| group_matches(g, query))
        .collect();
    if matched.is_empty() {
        label_node(ctx, "NO LISTENER");
        painter.text(
            Pos2::new(rect.center().x, rect.center().y + COLS_H / 2.0),
            Align2::CENTER_CENTER,
            "NO LISTENER",
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
        return;
    }
    paint_group_rows_scrolled(ui, rect, &matched);
}

/// U1: the real vertical scroll viewport under the pinned column header —
/// every matched group is a wheel away (the silent `break` is retired).
fn paint_group_rows_scrolled(ui: &egui::Ui, rect: Rect, matched: &[&PortGroup]) {
    let layer = ui.layer_id(); // F4a: the body rides the host's layer.
    let body = Rect::from_min_max(
        Pos2::new(rect.min.x, rect.min.y + COLS_H),
        Pos2::new(rect.max.x, rect.max.y),
    );
    let mut body_ui = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique(ROWS_SCROLL_ID),
        egui::UiBuilder::new().layer_id(layer).max_rect(body),
    );
    // Zero spacing: the viewport starts exactly at the body edges.
    let prev_spacing = body_ui.spacing().item_spacing;
    body_ui.spacing_mut().item_spacing = Vec2::ZERO;
    let row_font = theme::exo(theme::LABEL_SIZE);
    egui::ScrollArea::vertical()
        .id_salt(ROWS_SCROLL_ID)
        .content_margin(Margin::ZERO)
        .show(&mut body_ui, |ui| {
            let origin = ui.max_rect().min;
            // One allocation reserves the full row extent — painter-only
            // text never advances the cursor, so the viewport must.
            let content_height = matched.len() as f32 * ROW_PITCH;
            ui.allocate_rect(
                Rect::from_min_size(origin, Vec2::new(body.width(), content_height)),
                Sense::hover(),
            );
            for (i, group) in matched.iter().enumerate() {
                paint_group_row(ui, rect, origin.y + i as f32 * ROW_PITCH, group, &row_font);
            }
            // QW8b/M3: filler rules rule the height below the last row.
            let rows_bottom = origin.y + content_height;
            let fill = Rect::from_min_max(
                Pos2::new(rect.min.x, rows_bottom - COLS_H),
                Pos2::new(
                    rect.max.x,
                    (origin.y + ui.clip_rect().height()).max(rows_bottom),
                ),
            );
            let filler = Stroke::new(1.0, theme::HAIRLINE);
            for rule_y in ledger_fill_rule_ys(fill, 0) {
                ui.painter()
                    .hline((rect.min.x + 1.0)..=(rect.max.x - 1.0), rule_y, filler);
            }
        });
    body_ui.spacing_mut().item_spacing = prev_spacing;
}

/// One ledger row: state token · address(+port) · bind chip · owner · class
/// chip. Unresolved owners dim one step (the r2 base-dim grammar); nothing
/// here is ever hidden by a filter (dim-not-hide).
fn paint_group_row(ui: &mut egui::Ui, rect: Rect, y: f32, group: &PortGroup, font: &egui::FontId) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let x0 = rect.min.x + ROW_PAD_X;
    let cy = y + ROW_PITCH / 2.0;
    let member = &group.members[0];
    let listening = matches!(member.label(), RowLabel::Listening);
    let state_ink = if listening {
        theme::INK_PRIMARY
    } else {
        theme::INK_SUB
    };
    label_node(ctx, state_label(member));
    painter.text(
        Pos2::new(x0 + COL_STATE, cy),
        Align2::LEFT_CENTER,
        state_label(member),
        font.clone(),
        state_ink,
    );
    let mut addr = addr_token(member);
    if group.members.len() > 1 {
        addr.push_str(&format!("  ×{}", group.members.len()));
    }
    label_node(ctx, &addr);
    painter.text(
        Pos2::new(x0 + COL_ADDR, cy),
        Align2::LEFT_CENTER,
        addr,
        font.clone(),
        theme::INK_PRIMARY,
    );
    let bind = exposure_label(&member.exposure);
    label_node(ctx, &bind);
    let bind_w = chip_rect(ctx, Pos2::ZERO, &bind, false).width();
    paint_annunciator_chip(
        painter,
        Rect::from_min_size(Pos2::new(x0 + COL_BIND, cy - 9.0), Vec2::new(bind_w, 18.0)),
        &bind,
        ChipTone::Quiet,
        false,
    );
    let owner = owner_cell(group);
    let owner_ink = if member.row.proc_name.is_some() || member.row.pid.is_some() {
        theme::INK_PRIMARY
    } else {
        theme::INK_SUB
    };
    label_node(ctx, &owner);
    let owner_w = processes::measure(ctx, font.clone(), &owner);
    painter.text(
        Pos2::new(x0 + COL_OWNER, cy),
        Align2::LEFT_CENTER,
        owner,
        font.clone(),
        owner_ink,
    );
    // The class chip flows after the owner cell, clamped inside the row.
    let class = class_label(group.class);
    label_node(ctx, class);
    let class_w = chip_rect(ctx, Pos2::ZERO, class, false).width();
    let class_x = (x0 + COL_OWNER + owner_w + 24.0).min(rect.max.x - class_w - ROW_PAD_X);
    paint_annunciator_chip(
        painter,
        Rect::from_min_size(Pos2::new(class_x, cy - 9.0), Vec2::new(class_w, 18.0)),
        class,
        ChipTone::Quiet,
        false,
    );
}

/// The pinned bind-scope footnote (NP3 §4 rule 1 + E15 §4): the chip
/// wording's honesty contract + the display-only contract, in one dim line.
fn paint_footnote(ui: &mut egui::Ui, rect: Rect) {
    let note = "BIND SCOPE ONLY — REACHABILITY UNKNOWN · FIREWALL STATE UNREADABLE UNPRIVILEGED · DISPLAY ONLY — NO KILL / NO ELEVATION";
    label_node(ui.ctx(), note);
    ui.painter().text(
        Pos2::new(rect.min.x + ROW_PAD_X, rect.max.y - FOOT_H / 2.0),
        Align2::LEFT_CENTER,
        note,
        theme::exo(theme::CAP_SIZE),
        theme::INK_DIM,
    );
}
