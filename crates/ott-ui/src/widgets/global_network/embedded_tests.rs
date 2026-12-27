//! GN6 unit tests: the compact embedded dashboard lens — the count
//! readout grammar, the geo-hit → CC-label mapping, the measure-then-layout
//! drop guards, the pop-out trigger click/cursor contract, the degenerate
//! rect guard and the `refresh_sample` shared-state swap.

use eframe::egui::{self, Pos2, Rect};

use ott_core::{GeoHit, GeoResolver, GeoStatus, MockGeoDb, MockSocketProvider, SocketProvider};

use crate::widgets::{
    global_network::{
        embedded, geo_labels, map_2d, resolve_geo_labels, GeoLabel, GlobalNetworkState, LensMode,
        LOCAL, UNRESOLVED,
    },
    testutil::cursor_icon_at,
};

/// The deterministic E15 §6 mock sheet.
fn mock() -> GlobalNetworkState {
    GlobalNetworkState::mock()
}

fn layout_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    ctx
}

// ── GN6: the embedded dashboard lens ──────────────────────────────────────

/// GN6: the compact count readout grammar — `EST · LIS · UDP` hero legs,
/// plus `TW` only while TIME_WAIT rows are present (the r2 churn-demo
/// state; E15 §6 hero counts).
#[test]
fn embedded_counts_readout_grammar() {
    assert_eq!(
        embedded::counts_readout(&mock()),
        "EST 12 · LIS 3 · UDP 2 · TW 1"
    );
    let mut state = mock();
    state.refresh_sample(Vec::new(), GeoStatus::Missing, Vec::new());
    assert_eq!(embedded::counts_readout(&state), "EST 0 · LIS 0 · UDP 0");
}

/// GN6/T6b: the geo-hit → label mapping — LOCAL short-circuit, DB hit and
/// the honest unresolved token (E15 §3.3/§3.4); a City DB hit additionally
/// carries its city/coords through the label.
#[test]
fn geo_labels_map_hits_to_the_r2_vocabulary() {
    let hits = vec![
        GeoHit::local(),
        GeoHit::unknown(),
        GeoHit {
            cc: Some("US".to_owned()),
            city: Some("Ashburn".to_owned()),
            lat: Some(39.04),
            lon: Some(-77.49),
            local: false,
        },
    ];
    let labels = geo_labels(&hits);
    assert_eq!(
        labels.iter().map(|l| l.cc.as_str()).collect::<Vec<_>>(),
        vec![LOCAL, UNRESOLVED, "US"]
    );
    assert_eq!(labels[2].city.as_deref(), Some("Ashburn"));
    assert_eq!((labels[2].lat, labels[2].lon), (Some(39.04), Some(-77.49)));
    // The LOCAL / miss labels stay city-less (the centroid-fallback grammar).
    assert_eq!(
        labels[0],
        GeoLabel {
            cc: LOCAL.to_owned(),
            ..GeoLabel::default()
        }
    );
    assert_eq!(
        labels[1],
        GeoLabel {
            cc: UNRESOLVED.to_owned(),
            ..GeoLabel::default()
        }
    );
}

/// GN6/T4: the framing tag-rule grammar on the embedded band — the wide
/// rect carries the title + live count stat (the framing M3 guard keeps it),
/// the cramped rect drops the count cleanly, never the tag or the trigger;
/// the rule clamps left of the trigger keep-out and the body stays inside
/// the frame padding.
#[test]
fn embedded_layout_drop_guards() {
    let ctx = layout_ctx();
    let wide = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 150.0));
    let mut state = mock();
    state.set_state(Some("EST"));
    let layout = embedded::embedded_layout(&ctx, wide, &state);
    assert!(layout.counts.is_some(), "the wide rect keeps the count");
    assert_eq!(layout.rule_x0, wide.min.x);
    assert!(
        layout.rule_x1 <= layout.trigger.min.x,
        "the rule clamps left of the trigger keep-out"
    );
    assert_eq!(layout.rule_y, wide.min.y.round() + 0.5);
    assert!(
        wide.contains_rect(layout.body),
        "the body stays inside the frame"
    );
    // The chip rides the rule (centred on it, straddling the rect top the
    // same way the tag glyphs do) but never leaves the frame width.
    assert_eq!(layout.trigger.center().y, layout.rule_y);
    assert!(
        layout.trigger.min.x >= wide.min.x && layout.trigger.max.x <= wide.max.x,
        "the trigger chip stays inside the frame width"
    );

    let cramped = Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 150.0));
    let layout = embedded::embedded_layout(&ctx, cramped, &state);
    assert!(layout.counts.is_none(), "the cramped rect drops the count");
    assert!(
        cramped.min.x <= layout.trigger.min.x && layout.trigger.max.x <= cramped.max.x,
        "the cramped rect keeps the trigger"
    );
}

