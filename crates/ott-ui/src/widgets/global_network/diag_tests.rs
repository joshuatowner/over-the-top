//! UN5 / v01310 DF2 → v01311 N1 DIAG-tab honesty tests: the 5-ping burst
//! bridge chain (a fully silent hop is never `0 ms`, an unavailable probe
//! is never a latency, the ± jitter run is a sample detail and the
//! `<n>% LOSS` tag fires ONLY above 0%), the Opt 3 fork-owner rule, the
//! DNS node resolver sub-line, the DNS fork value token+tone (the only
//! `#c40606` triggers), the N1 Option C geometry (the centered clamped
//! topology + the 42/58 lower split) and the N1 row tokens (RESOLVERS /
//! PATH HOPS header + honest degrade states). Pure data — no probes, no
//! host.

use std::net::Ipv4Addr;
use std::time::Duration;

use eframe::egui::{self, Rect};
use ott_core::net_diag::{
    BurstReading, DnsKind, DnsOutcome, DnsTiming, HopOutcome, TraceHop, TraceReport,
};

use super::diag::{
    bridge_token, chain_xs, column_rects, dns_bridge_token, dns_fork_owner, dns_node_addr,
    is_broken, path_header, path_state_token, resolvers_token, split_anchor, topology_bus_cy,
    DiagData, Tone, LOWER_GAP, LOWER_H, LOWER_PAD, ROW_PITCH, TOPO_DOWN, TOPO_MARGIN, TOPO_UP,
};

/// A one-query fixture: the given resolver + outcome.
fn timing(server: Option<&str>, outcome: DnsOutcome) -> DnsTiming {
    DnsTiming {
        server: server.map(|s| s.parse().expect("fixture address")),
        kind: DnsKind::A,
        outcome,
    }
}

/// An answered fixture with the given rcode.
fn answered(rcode: u8, rtt_ms: u64) -> DnsOutcome {
    DnsOutcome::Answered {
        rcode,
        answers: 0,
        addresses: vec![],
        rtt: Duration::from_millis(rtt_ms),
    }
}

/// DF2: a measured burst seats the crisp RTT at `Sub` with the quieter
/// ± jitter run right beside it; the `<n>% LOSS` tag fires ONLY above
/// 0% loss (a clean burst never carries the tag).
#[test]
fn measured_bridge_seats_jitter_and_loss_tag() {
    let label = bridge_token(
        Some(&BurstReading::Measured {
            rtt_ms: 0.9,
            jitter_ms: Some(0.2),
            loss_pct: 0.0,
        }),
        false,
    );
    assert_eq!(label.main, "0.9 MS");
    assert_eq!(label.tone, Tone::Sub);
    assert_eq!(
        label.jitter.as_deref(),
        Some("±0.2"),
        "the jitter rides beside the crisp RTT"
    );
    assert_eq!(label.loss, None, "0% loss never carries the tag");

    // Partial loss: the quiet red tag; one reply: no jitter (no delta).
    let lossy = bridge_token(
        Some(&BurstReading::Measured {
            rtt_ms: 12.4,
            jitter_ms: None,
            loss_pct: 40.0,
        }),
        false,
    );
    assert_eq!(lossy.main, "12.4 MS");
    assert_eq!(lossy.jitter, None);
    assert_eq!(lossy.loss.as_deref(), Some("40% LOSS"));
}

/// DF2: the degrade grammar — a fully silent hop is `NO REPLY` at
/// `Broken` (the only red, and never a loss tag: the token IS the loss
/// story); the capability state and the untested lanes stay dim.
#[test]
fn bridge_degrades_stay_honest_and_dim() {
    let silent = bridge_token(Some(&BurstReading::NoReply), false);
    assert_eq!(silent.main, "NO REPLY");
    assert_eq!(silent.tone, Tone::Broken, "a silent hop is the only red");
    assert_eq!(
        silent.loss, None,
        "the silent lane reads NO REPLY, not a tag"
    );

    let unavail = bridge_token(
        Some(&BurstReading::Unavailable {
            reason: "permission denied".into(),
        }),
        false,
    );
    assert_eq!(unavail.main, "ICMP UNAVAILABLE");
    assert_eq!(unavail.tone, Tone::Dim, "the capability state is dim");

    assert_eq!(bridge_token(None, false).main, "NOT RUN");
    assert_eq!(bridge_token(None, true).main, "UNTESTED");
    assert_eq!(bridge_token(None, true).tone, Tone::Dim);
}

