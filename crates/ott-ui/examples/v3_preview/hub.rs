//! UN5 target group split out of `main` for the workspace line budget:
//! the three tabbed-network-hub shots at the r2 sheet's full-bleed
//! 1280×760 — `net_hub_global_1280x760` (the shipped GN body through the
//! hub shell), `net_hub_ports_1280x760` and `net_hub_diag_1280x760` (the
//! UN5 tab bodies). The PORTS lens rides the E15 §6 mock socket table;
//! the DIAG tab seeds the host-truth fixture measured unprivileged on this
//! host (DIAG_FEASIBILITY §4, 2026-12-22) — zero fabricated numbers.
//!
//! U1 targets: `net_hub_ports_busy_1280x760` (the PORTS tab over the 66-row
//! busy-host sheet — the grouped-ledger overflow story) and the two
//! `*_scrolled_1280x760` shots (the wheel-driven scroll viewports at the
//! bottom of their lists — the last row reachable inside the frame).
use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use eframe::egui;
use egui_kittest::Harness;
use ott_core::net_diag::{
    DefaultRoute, DnsKind, DnsOutcome, DnsTiming, HopOutcome, RttReading, TraceHop, TraceReport,
};
use ott_core::net_wifi::{MockWifiProvider, WifiProvider as _};
use ott_core::MockTelemetryProvider;
use ott_ui::widgets::global_network::{
    diag::DiagData,
    hub::{BandData, HubSpec, HubTab},
    wifi::WifiTabData,
    GlobalNetworkState,
};
use ott_ui::widgets::net_status::BadgeOutcome;

use super::PreviewApp;

/// UN5: the DIAG tab's host-truth fixture — every value measured
/// unprivileged on this host 2026-12-22 (DIAG_FEASIBILITY §4): gateway
/// `enp11s0 · 192.168.1.254` at 0.4 ms, internet 8.8.8.8 at 6.5 ms,
/// resolver 8.8.8.8 answering `example.com` A 16.1 / AAAA 18.4 ms
/// (rcode 0), the `tracepath -n -m 6` ladder with its honest silent hop 6,
/// and the host's missing `::/0` (`NO V6 DEFAULT`). The DNS addresses stay
/// empty — the card renders rcode + timing only, never a fabricated rdata.
fn diag_fixture() -> DiagData {
    let resolver = IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8));
    DiagData {
        route_v4: Some(DefaultRoute {
            iface: "enp11s0".to_owned(),
            gateway: Some(Ipv4Addr::new(192, 168, 1, 254)),
        }),
        route_v6: None,
        gateway_rtt: Some(RttReading::Measured { ms: 0.4 }),
        internet_rtt: Some(RttReading::Measured { ms: 6.5 }),
        internet_target: "8.8.8.8".to_owned(),
        dns: vec![
            DnsTiming {
                server: Some(resolver),
                kind: DnsKind::A,
                outcome: DnsOutcome::Answered {
                    rcode: 0,
                    answers: 2,
                    addresses: Vec::new(),
                    rtt: Duration::from_secs_f64(0.0161),
                },
            },
            DnsTiming {
                server: Some(resolver),
                kind: DnsKind::Aaaa,
                outcome: DnsOutcome::Answered {
                    rcode: 0,
                    answers: 2,
                    addresses: Vec::new(),
                    rtt: Duration::from_secs_f64(0.0184),
                },
            },
        ],
        dns_target: "example.com".to_owned(),
        trace: Some(TraceReport::Ran {
            target: Ipv4Addr::new(8, 8, 8, 8),
            hops: vec![
                TraceHop {
                    ttl: 1,
                    outcome: hop_reply("192.168.1.254", 0.2),
                },
                TraceHop {
                    ttl: 2,
                    outcome: hop_reply("172.10.232.1", 1.5),
                },
                TraceHop {
                    ttl: 3,
                    outcome: hop_reply("71.148.149.42", 3.0),
                },
                TraceHop {
                    ttl: 4,
                    outcome: hop_reply("32.130.88.90", 4.5),
                },
                TraceHop {
                    ttl: 5,
                    outcome: hop_reply("32.130.26.233", 5.0),
                },
                // The honest silent hop: `tracepath` heard nothing at TTL 6.
                TraceHop {
                    ttl: 6,
                    outcome: HopOutcome::Silent,
                },
            ],
            // The -m 6 walk ended on the silent hop: never a synthesized
            // `Reached`.
            reached: false,
        }),
        probing: false,
        trace_age: Some("4 MIN".to_owned()),
        run_requested: false,
    }
}

