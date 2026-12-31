//! NC9 / Q2 regression tests: the ledger row-hover → lens highlight seam
//! driven END-TO-END through [`render_body`] — the one harness the seam-level
//! pins in `ledger_hover_tests` deliberately skip. Those test the two halves
//! in isolation (the ledger's bands write `ledger_hover`; a lens resolves it
//! to the arc + marker); nothing there ties them together, so a paint-order
//! regression (the lens painting AHEAD of the ledger, reading a stale hover)
//! or a row-indexing slip (the drawn position written instead of the row
//! index) would stay green while live usage broke.
//!
//! Every test here rides the REAL column layout + a synthetic `PointerMoved`
//! over a ledger row and asserts the lens output — the closest headless
//! witness of the live pop-out path (`render_hub` → `render_body`). The
//! covered grammar:
//!
//! - **Metro cluster, 2D map:** hovering a cluster member's row lights the
//!   whole tight cluster (the hub trunk + both lock rings) and steps the far
//!   isolated destination down to the [`map_2d::halo::FOCUS_DIM_INK`] floor.
//! - **Isolated row, 2D map (F4b):** hovering an isolated single-city row
//!   still opens the focus floor — the row's trunk + marker pop while the
//!   metro cluster's resting ink steps down (no `focus` needed).
//! - **3D globe:** the same synthetic hover lights the near-side landing.
//! - **Filtered rows:** a process filter dims every row; the hovered (dimmed)
//!   row STILL lights its destination — hover outranks the filter's
//!   dim-not-hide dimming.
//! - **Display order ≠ row index:** the ledger reorders rows into process
//!   groups (count-desc), so the drawn band position differs from the sample
//!   index; the hover band must write the ROW index (and key that row's
//!   destination), never the drawn position.
//! - **The live modal backdrop:** the pop-out rides `show_detail_shell` →
//!   `paint_modal`, whose full-screen `Sense::click()` backdrop is the one
//!   widget the `render_body`-level pins skip — a pin drives the real modal
//!   chrome + backdrop + content in one frame and proves the hover survives.
//! - **The CentralPanel host (F4a):** the live app hosts the shell inside a
//!   panel — the ledger's `Ui::new` scroll body must inherit the host's
//!   layer or it drops to `LayerId::background()` under the backdrop.
//!
//! The shared headless probe harness (the column geometry, the pipeline
//! passes, the shape probes) rides the `ledger_hover_probes` sibling.

use std::cell::Cell;

use eframe::egui::{self, pos2, Rect, Vec2};

use ott_core::{DetailWindowMode, Proto, SocketRow, SocketState};

use crate::{
    theme,
    widgets::{
        detail_shell::{show_detail_shell, ShellSpec},
        global_network::{
            globe_3d,
            ledger_hover_probes::{
                band_cy, columns, has_circle, hover_row, hud_ctx, ledger_pass, paths_with, ring_ink,
            },
            ledger_hover_tests::{cluster_fixture, loaded_city},
            map_2d, GeoLabel, GlobalNetworkState, LensMode, TITLE,
        },
    },
};

// ── The metro cluster, 2D map, end-to-end ────────────────────────────────────

/// Q2: hovering a metro cluster MEMBER's ledger row lights the WHOLE cluster
/// on the 2D map through the full pipeline — the hub trunk rides PRIMARY 2.4,
/// both the hovered member AND its cluster hub carry the lock ring (W2's
/// same-cluster gate), and the far isolated destination steps down to the
/// focus floor (AB3). This is the seam-level map pin re-driven end-to-end:
/// the ledger's row band, the row-index write and the lens resolve all ride
/// one frame.
#[test]
fn ledger_row_hover_lights_the_map_cluster_end_to_end() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let mut state = cluster_fixture();
    let (left, right) = columns(rect);
    let (out, hover) = hover_row(rect, right, 1, &mut state);
    assert_eq!(
        hover,
        Some(1),
        "the pointer on drawn row 1 writes its row index"
    );
    // Aim through the ACTUAL left-column lens body (a layout drift fails here).
    let proj = map_2d::Projection::with_view(map_2d::lens_body(left), map_2d::Map2DView::default());
    let a_at = proj.project(-70.0, 43.0).expect("Albany in crop");
    let b_at = proj.project(-67.0, 43.0).expect("Boston in crop");
    let c_at = proj.project(139.7, 35.7).expect("Tokyo in crop");
    assert!(
        paths_with(&out, theme::PRIMARY, 2.4) > 0,
        "the hot trunk rides PRIMARY 2.4"
    );
    assert!(
        has_circle(&out, b_at, 5.5, theme::PRIMARY),
        "the hovered member's marker locks"
    );
    assert!(
        has_circle(&out, a_at, 5.5, theme::PRIMARY),
        "the cluster hub locks with its member (W2's same-cluster gate)"
    );
    assert_eq!(
        ring_ink(&out, c_at),
        Some(map_2d::halo::FOCUS_DIM_INK),
        "the far isolated destination dims to the focus floor"
    );
}

