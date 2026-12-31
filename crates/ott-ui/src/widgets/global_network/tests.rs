//! GN3 unit tests: the ledger model (E15 §6 hero counts, geo labels,
//! group/pill/option vocabularies, churn note), the filter composition +
//! dim-not-hide contract and the interactive chrome (pill / segmented-cell
//! clicks + pointing-hand cursors) through the two-pass harness.

use eframe::egui::{self, Rect};

use ott_core::{GeoResolver, GeoStatus, MockSocketProvider, SocketProvider};

use crate::widgets::{
    global_network::{
        chrome, map_2d, resolve_geo_labels, state_token, GlobalNetworkState, LensMode, LOCAL,
        UNRESOLVED,
    },
    testutil::{click_at, cursor_icon_at},
};

/// The deterministic E15 §6 mock sheet.
fn mock() -> GlobalNetworkState {
    GlobalNetworkState::mock()
}

/// A theme-installed context for the pure layout seams (test-side fonts).
fn layout_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    ctx
}

/// The r2 hero contract: 12 EST · 3 LISTEN · 2 UDP · 1 TIME_WAIT over the
/// §6 table over the Partial-coverage + loaded-geo model state (Q4 retired
/// the chips that used to announce them), `18 rows · 1 Hz` meta.
#[test]
fn mock_hero_counts_and_meta() {
    let state = mock();
    assert_eq!(state.counts(), (12, 3, 2, 1));
    assert_eq!(state.rows().len(), 18);
    assert_eq!(state.coverage(), ott_core::OwnerCoverage::Partial);
    assert!(matches!(state.geo(), GeoStatus::Loaded { .. }));
    assert_eq!(state.ledger_meta(), "18 rows · 1 Hz");
    // NC7: the header meta drops the `socket-table layer` run — the hero
    // counts stay.
    assert_eq!(
        state.header_meta(),
        "ott-hud · user josh · EST 12 · LISTEN 3 · UDP 2 · TIME_WAIT 1"
    );
}

/// NC5: the dynamic-home seam — `home_geo` rides the design default while
/// the locator is pending/unresolved and the resolved city once pushed;
/// `set_home` keeps the globe view in sync (re-centering on the resolved
/// home while KEEPING the user's rotation/zoom), and `None` restores the
/// default on both seams — they never diverge.
#[test]
fn dynamic_home_seam_and_globe_sync() {
    let mut state = mock();
    let default_home = (map_2d::HOME_LAT, map_2d::HOME_LON);
    assert_eq!(state.home_geo(), default_home, "pending → design default");
    // The user rotates + zooms the globe; the home push must keep those.
    state.globe_mut().yaw = 30.0;
    state.globe_mut().pitch = 10.0;
    state.globe_mut().apply_wheel(1.5);
    // Exact-representable fixture: the center assertions stay bit-exact.
    let resolved = (52.5, 10.0);
    state.set_home(Some(resolved));
    assert_eq!(
        state.home_geo(),
        resolved,
        "resolved → the locator's answer"
    );
    assert_eq!(state.globe().home, resolved, "the globe rides the seam");
    assert_eq!(state.globe().yaw, 30.0, "the rotation survives");
    assert_eq!(state.globe().pitch, 10.0, "the tilt survives");
    assert_eq!(state.globe().zoom, 1.5, "the zoom survives");
    assert_eq!(state.globe().center(), (62.5, 40.0), "re-centered on home");
    state.set_home(None);
    assert_eq!(state.home_geo(), default_home, "None → design default");
    assert_eq!(state.globe().home, default_home, "the globe rides back");
}

/// The CC column follows the geo contract: DB hits → cc, LOCAL short-circuit
/// (RFC1918 + broadcast) → `LOCAL`, misses/unresolved remotes and listeners
/// → `—` (E15 §3.3/§3.4).
#[test]
fn cc_labels_follow_the_geo_contract() {
    let state = mock();
    let cc_of = |addr: &str| {
        state
            .rows()
            .iter()
            .find(|r| r.row.raddr.map(|a| a.to_string()).as_deref() == Some(addr))
            .map(|r| r.cc.as_str())
    };
    assert_eq!(cc_of("162.159.130.233"), Some("US"));
    assert_eq!(cc_of("158.175.128.96"), Some("DE"));
    assert_eq!(cc_of("141.193.213.21"), Some("JP"));
    assert_eq!(cc_of("139.180.14.8"), Some("SG"));
    let local_peer = state
        .rows()
        .iter()
        .find(|r| r.row.raddr.map(|a| a.to_string()) == Some("192.168.1.50".into()))
        .expect("LOCAL peer row");
    assert_eq!(local_peer.cc, LOCAL);
    let broadcast = state
        .rows()
        .iter()
        .find(|r| r.row.raddr.map(|a| a.to_string()) == Some("255.255.255.255".into()))
        .expect("dhclient broadcast row");
    assert_eq!(broadcast.cc, LOCAL);
    let unresolved = state
        .rows()
        .iter()
        .find(|r| r.row.raddr.map(|a| a.to_string()) == Some("203.0.113.45".into()))
        .expect("TEST-NET-3 row");
    assert_eq!(unresolved.cc, UNRESOLVED);
    let listener = state
        .rows()
        .iter()
        .find(|r| r.row.raddr.is_none() && r.row.state == ott_core::SocketState::Listen)
        .expect("a listener row");
    assert_eq!(listener.cc, UNRESOLVED);
    assert_eq!(state.geo_unresolved(), 1);
}