/// One replying hop: the router address + the sender-side round-trip.
fn hop_reply(addr: &str, ms: f64) -> HopOutcome {
    HopOutcome::Reply {
        addr: addr.parse().expect("fixture address"),
        rtt: Duration::from_secs_f64(ms / 1000.0),
    }
}

/// The band's LINK cell rides the mock provider's network sampler (the
/// preview's sampler lane — the same deterministic `eth0 · UP` story the
/// production dashboard's mock shows); the PING cell hides (no probe
/// result in a mock frame) and the LIS cell reads the shared socket state.
fn band_fixture(state: &GlobalNetworkState) -> BandData {
    let mut mock = MockTelemetryProvider::new();
    let snap = mock.sample_network().expect("mock network sample");
    let (_, listeners, _, _) = state.counts();
    BandData {
        interface: snap.interface.clone(),
        oper_state: snap.oper_state.clone(),
        up_bps: snap.up_bytes_per_sec,
        down_bps: snap.down_bytes_per_sec,
        ping_value: String::new(),
        ping_outcome: BadgeOutcome::default(),
        listeners,
        ownership: state.coverage(),
        resolved: state.rows().iter().filter(|r| r.row.pid.is_some()).count(),
        total: state.rows().len(),
    }
}

/// The screenshot-0 story: a busy host with 66 socket rows, so the ledger
/// drop guard (QW4b) gets a full `+N MORE ROWS` note + pinned footnotes to
/// prove the rows stop strictly above them. Synthetic rows clone the mock's
/// shape with fresh ports; the geo labels re-resolve through the mock DB
/// (unknown IPs degrade to `—`, the honest miss).
pub(super) fn sixty_six_rows(base: &GlobalNetworkState) -> GlobalNetworkState {
    let seed: Vec<ott_core::SocketRow> = base.rows().iter().map(|r| r.row.clone()).collect();
    let mut rows = seed.clone();
    while rows.len() < 66 {
        let mut row = seed[rows.len() % seed.len()].clone();
        row.lport = row.lport.wrapping_add(rows.len() as u16 * 3 + 1);
        row.rport = row.rport.map(|p| p.wrapping_add(rows.len() as u16 * 7 + 1));
        rows.push(row);
    }
    let mut resolver =
        ott_core::GeoResolver::with_backend(Box::new(ott_core::MockGeoDb::standard()));
    let geo = resolver.status().clone();
    let labels = ott_ui::widgets::global_network::resolve_geo_labels(&rows, &mut resolver);
    GlobalNetworkState::build("ott-hud", "josh", rows, geo, labels)
}

/// UN5 target: the hub on the GLOBAL tab — the shipped GN body through the
/// UN4 shell (header + summary band + 3-tab bar; `WI-FI` auto-hidden on the
/// host-truth `Absent` sweep) over the 66-row busy-host sheet.
pub(super) fn build_net_hub_global(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mock = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    PreviewApp::NetHub(Box::new(sixty_six_rows(&mock)))
}

/// UN5 target: the PORTS tab — the E15 §6 mock's listener/UDP lens (census
/// strip + search + grouped ledger, bind-scope-only chips).
pub(super) fn build_net_hub_ports(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    state.set_hub_tab(HubTab::Ports);
    PreviewApp::NetHub(Box::new(state))
}