// ── The isolated row, end-to-end (F4b) ───────────────────────────────────────

/// F4b: hovering an ISOLATED single-city row through the full pipeline —
/// the row's trunk + lock ring pop while the metro cluster's resting ink
/// steps down to the focus floor: the floor opens for ANY plottable row,
/// not only the multi-city cluster hovers (AB3's gap, closed end-to-end).
#[test]
fn ledger_row_hover_isolated_destination_pops_end_to_end() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let mut state = cluster_fixture();
    let (left, right) = columns(rect);
    let (out, hover) = hover_row(rect, right, 2, &mut state);
    assert_eq!(
        hover,
        Some(2),
        "the pointer on drawn row 2 writes its row index"
    );
    let proj = map_2d::Projection::with_view(map_2d::lens_body(left), map_2d::Map2DView::default());
    let a_at = proj.project(-70.0, 43.0).expect("Albany in crop");
    let c_at = proj.project(139.7, 35.7).expect("Tokyo in crop");
    assert!(
        paths_with(&out, theme::PRIMARY, 2.4) > 0,
        "the isolated row's trunk pops PRIMARY 2.4"
    );
    assert!(
        has_circle(&out, c_at, 5.5, theme::PRIMARY),
        "the isolated marker locks"
    );
    assert_eq!(
        ring_ink(&out, a_at),
        Some(map_2d::halo::FOCUS_DIM_INK),
        "the metro cluster dims to the focus floor"
    );
}

// ── The 3D globe, end-to-end ──────────────────────────────────────────────────

/// Q2: the 3D globe rides the SAME synthetic hover — hovering the cluster
/// member's row lights its near-side landing (the hot trunk + the lock ring at
/// the projected marker) through the full pipeline. The far-side Tokyo stays
/// marker-free (the `FAR SIDE` readout carries it — the honest no-op the G2
/// grammar pins), so the hover simply never finds a near entry for it.
#[test]
fn ledger_row_hover_lights_the_globe_end_to_end() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let mut state = cluster_fixture();
    state.set_lens_mode(LensMode::Globe3D);
    let (left, right) = columns(rect);
    let (out, hover) = hover_row(rect, right, 1, &mut state);
    assert_eq!(
        hover,
        Some(1),
        "globe: the pointer on drawn row 1 writes its row index"
    );
    assert!(
        paths_with(&out, theme::PRIMARY, 2.4) > 0,
        "globe: the hot near-side trunk rides PRIMARY 2.4"
    );
    let ortho = globe_3d::Ortho::new(map_2d::lens_body(left), *state.globe());
    let b_at = ortho
        .project(-67.0, 43.0)
        .expect("Boston near side from the design home");
    assert!(
        has_circle(&out, b_at, 5.5, theme::PRIMARY),
        "globe: the hovered marker locks on the disc"
    );
}

// ── Filtered rows, end-to-end ────────────────────────────────────────────────

/// Q2: a process filter dims every row (dim-not-hide), but the hovered
/// (filtered-out) row STILL lights its destination through the full pipeline —
/// hover is the explicit pointer intent and outranks the filter's dimming (the
/// `arc_style` hot gate). The ledger meta reports `0 of 3 rows` while the
/// filter is active; the lens highlight is unaffected.
#[test]
fn filtered_row_hover_still_lights_the_lens_end_to_end() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let mut state = cluster_fixture();
    // A process NO row has → every row is filtered out (dimmed, never hidden).
    state.set_process(Some("nonexistent"));
    assert!(state.filters().is_active(), "the fixture filter is active");
    let (left, right) = columns(rect);
    let (out, hover) = hover_row(rect, right, 1, &mut state);
    assert_eq!(
        hover,
        Some(1),
        "filtered: the pointer on row 1 writes the hover"
    );
    assert!(
        paths_with(&out, theme::PRIMARY, 2.4) > 0,
        "filtered: the hovered (dimmed) row still lights the lens — hover outranks the filter dim"
    );
    let proj = map_2d::Projection::with_view(map_2d::lens_body(left), map_2d::Map2DView::default());
    let b_at = proj.project(-67.0, 43.0).expect("in crop");
    assert!(
        has_circle(&out, b_at, 5.5, theme::PRIMARY),
        "filtered: the hovered marker locks"
    );
}