/// Iron rule 2: `NO REPLY` is the broken-hop trigger (the dashed red link
/// + red node); a measured or capability reading never is.
#[test]
fn is_broken_only_on_a_fully_silent_hop() {
    assert!(is_broken(Some(&BurstReading::NoReply)));
    assert!(!is_broken(Some(&BurstReading::Measured {
        rtt_ms: 1.0,
        jitter_ms: None,
        loss_pct: 0.0,
    })));
    assert!(!is_broken(None));
}

/// The Opt 3 fork owner: a stub resolver forks at LOCAL; a router-hosted
/// or public resolver forks at ROUTER (parallel to INTERNET — zero
/// additive-RTT confusion); unsampled defaults to ROUTER.
#[test]
fn dns_fork_owner_stub_vs_router_or_public() {
    let stub = timing(Some("127.0.0.53"), DnsOutcome::Timeout);
    let router = timing(Some("192.168.1.1"), DnsOutcome::Timeout);
    let public = timing(Some("1.1.1.1"), DnsOutcome::Timeout);
    assert_eq!(
        dns_fork_owner(&[stub]),
        0,
        "a stub resolver is hosted at LOCAL"
    );
    assert_eq!(
        dns_fork_owner(&[router]),
        1,
        "a router resolver forks at ROUTER"
    );
    assert_eq!(
        dns_fork_owner(&[public]),
        1,
        "public DNS runs parallel to INTERNET"
    );
    assert_eq!(dns_fork_owner(&[]), 1, "unsampled defaults to ROUTER");
}

/// The DNS node's resolver sub-line: the IP at `Sub` with the quiet
/// `STUB` cue on loopback; the honest dim diagnosis otherwise.
#[test]
fn dns_node_addr_marks_stub_and_degrades_honestly() {
    let stub = timing(Some("127.0.0.53"), DnsOutcome::Timeout);
    assert_eq!(
        dns_node_addr(&[stub]),
        ("127.0.0.53".to_owned(), Tone::Sub, true)
    );
    let direct = timing(Some("1.1.1.1"), DnsOutcome::Timeout);
    assert_eq!(
        dns_node_addr(&[direct]),
        ("1.1.1.1".to_owned(), Tone::Sub, false)
    );
    assert_eq!(dns_node_addr(&[]), ("NOT RUN".to_owned(), Tone::Dim, false));
    let none = timing(None, DnsOutcome::NoResolver);
    assert_eq!(
        dns_node_addr(&[none]),
        ("NO RESOLVER".to_owned(), Tone::Dim, false)
    );
}

/// DF2: the DNS fork bridge value — the chain bridges' exact grammar: a
/// clean `NOERROR` resolves to `X.X MS` at `Sub`; `TIMEOUT` / `SERVFAIL`
/// / `REFUSED` / `NO RESOLVER` are `Broken` (the fork's only red — the
/// main physical chain stays solid white); other rcodes stay monochrome
/// outcomes; unsampled is dim `NOT RUN`.
#[test]
fn dns_bridge_token_red_only_on_true_failures() {
    let ok = timing(
        Some("1.1.1.1"),
        DnsOutcome::Answered {
            rcode: 0,
            answers: 1,
            addresses: vec!["93.184.216.34".parse().unwrap()],
            rtt: Duration::from_secs_f64(0.0112),
        },
    );
    assert_eq!(dns_bridge_token(&[ok]), ("11.2 MS".to_owned(), Tone::Sub));
    assert_eq!(
        dns_bridge_token(&[timing(Some("1.1.1.1"), answered(2, 5))]),
        ("SERVFAIL".to_owned(), Tone::Broken)
    );
    assert_eq!(
        dns_bridge_token(&[timing(Some("1.1.1.1"), answered(5, 5))]),
        ("REFUSED".to_owned(), Tone::Broken)
    );
    assert_eq!(
        dns_bridge_token(&[timing(Some("1.1.1.1"), DnsOutcome::Timeout)]),
        ("TIMEOUT".to_owned(), Tone::Broken)
    );
    assert_eq!(
        dns_bridge_token(&[timing(None, DnsOutcome::NoResolver)]),
        ("NO RESOLVER".to_owned(), Tone::Broken)
    );
    // NXDOMAIN is an outcome, never a second alarm.
    assert_eq!(
        dns_bridge_token(&[timing(Some("1.1.1.1"), answered(3, 5))]),
        ("NXDOMAIN".to_owned(), Tone::Sub)
    );
    assert_eq!(dns_bridge_token(&[]), ("NOT RUN".to_owned(), Tone::Dim));
}

