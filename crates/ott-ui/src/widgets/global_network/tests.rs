//! GN3 unit tests: the ledger model (E15 §6 hero counts, geo labels,
//! group/pill/option vocabularies, churn note), the filter composition +
//! dim-not-hide contract and the interactive chrome (pill / segmented-cell
//! clicks + pointing-hand cursors) through the two-pass harness.

use eframe::egui::{self, Rect};

use ott_core::{GeoResolver, GeoStatus, MockSocketProvider, Proto, SocketProvider};

use crate::widgets::{
    global_network::{
        chrome, resolve_geo_labels, state_token, GlobalNetworkState, LensMode, LOCAL, UNRESOLVED,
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
/// §6 table, Partial ownership + GEO LOADED chips, `18 rows · 1 Hz` meta.
#[test]
fn mock_hero_counts_and_meta() {
    let state = mock();
    assert_eq!(state.counts(), (12, 3, 2, 1));
    assert_eq!(state.rows().len(), 18);
    assert_eq!(state.coverage(), ott_core::OwnerCoverage::Partial);
    assert!(matches!(state.geo(), GeoStatus::Loaded { .. }));
    assert_eq!(state.ledger_meta(), "18 rows · 1 Hz");
    let meta = state.header_meta();
    assert!(meta.starts_with("ott-hud · user josh · socket-table layer ·"));
    assert!(meta.ends_with("EST 12 · LISTEN 3 · UDP 2 · TIME_WAIT 1"));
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

/// Facets compose with AND: UDP + LOCAL leaves exactly the dhclient row.
#[test]
fn facets_compose_with_and() {
    let mut state = mock();
    state.set_proto(Some(Proto::Udp));
    state.set_cc(Some(LOCAL));
    let matched = state.matched();
    assert_eq!(matched.len(), 1);
    assert_eq!(state.rows()[matched[0]].proc_group(), "dhclient");
    state.set_state(Some("LISTEN"));
    assert!(state.matched().is_empty());
}

/// The pill / state / proto / cc vocabularies (data-driven, capped).
#[test]
fn pill_and_option_vocabularies() {
    let state = mock();
    assert_eq!(
        state.pills(),
        vec!["ALL", "firefox", "node", "discord", "sshd", "avahi", "dhclient"]
    );
    assert_eq!(
        state.state_options(),
        vec!["ALL", "EST", "LISTEN", "UDP", "T-WAIT"]
    );
    assert_eq!(state.proto_options(), vec!["ALL", "TCP", "UDP"]);
    assert_eq!(
        state.cc_options(),
        vec!["ALL", "US", "JP", "DE", "SG", "BR", "GB", "FR", LOCAL, UNRESOLVED]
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

/// Segmented filter cells route onto the facets: PROTO `UDP`, STATE
/// `T-WAIT` each land on their filter.
#[test]
fn seg_cells_set_the_facets() {
    let band = Rect::from_min_size(egui::pos2(20.0, 60.0), egui::vec2(1200.0, chrome::FILT_H));
    let mut state = mock();
    let ctx = layout_ctx();
    let proto = chrome::seg_layouts(&ctx, band, &state)
        .into_iter()
        .find(|c| c.caption == "PROTO")
        .expect("proto control");
    let udp = proto
        .labels
        .iter()
        .position(|l| l == "UDP")
        .expect("udp cell");
    click_at(band, proto.cells[udp].center(), |ui| {
        chrome::paint_filter_band(ui, band, &mut state);
    });
    assert_eq!(state.filters().proto, Some(Proto::Udp));
    let state_ctl = chrome::seg_layouts(&ctx, band, &state)
        .into_iter()
        .find(|c| c.caption == "STATE")
        .expect("state control");
    let tw = state_ctl
        .labels
        .iter()
        .position(|l| l == "T-WAIT")
        .expect("t-wait cell");
    click_at(band, state_ctl.cells[tw].center(), |ui| {
        chrome::paint_filter_band(ui, band, &mut state);
    });
    assert_eq!(state.filters().state.as_deref(), Some("T-WAIT"));
    // The composed filter describes both facets in the caption tail.
    assert_eq!(
        state.filters().describe().as_deref(),
        Some("filter: udp · t-wait")
    );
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
    let mid = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 40.0));
    let fit = super::tokens::header_fit(&ctx, mid, &state);
    let shown = fit.meta.expect("meta survives at 800");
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
    let full = "abc déf ghï · socket-table layer";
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

/// QW4b: the drop-guard note owns its own whole row slot — at the
/// screenshot-0 ledger geometry (66 rows over the r2 column) the last drawn
/// row's ink box stops strictly above the note, the note strictly above the
/// footnote block, and the footnotes stay inside the panel; the sparse case
/// keeps the PA5 trailing grammar.
#[test]
fn ledger_rows_stop_above_note_and_footnotes() {
    let ctx = layout_ctx();
    let text_h = |font: egui::FontId, text: &str| {
        ctx.fonts_mut(|f| {
            f.layout_job(egui::text::LayoutJob::simple(
                text.to_owned(),
                font,
                egui::Color32::WHITE,
                f32::INFINITY,
            ))
            .rect
            .height()
        })
    };
    let row_h = text_h(crate::theme::exo_medium(crate::theme::LABEL_SIZE), "chrome").max(text_h(
        crate::theme::exo(crate::theme::TAG_SIZE),
        "192.168.0.158:32400",
    ));
    let micro_h = text_h(
        crate::theme::exo(crate::theme::MICRO_SIZE),
        "+52 MORE ROWS — TALLER VIEWPORT",
    );
    // The r2 ledger column at 1280×760 (≈433px body height, 66 live rows).
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(700.0, 433.0));
    let plan = super::ledger::ledger_plan(rect, 66);
    assert!(plan.note, "66 rows must drop at the r2 column height");
    assert!(plan.drawn >= 1);
    let last_row_bottom =
        plan.rows_top + (plan.drawn as f32 - 0.5) * super::ledger::ROW_PITCH + row_h / 2.0;
    let note_cy = plan.content_bottom + super::ledger::ROW_PITCH / 2.0;
    let note_top = note_cy - micro_h / 2.0;
    let note_bottom = note_cy + micro_h / 2.0;
    let foot_top = plan.footnotes_top + super::ledger::FOOT_LEAD - micro_h / 2.0;
    let foot_bottom = plan.footnotes_top
        + super::ledger::FOOT_LEAD
        + 2.0 * super::ledger::FOOT_PITCH
        + micro_h / 2.0;
    assert!(
        last_row_bottom <= note_top,
        "last row rides into the note: {last_row_bottom} > {note_top}"
    );
    assert!(
        note_bottom <= foot_top,
        "note rides into the footnotes: {note_bottom} > {foot_top}"
    );
    assert!(
        foot_bottom <= rect.max.y,
        "footnotes spill the panel: {foot_bottom} > {}",
        rect.max.y
    );
    // Sparse case: everything fits, no note, footnotes trail the stack.
    let sparse = super::ledger::ledger_plan(rect, 10);
    assert!(!sparse.note);
    assert_eq!(sparse.drawn, 10);
    let sparse_last_bottom = sparse.rows_top + 9.5 * super::ledger::ROW_PITCH + row_h / 2.0;
    let sparse_foot_top = sparse.footnotes_top + super::ledger::FOOT_LEAD - micro_h / 2.0;
    assert!(
        sparse_last_bottom <= sparse_foot_top,
        "sparse footnotes ride into the last row"
    );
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
