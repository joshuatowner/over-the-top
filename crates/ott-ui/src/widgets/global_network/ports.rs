//! W2 (v0.13.10): the PORTS tab body — the OPT 1 ultra-clean sortable
//! table over the [`PortsView`](ott_core::net_ports::PortsView)
//! (`ports_clean_3opts.png` OPT 1: "what is this machine bound on, and who
//! owns it?" — nothing else).
//!
//! Contract (the v0.13.10 declutter + the NP3 honesty rules):
//!
//! - **Zero new collectors:** the view is a pure lens over the shipped
//!   socket rows — this painter adds no I/O of its own.
//! - **OPT 1 declutter:** the census strip, the bind-scope / IANA-class
//!   chips, the `STATE` column, the `SEARCH` card and the pinned
//!   reachability footnote are retired — one sortable table, one dedicated
//!   toolbar filter strip above the column headers, zero editorial prose.
//! - **BIND honesty:** the bind column states the bind address itself —
//!   exposed (`0.0.0.0` / `::`) bright white, loopback (`127.0.0.1` /
//!   `::1`) dim — never a reachability verdict (firewall state is
//!   unreadable unprivileged).
//! - **Ownership honesty:** unresolved rows degrade to the platform's
//!   `root (uid 0)` / `uid <n>` / `—` tokens — never a fabricated process
//!   name.
//! - **Sort + filter:** the PORT header toggles ascending/descending
//!   (painted caret); the toolbar filter matches port / process / address,
//!   case-insensitive; an empty result is the honest `NO LISTENER` zero.
//! - **Display-only:** zero kill / elevation affordances (E15 §4);
//!   monochrome discipline — `#c40606` never fires in this lane.

use eframe::egui::{self, Align2, Color32, CursorIcon, Margin, Pos2, Rect, Sense, Stroke, Vec2};
use ott_core::net_ports::{unwrap_v4_mapped, Exposure, PortGroup, PortMember, PortsView};
use ott_core::Proto;

use crate::{
    theme,
    widgets::{
        global_network::{label_node, GlobalNetworkState},
        processes,
    },
};

/// N2: the dedicated toolbar strip above the column headers — the filter
/// box rides it, vertically centred, with its own crisp 1px frame.
pub const TOOLBAR_H: f32 = 30.0;
/// Ledger column-header row height (OPT 1: `PORT ▲ · PROTO · BIND ·
/// PROCESS … PID`).
pub const COLS_H: f32 = 26.0;
/// Group-row pitch.
pub const ROW_PITCH: f32 = 28.0;
/// The scroll viewport's stable id salt (`Id::unique` hashes
/// deterministically, so the scroll offset survives sample swaps).
pub const ROWS_SCROLL_ID: &str = "gn_ports_rows";
/// Row text inset.
const ROW_PAD_X: f32 = 12.0;
/// Column offsets inside a ledger row (from the row's left inset):
/// PROTO · BIND · PROCESS (PORT rides the left inset; PID right-aligns).
const COL_PROTO: f32 = 110.0;
const COL_BIND: f32 = 200.0;
const COL_PROC: f32 = 360.0;
/// Toolbar filter box (N2: right-anchored in its own strip).
const FILTER_W: f32 = 200.0;
const FILTER_H: f32 = 22.0;
/// Minimum breathing room between the filter box and the toolbar's left
/// edge on a narrow body (degrade, never overlap).
const FILTER_MIN_X: f32 = 8.0;

/// The transport token (`TCP` / `UDP`).
pub fn proto_label(proto: Proto) -> &'static str {
    match proto {
        Proto::Tcp => "TCP",
        Proto::Udp => "UDP",
    }
}

/// The BIND cell token: the group's first member's bind address, port
/// stripped, `::ffff:` v4-mapped binds rendered through their embedded v4
/// (the NP3 §4 rule 6 unwrap — the classifier unwraps too).
pub fn bind_token(member: &PortMember) -> String {
    unwrap_v4_mapped(member.row.laddr).to_string()
}

/// The BIND cell ink: exposed (`0.0.0.0` / `::`) bright white, loopback
/// (`127.0.0.1` / `::1`) dim, every other scope a quiet middle step.
pub fn bind_ink(exposure: &Exposure) -> Color32 {
    match exposure {
        Exposure::Wildcard => theme::INK_PRIMARY,
        Exposure::Loopback => theme::INK_DIM,
        _ => theme::INK_SUB,
    }
}