/// U1 fixture: the 60+-listener busy host for the PORTS tab — the grouped
/// ledger's overflow story (the viewport carries ~17 groups; the rest are
/// one wheel away). Unique-port TCP listeners (every fourth one left
/// unresolved — the honest `— (uid …)` degrade) plus a few unconnected UDP
/// rows so the census stays mixed; synthetic by contract, like the other
/// preview sheets.
fn ports_busy_state() -> GlobalNetworkState {
    let mut rows: Vec<ott_core::SocketRow> = Vec::new();
    for i in 0..60u32 {
        let owned = i % 4 != 3;
        rows.push(ott_core::SocketRow {
            proto: ott_core::Proto::Tcp,
            laddr: if i % 3 == 0 {
                "0.0.0.0".parse().expect("fixture v4")
            } else {
                "127.0.0.1".parse().expect("fixture v4")
            },
            lport: 8000 + i as u16,
            raddr: None,
            rport: None,
            state: ott_core::SocketState::Listen,
            uid: Some(1000),
            pid: owned.then_some(2000 + i),
            proc_name: owned.then(|| format!("svc{i:02}")),
        });
    }
    for (addr, port) in [("224.0.0.251", 5353u16), ("0.0.0.0", 5355), ("::", 546)] {
        rows.push(ott_core::SocketRow {
            proto: ott_core::Proto::Udp,
            laddr: addr.parse().expect("fixture udp addr"),
            lport: port,
            raddr: None,
            rport: None,
            state: ott_core::SocketState::Udp,
            uid: Some(0),
            pid: None,
            proc_name: None,
        });
    }
    let mut resolver =
        ott_core::GeoResolver::with_backend(Box::new(ott_core::MockGeoDb::standard()));
    let geo = resolver.status().clone();
    let labels = ott_ui::widgets::global_network::resolve_geo_labels(&rows, &mut resolver);
    GlobalNetworkState::build("ott-hud", "josh", rows, geo, labels)
}

/// U1 target: the PORTS tab over the 60+-listener busy host — the grouped
/// ledger overflow story (census / search / a list the scroll viewport has
/// to carry, the silent row break retired).
pub(super) fn build_net_hub_ports_busy(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ports_busy_state();
    state.set_hub_tab(HubTab::Ports);
    PreviewApp::NetHub(Box::new(state))
}

/// UN5 target: the DIAG tab — the host-truth fixture (gateway / DNS / path
/// cards over the measured ladder).
pub(super) fn build_net_hub_diag(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    state.set_hub_tab(HubTab::Diag);
    PreviewApp::NetHub(Box::new(state))
}

/// WF2 target: the `b1` Wi-Fi tab — the deterministic `MockWifiProvider`
/// persona sweep (PERSONA-5G / ch 36 / -52 dBm / 1200.9 Mbit/s / the eight
/// survey channels / the six cached neighbors) with a synthetic 60-sample
/// sparkline trace ending at the persona's NOW (the `b1` sheet's own
/// PERSONA TRACE grammar).
pub(super) fn build_net_hub_wifi(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    let mut state = ott_ui::widgets::global_network::GlobalNetworkState::mock();
    state.set_hub_tab(HubTab::Wifi);
    PreviewApp::NetHub(Box::new(state))
}

/// The `b1` persona frame: the mock sweep + the deterministic synthetic
/// sparkline trace (jagged around the persona's -52 dBm NOW, never a
/// production number — the sheet's PERSONA TRACE is synthetic by contract).
fn wifi_persona() -> WifiTabData {
    let sample = MockWifiProvider::standard().sample();
    let history: VecDeque<i8> = (0..60)
        .map(|i| -52 - (((59 - i) * 13) % 15) as i8)
        .collect();
    WifiTabData::from_snapshot(sample, history)
}

/// UN5 target: the hub shell is painter-only and deterministic — one frame
/// paints the fixture, ready for `render()`.
pub(super) fn run_net_hub(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}

