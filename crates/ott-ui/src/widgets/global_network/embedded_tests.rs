//! GN6 unit tests: the compact embedded dashboard lens — the count
//! readout grammar, the geo-hit → CC-label mapping, the measure-then-layout
//! drop guards, the pop-out trigger click/cursor contract, the degenerate
//! rect guard and the `refresh_sample` shared-state swap.

use std::net::{IpAddr, Ipv4Addr};

use eframe::egui::{self, Pos2, Rect};

use ott_core::{
    GeoDbKind, GeoHit, GeoResolver, GeoStatus, MockGeoDb, MockSocketProvider, Proto,
    SocketProvider, SocketRow, SocketState,
};

use crate::widgets::{
    global_network::{
        clusters, embedded, geo_labels, map_2d, resolve_geo_labels, GeoLabel, GlobalNetworkState,
        LensMode, LOCAL, UNRESOLVED,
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

/// GN6/NC6: the compact count readout grammar — one clear metric,
/// `<N> ACTIVE` (the count of established remote connections); the old
/// `EST · LIS · UDP · TW` four-number run is retired.
#[test]
fn embedded_counts_readout_grammar() {
    assert_eq!(embedded::counts_readout(&mock()), "12 ACTIVE");
    let mut state = mock();
    state.refresh_sample(Vec::new(), GeoStatus::Missing, Vec::new());
    assert_eq!(embedded::counts_readout(&state), "0 ACTIVE");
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
    let state = mock();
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

    // NC6: the `<N> ACTIVE` stat is shorter than the retired four-number
    // run, so the cramped lane narrows with it — at 120px the rule's inner
    // width (120 − 2·TAG_MARGIN − the trigger keep-out) cannot carry the
    // title + clear gap + stat, and the count still drops cleanly.
    let cramped = Rect::from_min_size(Pos2::ZERO, egui::vec2(120.0, 150.0));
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
    // NC7: the process filter is the surface's only filter now — it rides
    // the user-owned-state contract like the retired facets once did.
    state.set_process(Some("discord"));
    state.set_lens_mode(LensMode::Globe3D);
    // NC5: the resolved home is surface state like the filters — a fresh
    // sample must never drop it back to the design default.
    state.set_home(Some((52.5, 10.0)));

    let rows = MockSocketProvider::standard().sample_sockets();
    let mut resolver = GeoResolver::with_backend(Box::new(MockGeoDb::standard()));
    let geo = resolver.status().clone();
    let labels = resolve_geo_labels(&rows, &mut resolver);
    state.refresh_sample(rows, geo, labels);
    state.set_churn(3, 1);

    assert_eq!(state.counts(), (12, 3, 2, 1));
    assert_eq!(state.filters().process.as_deref(), Some("discord"));
    assert_eq!(state.lens_mode(), LensMode::Globe3D);
    assert_eq!(state.churn_note().as_deref(), Some("60s churn +3 / −1"));
    assert_eq!(state.home_geo(), (52.5, 10.0), "the resolved home survives");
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

/// One ESTABLISHED row with an explicit process (the AB2 bundling fixture).
fn est_row(remote: [u8; 4], proc: &str) -> SocketRow {
    SocketRow {
        proto: Proto::Tcp,
        laddr: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 42)),
        lport: 51833,
        raddr: Some(IpAddr::V4(Ipv4Addr::from(remote))),
        rport: Some(443),
        state: SocketState::Established,
        uid: Some(1000),
        pid: Some(4200),
        proc_name: Some(proc.to_owned()),
    }
}

/// A City-DB label at an exact city coordinate (the AB2 bundling fixture).
fn city(cc: &str, name: &str, lat: f32, lon: f32) -> GeoLabel {
    GeoLabel {
        cc: cc.to_owned(),
        city: Some(name.to_owned()),
        lat: Some(lat),
        lon: Some(lon),
    }
}

/// The AB2/W3 fixture: the dashboard seat's compact widget geometry (the
/// ~380×140 lane) over three tight Western-European capitals + one spread
/// contrast — the City-DB labels carry their real centers, so the plan
/// lands each on its exact point. Shared by the bundling + hover pins.
fn trio_fixture() -> (GlobalNetworkState, map_2d::Projection, Vec<map_2d::ArcPlan>) {
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(380.0, 140.0));
    let layout = embedded::embedded_layout(&layout_ctx(), rect, &mock());
    let proj = map_2d::Projection::new(layout.body);
    let rows = vec![
        est_row([10, 0, 0, 1], "firefox"),
        est_row([10, 0, 0, 2], "firefox"),
        est_row([10, 0, 0, 3], "discord"),
        est_row([10, 0, 0, 4], "firefox"),
    ];
    let labels = vec![
        city("GB", "London", 51.51, -0.13),
        city("FR", "Paris", 48.86, 2.35),
        city("NL", "Amsterdam", 52.37, 4.9),
        city("JP", "Tokyo", 35.68, 139.69),
    ];
    let state = GlobalNetworkState::build(
        "ott-hud",
        "josh",
        rows,
        GeoStatus::Loaded {
            db: GeoDbKind::City,
        },
        labels,
    );
    let plan = map_2d::arc_plan(&state, proj);
    (state, proj, plan)
}