/// The unsampled frame: every lane in its honest empty state — the tab
/// renders `NOT RUN` / dim states, never a fabricated number.
#[test]
fn default_data_is_the_honest_empty_state() {
    let data = DiagData::default();
    assert!(data.route_v4.is_none());
    assert!(data.route_v6.is_none());
    assert!(data.gateway_rtt.is_none());
    assert!(data.internet_rtt.is_none());
    assert!(data.dns.is_empty());
    assert!(data.trace.is_none());
    assert!(!data.probing);
    assert!(!data.run_requested);
}

/// N1: the RESOLVERS row token — the deduped resolver IPs (order
/// preserved) with the quiet ` (STUB)` cue on loopback servers; the
/// honest dim diagnosis before the first probe / without a resolver.
#[test]
fn resolvers_token_dedupes_and_marks_stub() {
    let stub = timing(Some("127.0.0.53"), DnsOutcome::Timeout);
    assert_eq!(
        resolvers_token(&[stub.clone(), stub.clone()]),
        ("127.0.0.53 (STUB)".to_owned(), Tone::Sub),
        "the deduped loopback resolver carries the STUB cue"
    );
    let a = timing(Some("8.8.8.8"), answered(0, 5));
    let c = timing(Some("1.1.1.1"), answered(0, 5));
    assert_eq!(
        resolvers_token(&[a.clone(), a, c]),
        ("8.8.8.8 · 1.1.1.1".to_owned(), Tone::Sub)
    );
    assert_eq!(resolvers_token(&[]), ("NOT RUN".to_owned(), Tone::Dim));
    let none = timing(None, DnsOutcome::NoResolver);
    assert_eq!(
        resolvers_token(&[none]),
        ("NO RESOLVER".to_owned(), Tone::Dim)
    );
}

/// N1: the PATH HOPS micro header — `PATH TO <target> · <N> HOPS` over a
/// ran trace (the trace's own destination + honest hop count); the lane's
/// target alone before the first run / on the unsupported degrade.
#[test]
fn path_header_counts_only_a_ran_trace() {
    let trace = TraceReport::Ran {
        target: Ipv4Addr::new(8, 8, 8, 8),
        hops: vec![
            TraceHop {
                ttl: 1,
                outcome: HopOutcome::Silent,
            },
            TraceHop {
                ttl: 2,
                outcome: HopOutcome::Silent,
            },
        ],
        reached: false,
    };
    assert_eq!(
        path_header(Some(&trace), "fallback"),
        "PATH TO 8.8.8.8 · 2 HOPS"
    );
    let unsupported = TraceReport::Unsupported {
        reason: "off-platform",
    };
    assert_eq!(
        path_header(Some(&unsupported), "8.8.8.8"),
        "PATH TO 8.8.8.8"
    );
    assert_eq!(path_header(None, "8.8.8.8"), "PATH TO 8.8.8.8");
    assert_eq!(path_header(None, ""), "PATH TO —");
    let empty = TraceReport::Ran {
        target: Ipv4Addr::new(1, 1, 1, 1),
        hops: vec![],
        reached: false,
    };
    assert_eq!(path_header(Some(&empty), ""), "PATH TO 1.1.1.1");
}

/// N1: the PATH HOPS body's honest degrade — `NOT RUN` before the first
/// probe (and an empty ladder), `UNAVAILABLE` on the off-platform
/// degrade; a ran trace with hops gives the ladder its rows (`None`).
#[test]
fn path_state_degrades_honestly() {
    assert_eq!(path_state_token(None), Some("NOT RUN"));
    let unsupported = TraceReport::Unsupported {
        reason: "off-platform",
    };
    assert_eq!(path_state_token(Some(&unsupported)), Some("UNAVAILABLE"));
    let empty = TraceReport::Ran {
        target: Ipv4Addr::LOCALHOST,
        hops: vec![],
        reached: false,
    };
    assert_eq!(path_state_token(Some(&empty)), Some("NOT RUN"));
    let ran = TraceReport::Ran {
        target: Ipv4Addr::LOCALHOST,
        hops: vec![TraceHop {
            ttl: 1,
            outcome: HopOutcome::Silent,
        }],
        reached: false,
    };
    assert_eq!(
        path_state_token(Some(&ran)),
        None,
        "a ran ladder gives rows"
    );
}

