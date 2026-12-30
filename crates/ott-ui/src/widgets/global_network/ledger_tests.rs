//! NC8 regression tests: the endpoint ledger's cells strict-fit their column
//! spans — the pathological row's long process name, u32-max pid and wide
//! `ip:port` run ellipsize inside their own columns instead of bleeding into
//! their neighbours, short tokens pass through verbatim, and no two row
//! cells' galleys overlap at any width.

use eframe::egui::{self, Rect};

use ott_core::{GeoStatus, Proto, SocketRow, SocketState};

use crate::{
    theme,
    widgets::{
        global_network::{ledger, GeoLabel, GlobalNetworkState},
        processes,
    },
};

/// The widest uncompressed IPv6 run (no `::` compression possible) — the
/// fixture's remote, long enough to overflow every ledger width verbatim.
const V6: &str = "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff";

/// The pathological one-row sheet: a 120-char process name, a u32-max pid
/// and a 45-char `ip:port` remote — every cell overflows its column. No
/// city resolves → the bare cc column at `COL_CC` (the T6b grammar).
fn pathological() -> GlobalNetworkState {
    let rows = vec![SocketRow {
        proto: Proto::Tcp,
        laddr: "0.0.0.0".parse().expect("fixture v4"),
        lport: 22,
        raddr: Some(V6.parse().expect("fixture v6")),
        rport: Some(65535),
        state: SocketState::Established,
        uid: Some(1000),
        pid: Some(u32::MAX),
        proc_name: Some("x".repeat(120)),
    }];
    let labels = vec![GeoLabel {
        cc: "US".to_owned(),
        city: None,
        lat: None,
        lon: None,
    }];
    GlobalNetworkState::build("ott-hud", "josh", rows, GeoStatus::Missing, labels)
}

/// One headless pass of [`ledger::paint_ledger`] into a child ui filling
/// `rect`; every painted text paired with its absolute galley rect (the
/// `FullOutput::shapes` probe — `t.pos` is the anchored galley's top-left).
fn painted(rect: Rect, state: &mut GlobalNetworkState) -> (egui::Context, Vec<(String, Rect)>) {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("ledger_overflow_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            ledger::paint_ledger(&child, rect, state);
        },
    );
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the testutil contract) before `output` drops.
    output.textures_delta.clear();
    let texts = output
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::epaint::Shape::Text(t) => Some((
                t.galley.text().to_owned(),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            _ => None,
        })
        .collect();
    (ctx, texts)
}

/// The `col_x` grammar over the public constants — the PROC / PID / CC /
/// REMOTE column anchors (the STATE cell right-aligns at the panel edge).
fn column_anchors(rect: Rect, cc_w: f32) -> [f32; 4] {
    let bar = rect.min.x + ledger::ROW_PAD_X + ledger::BAR_W + 8.0;
    [
        bar,
        bar + ledger::COL_PROC,
        bar + ledger::COL_PROC + ledger::COL_PID,
        bar + ledger::COL_PROC + ledger::COL_PID + cc_w,
    ]
}

/// The row band's painted cells (the ±2px tolerance the scroll probes ride).
fn row_cells(texts: &[(String, Rect)], rect: Rect) -> Vec<(String, Rect)> {
    let rows_top = rect.min.y + ledger::CAP_H + ledger::COLS_H + 2.0;
    texts
        .iter()
        .filter(|(_, r)| {
            r.center().y >= rows_top - 2.0 && r.center().y < rows_top + ledger::ROW_PITCH + 2.0
        })
        .map(|(t, r)| (t.clone(), *r))
        .collect()
}

/// One cell's NC8 pin: it ellipsized (ends with `…`), its kept run is a
/// strict prefix of the source, and its galley fits `max_w`.
fn assert_ellipsized(
    ctx: &egui::Context,
    font: &egui::FontId,
    cell: &(String, Rect),
    src: &str,
    max_w: f32,
) {
    let (text, rect) = cell;
    assert!(
        text.ends_with('…'),
        "the cell must ellipsize: {text:?} in {rect:?}"
    );
    let kept = &text[..text.len() - '…'.len_utf8()];
    assert!(
        src.starts_with(kept),
        "the kept run {kept:?} is not a prefix of {src:?}"
    );
    assert!(
        processes::measure(ctx, font.clone(), text) <= max_w + 0.5,
        "the cell overruns its {max_w}px column: {text:?}"
    );
}