/// T4: the embedded title bar honors the shared rhythm — the tag rule snaps
/// to the rect top (the framing grammar snap) and the lens body starts
/// [`framing::TITLE_CONTENT_GAP`] below it, clear of the trigger chip.
#[test]
fn embedded_title_bar_honors_the_shared_rhythm() {
    let ctx = layout_ctx();
    let rect = Rect::from_min_size(Pos2::new(0.0, 713.0), egui::vec2(400.0, 150.0));
    let layout = embedded::embedded_layout(&ctx, rect, &mock());
    assert_eq!(layout.rule_y, rect.min.y.round() + 0.5);
    assert_eq!(
        layout.body.min.y - rect.min.y,
        crate::widgets::framing::TITLE_CONTENT_GAP
    );
    assert!(
        layout.body.min.y > layout.trigger.max.y,
        "the lens body clears the trigger chip"
    );
}

/// GN6: the pop-out trigger click contract — a primary click (hover →
/// press → release, the `click_at` two-pass sequence) on the trigger chip
/// reports a click; a click anywhere else in the slot reports none.
#[test]
fn embedded_trigger_click_opens_the_popout() {
    let state = mock();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 150.0));
    let ctx = layout_ctx();
    let trigger = embedded::embedded_layout(&ctx, rect, &state).trigger;

    let clicked = embedded_click(rect, trigger.center(), &state);
    assert!(clicked, "a click on the trigger opens the pop-out");
    let elsewhere = embedded_click(
        rect,
        Pos2::new(rect.min.x + 40.0, rect.max.y - 20.0),
        &state,
    );
    assert!(!elsewhere, "a click on the lens body opens nothing");
}

/// GN6: the trigger reports the pointing-hand cursor on hover (the sharp
/// chip is the surface's only interactive widget at the compact scale).
#[test]
fn embedded_trigger_reports_pointing_hand() {
    let state = mock();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 150.0));
    let ctx = layout_ctx();
    let trigger = embedded::embedded_layout(&ctx, rect, &state).trigger;
    let icon = cursor_icon_at(rect, trigger.center(), |ui| {
        embedded::paint_embedded(ui, rect, &state);
    });
    assert_eq!(icon, egui::CursorIcon::PointingHand);
}

/// GN6: the degenerate-rect guard — a zero/negative-extent slot paints
/// nothing and reports no click (never panics on a starved rect).
#[test]
fn embedded_degenerate_rect_is_inert() {
    let state = mock();
    let ctx = layout_ctx();
    let zero = Rect::from_min_size(Pos2::ZERO, egui::Vec2::ZERO);
    let mut painted = false;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(zero.expand(10.0)),
            ..Default::default()
        },
        |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("embedded_zero_probe"),
                egui::UiBuilder::new().max_rect(zero),
            );
            painted = embedded::paint_embedded(&mut child, zero, &state);
        },
    );
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the debug-asserted contract) before `output` drops.
    output.textures_delta.clear();
    assert!(!painted, "a degenerate rect reports no click");
}

