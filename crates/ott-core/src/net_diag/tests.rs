//! UN3 contract tests: the gateway LE/BE-hex parsers (NP2 §1.1), the
//! stdlib DNS wire format + honest outcome states (NP2 §1.2), the
//! errqueue hop classifier + bounded trace (NP2 §1.4), and the ICMP
//! `RttReading` honesty mapping (NP2 iron rules 2/3 — `NO REPLY` is never
//! `0 ms`, a capability failure is never a measurement).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use super::dns::{
    build_dns_query, is_stub_resolver, parse_dns_response, parse_resolv_conf, rcode_label, DnsKind,
    DnsOutcome, DnsProbe,
};
use super::route::{parse_default_route_v4, parse_default_route_v6};
use super::trace::{
    classify_event, parse_errqueue, probe_port, ErrqueueEvent, HopOutcome, HopTracer, TraceLimits,
    TraceReport,
};
use super::RttReading;
use crate::probes::PingResult;

fn v4(o: [u8; 4]) -> IpAddr {
    IpAddr::V4(Ipv4Addr::from(o))
}

// ---- route: IPv4 (little-endian hex Gateway column) -------------------

const ROUTE_TABLE: &str = "Iface\tDestination\tGateway\tFlags\n\
     enp11s0\t00000000\tFE01A8C0\t0003\n\
     wg0\t0000080A\t00000000\t0001\n";

#[test]
fn v4_default_route_decodes_le_gateway() {
    let route = parse_default_route_v4(ROUTE_TABLE).expect("default route");
    assert_eq!(route.iface, "enp11s0");
    // FE01A8C0 is the kernel's LE word for 192.168.1.254 (host-verified).
    assert_eq!(route.gateway, Some(Ipv4Addr::from([192, 168, 1, 254])));
}

#[test]
fn v4_on_link_default_has_no_gateway() {
    let table = "Iface\tDestination\tGateway\nonlink0\t00000000\t00000000\n";
    let route = parse_default_route_v4(table).expect("default route");
    // An on-link default (zero gateway) is `None` — never `0.0.0.0`.
    assert_eq!(route.gateway, None);
}

#[test]
fn v4_no_default_route_is_none() {
    let table = "Iface\tDestination\tGateway\nwg0\t0000080A\t00000000\n";
    assert!(parse_default_route_v4(table).is_none());
}

#[test]
fn v4_malformed_rows_drop_without_panic() {
    // Short / non-hex / wrong-length cells degrade, never panic.
    assert!(parse_default_route_v4("Iface\tDest\nx\t00\n").is_none());
    assert!(parse_default_route_v4("Iface\tDest\tGateway\neth0\t00000000\tZZZZZZZZ\n").is_some());
    let route = parse_default_route_v4("Iface\tDest\tGateway\neth0\t00000000\tZZZZZZZZ\n")
        .expect("row kept");
    assert_eq!(route.gateway, None); // unparseable gateway → honest None
}

// ---- route: IPv6 (big-endian hex next-hop column) ---------------------

#[test]
fn v6_default_route_decodes_be_next_hop() {
    let table = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 \
                 fe80000000000000eec302fffeea1f01 00000064 00000021 00000000 00000003  enp11s0\n";
    let route = parse_default_route_v6(table).expect("v6 default");
    assert_eq!(route.iface, "enp11s0");
    assert_eq!(
        route.next_hop,
        "fe80::eec3:2ff:feea:1f01".parse::<Ipv6Addr>().unwrap()
    );
}

#[test]
fn v6_unspecified_next_hop_is_not_a_gateway() {
    // The kernel null entry (::/0, all-zero next-hop, metric ffffffff).
    let table = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 \
                 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200       lo\n";
    assert!(parse_default_route_v6(table).is_none());
}

#[test]
fn v6_lowest_metric_default_wins() {
    let table = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 \
                 fe800000000000000000000000000002 000000ff 00000001 00000000 00000003  eth9\n\
                 00000000000000000000000000000000 00 00000000000000000000000000000000 00 \
                 fe800000000000000000000000000001 00000064 00000001 00000000 00000003  eth0\n";
    let route = parse_default_route_v6(table).expect("v6 default");
    // eth0 metric 0x64=100 < eth9 0xff=255 → eth0 wins.
    assert_eq!(route.iface, "eth0");
    assert_eq!(route.next_hop, "fe80::1".parse::<Ipv6Addr>().unwrap());
}

