//! NC9 regression tests: the ledger row-hover → lens highlight seam. The
//! hovered row keys its dedup destination ([`map_2d::hover_dest_key`]), the
//! ledger's per-row hover bands write [`GlobalNetworkState::ledger_hover`],
//! and both lenses light the resolved destination through the SAME hot gate
//! the pointer rides — the whole tight cluster + the marker lock rings, with
//! every other destination stepping down to the [`map_2d::halo::FOCUS_DIM_INK`]
//! focus floor. F4b: the floor opens for ANY plottable row — an isolated
//! single-city destination pops while the rest dims (no `focus` needed). The
//! rest frame (no hover) stays byte-identical (the frozen snapshot grammar),
//! and the pointer hover still outranks the ledger row. The shared headless
//! probe harness rides the `ledger_hover_probes` sibling (line budget).

use eframe::egui::{self, Color32, Rect};

use ott_core::{GeoDbKind, GeoStatus, Proto, SocketRow, SocketState};

use super::ledger_hover_probes::{
    dot_fill, has_circle, hud_ctx, ledger_pass, lens_pass, paths_with, ring_ink,
};
use crate::{
    theme,
    widgets::global_network::{clusters, globe_3d, ledger, map_2d, GeoLabel, GlobalNetworkState},
};

/// The U3 arc tier's soft white (the `ink_tests` literal) — the resting ring
/// ink the focus floor steps down from.
const ARC_SOFT: Color32 = Color32::from_rgb(0xB8, 0xB8, 0xB8);

/// One probe row (the fixture grammar every probe rides) — v4 loopback →
/// `203.0.113.7:rport`, the given socket state, owned by `pid`.
fn row_of(state: SocketState, pid: u32, rport: u16) -> SocketRow {
    SocketRow {
        proto: Proto::Tcp,
        laddr: "127.0.0.1".parse().expect("fixture v4"),
        lport: 40000 + pid as u16,
        raddr: Some("203.0.113.7".parse().expect("fixture v4")),
        rport: Some(rport),
        state,
        uid: Some(1000),
        pid: Some(pid),
        proc_name: Some("probe".to_owned()),
    }
}

// ── The fixture ──────────────────────────────────────────────────────────────

/// Three EST rows over the design-default home (40.7°N 74°W): A + B land a
/// few px apart — one tight complete-linkage cluster on both lenses (A the
/// hub, B the micro-pinpoint) — and C lands on Tokyo, far side of the globe
/// from the home center. All one process group → the ledger's drawn order =
/// sample order.
pub(super) fn cluster_fixture() -> GlobalNetworkState {
    let rows = vec![
        row_of(SocketState::Established, 1, 443),
        row_of(SocketState::Established, 2, 8443),
        row_of(SocketState::Established, 3, 9443),
    ];
    let labels = vec![
        GeoLabel {
            cc: "US".to_owned(),
            city: Some("Albany".to_owned()),
            lat: Some(43.0),
            lon: Some(-70.0),
        },
        GeoLabel {
            cc: "US".to_owned(),
            city: Some("Boston".to_owned()),
            lat: Some(43.0),
            lon: Some(-67.0),
        },
        GeoLabel {
            cc: "JP".to_owned(),
            city: Some("Tokyo".to_owned()),
            lat: Some(35.7),
            lon: Some(139.7),
        },
    ];
    GlobalNetworkState::build("ott-hud", "josh", rows, loaded_city(), labels)
}

/// The bundled city DB's loaded status (the geo seam every plotted fixture
/// rides — the resolvable labels below need it to plot).
pub(super) fn loaded_city() -> GeoStatus {
    GeoStatus::Loaded {
        db: GeoDbKind::City,
    }
}

/// One row + one label through the build seam — the key-grammar probe.
fn key_of(state: SocketState, cc: &str, city: Option<&str>) -> Option<(String, Option<String>)> {
    let row = row_of(state, 1, 443);
    let label = GeoLabel {
        cc: cc.to_owned(),
        city: city.map(str::to_owned),
        lat: None,
        lon: None,
    };
    let mut s = GlobalNetworkState::build("h", "u", vec![row], GeoStatus::Missing, vec![label]);
    s.set_ledger_hover(Some(0));
    map_2d::hover_dest_key(&s)
}

// ── The pure key + plan-resolution seams ─────────────────────────────────────