/// The PROCESS cell: the first member's process name, or the honest
/// platform-shaped degrade — a root-owned system daemon whose pid the
/// unprivileged walk hides reads `root (uid 0)`, any other unresolved
/// owner `uid <n>`, nothing at all the bare `—` (N2: never a fabricated
/// process name); a multiplicity group carries its `+N` extra-socket
/// suffix — never silently deduped.
pub fn process_cell(group: &PortGroup) -> String {
    let row = &group.members[0].row;
    let base = match row.proc_name.as_deref() {
        Some(name) => name.to_owned(),
        None => match row.uid {
            Some(0) => "root (uid 0)".to_owned(),
            Some(uid) => format!("uid {uid}"),
            None => "—".to_owned(),
        },
    };
    match group.members.len() {
        1 => base,
        n => format!("{base} +{}", n - 1),
    }
}

/// The PROCESS cell's ink: the resolved process name rides primary white;
/// every unresolved owner degrade (`root (uid 0)` / `uid <n>` / `—`)
/// rides dim ink so the caveat reads at a glance (N2).
pub fn process_ink(group: &PortGroup) -> Color32 {
    if group.members[0].row.proc_name.is_some() {
        theme::INK_PRIMARY
    } else {
        theme::INK_DIM
    }
}

/// The PID cell: the first member's pid, right-aligned dim, or the
/// honest `—` when the platform gave none.
pub fn pid_cell(group: &PortGroup) -> String {
    match group.members[0].row.pid {
        Some(pid) => pid.to_string(),
        None => "—".to_owned(),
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

/// The OPT 1 row order: the groups passing the filter, sorted by port —
/// ascending by default, the PORT header flipping it descending (stable, so
/// same-port proto ties keep the view's deterministic order).
pub fn sorted_groups<'a>(view: &'a PortsView, query: &str, desc: bool) -> Vec<&'a PortGroup> {
    let mut matched: Vec<&PortGroup> = view
        .groups
        .iter()
        .filter(|g| group_matches(g, query))
        .collect();
    if desc {
        matched.sort_by_key(|g| std::cmp::Reverse(g.lport));
    } else {
        matched.sort_by_key(|g| g.lport);
    }
    matched
}

/// The painted sort caret's three points at `x` (the PORT label's right
/// edge + gap): apex up for ascending, down for descending.
pub fn caret_points(x: f32, cy: f32, desc: bool) -> [Pos2; 3] {
    let base_y = if desc { cy - 2.0 } else { cy + 2.0 };
    let apex_y = if desc { cy + 3.0 } else { cy - 3.0 };
    [
        Pos2::new(x, base_y),
        Pos2::new(x + 6.0, base_y),
        Pos2::new(x + 3.0, apex_y),
    ]
}

/// The clickable PORT-header hit rect: the label + caret run plus a quiet
/// pad, the whole header-row band tall.
pub fn port_sort_hit_rect(header: Rect, x0: f32, port_w: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(x0 - 4.0, header.min.y),
        Vec2::new(port_w + 6.0 + 6.0 + 8.0, COLS_H),
    )
}

/// N2: the toolbar filter box's rect — right-anchored in its dedicated
/// strip, vertically centred; `None` when the body is too narrow to host
/// it without clipping (degrade, never overlap).
pub fn filter_box_rect(toolbar: Rect) -> Option<Rect> {
    let x = toolbar.max.x - ROW_PAD_X - FILTER_W;
    if x < toolbar.min.x + FILTER_MIN_X {
        return None;
    }
    Some(Rect::from_min_size(
        Pos2::new(x, toolbar.center().y - FILTER_H / 2.0),
        Vec2::new(FILTER_W, FILTER_H),
    ))
}

/// Renders the PORTS tab body into `rect`: the dedicated toolbar filter
/// strip (N2) → the pinned OPT 1 header row (sortable PORT) → the grouped
/// rows in a real vertical scroll viewport (or the honest `NO LISTENER`
/// zero). `view` is the per-frame [`PortsView`](ott_core::net_ports::PortsView);
/// the query and the sort direction ride the shared
/// [`GlobalNetworkState`].
pub fn render_ports_tab(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut GlobalNetworkState,
    view: &PortsView,
) {
    if rect.width() <= 0.0 || rect.height() < TOOLBAR_H + COLS_H + ROW_PITCH {
        return;
    }
    let toolbar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), TOOLBAR_H));
    paint_toolbar(ui, toolbar, state);
    let header = Rect::from_min_size(
        Pos2::new(rect.min.x, toolbar.max.y),
        Vec2::new(rect.width(), COLS_H),
    );
    paint_header(ui, header, state);
    let body = Rect::from_min_max(
        Pos2::new(rect.min.x, header.max.y),
        Pos2::new(rect.max.x, rect.max.y),
    );
    let query = state.ports_query().to_owned();
    let rows = sorted_groups(view, &query, state.ports_sort_desc());
    paint_rows(ui, body, &rows);
}