/// N1 Option C: the hero topology seats horizontally centred with the
/// outer-node span clamped to 920px — ultrawide bodies never stretch the
/// wires, narrow bodies keep the edge padding.
#[test]
fn chain_xs_centers_and_clamps_the_span() {
    let wide = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(2000.0, 600.0));
    let xs = chain_xs(wide);
    assert_eq!(xs, [540.0, 1000.0, 1460.0], "span clamped to 920px");
    let narrow = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 600.0));
    let xs = chain_xs(narrow);
    assert_eq!(xs[1], 200.0, "the middle node stays centred");
    assert_eq!(xs[0], 24.0, "span = width - 2 * EDGE_PAD");
    assert_eq!(xs[2], 376.0);
}

/// N1: the compact lower split — 42% LINK & ROUTE / 58% PATH HOPS around
/// the vertical hairline (the 16px column gap straddles the split).
#[test]
fn lower_columns_split_42_58() {
    let body = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 200.0));
    let (left, right) = column_rects(body);
    assert_eq!(left.min.x, 0.0);
    assert_eq!(left.max.x, 412.0, "42% of the body minus the half gap");
    assert_eq!(right.min.x, 428.0);
    assert_eq!(right.max.x, 1000.0);
}

/// The T1 rhythm pins read through a runtime seam — a bare const assertion
/// would be compile-time evaluated and trip clippy's
/// `assertions_on_constants` (the header's `PinnedGeometry` pattern):
/// (row pitch, breathing pad, topology extent).
fn rhythm_pins() -> (f32, f32, f32) {
    (ROW_PITCH, LOWER_PAD, TOPO_UP + TOPO_DOWN)
}

/// T1: the lower split anchors at the BODY FLOOR — `bar.min.y - LOWER_H -
/// LOWER_GAP` — so the band seats directly above the bottom bar with the
/// 14px moat; a body too short to host the band AND the centred topology
/// degrades the split away (`None` — the topology wins, the hairline never
/// overlaps the hero chain).
#[test]
fn lower_split_anchors_at_the_body_floor() {
    let body = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1240.0, 630.0));
    let bar = Rect::from_min_size(
        egui::pos2(0.0, body.max.y - bottom_bar_h()),
        egui::vec2(1240.0, bottom_bar_h()),
    );
    let split = split_anchor(body, bar).expect("the 630px body hosts the band");
    assert!(
        (split - (bar.min.y - LOWER_H - LOWER_GAP)).abs() < 0.01,
        "the split rides the body-floor anchor formula"
    );
    // The band between the hairline and the moat is exactly the natural
    // height: the 26px pitch ladder + the 12px breathings.
    let band_h = bar.min.y - LOWER_GAP - split;
    assert!((band_h - LOWER_H).abs() < 0.01);
    let (pitch, pad, _) = rhythm_pins();
    assert!(pitch >= 26.0, "the roomy row rhythm");
    assert!(pad >= 12.0, "the top/bottom breathing room");
    // A short body: the split degrades away instead of overlapping.
    let short = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1240.0, 260.0));
    let short_bar = Rect::from_min_size(egui::pos2(0.0, 238.0), egui::vec2(1240.0, 22.0));
    assert_eq!(split_anchor(short, short_bar), None);
}

/// The DIAG bottom bar's height (the anchor fixture mirrors it).
fn bottom_bar_h() -> f32 {
    22.0
}

/// T1: the hero topology seats VERTICALLY CENTRED in the upper stage —
/// the bus line rides so the node-box top above and the DNS sub-line
/// bottom below keep EQUAL air (~180px topology in the stage above the
/// split); a cramped stage clamps clear of the body top instead of
/// clipping the chain.
#[test]
fn topology_centers_in_the_upper_stage() {
    let body = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1240.0, 630.0));
    let stage_bottom = 419.0;
    let bus_cy = topology_bus_cy(body, stage_bottom);
    let air_up = bus_cy - TOPO_UP;
    let air_down = stage_bottom - (bus_cy + TOPO_DOWN);
    assert!(
        (air_up - air_down).abs() < 0.01,
        "equal air above / below the topology"
    );
    let (_, _, topo_h) = rhythm_pins();
    assert!(
        (170.0..=190.0).contains(&topo_h),
        "the ~180px topology extent"
    );
    // The clamp: a cramped stage never rides the topology above the body.
    let cramped = topology_bus_cy(body, 120.0);
    assert!(cramped >= TOPO_UP + TOPO_MARGIN - 0.01);
}