/// NC9: the destination-key grammar — an EST row with a resolvable cc keys
/// `(cc, city)` (the city's empty-string filter rides `dest_groups`); a
/// non-EST / LOCAL / unresolved row keys nothing (the ledger-only degrade).
#[test]
fn hover_dest_key_grammar() {
    assert_eq!(
        key_of(SocketState::Established, "US", Some("Boston")),
        Some(("US".to_owned(), Some("Boston".to_owned())))
    );
    assert_eq!(
        key_of(SocketState::Established, "DE", None),
        Some(("DE".to_owned(), None))
    );
    assert_eq!(
        key_of(SocketState::Established, "DE", Some("")),
        Some(("DE".to_owned(), None)),
        "the empty city filters"
    );
    for (state, why) in [
        (SocketState::Listen, "a listener"),
        (SocketState::Udp, "a UDP row"),
        (SocketState::TimeWait, "churn"),
    ] {
        assert_eq!(key_of(state, "US", None), None, "{why} is ledger-only");
    }
    assert_eq!(
        key_of(SocketState::Established, "LOCAL", None),
        None,
        "LOCAL never keys"
    );
    assert_eq!(
        key_of(SocketState::Established, "—", None),
        None,
        "unresolved never keys"
    );
}

/// NC9: the hovered row resolves to its destination's plan entry (the
/// lens-side match), and a row whose landing falls outside the crop keys a
/// destination the plan never carries — the honest no-highlight degrade.
#[test]
fn hovered_row_resolves_to_its_plan_entry() {
    let mut state = cluster_fixture();
    let proj = map_2d::Projection::new(Rect::from_min_size(
        egui::pos2(0.0, 0.0),
        egui::vec2(720.0, 400.0),
    ));
    let plan = map_2d::arc_plan(&state, proj);
    assert_eq!(
        plan.len(),
        3,
        "the three destinations dedupe into three entries"
    );
    for (row_idx, expect_city) in [(0, "Albany"), (1, "Boston"), (2, "Tokyo")] {
        state.set_ledger_hover(Some(row_idx));
        let (cc, city) = map_2d::hover_dest_key(&state).expect("the hovered row keys");
        let idx = plan
            .iter()
            .position(|a| a.cc == cc && a.city == city)
            .expect("the plan carries the destination");
        assert_eq!(idx, row_idx, "row {row_idx} resolves to its own plan entry");
        assert_eq!(plan[idx].city.as_deref(), Some(expect_city));
    }
    // An off-crop landing (85°N > the 78° crop top) keys, but the plan never
    // carries it — the lens finds no entry and lights nothing.
    let row = row_of(SocketState::Established, 4, 443);
    let label = GeoLabel {
        cc: "NOAREA".to_owned(),
        city: None,
        lat: Some(85.0),
        lon: Some(0.0),
    };
    let mut state = GlobalNetworkState::build("h", "u", vec![row], loaded_city(), vec![label]);
    state.set_ledger_hover(Some(0));
    let plan = map_2d::arc_plan(&state, proj);
    assert!(plan.is_empty(), "the off-crop landing never joins the plan");
    let (cc, city) = map_2d::hover_dest_key(&state).expect("the row keys");
    assert!(
        plan.iter()
            .position(|a| a.cc == cc && a.city == city)
            .is_none(),
        "the off-crop row resolves to no plan entry"
    );
}

// ── The ledger-side seam ─────────────────────────────────────────────────────

/// NC9: the ledger's per-row hover bands write the shared `ledger_hover`
/// state — the pointer riding a row writes its ledger index, sweeping to
/// another row follows, and the pointer off every row clears it (the
/// multi-pass grammar: pass 1 registers the allocations, later passes ride
/// the pointer).
#[test]
fn ledger_row_bands_write_the_hover_state() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(700.0, 300.0));
    let mut state = cluster_fixture();
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    ledger_pass(&ctx, rect, vec![], &mut state); // pass 1 registers the row bands
    let rows_top = rect.min.y + ledger::CAP_H + ledger::COLS_H + 2.0;
    let band_cy =
        |drawn: usize| rows_top + drawn as f32 * ledger::ROW_PITCH + ledger::ROW_PITCH / 2.0;
    let moved = |y: f32| vec![egui::Event::PointerMoved(egui::pos2(rect.center().x, y))];
    ledger_pass(&ctx, rect, moved(band_cy(1)), &mut state);
    assert_eq!(
        state.ledger_hover(),
        Some(1),
        "the pointer on row 1 writes index 1"
    );
    ledger_pass(&ctx, rect, moved(band_cy(0)), &mut state);
    assert_eq!(state.ledger_hover(), Some(0), "sweeping to row 0 follows");
    ledger_pass(&ctx, rect, moved(rect.min.y + 4.0), &mut state);
    assert_eq!(state.ledger_hover(), None, "off every row clears the hover");
}

// ── The lens-side highlight ──────────────────────────────────────────────────