/// The no-bleed invariant: no two cells' galleys overlap in both axes.
fn assert_disjoint(cells: &[(String, Rect)]) {
    for (i, (a, ra)) in cells.iter().enumerate() {
        for (b, rb) in &cells[i + 1..] {
            let x_over = ra.max.x > rb.min.x + 0.5 && rb.max.x > ra.min.x + 0.5;
            let y_over = ra.max.y > rb.min.y + 0.5 && rb.max.y > ra.min.y + 0.5;
            assert!(!(x_over && y_over), "row cells bleed: {a:?} vs {b:?}");
        }
    }
}

/// NC8: every ledger cell ellipsizes inside its column span — the
/// pathological row's proc name / pid / address never paint verbatim nor
/// cross the next column's anchor, the short cc/state tokens pass through,
/// and the five row cells' galleys stay pairwise disjoint.
#[test]
fn ledger_cells_ellipsis_fit_their_columns() {
    // The MIN_W floor: the narrowest table the ledger paints — every
    // column squeezed to its budget, the fixture's overruns forced.
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(360.0, 300.0));
    let mut state = pathological();
    let (ctx, texts) = painted(rect, &mut state);
    let cell_font = theme::exo(theme::TAG_SIZE);
    let cc_w = ledger::cc_column(&ctx, rect, state.rows()).unwrap_or(ledger::COL_CC);
    assert_eq!(cc_w, ledger::COL_CC, "no city → the bare cc column");
    let xs = column_anchors(rect, cc_w);
    let row = row_cells(&texts, rect);
    assert_eq!(
        row.len(),
        5,
        "the row paints exactly its five cells: {row:?}"
    );
    let at = |x: f32| row.iter().find(|(_, r)| (r.min.x - x).abs() < 0.5);

    // PROC / PID: the overruns ellipsize inside their columns and stop at
    // the next anchor.
    let proc_cell = at(xs[0]).cloned().expect("the PROC cell");
    let proc_font = theme::exo_medium(theme::LABEL_SIZE);
    assert_ellipsized(
        &ctx,
        &proc_font,
        &proc_cell,
        &"x".repeat(120),
        ledger::COL_PROC,
    );
    assert!(
        proc_cell.1.max.x <= xs[1] + 0.5,
        "the PROC cell bleeds into PID: {:?}",
        proc_cell.1
    );
    let pid_cell = at(xs[1]).cloned().expect("the PID cell");
    assert_ellipsized(&ctx, &cell_font, &pid_cell, "4294967295", ledger::COL_PID);
    assert!(
        pid_cell.1.max.x <= xs[2] + 0.5,
        "the PID cell bleeds into CC: {:?}",
        pid_cell.1
    );

    // CC: the fitting bare token passes through verbatim inside the column.
    let cc = at(xs[2]).cloned().expect("the CC cell");
    assert_eq!(cc.0, "US", "the fitting token passes through verbatim");
    assert!(
        cc.1.max.x <= xs[3] + 0.5,
        "the CC cell bleeds into REMOTE: {:?}",
        cc.1
    );

    // REMOTE: the 45-char address ellipsizes and stops hard at the STATE
    // token's drawn left edge — the no-bleed bound the painter computes.
    let addr = at(xs[3]).cloned().expect("the REMOTE cell");
    let state_right = rect.max.x - ledger::ROW_PAD_X;
    let st = row
        .iter()
        .find(|(_, r)| (r.max.x - state_right).abs() < 0.5)
        .cloned()
        .expect("the STATE cell");
    let addr_src = format!("{V6}:65535");
    assert_ellipsized(
        &ctx,
        &cell_font,
        &addr,
        &addr_src,
        state_right - st.1.width() - xs[3],
    );
    assert!(
        addr.1.max.x <= st.1.min.x + 0.5,
        "the address bleeds into STATE: {:?} vs {:?}",
        addr.1,
        st.1
    );

    // The no-bleed invariant: the five cells' galleys stay pairwise disjoint.
    assert_disjoint(&row);
}