/// AB2: dense co-located destinations bundle into a single trunk on the
/// embedded widget — the complete-linkage seam folds the tight trio of
/// Western-European capitals (all inside the 13.5px cap at the compact
/// body) behind ONE HOME→hub trunk + ONE hub ring + micro-pinpoints for the
/// bundled neighbours, while the spread city keeps its own trunk; the
/// trunk's crisp gate ORs across the members (a filter the hub does not
/// carry still keeps the bundled trunk crisp).
#[test]
fn embedded_dense_destinations_bundle_into_one_trunk() {
    let (mut state, proj, plan) = trio_fixture();
    assert_eq!(plan.len(), 4, "all four destinations plot");
    let bundles = embedded::bundled_trunks(&plan);
    // The trio shares one tight cluster; Tokyo stays isolated.
    assert_eq!(bundles.dense.cluster_count(), 2);
    assert_eq!(bundles.dense.cluster(1), bundles.dense.cluster(0));
    assert_eq!(bundles.dense.cluster(2), bundles.dense.cluster(0));
    assert_ne!(bundles.dense.cluster(3), bundles.dense.cluster(0));
    // ONE bundled trunk for the trio (its hub) + Tokyo's own trunk: the
    // member sweeps stay undrawn — zero overlapping arcs.
    let hub = (0..3).find(|&i| bundles.drawn[i]).expect("the trio hubs");
    assert!(bundles.dense.is_hub(hub));
    assert_eq!(
        bundles.drawn.iter().filter(|&&d| d).count(),
        2,
        "one trunk per cluster"
    );
    // The hub keeps the ring; the bundled neighbours drop to micro-pinpoints.
    assert_eq!(bundles.dense.role(hub), clusters::MarkerRole::Ring);
    for i in [0, 1, 2].into_iter().filter(|&i| i != hub) {
        assert_eq!(bundles.dense.role(i), clusters::MarkerRole::Micro);
    }
    // The crisp gate ORs across the members: the discord filter matches only
    // the Amsterdam row — the hub's own row dims, but the trio's trunk stays
    // crisp through the member OR.
    state.set_process(Some("discord"));
    let plan = map_2d::arc_plan(&state, proj);
    let bundles = embedded::bundled_trunks(&plan);
    assert!(!plan[hub].crisp, "the hub's own row does not match");
    assert!(
        bundles.trunk_crisp[bundles.dense.cluster(hub)],
        "the member OR keeps the bundled trunk crisp"
    );
}

/// W3: the embedded lens's cluster-hover pins ride the detail 2D map's one
/// source — the halo entries + the focus gate through the shared
/// [`map_2d::halo::focus_and_idle_halos`] seam (at rest the trio's hub
/// carries the weighted entry; a member hover yields it; an isolated hover
/// opens nothing), the readout through the re-exported
/// [`map_2d::hover_tooltip`] roster fan.
#[test]
fn embedded_cluster_hover_pins_ride_the_shared_seams() {
    let (_state, _proj, plan) = trio_fixture();
    let bundles = embedded::bundled_trunks(&plan);
    let hub = (0..3).find(|&i| bundles.drawn[i]).expect("the trio hubs");
    let at = |i: usize| plan[i].at;
    let (focus, entries) = map_2d::halo::focus_and_idle_halos(&bundles.dense, None, at);
    assert!(focus.is_none(), "no hover opens no focus");
    assert_eq!(
        entries,
        vec![(plan[hub].at, 3)],
        "the trio's weighted entry"
    );
    let member = (0..3).find(|&i| i != hub).expect("the trio has neighbours");
    let (focus, entries) = map_2d::halo::focus_and_idle_halos(&bundles.dense, Some(member), at);
    assert_eq!(focus, Some(member), "a cluster member opens the focus");
    assert!(entries.is_empty(), "the focused ring yields to its bloom");
    let (focus, entries) = map_2d::halo::focus_and_idle_halos(&bundles.dense, Some(3), at);
    assert!(focus.is_none(), "an isolated hover opens nothing");
    assert_eq!(entries.len(), 1, "the trio keeps its idle ring");
    // The readout: a member's hover fans the shared roster (`CLUSTER · 3
    // CITIES` over the members' `{place} · {count}` lines, count-desc, ties
    // → marker order); the isolated Tokyo keeps the single-city readout.
    let lines = map_2d::hover_tooltip(&plan, &bundles.dense, member);
    assert_eq!(lines[0], "CLUSTER · 3 CITIES");
    assert_eq!(lines.len(), 4, "the header + the three members");
    assert_eq!(lines[1], "London, GB · 1", "ties rank by marker order");
    let tokyo = map_2d::hover_tooltip(&plan, &bundles.dense, 3);
    assert_eq!(
        tokyo[0], "Tokyo, JP",
        "the isolated city keeps its single-city readout"
    );
}