/// NC9: the 2D map lights the ledger-hovered row's destination — the hot
/// trunk (PRIMARY 2.4pt) + both cluster lock rings ride the hovered row's
/// tight cluster, the far isolated destination steps down to the
/// [`map_2d::halo::FOCUS_DIM_INK`] focus floor, and the rest frame (no
/// hover) stays clean: no hot trunk, no lock ring, the resting soft-white
/// ring tier (the frozen snapshot grammar).
#[test]
fn ledger_hover_highlights_the_map_destination() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 500.0));
    let mut state = cluster_fixture();
    let body = map_2d::lens_body(rect);
    let proj = map_2d::Projection::with_view(body, map_2d::Map2DView::default());
    let a_at = proj.project(-70.0, 43.0).expect("in crop");
    let b_at = proj.project(-67.0, 43.0).expect("in crop");
    let c_at = proj.project(139.7, 35.7).expect("in crop");

    // The rest frame: nothing hot, the far destination keeps its ring tier.
    let rest = lens_pass(&hud_ctx(), rect, vec![], false, &mut state);
    assert_eq!(
        paths_with(&rest, theme::PRIMARY, 2.4),
        0,
        "rest: no hot trunk"
    );
    assert!(
        !has_circle(&rest, b_at, 5.5, theme::PRIMARY),
        "rest: no lock ring"
    );
    assert_eq!(
        ring_ink(&rest, c_at),
        Some(ARC_SOFT),
        "rest: the soft-white ring tier"
    );

    // Hover row 1 (Boston — the cluster's micro member): the whole cluster
    // lights (the hub's trunk + both lock rings) and the far destination
    // steps down to the focus floor.
    state.set_ledger_hover(Some(1));
    let hot = lens_pass(&hud_ctx(), rect, vec![], false, &mut state);
    assert!(
        paths_with(&hot, theme::PRIMARY, 2.4) > 0,
        "the hot trunk rides PRIMARY 2.4"
    );
    assert!(
        has_circle(&hot, b_at, 5.5, theme::PRIMARY),
        "the hovered marker locks"
    );
    assert!(
        has_circle(&hot, a_at, 5.5, theme::PRIMARY),
        "the cluster member locks with it (W2's same-cluster gate)"
    );
    assert_eq!(
        ring_ink(&hot, c_at),
        Some(map_2d::halo::FOCUS_DIM_INK),
        "the far destination dims to the focus floor"
    );

    // Clearing the hover restores the rest frame exactly.
    state.set_ledger_hover(None);
    let cleared = lens_pass(&hud_ctx(), rect, vec![], false, &mut state);
    assert_eq!(
        paths_with(&cleared, theme::PRIMARY, 2.4),
        0,
        "cleared: no hot trunk"
    );
    assert_eq!(
        ring_ink(&cleared, c_at),
        Some(ARC_SOFT),
        "cleared: the ring tier returns"
    );
}

/// F4b: hovering an ISOLATED single-city row still opens the focus floor —
/// the destination carries no `focus` (the single-target grammar keeps the
/// bloom / roster away), but the row hover steps every other resting ink
/// down to the [`map_2d::halo::FOCUS_DIM_INK`] floor: the row's trunk pops
/// PRIMARY 2.4, its marker locks, the metro cluster's trunk / hub ring /
/// micro-pinpoint dim, and clearing the hover restores the rest frame
/// exactly.
#[test]
fn ledger_hover_isolated_row_opens_the_focus_floor() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 500.0));
    let mut state = cluster_fixture();
    let body = map_2d::lens_body(rect);
    let proj = map_2d::Projection::with_view(body, map_2d::Map2DView::default());
    let a_at = proj.project(-70.0, 43.0).expect("in crop");
    let b_at = proj.project(-67.0, 43.0).expect("in crop");
    let c_at = proj.project(139.7, 35.7).expect("in crop");

    // The rest frame: the isolated destination keeps its resting ring tier.
    let rest = lens_pass(&hud_ctx(), rect, vec![], false, &mut state);
    assert_eq!(
        ring_ink(&rest, c_at),
        Some(ARC_SOFT),
        "rest: the soft-white ring tier"
    );

    // Hover row 2 (Tokyo — the far ISOLATED destination): its trunk + marker
    // pop, and the metro cluster's resting ink steps down to the floor.
    state.set_ledger_hover(Some(2));
    let hot = lens_pass(&hud_ctx(), rect, vec![], false, &mut state);
    assert!(
        paths_with(&hot, theme::PRIMARY, 2.4) > 0,
        "the isolated row's trunk pops PRIMARY 2.4"
    );
    assert!(
        has_circle(&hot, c_at, 5.5, theme::PRIMARY),
        "the isolated marker locks"
    );
    assert_eq!(
        ring_ink(&hot, a_at),
        Some(map_2d::halo::FOCUS_DIM_INK),
        "the cluster hub dims to the focus floor"
    );
    assert_eq!(
        dot_fill(&hot, b_at, clusters::MICRO_R),
        Some(map_2d::halo::FOCUS_DIM_INK),
        "the cluster's micro-pinpoint dims with it"
    );
    assert_eq!(
        paths_with(&hot, map_2d::halo::FOCUS_DIM_INK, 1.0),
        1,
        "exactly the cluster's trunk rides the floor ink"
    );

    // Clearing the hover restores the rest frame exactly.
    state.set_ledger_hover(None);
    let cleared = lens_pass(&hud_ctx(), rect, vec![], false, &mut state);
    assert_eq!(
        ring_ink(&cleared, a_at),
        Some(ARC_SOFT),
        "cleared: the ring tier returns"
    );
}