/// Grouping: count-desc (stable first-appearance tiebreak), unresolved
/// `—` group always last; sample order within a group.
#[test]
fn group_order_counts_desc_unresolved_last() {
    let state = mock();
    let groups = state.groups();
    let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["firefox", "node", "discord", "sshd", "avahi", "dhclient", UNRESOLVED]
    );
    assert_eq!(groups[0].rows.len(), 5);
    let node = groups.iter().find(|g| g.name == "node").unwrap();
    assert_eq!(node.rows.len(), 4);
    // Within-group order: EST rows above the LISTEN / T-WAIT tail (r2).
    let node_last = state.rows()[*node.rows.last().unwrap()].row.state;
    assert_eq!(node_last, ott_core::SocketState::Listen);
    let firefox = groups.iter().find(|g| g.name == "firefox").unwrap();
    let ff_last = state.rows()[*firefox.rows.last().unwrap()].row.state;
    assert_eq!(ff_last, ott_core::SocketState::TimeWait);
    // Total rows conserved across groups.
    assert_eq!(groups.iter().map(|g| g.rows.len()).sum::<usize>(), 18);
}

/// The dim-not-hide contract: the process filter highlights the matching
/// rows (4 of 18) while the table keeps every row; the meta + caption tail
/// report the filter.
#[test]
fn process_filter_dims_not_hides() {
    let mut state = mock();
    state.set_process(Some("discord"));
    assert_eq!(state.matched().len(), 4);
    assert_eq!(state.rows().len(), 18);
    assert_eq!(state.ledger_meta(), "4 of 18 rows");
    assert_eq!(
        state.filters().describe().as_deref(),
        Some("filter: discord")
    );
    for idx in state.matched() {
        assert_eq!(state.rows()[idx].proc_group(), "discord");
    }
    state.set_process(None);
    assert!(!state.filters().is_active());
    assert_eq!(state.matched().len(), 18);
}

/// The pill vocabulary + the state display tokens (data-driven, capped).
/// NC7 retired the proto / state / cc option vocabularies with their
/// filter band — the pills are the surface's only filter vocabulary now.
#[test]
fn pill_vocabulary_and_state_tokens() {
    let state = mock();
    assert_eq!(
        state.pills(),
        vec!["ALL", "firefox", "node", "discord", "sshd", "avahi", "dhclient"]
    );
    assert_eq!(state_token(ott_core::SocketState::Established), "EST");
    assert_eq!(state_token(ott_core::SocketState::TimeWait), "T-WAIT");
    assert_eq!(state_token(ott_core::SocketState::Unknown), UNRESOLVED);
}

/// The churn note only renders over a non-quiet window (never a fake zero).
#[test]
fn churn_note_only_when_nonzero() {
    let mut state = mock();
    assert_eq!(state.churn_note(), None);
    state.set_churn(3, 2);
    assert_eq!(state.churn_note().as_deref(), Some("60s churn +3 / −2"));
}

/// GEO-OFFLINE mode: every remote non-local label degrades to `—`, the
/// unresolved footnote count goes live, LOCAL still short-circuits.
#[test]
fn geo_offline_degrades_honestly() {
    let rows = MockSocketProvider::standard().sample_sockets();
    let mut resolver = GeoResolver::offline();
    let geo = resolver.status().clone();
    let labels = resolve_geo_labels(&rows, &mut resolver);
    let state = GlobalNetworkState::build("ott-hud", "josh", rows, geo, labels);
    assert!(matches!(state.geo(), GeoStatus::Missing));
    // 12 remote EST rows less the LOCAL peer, plus the TIME_WAIT remote
    // twin (no DB to resolve either mode): 12 degraded `—` rows offline.
    assert_eq!(state.geo_unresolved(), 12);
    let local_peer = state
        .rows()
        .iter()
        .find(|r| r.row.raddr.map(|a| a.to_string()) == Some("192.168.1.50".into()))
        .expect("LOCAL peer row");
    assert_eq!(local_peer.cc, LOCAL);
}