/// The pinned header row: bold white `PORT` + the painted sort caret
/// (click = toggle direction) · dim `PROTO` / `BIND` / `PROCESS` · dim
/// right-aligned `PID` (N2: the filter box moved up to its own toolbar
/// strip — the header row is pure column chrome).
fn paint_header(ui: &mut egui::Ui, header: Rect, state: &mut GlobalNetworkState) {
    // Owned clones: the click response below needs `&mut ui` while the
    // painted runs keep using their handles.
    let ctx_owned = ui.ctx().clone();
    let ctx = &ctx_owned;
    let painter = ui.painter().clone();
    let x0 = header.min.x + ROW_PAD_X;
    let cy = header.center().y;
    let port_font = theme::exo_bold(theme::MICRO_SIZE);
    let port_w = processes::measure(ctx, port_font.clone(), "PORT");
    label_node(ctx, "PORT");
    painter.text(
        Pos2::new(x0, cy),
        Align2::LEFT_CENTER,
        "PORT",
        port_font,
        theme::INK_PRIMARY,
    );
    let desc = state.ports_sort_desc();
    let caret_x = x0 + port_w + 6.0;
    painter.add(egui::epaint::Shape::convex_polygon(
        caret_points(caret_x, cy, desc).to_vec(),
        theme::INK_PRIMARY,
        Stroke::NONE,
    ));
    let hit = port_sort_hit_rect(header, x0, port_w);
    let resp = ui
        .allocate_rect(hit, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        state.toggle_ports_sort();
    }
    let head_font = theme::exo(theme::MICRO_SIZE);
    for (x, head) in [
        (x0 + COL_PROTO, "PROTO"),
        (x0 + COL_BIND, "BIND"),
        (x0 + COL_PROC, "PROCESS"),
    ] {
        label_node(ctx, head);
        painter.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            head,
            head_font.clone(),
            theme::INK_SUB,
        );
    }
    let pid_font = theme::exo(theme::MICRO_SIZE);
    label_node(ctx, "PID");
    painter.text(
        Pos2::new(header.max.x - ROW_PAD_X, cy),
        Align2::RIGHT_CENTER,
        "PID",
        pid_font,
        theme::INK_DIM,
    );
    painter.hline(
        (header.min.x)..=(header.max.x),
        header.max.y,
        Stroke::new(1.0, theme::GUIDE_PRIMARY),
    );
}

/// N2: the dedicated toolbar strip — the caption-free filter box,
/// right-anchored and vertically centred. The real [`egui::TextEdit`]
/// rides frameless with every egui stroke cleared inside the child Ui
/// (selecting the filter never shows a double bounding box); our own
/// crisp 1px frame paints around it — `#4D4D4D` idle, `#FFFFFF` focused.
fn paint_toolbar(ui: &mut egui::Ui, toolbar: Rect, state: &mut GlobalNetworkState) {
    let Some(box_rect) = filter_box_rect(toolbar) else {
        return;
    };
    let layer = ui.layer_id(); // F4a: the child rides the host's layer.
    let cy = box_rect.center().y;
    // The painted magnifier at the inner left (dim, quiet chrome).
    let mag = Pos2::new(box_rect.min.x + 14.0, cy);
    ui.painter().circle(
        mag,
        4.0,
        Color32::TRANSPARENT,
        Stroke::new(1.0, theme::INK_DIM),
    );
    ui.painter().line(
        vec![mag + Vec2::new(3.0, 3.0), mag + Vec2::new(7.0, 7.0)],
        Stroke::new(1.0, theme::INK_DIM),
    );
    let text_rect = Rect::from_min_size(
        Pos2::new(box_rect.min.x + 26.0, box_rect.min.y + 2.0),
        Vec2::new(FILTER_W - 32.0, FILTER_H - 4.0),
    );
    let mut child = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique("ports_filter_box"),
        egui::UiBuilder::new().layer_id(layer).max_rect(text_rect),
    );
    child.visuals_mut().widgets.inactive.bg_fill = theme::BG;
    child.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
    child.visuals_mut().widgets.active.bg_stroke = Stroke::NONE;
    child.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
    child.visuals_mut().selection.stroke = Stroke::NONE;
    let resp = child.add(
        egui::TextEdit::singleline(state.ports_query_mut())
            .font(theme::exo(theme::MICRO_SIZE))
            .hint_text("FILTER")
            .frame(egui::Frame::NONE),
    );
    // Our own crisp 1px frame — white ONLY on focus (the monochrome
    // discipline: never an accent color, just the ink ramp).
    let frame_col = if resp.has_focus() {
        theme::INK_PRIMARY
    } else {
        theme::GUIDE_PRIMARY
    };
    ui.painter().rect_stroke(
        box_rect,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, frame_col),
        eframe::egui::StrokeKind::Middle,
    );
}

