//! U1 scroll-viewport contract tests: the endpoint ledger's pure row
//! budget ([`ledger_viewport`](super::ledger::ledger_viewport) — pinned
//! header above, rows running to the panel bottom, every row
//! scroll-reachable) and the two headless paint probes proving overflowing
//! lists render inside a real scroll viewport: no truncated rows, no
//! `TALLER VIEWPORT` drop-guard note, and every row's clip riding the
//! viewport band.

use eframe::egui::{self, Rect};

use ott_core::{GeoResolver, MockGeoDb, Proto, SocketRow, SocketState};

use crate::widgets::global_network::{
    ledger::{self, ROW_PITCH},
    ports, resolve_geo_labels, GlobalNetworkState,
};

/// The r2 ledger column at 1280×760 (≈433px body height, the QW4b sheet).
fn ledger_rect() -> Rect {
    Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(700.0, 433.0))
}

/// The 66-row busy-host sheet (the `v3_preview` fixture, inlined): the mock
/// table cloned with fresh ports until 66 rows, geo re-resolved through the
/// mock DB (unknown IPs degrade to `—`, the honest miss).
fn busy_state() -> GlobalNetworkState {
    let base = GlobalNetworkState::mock();
    let seed: Vec<SocketRow> = base.rows().iter().map(|r| r.row.clone()).collect();
    let mut rows = seed.clone();
    while rows.len() < 66 {
        let mut row = seed[rows.len() % seed.len()].clone();
        row.lport = row.lport.wrapping_add(rows.len() as u16 * 3 + 1);
        row.rport = row.rport.map(|p| p.wrapping_add(rows.len() as u16 * 7 + 1));
        rows.push(row);
    }
    let mut resolver = GeoResolver::with_backend(Box::new(MockGeoDb::standard()));
    let geo = resolver.status().clone();
    let labels = resolve_geo_labels(&rows, &mut resolver);
    GlobalNetworkState::build("ott-hud", "josh", rows, geo, labels)
}

/// One headless pass of `paint` into a child ui filling `rect`; the full
/// text of every painted text shape paired with its clip rect (the
/// `FullOutput::shapes` probe — painter text never reaches the widget tree,
/// so shapes are the only headless witness of what got painted, clipped
/// rows included).
fn painted(rect: Rect, mut paint: impl FnMut(&mut egui::Ui)) -> Vec<(String, Rect)> {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    let input = egui::RawInput {
        screen_rect: Some(rect),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let mut child = egui::Ui::new(
            ui.ctx().clone(),
            egui::Id::unique("scroll_probe"),
            egui::UiBuilder::new().max_rect(rect),
        );
        paint(&mut child);
    });
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the testutil contract) before `output` drops.
    output.textures_delta.clear();
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(t) => Some((t.galley.text().to_owned(), clipped.clip_rect)),
            _ => None,
        })
        .collect()
}

// ── The pure ledger viewport seam ───────────────────────────────────────────

/// U1 + Q4: overflow scrolls to the panel bottom — the 66-row stack
/// overflows the r2 band (every row is a wheel away) and the viewport spans
/// the pinned header to the bottom inset (the Q4-retired footnote block no
/// longer reserves a band).
#[test]
fn ledger_viewport_overflow_runs_to_the_panel_bottom() {
    let rect = ledger_rect();
    let vp = ledger::ledger_viewport(rect, 66);
    let rows_top = rect.min.y + ledger::CAP_H + ledger::COLS_H + 2.0;
    assert_eq!(
        vp.viewport.min.y, rows_top,
        "the column header stays pinned"
    );
    assert_eq!(
        vp.viewport.max.y,
        rect.max.y - 2.0,
        "overflow runs to the panel bottom inset"
    );
    assert_eq!(vp.content_height, 66.0 * ROW_PITCH);
    assert!(
        vp.content_height > vp.viewport.height(),
        "66 rows must overflow the r2 band — scrolling carries them"
    );
}

/// U1: the sparse case keeps the PA5 trailing grammar — the viewport hugs
/// the stack (nothing to scroll).
#[test]
fn ledger_viewport_sparse_trails_the_stack() {
    let rect = ledger_rect();
    let vp = ledger::ledger_viewport(rect, 10);
    let rows_top = rect.min.y + ledger::CAP_H + ledger::COLS_H + 2.0;
    assert_eq!(vp.viewport.min.y, rows_top);
    assert_eq!(vp.viewport.height(), vp.content_height);
}

/// Degenerate rects clamp instead of inverting — the viewport collapses to
/// the empty stack head (the QW4b no-slot-fits branch), never flipping
/// above its own top edge.
#[test]
fn ledger_viewport_degenerate_clamps() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(700.0, 30.0));
    let vp = ledger::ledger_viewport(rect, 66);
    assert!(
        vp.viewport.max.y >= vp.viewport.min.y,
        "the viewport never inverts"
    );
    assert_eq!(
        vp.viewport.height(),
        0.0,
        "no band fits — the viewport collapses"
    );
}

// ── The headless paint probes ───────────────────────────────────────────────