/// U1: the scrolled variant — the pointer rides `pos` (inside the target
/// list) and one big wheel gesture drives the scroll viewport to the bottom,
/// so the shot proves the last row is reachable. egui's wheel convention: a
/// positive delta moves the content down (reveals what is *above*), so
/// scrolling *down* to the list tail needs the negative delta. egui smooths
/// the wheel over frames; the generous step count guarantees arrival.
fn run_net_hub_scrolled_at(harness: &mut Harness<'_, PreviewApp>, pos: egui::Pos2) {
    harness.step();
    harness.hover_at(pos);
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -6000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    for _ in 0..120 {
        harness.step();
    }
}

/// U1 target: the GLOBAL tab's endpoint ledger scrolled to the bottom — the
/// 66-row sheet's last rows inside the scroll viewport (the drop-guard note
/// retired; the pointer rides the ledger column's center).
pub(super) fn run_net_hub_scrolled(harness: &mut Harness<'_, PreviewApp>) {
    // The ledger column center at the 1280×760 full-bleed geometry:
    // content (20,69) → body2 top 255, right column x ∈ [786, 1260].
    run_net_hub_scrolled_at(harness, egui::pos2(1020.0, 480.0));
}

/// U1 target: the busy-host PORTS ledger scrolled to the bottom — the last
/// grouped rows reachable inside the scroll viewport (the pointer rides the
/// ledger body's center).
pub(super) fn run_net_hub_ports_scrolled(harness: &mut Harness<'_, PreviewApp>) {
    run_net_hub_scrolled_at(harness, egui::pos2(640.0, 500.0));
}

/// The sheet through the real `detail_shell` chrome (full viewport = the
/// r2 sheet's full-bleed 1280×760 geometry), the hub shell inside it: the
/// `WI-FI` tab rides the host-truth `Absent` sweep (3-tab bar), the band
/// the mock sampler, the PORTS lens the E15 §6 rows (empty iface join —
/// the preview has no live networks), and the DIAG tab the host-truth
/// fixture (the other tabs never read it).
pub(super) fn paint_net_hub(ui: &mut egui::Ui, state: &mut GlobalNetworkState) {
    let spec = ott_ui::widgets::detail_shell::ShellSpec {
        mode: ott_core::DetailWindowMode::InlineFull,
        title: ott_ui::widgets::global_network::TITLE,
        meta: "",
        panel_size: egui::Vec2::new(1280.0, 760.0),
        id: "global_net",
    };
    let band = band_fixture(state);
    // WF2: the `WI-FI` tab rides the mock persona (the confirmed-radio
    // sweep the tab's auto-hide gate needs); every other tab keeps the
    // host-truth `Absent` 3-tab bar.
    let (radio, wifi) = if state.hub_tab() == HubTab::Wifi {
        (
            ott_core::net_wifi::WifiDetection::Present(vec!["wlan0".to_owned()]),
            wifi_persona(),
        )
    } else {
        (
            ott_core::net_wifi::WifiDetection::Absent,
            WifiTabData::empty(),
        )
    };
    let geo = ott_ui::widgets::geo_install::GeoDbView::default();
    let socket_rows: Vec<ott_core::SocketRow> =
        state.rows().iter().map(|r| r.row.clone()).collect();
    let ports = ott_core::net_ports::build_ports_view(&socket_rows, &[]);
    let mut diag = if state.hub_tab() == HubTab::Diag {
        diag_fixture()
    } else {
        DiagData::default()
    };
    let mut hub_spec = HubSpec {
        geo: &geo,
        band: &band,
        radio: &radio,
        ports: &ports,
        diag: &mut diag,
        wifi: &wifi,
    };
    let _ = ott_ui::widgets::detail_shell::show_detail_shell(
        ui,
        ui.max_rect(),
        &spec,
        &mut |ui, rect| {
            let _ =
                ott_ui::widgets::global_network::hub::render_hub(ui, rect, state, &mut hub_spec);
        },
    );
}