// ── Display order ≠ row index ────────────────────────────────────────────────

/// One ledger row over a given process + destination (the multi-group
/// fixture's grammar — `row_of` hardcodes one process, this rides a named one).
fn named_row(pid: u32, proc: &str, rport: u16) -> SocketRow {
    SocketRow {
        proto: Proto::Tcp,
        laddr: "127.0.0.1".parse().expect("fixture v4"),
        lport: 40000 + pid as u16,
        raddr: Some("203.0.113.7".parse().expect("fixture v4")),
        rport: Some(rport),
        state: SocketState::Established,
        uid: Some(1000),
        pid: Some(pid),
        proc_name: Some(proc.to_owned()),
    }
}

/// Q2: the ledger reorders rows into process groups (count-desc, first-
/// appearance tiebreak), so the DRAWN band position differs from the sample /
/// row index. Hovering a drawn band must write the ROW index and key THAT
/// row's destination — never the drawn position (the `state.rows()` vs
/// filtered/sorted-display-index hint). Fixture: `zeta`→London (1 row),
/// `alpha`→Paris + `alpha`→Berlin (2 rows) → the `alpha` group draws first,
/// so drawn order = [row1 (Paris), row2 (Berlin), row0 (London)].
#[test]
fn multi_group_display_order_keys_the_right_row() {
    let rows = vec![
        named_row(11, "zeta", 443),
        named_row(22, "alpha", 8443),
        named_row(33, "alpha", 9443),
    ];
    let labels = vec![
        GeoLabel {
            cc: "GB".to_owned(),
            city: Some("London".to_owned()),
            lat: Some(51.5),
            lon: Some(-0.1),
        },
        GeoLabel {
            cc: "FR".to_owned(),
            city: Some("Paris".to_owned()),
            lat: Some(48.85),
            lon: Some(2.35),
        },
        GeoLabel {
            cc: "DE".to_owned(),
            city: Some("Berlin".to_owned()),
            lat: Some(52.5),
            lon: Some(13.4),
        },
    ];
    let mut state = GlobalNetworkState::build("h", "u", rows, loaded_city(), labels);
    // Pin the drawn order the groups() produces (alpha's 2 rows before zeta's 1).
    let order: Vec<usize> = state.groups().into_iter().flat_map(|g| g.rows).collect();
    assert_eq!(order, vec![1, 2, 0], "alpha(2 rows) draws before zeta(1)");
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(700.0, 300.0));
    let ctx = hud_ctx();
    ledger_pass(&ctx, rect, vec![], &mut state); // pass 1 registers the bands
    let moved = |drawn: usize| {
        vec![egui::Event::PointerMoved(pos2(
            rect.center().x,
            band_cy(rect, drawn),
        ))]
    };
    // Hover drawn 0 (= row1, Paris): must write ROW index 1, key (FR, Paris).
    ledger_pass(&ctx, rect, moved(0), &mut state);
    assert_eq!(
        state.ledger_hover(),
        Some(1),
        "drawn 0 writes ROW index 1, not drawn 0"
    );
    assert_eq!(
        map_2d::hover_dest_key(&state),
        Some(("FR".to_owned(), Some("Paris".to_owned()))),
        "the hovered row keys Paris"
    );
    // Hover drawn 2 (= row0, London): must write ROW index 0, key (GB, London).
    ledger_pass(&ctx, rect, moved(2), &mut state);
    assert_eq!(state.ledger_hover(), Some(0), "drawn 2 writes ROW index 0");
    assert_eq!(
        map_2d::hover_dest_key(&state),
        Some(("GB".to_owned(), Some("London".to_owned()))),
        "the hovered row keys London"
    );
}

// ── The live modal path (Q2 adversarial re-check) ────────────────────────────