/// U1: the 66-row ledger paints every row inside the scroll viewport — the
/// `+N MORE ROWS · TALLER VIEWPORT` note is gone, no row is truncated, the
/// pinned chrome (caption / column header) survives, every row's clip
/// rides the viewport band, and the Q4-retired footnotes stay gone.
#[test]
fn ledger_paints_every_row_inside_the_scroll_viewport() {
    let mut state = busy_state();
    let rect = ledger_rect();
    let vp = ledger::ledger_viewport(rect, state.rows().len());
    let texts = painted(rect, |ui| ledger::paint_ledger(ui, rect, &mut state));
    let all: Vec<&str> = texts.iter().map(|(t, _)| t.as_str()).collect();
    assert!(
        !all.iter().any(|t| t.contains("TALLER VIEWPORT")),
        "the drop-guard note must be retired, got: {all:?}"
    );
    for row in state.rows() {
        let addr = match (row.row.raddr, row.row.rport) {
            (Some(ip), Some(port)) => format!("{ip}:{port}"),
            _ => format!("{}:{}", row.row.laddr, row.row.lport),
        };
        let Some((_, clip)) = texts.iter().find(|(t, _)| *t == addr) else {
            panic!("row {addr:?} never painted — the list truncated");
        };
        assert!(
            clip.min.y >= vp.viewport.min.y - 2.0 && clip.max.y <= vp.viewport.max.y + 2.0,
            "row {addr:?} escapes the scroll viewport clip: {clip:?}"
        );
    }
    // The pinned chrome survives the scroll split.
    assert!(all.contains(&ledger::LEDGER_CAP));
    assert!(all.contains(&"REMOTE ADDR : PORT"));
    // Q4: the ledger ends cleanly — the OWNERSHIP / GEO / CHURN footnote
    // block is retired with the header chips.
    for retired in ["OWNERSHIP", "GEO", "CHURN"] {
        assert!(
            !all.iter().any(|t| t.starts_with(retired)),
            "the retired {retired:?} footnote must stay gone: {all:?}"
        );
    }
}

/// The 63-row busy-host PORTS fixture: 60 unique-port TCP listeners (every
/// fourth one left unresolved — the honest `— (uid …)` degrade) plus three
/// unconnected UDP rows.
fn ports_busy_view() -> ott_core::net_ports::PortsView {
    let mut rows: Vec<SocketRow> = Vec::new();
    for i in 0..60u32 {
        let owned = i % 4 != 3;
        rows.push(SocketRow {
            proto: Proto::Tcp,
            laddr: if i % 3 == 0 {
                "0.0.0.0".parse().expect("fixture v4")
            } else {
                "127.0.0.1".parse().expect("fixture v4")
            },
            lport: 8000 + i as u16,
            raddr: None,
            rport: None,
            state: SocketState::Listen,
            uid: Some(1000),
            pid: owned.then_some(2000 + i),
            proc_name: owned.then(|| format!("svc{i:02}")),
        });
    }
    for (addr, port) in [("224.0.0.251", 5353u16), ("0.0.0.0", 5355), ("::", 546)] {
        rows.push(SocketRow {
            proto: Proto::Udp,
            laddr: addr.parse().expect("fixture udp addr"),
            lport: port,
            raddr: None,
            rport: None,
            state: SocketState::Udp,
            uid: Some(0),
            pid: None,
            proc_name: None,
        });
    }
    ott_core::net_ports::build_ports_view(&rows, &[])
}

/// U1 + W2: the PORTS tab paints every matched group inside the scroll
/// viewport — the OPT 1 declutter retired the census strip / bind-scope +
/// IANA chips / `STATE` column / pinned footnote, the sortable header row
/// survives, and every group's cells paint with their clips riding the
/// body band below the pinned header.
#[test]
fn ports_paints_every_group_inside_the_scroll_viewport() {
    let view = ports_busy_view();
    let mut state = GlobalNetworkState::mock();
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1240.0, 690.0));
    let texts = painted(rect, |ui| {
        ports::render_ports_tab(ui, rect, &mut state, &view)
    });
    let all: Vec<&str> = texts.iter().map(|(t, _)| t.as_str()).collect();
    assert!(
        !all.iter().any(|t| t.contains("NO LISTENER")),
        "63 groups must never read as the empty zero"
    );
    // W2: the retired census / chips / STATE column / footnote stay gone.
    for retired in [
        "SOCKETS",
        "BIND SCOPE",
        "WELL-KNOWN",
        "REGISTERED",
        "DYNAMIC",
        "SEARCH",
        "LISTEN",
        "UDP · UNCONN",
        "DISPLAY ONLY",
    ] {
        assert!(
            !all.iter().any(|t| t.contains(retired)),
            "the retired {retired:?} chrome must stay gone: {all:?}"
        );
    }
    // The OPT 1 header row survives.
    for head in ["PORT", "PROTO", "BIND", "PROCESS", "PID"] {
        assert!(
            all.contains(&head),
            "the {head:?} header must paint: {all:?}"
        );
    }
    // Every group's cells paint inside the body band (below the N2
    // toolbar strip + the pinned header).
    let body_top = ports::TOOLBAR_H + ports::COLS_H;
    for group in &view.groups {
        let port = group.lport.to_string();
        let proto = ports::proto_label(group.proto).to_owned();
        let proc = ports::process_cell(group);
        let pid = ports::pid_cell(group);
        for cell in [&port, &proto, &proc, &pid] {
            let hits: Vec<&(String, Rect)> = texts.iter().filter(|(t, _)| t == cell).collect();
            assert!(!hits.is_empty(), "cell {cell:?} never painted — truncated");
            for (_, clip) in hits {
                assert!(
                    clip.min.y >= body_top - 2.0 && clip.max.y <= rect.max.y + 2.0,
                    "cell {cell:?} escapes the body band: {clip:?}"
                );
            }
        }
    }
}