/// GN6: `refresh_sample` swaps in the fresh rows + geo state + churn
/// counts while **preserving the user-owned surface state** (filters, lens
/// mode) — the embedded lens and the pop-out shell share one state.
#[test]
fn refresh_sample_preserves_user_state() {
    let mut state = mock();
    state.set_state(Some("EST"));
    state.set_lens_mode(LensMode::Globe3D);

    let rows = MockSocketProvider::standard().sample_sockets();
    let mut resolver = GeoResolver::with_backend(Box::new(MockGeoDb::standard()));
    let geo = resolver.status().clone();
    let labels = resolve_geo_labels(&rows, &mut resolver);
    state.refresh_sample(rows, geo, labels);
    state.set_churn(3, 1);

    assert_eq!(state.counts(), (12, 3, 2, 1));
    assert_eq!(state.filters().state.as_deref(), Some("EST"));
    assert_eq!(state.lens_mode(), LensMode::Globe3D);
    assert_eq!(state.churn_note().as_deref(), Some("60s churn +3 / −1"));
}

/// QW5b: the embedded lens's wiring keeps every marker and arc pixel inside
/// its own frame body at the screenshot's compact geometry — the plan
/// endpoints, the home marker's crosshair budget and the fitted bow all
/// clear the rect (the painter additionally clips to it).
#[test]
fn embedded_lens_geometry_stays_inside_the_frame() {
    let ctx = layout_ctx();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(640.0, 260.0));
    let layout = embedded::embedded_layout(&ctx, rect, &mock());
    let body = layout.body;
    let proj = map_2d::Projection::new(body);
    let plan = map_2d::arc_plan(&mock(), proj);
    assert!(!plan.is_empty(), "the mock sheet plots arcs");
    let home = map_2d::contained(
        proj.project(map_2d::HOME_LON, map_2d::HOME_LAT)
            .expect("home in crop"),
        body,
        map_2d::HOME_PAD,
    );
    assert!(
        body.shrink(11.5).contains(home),
        "home ticks inside the frame"
    );
    for arc in &plan {
        assert!(
            body.shrink(4.0).contains(arc.at),
            "{} marker escapes the lens body",
            arc.cc
        );
        let (c0, c1) = map_2d::bow_controls_fit(home, arc.at, body);
        for q in map_2d::bezier_points(home, c0, c1, arc.at) {
            assert!(
                body.shrink(1.0).contains(q),
                "{} arc escapes the lens body at {q}",
                arc.cc
            );
        }
    }
}

/// GN6 test seam: the two-pass click frame over [`embedded::paint_embedded`]
/// — pass 1 registers the widget rects, pass 2 delivers the press + release
/// (the `testutil::click_at` contract); the click result travels back
/// through the captured bool.
fn embedded_click(rect: Rect, pos: Pos2, state: &GlobalNetworkState) -> bool {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    let input = || egui::RawInput {
        screen_rect: Some(rect),
        events: vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            },
        ],
        ..Default::default()
    };
    let mut clicked = false;
    let mut run = |ctx: &egui::Context| {
        let mut output = ctx.run_ui(input(), |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("embedded_click_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            clicked = embedded::paint_embedded(&mut child, rect, state);
        });
        // Headless: no backend applies the font-atlas delta — drop it
        // intentionally (the debug-asserted contract) before `output` drops.
        output.textures_delta.clear();
    };
    run(&ctx);
    run(&ctx);
    clicked
}

/// QW5d: the embedded lens's hover frame — the pointer parked on a plotted
/// marker runs the highlight + tooltip path end-to-end (the hit contract
/// itself is pinned by the pure seams in `map_2d::tests`); no widget claims
/// the pointer, so the cursor stays Default.
#[test]
fn embedded_hover_frame_runs_the_highlight_path() {
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(640.0, 260.0));
    let layout = embedded::embedded_layout(&layout_ctx(), rect, &mock());
    let proj = map_2d::Projection::new(layout.body);
    let plan = map_2d::arc_plan(&mock(), proj);
    assert!(!plan.is_empty(), "the mock sheet plots arcs");
    // Two-pass frame (the `cursor_icon_at` contract): pass 1 registers the
    // body's hover rect, pass 2 resolves it — the arc + marker highlight
    // and the tooltip paint without a panic.
    let icon = cursor_icon_at(rect, plan[0].at, |ui| {
        embedded::paint_embedded(ui, rect, &mock());
    });
    assert_eq!(icon, egui::CursorIcon::Default);
}