#[test]
fn v6_no_default_route_is_none() {
    // Only a /60 RA route, no ::/0 → the honest NO V6 DEFAULT state.
    let table = "260017003ec328b00000000000000000 3c 00000000000000000000000000000000 00 \
                 fe80000000000000eec302fffeea1f01 00000064 00000001 00000000 08000003  enp11s0\n";
    assert!(parse_default_route_v6(table).is_none());
}

#[test]
fn v6_malformed_rows_drop_without_panic() {
    assert!(parse_default_route_v6("short row\n").is_none());
    assert!(parse_default_route_v6(
        "00000000000000000000000000000000 00 00000000000000000000000000000000 00 ZZZZ 00 0 0 0 eth0\n"
    )
    .is_none());
}

// ---- dns: resolv.conf + query builder ---------------------------------

#[test]
fn resolv_conf_parses_nameservers_and_skips_junk() {
    let text = "# comment\nnameserver 8.8.8.8\nnameserver 1.1.1.1\nnameserver 8.8.8.8\n\
                bogus\nnameserverfoo 9.9.9.9\n";
    assert_eq!(
        parse_resolv_conf(text),
        vec![v4([8, 8, 8, 8]), v4([1, 1, 1, 1])] // deduped, order kept
    );
}

#[test]
fn build_dns_query_a_encodes_name_and_header() {
    let q = build_dns_query(0x42, "example.com", DnsKind::A).expect("builds");
    assert_eq!(u16::from_be_bytes([q[0], q[1]]), 0x42); // id
    assert_eq!(u16::from_be_bytes([q[2], q[3]]), 0x0100); // flags: RD=1
    assert_eq!(u16::from_be_bytes([q[4], q[5]]), 1); // QDCOUNT
    assert_eq!(q[12], 7); // "example"
    assert_eq!(&q[13..20], b"example");
    assert_eq!(q[20], 3); // "com"
    assert_eq!(&q[21..24], b"com");
    assert_eq!(q[24], 0); // root terminator
    assert_eq!(u16::from_be_bytes([q[25], q[26]]), 1); // QTYPE A
    assert_eq!(u16::from_be_bytes([q[27], q[28]]), 1); // QCLASS IN
}

#[test]
fn build_dns_query_rejects_bad_names() {
    assert!(build_dns_query(1, "", DnsKind::A).is_none());
    assert!(build_dns_query(1, "ex..ample.com", DnsKind::A).is_none());
    assert!(build_dns_query(1, &"a".repeat(64), DnsKind::A).is_none());
}

// ---- dns: response parser ---------------------------------------------

/// Build a minimal DNS response: question (example.com / `qtype`), then
/// `answers` RRs (each `(rrtype, rdata)`) with the name compressed to the
/// question (`0xC00C` pointer). The parser only reads rcode + the answer
/// RRs, so the QR bit is set for realism.
fn dns_response(id: u16, rcode: u8, qtype: u16, answers: &[(u16, &[u8])]) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&id.to_be_bytes());
    p.extend_from_slice(&(0x8000 | (rcode as u16 & 0x0F)).to_be_bytes()); // QR=1 + rcode
    p.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT
    p.extend_from_slice(&(answers.len() as u16).to_be_bytes()); // ANCOUNT
    p.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT
    p.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT
    for label in "example.com".split('.') {
        p.push(label.len() as u8);
        p.extend_from_slice(label.as_bytes());
    }
    p.push(0);
    p.extend_from_slice(&qtype.to_be_bytes());
    p.extend_from_slice(&1u16.to_be_bytes()); // QCLASS IN
    for (rtype, rdata) in answers {
        p.extend_from_slice(&[0xC0, 0x0C]); // compressed name → offset 12
        p.extend_from_slice(&rtype.to_be_bytes());
        p.extend_from_slice(&1u16.to_be_bytes()); // CLASS IN
        p.extend_from_slice(&300u32.to_be_bytes()); // TTL
        p.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
        p.extend_from_slice(rdata);
    }
    p
}

#[test]
fn dns_response_noerror_a_record() {
    let packet = dns_response(0x1234, 0, 1, &[(1, &[93, 184, 216, 34])]);
    let resp = parse_dns_response(0x1234, &packet, DnsKind::A).expect("parses");
    assert_eq!(resp.rcode, 0);
    assert_eq!(resp.answers, 1);
    assert_eq!(resp.addresses, vec![v4([93, 184, 216, 34])]);
}