/// The grouped rows: one row per `(proto, lport)` group passing the
/// filter, a crisp hairline under every row, inside a real vertical scroll
/// viewport; an empty match is the honest `NO LISTENER` zero.
fn paint_rows(ui: &mut egui::Ui, body: Rect, rows: &[&PortGroup]) {
    if rows.is_empty() {
        label_node(ui.ctx(), "NO LISTENER");
        ui.painter().text(
            Pos2::new(body.center().x, body.center().y),
            Align2::CENTER_CENTER,
            "NO LISTENER",
            theme::exo(theme::MICRO_SIZE),
            theme::INK_DIM,
        );
        return;
    }
    let layer = ui.layer_id(); // F4a: the body rides the host's layer.
    let mut body_ui = egui::Ui::new(
        ui.ctx().clone(),
        egui::Id::unique(ROWS_SCROLL_ID),
        egui::UiBuilder::new().layer_id(layer).max_rect(body),
    );
    // Zero spacing: the viewport starts exactly at the body edges.
    let prev_spacing = body_ui.spacing().item_spacing;
    body_ui.spacing_mut().item_spacing = Vec2::ZERO;
    let rule = Stroke::new(1.0, theme::GUIDE_PRIMARY);
    egui::ScrollArea::vertical()
        .id_salt(ROWS_SCROLL_ID)
        .content_margin(Margin::ZERO)
        .show(&mut body_ui, |ui| {
            let origin = ui.max_rect().min;
            // One allocation reserves the full row extent — painter-only
            // text never advances the cursor, so the viewport must.
            let content_height = rows.len() as f32 * ROW_PITCH;
            ui.allocate_rect(
                Rect::from_min_size(origin, Vec2::new(body.width(), content_height)),
                Sense::hover(),
            );
            for (i, group) in rows.iter().enumerate() {
                let y = origin.y + i as f32 * ROW_PITCH;
                paint_row(ui, body, y, group);
                ui.painter()
                    .hline((body.min.x + 1.0)..=(body.max.x - 1.0), y + ROW_PITCH, rule);
            }
        });
    body_ui.spacing_mut().item_spacing = prev_spacing;
}

/// One ledger row: crisp 12px-medium white PORT · dim PROTO · ink-graded
/// BIND · PROCESS (truncated to the PID zone; unresolved owners ride dim
/// ink — N2) · right-aligned dim PID.
fn paint_row(ui: &mut egui::Ui, body: Rect, y: f32, group: &PortGroup) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let x0 = body.min.x + ROW_PAD_X;
    let cy = y + ROW_PITCH / 2.0;
    let member = &group.members[0];
    label_node(ctx, &group.lport.to_string());
    painter.text(
        Pos2::new(x0, cy),
        Align2::LEFT_CENTER,
        group.lport.to_string(),
        theme::exo_medium(theme::LABEL_SIZE),
        theme::INK_PRIMARY,
    );
    let proto = proto_label(group.proto);
    label_node(ctx, proto);
    painter.text(
        Pos2::new(x0 + COL_PROTO, cy),
        Align2::LEFT_CENTER,
        proto,
        theme::exo(theme::TAG_SIZE),
        theme::INK_SUB,
    );
    let bind = bind_token(member);
    let bind_font = if member.exposure == Exposure::Wildcard {
        theme::exo_medium(theme::LABEL_SIZE)
    } else {
        theme::exo(theme::LABEL_SIZE)
    };
    label_node(ctx, &bind);
    painter.text(
        Pos2::new(x0 + COL_BIND, cy),
        Align2::LEFT_CENTER,
        bind,
        bind_font,
        bind_ink(&member.exposure),
    );
    let proc_font = theme::exo(theme::LABEL_SIZE);
    let pid_x = body.max.x - ROW_PAD_X;
    let proc = processes::truncate(
        ctx,
        &proc_font,
        &process_cell(group),
        (pid_x - 24.0 - (x0 + COL_PROC)).max(0.0),
    );
    label_node(ctx, &proc);
    painter.text(
        Pos2::new(x0 + COL_PROC, cy),
        Align2::LEFT_CENTER,
        proc,
        proc_font,
        process_ink(group),
    );
    let pid = pid_cell(group);
    label_node(ctx, &pid);
    painter.text(
        Pos2::new(pid_x, cy),
        Align2::RIGHT_CENTER,
        pid,
        theme::exo(theme::TAG_SIZE),
        theme::INK_DIM,
    );
}