/// Pill clicks: the discord pill sets the process filter, `ALL` clears it.
#[test]
fn pill_click_sets_and_clears_filter() {
    let band = Rect::from_min_size(
        egui::pos2(20.0, 20.0),
        egui::vec2(1200.0, chrome::TOOLBAR_H),
    );
    let mut state = mock();
    let ctx = layout_ctx();
    let pills = chrome::pill_layout(&ctx, band, &state);
    let discord = pills
        .iter()
        .find(|p| p.label == "discord")
        .expect("discord pill");
    click_at(band, discord.rect.center(), |ui| {
        chrome::paint_toolbar(ui, band, &mut state);
    });
    assert_eq!(state.filters().process.as_deref(), Some("discord"));
    let pills = chrome::pill_layout(&ctx, band, &state);
    let all = pills.iter().find(|p| p.label == "ALL").expect("ALL pill");
    click_at(band, all.rect.center(), |ui| {
        chrome::paint_toolbar(ui, band, &mut state);
    });
    assert!(state.filters().process.is_none());
}

/// The pills carry the pointing-hand cursor on hover.
#[test]
fn pill_hover_points_hand() {
    let band = Rect::from_min_size(
        egui::pos2(20.0, 20.0),
        egui::vec2(1200.0, chrome::TOOLBAR_H),
    );
    let mut state = mock();
    let ctx = layout_ctx();
    let pills = chrome::pill_layout(&ctx, band, &state);
    let firefox = pills
        .iter()
        .find(|p| p.label == "firefox")
        .expect("firefox pill");
    let icon = cursor_icon_at(band, firefox.rect.center(), |ui| {
        chrome::paint_toolbar(ui, band, &mut state);
    });
    assert_eq!(icon, egui::CursorIcon::PointingHand);
}

/// NC7 + Q4 declutter regression: the surface keeps the one quiet DB-IP
/// credit in its footer and paints none of the retired chrome — the
/// proto/state/cc filter captions, the `REMOTE COUNTRIES` tally, the map
/// legend, the pinned `SCOPE` band and the `socket-table` surface note are
/// all gone, and Q4 retired the `PARTIAL-OWNERSHIP` / `GEO LOADED` header
/// chips, the ledger's `OWNERSHIP` / `GEO` / `CHURN` footnotes and the
/// separator bar above the credit. The ledger's own STATE/CC column headers
/// survive (the filters went, the columns did not).
#[test]
fn decluttered_surface_keeps_only_the_credit_footer() {
    let ctx = layout_ctx();
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 760.0));
    let mut state = mock();
    let geo = crate::widgets::geo_install::GeoDbView::default();
    let mut output = ctx.run_ui(
        eframe::egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("declutter_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            super::render(&mut child, rect, &mut state, &geo);
        },
    );
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the testutil contract) before `output` drops.
    output.textures_delta.clear();
    let texts: Vec<String> = output
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            eframe::egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    // The footer keeps the one CC BY 4.0 credit (DB-IP Lite's requirement).
    assert!(
        texts.iter().any(|t| t == chrome::GEO_CREDIT),
        "the footer credit must survive the declutter: {texts:?}"
    );
    // Every retired string is gone — captions, bands and notes alike
    // (Q4: the header chips joined the retired chrome).
    for retired in [
        "PROTO",
        "REMOTE COUNTRIES",
        "SCOPE",
        "arc = ESTABLISHED flow",
        "remote endpoint",
        "PARTIAL-OWNERSHIP",
        "GEO LOADED",
    ] {
        assert!(
            !texts.iter().any(|t| t == retired),
            "the retired {retired:?} chrome must stay gone: {texts:?}"
        );
    }
    for retired in [
        "socket-table",
        "per-app country",
        "GeoIP: offline DB-IP Lite",
        "GeoIP: no DB loaded",
    ] {
        assert!(
            !texts.iter().any(|t| t.contains(retired)),
            "the retired {retired:?} run must stay gone: {texts:?}"
        );
    }
    // Q4: the ledger ends cleanly — the OWNERSHIP / GEO / CHURN footnote
    // block is retired (the mock's Partial coverage + loaded geo would
    // have painted all three).
    for retired in ["OWNERSHIP", "GEO", "CHURN"] {
        assert!(
            !texts.iter().any(|t| t.starts_with(retired)),
            "the retired {retired:?} footnote must stay gone: {texts:?}"
        );
    }
    // Q4: the footer keeps only the quiet credit text — the separator bar
    // above it is retired (no line shape rides the footer band).
    let footer_top = rect.max.y - chrome::FOOTER_H;
    assert!(
        !output.shapes.iter().any(|cs| match &cs.shape {
            eframe::egui::epaint::Shape::LineSegment { points, .. } => points
                .iter()
                .any(|p| p.y >= footer_top - 0.5 && p.y <= rect.max.y),
            _ => false,
        }),
        "the retired footer separator must stay gone"
    );
    // The ledger's columns survive the filter removal (the filter band
    // went; the table grammar did not).
    assert!(
        texts.iter().any(|t| t == "STATE"),
        "the ledger STATE column"
    );
    assert!(texts.iter().any(|t| t == "CC"), "the ledger CC column");
}