#[test]
fn dns_response_nxdomain_is_an_outcome_not_an_error() {
    let packet = dns_response(0xABCD, 3, 1, &[]);
    let resp = parse_dns_response(0xABCD, &packet, DnsKind::A).expect("parses");
    assert_eq!(resp.rcode, 3);
    assert_eq!(rcode_label(resp.rcode), "NXDOMAIN");
    assert!(resp.addresses.is_empty());
}

#[test]
fn dns_response_aaaa_record() {
    let rdata = [0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let packet = dns_response(1, 0, 28, &[(28, &rdata)]);
    let resp = parse_dns_response(1, &packet, DnsKind::Aaaa).expect("parses");
    assert_eq!(resp.addresses.len(), 1);
    assert!(resp.addresses[0].is_ipv6());
}

#[test]
fn dns_response_id_mismatch_or_short_packet_drops() {
    let packet = dns_response(0x1111, 0, 1, &[(1, &[1, 2, 3, 4])]);
    // A stray response (wrong ID) is never trusted.
    assert!(parse_dns_response(0x2222, &packet, DnsKind::A).is_none());
    // A truncated packet drops, never panics.
    assert!(parse_dns_response(1, &[0, 1, 2], DnsKind::A).is_none());
}

#[test]
fn rcode_labels_and_stub_detection() {
    assert_eq!(rcode_label(0), "NOERROR");
    assert_eq!(rcode_label(2), "SERVFAIL");
    assert_eq!(rcode_label(3), "NXDOMAIN");
    assert_eq!(rcode_label(99), "RCODE?"); // unknown → honest, never a guess
    assert!(is_stub_resolver(v4([127, 0, 0, 53]))); // systemd-resolved stub
    assert!(!is_stub_resolver(v4([8, 8, 8, 8])));
}

// ---- dns: live probe (bounded error paths) ----------------------------

#[test]
fn dns_probe_without_resolver_reports_no_resolver() {
    let mut probe = DnsProbe::with_timeout(vec![], Duration::from_millis(50));
    let timing = probe.query("example.com", DnsKind::A);
    assert_eq!(timing.server, None);
    assert!(matches!(timing.outcome, DnsOutcome::NoResolver));
}

#[test]
fn dns_probe_unreachable_server_is_bounded_not_fake() {
    // 192.0.2.0/24 (RFC 5737 TEST-NET-1) is never routed — the query must
    // degrade to Timeout/Err within the window, never a fake Answered.
    let server = v4([192, 0, 2, 1]);
    let mut probe = DnsProbe::with_timeout(vec![server], Duration::from_millis(150));
    let timing = probe.query("example.com", DnsKind::A);
    assert_eq!(timing.server, Some(server));
    assert!(
        !matches!(timing.outcome, DnsOutcome::Answered { .. }),
        "an unreachable resolver must never report a fake answer: {:?}",
        timing.outcome
    );
}

// ---- trace: pure errqueue parser + classifier -------------------------

#[test]
fn probe_port_increments_per_hop() {
    assert_eq!(probe_port(1), 33435);
    assert_eq!(probe_port(30), 33464);
}

#[test]
fn parse_errqueue_decodes_offender() {
    // sock_extended_err (16 B) + offender sockaddr_in (192.168.1.254).
    let mut data = vec![0u8; 32];
    data[0] = 113; // ee_errno = EHOSTUNREACH
    data[1] = 2; // ee_origin = SO_EE_ORIGIN_ICMP
    data[2] = 11; // ee_type = ICMP_TIME_EXCEEDED
    data[3] = 0; // ee_code = 0 (in transit)
    data[16] = 2; // offender sin_family = AF_INET (host-order low byte)
    data[20..24].copy_from_slice(&[192, 168, 1, 254]); // sin_addr, network order
    let ev = parse_errqueue(&data).expect("decodes");
    assert_eq!((ev.ee_type, ev.ee_code), (11, 0));
    assert_eq!(ev.offender, Some(Ipv4Addr::new(192, 168, 1, 254)));
}

#[test]
fn parse_errqueue_short_payload_drops() {
    assert!(parse_errqueue(&[0u8; 8]).is_none());
}

#[test]
fn classify_time_exceeded_names_the_router() {
    let ev = ErrqueueEvent {
        ee_type: 11,
        ee_code: 0,
        offender: Some(Ipv4Addr::new(192, 168, 1, 254)),
    };
    let rtt = Duration::from_millis(2);
    assert_eq!(
        classify_event(&ev, Ipv4Addr::new(8, 8, 8, 8), rtt),
        HopOutcome::Reply {
            addr: v4([192, 168, 1, 254]),
            rtt
        }
    );
}

#[test]
fn classify_silent_and_reached_outcomes() {
    let target = Ipv4Addr::new(8, 8, 8, 8);
    let rtt = Duration::from_millis(5);
    // TIME_EXCEEDED without an offender → honest silence, never 0 ms.
    let no_offender = ErrqueueEvent {
        ee_type: 11,
        ee_code: 0,
        offender: None,
    };
    assert_eq!(
        classify_event(&no_offender, target, rtt),
        HopOutcome::Silent
    );
    // A dest-unreach PORT error means the destination was reached.
    let port = ErrqueueEvent {
        ee_type: 3,
        ee_code: 3,
        offender: Some(target),
    };
    assert_eq!(
        classify_event(&port, target, rtt),
        HopOutcome::Reached {
            addr: v4([8, 8, 8, 8]),
            rtt
        }
    );
    // Any other error → silence.
    let other = ErrqueueEvent {
        ee_type: 99,
        ee_code: 0,
        offender: Some(target),
    };
    assert_eq!(classify_event(&other, target, rtt), HopOutcome::Silent);
}

#[test]
fn hop_token_is_star_for_silent() {
    assert_eq!(HopOutcome::Silent.token(), "*");
    let reply = HopOutcome::Reply {
        addr: v4([1, 1, 1, 1]),
        rtt: Duration::from_millis(1),
    };
    assert_eq!(reply.token(), "1.1.1.1");
}

#[test]
fn hop_trace_is_bounded_and_honest() {
    // Live errqueue lane to an never-routed target: bounded by max_hops,
    // every hop an honest outcome (a silent hop is `*`, never 0 ms). The
    // exact path is network-dependent, so only the structure is asserted.
    let tracer = HopTracer::with_limits(TraceLimits {
        max_hops: 2,
        hop_timeout: Duration::from_millis(100),
    });
    match tracer.trace(Ipv4Addr::new(192, 0, 2, 1)) {
        TraceReport::Ran { hops, .. } => {
            assert!(hops.len() <= 2, "bounded by max_hops");
            for hop in hops {
                assert!(matches!(
                    hop.outcome,
                    HopOutcome::Silent | HopOutcome::Reply { .. } | HopOutcome::Reached { .. }
                ));
            }
        }
        TraceReport::Unsupported { .. } => {} // off-Linux / no socket: honest degrade
    }
}

// ---- ICMP wiring (RttReading honesty mapping) -------------------------

// ---- live smoke (real /proc read; lenient — host-dependent) -----------

#[test]
fn live_default_route_v4_is_honest() {
    // A real route or an honest None (container without a default route);
    // if a route exists, the iface is real and any gateway is never
    // `0.0.0.0` (the on-link / unspecified honesty contract).
    if let Some(route) = super::route::live_default_route_v4() {
        assert!(!route.iface.is_empty());
        if let Some(gw) = route.gateway {
            assert!(!gw.is_unspecified(), "a gateway is never 0.0.0.0");
        }
    }
}

#[test]
fn live_default_route_v6_is_honest() {
    // Some(real ::/0) or None (the NO V6 DEFAULT state) — both honest,
    // never a synthesized gateway; a real next-hop is never unspecified.
    if let Some(route) = super::route::live_default_route_v6() {
        assert!(!route.iface.is_empty());
        assert!(!route.next_hop.is_unspecified());
    }
}

#[test]
fn rtt_reading_maps_ping_outcomes_honestly() {
    assert_eq!(
        RttReading::from_ping(PingResult::Ok { latency_ms: 12.5 }),
        RttReading::Measured { ms: 12.5 }
    );
    // A failed probe is NO REPLY — never a 0 ms "success".
    assert_eq!(
        RttReading::from_ping(PingResult::Err("timeout".into())),
        RttReading::NoReply
    );
    // A capability failure stays a capability state, never a measurement.
    assert!(matches!(
        RttReading::from_ping(PingResult::Unavailable { reason: "no socket".into() }),
        RttReading::Unavailable { reason } if reason == "no socket"
    ));
}