/// Q2 adversarial re-check: the LIVE pop-out rides `show_detail_shell` →
/// `paint_modal` (Auto → InlineModal at ≥1000×700), which allocates a
/// full-screen `Sense::click()` backdrop BEFORE the content — the one widget
/// the `render_body`-level pins above deliberately skip. If that backdrop
/// blocked the ledger's `Sense::hover()` bands, row hover would be dead in
/// live use while every pin here stayed green. This drives the REAL modal
/// chrome + backdrop + content in one frame and asserts the hover write and
/// the lens highlight survive it (egui 0.38 hover model: a hover-only widget
/// is hovered when it sits ABOVE the topmost interactive widget under the
/// pointer — the bands are allocated after the backdrop, so they win).
#[test]
fn modal_backdrop_does_not_block_the_ledger_hover() {
    let screen = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let mut state = cluster_fixture();
    let spec = ShellSpec {
        mode: DetailWindowMode::Auto,
        title: TITLE,
        meta: "",
        panel_size: Vec2::new(1280.0, 760.0),
        id: "global_net",
    };
    let ctx = hud_ctx();
    let content = Cell::new(Rect::ZERO);
    let mut run = |events: Vec<egui::Event>| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                show_detail_shell(ui, screen, &spec, &mut |ui, rect| {
                    content.set(rect);
                    crate::widgets::global_network::render_body(
                        ui,
                        rect,
                        &mut state,
                        &crate::widgets::geo_install::GeoDbView::default(),
                    );
                });
            },
        );
        out.textures_delta.clear();
        out
    };
    run(vec![]); // pass 1: register the bands under the backdrop
    let (left, right) = columns(content.get());
    let out = run(vec![egui::Event::PointerMoved(pos2(
        right.center().x,
        band_cy(right, 1),
    ))]);
    assert_eq!(
        state.ledger_hover(),
        Some(1),
        "the modal backdrop must not block the ledger's hover bands"
    );
    let proj = map_2d::Projection::with_view(map_2d::lens_body(left), map_2d::Map2DView::default());
    let b_at = proj.project(-67.0, 43.0).expect("Boston in crop");
    assert!(
        paths_with(&out, theme::PRIMARY, 2.4) > 0,
        "the hot trunk rides PRIMARY 2.4 through the modal"
    );
    assert!(
        has_circle(&out, b_at, 5.5, theme::PRIMARY),
        "the hovered marker locks through the modal"
    );
}

// ── The CentralPanel host (F4a) ──────────────────────────────────────────────

/// F4a regression: the live app hosts every detail shell inside a real
/// panel — a `Ui::new` scroll body that omits `.layer_id(...)` drops to
/// `LayerId::background()`, UNDER the modal's active layer, where the
/// full-screen `Sense::click()` backdrop sits above the ledger's hover
/// bands and swallows the hover (egui 0.38 hover model: a hover-only
/// widget only wins when it sits above the topmost interactive widget
/// under the pointer). This pin drives the REAL hosting chain —
/// `CentralPanel` → `show_detail_shell` → `render_body` — and asserts the
/// row hover still writes through it.
#[test]
fn central_panel_hosted_shell_keeps_the_ledger_hover_alive() {
    let screen = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let mut state = cluster_fixture();
    let spec = ShellSpec {
        mode: DetailWindowMode::Auto,
        title: TITLE,
        meta: "",
        panel_size: Vec2::new(1280.0, 760.0),
        id: "global_net",
    };
    let ctx = hud_ctx();
    let content = Cell::new(Rect::ZERO);
    let mut run = |events: Vec<egui::Event>| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    show_detail_shell(ui, screen, &spec, &mut |ui, rect| {
                        content.set(rect);
                        crate::widgets::global_network::render_body(
                            ui,
                            rect,
                            &mut state,
                            &crate::widgets::geo_install::GeoDbView::default(),
                        );
                    });
                });
            },
        );
        out.textures_delta.clear();
        out
    };
    run(vec![]); // pass 1: register the bands under the backdrop
    let (left, right) = columns(content.get());
    let out = run(vec![egui::Event::PointerMoved(pos2(
        right.center().x,
        band_cy(right, 1),
    ))]);
    assert_eq!(
        state.ledger_hover(),
        Some(1),
        "the CentralPanel-hosted shell must keep the ledger hover alive (the layer_id fix)"
    );
    let proj = map_2d::Projection::with_view(map_2d::lens_body(left), map_2d::Map2DView::default());
    let b_at = proj.project(-67.0, 43.0).expect("Boston in crop");
    assert!(
        paths_with(&out, theme::PRIMARY, 2.4) > 0,
        "the hot trunk rides PRIMARY 2.4 through the CentralPanel host"
    );
    assert!(
        has_circle(&out, b_at, 5.5, theme::PRIMARY),
        "the hovered marker locks through the CentralPanel host"
    );
}