/// NC9: the 3D globe rides the same synthetic hover — the hovered row's
/// near-side destination lights (hot trunk + lock ring at its projected
/// landing) and clearing restores the rest frame. A far-side destination
/// stays marker-free (the `FAR SIDE` readout carries it — the honest no-op
/// the globe's G2 grammar pins), so the hover simply never finds a near
/// entry for it.
#[test]
fn ledger_hover_highlights_the_globe_destination() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 500.0));
    let mut state = cluster_fixture();
    let body = map_2d::lens_body(rect);
    let ortho = globe_3d::Ortho::new(body, *state.globe());
    let b_at = ortho
        .project(-67.0, 43.0)
        .expect("near side from the design home");
    assert!(
        ortho.project(139.7, 35.7).is_none(),
        "Tokyo is far side from the design-default home"
    );

    let rest = lens_pass(&hud_ctx(), rect, vec![], true, &mut state);
    assert_eq!(
        paths_with(&rest, theme::PRIMARY, 2.4),
        0,
        "rest: no hot trunk"
    );
    assert!(
        !has_circle(&rest, b_at, 5.5, theme::PRIMARY),
        "rest: no lock ring"
    );

    state.set_ledger_hover(Some(1));
    let hot = lens_pass(&hud_ctx(), rect, vec![], true, &mut state);
    assert!(
        paths_with(&hot, theme::PRIMARY, 2.4) > 0,
        "the hot near-side trunk rides PRIMARY 2.4"
    );
    assert!(
        has_circle(&hot, b_at, 5.5, theme::PRIMARY),
        "the hovered marker locks on the disc"
    );

    state.set_ledger_hover(None);
    let cleared = lens_pass(&hud_ctx(), rect, vec![], true, &mut state);
    assert_eq!(
        paths_with(&cleared, theme::PRIMARY, 2.4),
        0,
        "cleared: no hot trunk"
    );
}

/// NC9: the pointer hover still outranks the ledger row — the pointer riding
/// the lens body locks its nearest target (QW5d's grammar, untouched), while
/// the ledger's hovered row lights nothing behind it (the far destination
/// keeps its resting ring tier — no focus floor opens from the stale row).
#[test]
fn pointer_hover_outranks_the_ledger_row() {
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 500.0));
    let mut state = cluster_fixture();
    // The ledger row points at Tokyo (row 2); the pointer rides the lens
    // body over the Albany marker (row 0's landing).
    state.set_ledger_hover(Some(2));
    let body = map_2d::lens_body(rect);
    let proj = map_2d::Projection::with_view(body, map_2d::Map2DView::default());
    let a_at = proj.project(-70.0, 43.0).expect("in crop");
    let c_at = proj.project(139.7, 35.7).expect("in crop");
    // One shared context: pass 1 registers the lens allocations, pass 2
    // rides the pointer (the multi-pass grammar the ledger probe pins).
    let ctx = hud_ctx();
    lens_pass(&ctx, rect, vec![], false, &mut state);
    let output = lens_pass(
        &ctx,
        rect,
        vec![egui::Event::PointerMoved(a_at)],
        false,
        &mut state,
    );
    // The pointer-locked marker rides the lock ring; the ledger row's
    // destination does not light (the pointer won the `.or` seam). A is the
    // cluster's hub, so the pointer hover still opens the cluster focus
    // (W2 + AB3 intact — the far destination dims to the focus floor).
    assert!(
        has_circle(&output, a_at, 5.5, theme::PRIMARY),
        "the pointer-locked marker lights"
    );
    assert!(
        !has_circle(&output, c_at, 5.5, theme::PRIMARY),
        "the stale ledger row never lights behind the pointer"
    );
    assert_eq!(
        ring_ink(&output, c_at),
        Some(map_2d::halo::FOCUS_DIM_INK),
        "the pointer hover keeps the full cluster-focus grammar"
    );
}