/// QW4a: the header meta never crosses the right-anchored chip row — the
/// full meta fits verbatim at 1280, narrower bands ellipsis-fit, and a band
/// too narrow for the ellipsis drops the meta entirely (title + chips always
/// survive).
#[test]
fn header_fit_meta_never_overlaps_chips() {
    let ctx = layout_ctx();
    let state = mock();
    let meta_w = |text: &str| {
        crate::widgets::processes::measure(&ctx, crate::theme::exo(crate::theme::LABEL_SIZE), text)
    };
    for width in [1280.0, 1000.0, 800.0, 600.0, 400.0, 200.0] {
        let band = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(width, 40.0));
        let fit = super::tokens::header_fit(&ctx, band, &state);
        if let Some(meta) = &fit.meta {
            assert!(
                fit.meta_x + meta_w(meta) <= fit.chips_left + 0.5,
                "width {width}: meta {meta:?} crosses the chips at x {}",
                fit.chips_left,
            );
        }
    }
    // 1280: the full meta fits verbatim (no truncation at the r2 geometry).
    let wide = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 40.0));
    let fit = super::tokens::header_fit(&ctx, wide, &state);
    assert_eq!(fit.meta.as_deref(), Some(state.header_meta().as_str()));
    // Mid width: the truncation path kicks in (ellipsis, strict prefix).
    // NC7 shortened the meta run (the `socket-table layer` segment is
    // retired), so the truncation band moved down with it.
    let mid = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(500.0, 40.0));
    let fit = super::tokens::header_fit(&ctx, mid, &state);
    let shown = fit.meta.expect("meta survives at 500");
    assert!(shown.ends_with('…'));
    assert!(shown.len() < state.header_meta().len());
    assert!(state.header_meta().starts_with(shown.trim_end_matches('…')));
    // Tiny band: the meta drops entirely (never a clipped run).
    let tiny = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 40.0));
    assert!(super::tokens::header_fit(&ctx, tiny, &state).meta.is_none());
}

/// QW4a: `fit_meta` is char-boundary safe and degrades to `None` when even
/// the bare ellipsis does not fit.
#[test]
fn fit_meta_truncates_at_char_boundaries() {
    let ctx = layout_ctx();
    let full = "abc déf ghï · user josh";
    assert_eq!(
        super::tokens::fit_meta(&ctx, full, 10_000.0).as_deref(),
        Some(full)
    );
    let tight = super::tokens::fit_meta(&ctx, full, 24.0).expect("truncation fits");
    assert!(tight.ends_with('…'));
    assert!(tight.len() < full.len());
    assert!(full.starts_with(&tight[..tight.len() - "…".len()]));
    assert!(super::tokens::fit_meta(&ctx, full, 2.0).is_none());
}

/// The `[2D MAP │ 3D GLOBE]` toggle switches the shared lens mode (GN5) and
/// carries the pointing-hand cursor on hover.
#[test]
fn lens_toggle_switches_lens_mode() {
    let band = Rect::from_min_size(
        egui::pos2(20.0, 20.0),
        egui::vec2(1200.0, chrome::TOOLBAR_H),
    );
    let mut state = mock();
    let ctx = layout_ctx();
    let toggle = chrome::lens_toggle_rect(&ctx, band);
    let cell_w = toggle.width() / 2.0;
    let globe_cell = egui::pos2(toggle.min.x + cell_w * 1.5, toggle.center().y);
    click_at(band, globe_cell, |ui| {
        chrome::paint_toolbar(ui, band, &mut state);
    });
    assert_eq!(state.lens_mode(), LensMode::Globe3D);
    let map_cell = egui::pos2(toggle.min.x + cell_w * 0.5, toggle.center().y);
    click_at(band, map_cell, |ui| {
        chrome::paint_toolbar(ui, band, &mut state);
    });
    assert_eq!(state.lens_mode(), LensMode::Map2D);
    let icon = cursor_icon_at(band, map_cell, |ui| {
        chrome::paint_toolbar(ui, band, &mut state);
    });
    assert_eq!(icon, egui::CursorIcon::PointingHand);
}
