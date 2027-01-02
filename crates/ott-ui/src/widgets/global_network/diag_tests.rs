//! UN5 / v01310 D1 DIAG-tab honesty tests: the RTT degrade chain (a silent
//! gateway is never `0 ms`, an unavailable probe is never a latency), the
//! resolver `STUB`/`DIRECT` chip, the DNS outcome tokens, and the finalized
//! chain / DNS-bar token+tone helpers (the only `#c40606` triggers). Pure
//! data — no probes, no host.

use std::time::Duration;

use ott_core::net_diag::{DnsKind, DnsOutcome, DnsTiming, RttReading};

use super::diag::{
    bridge_token, dns_bar_addr, dns_bar_value, dns_token, resolver_chip, rtt_token, DiagData, Tone,
};

/// Iron rule 2: `NO REPLY` is never `0 ms` and never a measurement; the
/// capability state never carries a latency; only a real round-trip is
/// live ink.
#[test]
fn rtt_chain_is_honest() {
    let (token, live) = rtt_token(Some(&RttReading::Measured { ms: 0.4 }));
    assert_eq!(token, "0.4 ms");
    assert!(live);

    let (token, live) = rtt_token(Some(&RttReading::NoReply));
    assert_eq!(token, "NO REPLY");
    assert!(
        !live,
        "a silent gateway is a failure to hear, never a success"
    );
    assert!(!token.contains('0'), "never a zero-millisecond reading");

    let (token, live) = rtt_token(Some(&RttReading::Unavailable {
        reason: "permission denied".into(),
    }));
    assert_eq!(token, "ICMP UNAVAILABLE");
    assert!(!live, "the capability state is dim, never a number");

    // Before the first probe: the honest NOT RUN state.
    let (token, live) = rtt_token(None);
    assert_eq!(token, "NOT RUN");
    assert!(!live);
}

/// NP2 §1.2: a loopback resolver is a STUB (its timing measures the
/// stub, not the upstream); a public resolver is DIRECT; no configured
/// resolver is the honest diagnosis state.
#[test]
fn resolver_chip_marks_stub_vs_direct() {
    assert_eq!(resolver_chip(Some("127.0.0.53".parse().unwrap())), "STUB");
    assert_eq!(resolver_chip(Some("8.8.8.8".parse().unwrap())), "DIRECT");
    assert_eq!(resolver_chip(None), "NO RESOLVER");
}

/// Iron rule 4: rcode states are outcomes, not errors to hide — and
/// `TIMEOUT` is a distinct state from any rcode.
#[test]
fn dns_outcomes_are_labels_not_hides() {
    let answered = DnsTiming {
        server: Some("8.8.8.8".parse().unwrap()),
        kind: DnsKind::A,
        outcome: DnsOutcome::Answered {
            rcode: 0,
            answers: 2,
            addresses: vec!["93.184.216.34".parse().unwrap()],
            rtt: Duration::from_secs_f64(0.0161),
        },
    };
    assert_eq!(dns_token(&answered), "16.1 ms · NOERROR");
    let timeout = DnsTiming {
        server: Some("8.8.8.8".parse().unwrap()),
        kind: DnsKind::Aaaa,
        outcome: DnsOutcome::Timeout,
    };
    assert_eq!(dns_token(&timeout), "TIMEOUT");
    let nxdomain = DnsTiming {
        server: None,
        kind: DnsKind::A,
        outcome: DnsOutcome::NoResolver,
    };
    assert_eq!(dns_token(&nxdomain), "NO RESOLVER");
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

/// D1: the inline bridge token+tone — a measured RTT is `X.X MS` at
/// `Sub`; a silent hop is `NO REPLY` at `Broken` (the only red); an
/// untested lane is `UNTESTED` at `Dim`; before the probe `NOT RUN`.
#[test]
fn bridge_token_marks_broken_and_untested() {
    let (t, tone) = bridge_token(Some(&RttReading::Measured { ms: 0.9 }), false);
    assert_eq!(t, "0.9 MS");
    assert_eq!(tone, Tone::Sub);

    let (t, tone) = bridge_token(Some(&RttReading::NoReply), false);
    assert_eq!(t, "NO REPLY");
    assert_eq!(tone, Tone::Broken, "a silent hop is the only red");

    let (t, tone) = bridge_token(None, true);
    assert_eq!(t, "UNTESTED");
    assert_eq!(tone, Tone::Dim);

    let (t, tone) = bridge_token(None, false);
    assert_eq!(t, "NOT RUN");
    assert_eq!(tone, Tone::Dim);
}

/// D1: the DNS-bar value tone — a clean `NOERROR` resolves to `X.X MS` at
/// `Ink`; `TIMEOUT` / `SERVFAIL` / `REFUSED` / `NO RESOLVER` are `Broken`;
/// `NXDOMAIN` and socket errors stay monochrome.
#[test]
fn dns_bar_value_red_only_on_true_failures() {
    let ok = DnsTiming {
        server: Some("1.1.1.1".parse().unwrap()),
        kind: DnsKind::A,
        outcome: DnsOutcome::Answered {
            rcode: 0,
            answers: 1,
            addresses: vec!["93.184.216.34".parse().unwrap()],
            rtt: Duration::from_secs_f64(0.0112),
        },
    };
    let (v, tone) = dns_bar_value(&[ok]);
    assert_eq!(v, "11.2 MS");
    assert_eq!(tone, Tone::Ink);

    let servfail = DnsTiming {
        server: Some("1.1.1.1".parse().unwrap()),
        kind: DnsKind::A,
        outcome: DnsOutcome::Answered {
            rcode: 2,
            answers: 0,
            addresses: vec![],
            rtt: Duration::from_millis(5),
        },
    };
    assert_eq!(
        dns_bar_value(&[servfail]),
        ("SERVFAIL".to_owned(), Tone::Broken)
    );

    let timeout = DnsTiming {
        server: Some("1.1.1.1".parse().unwrap()),
        kind: DnsKind::A,
        outcome: DnsOutcome::Timeout,
    };
    assert_eq!(
        dns_bar_value(&[timeout]),
        ("TIMEOUT".to_owned(), Tone::Broken)
    );

    // No sample yet: honest NOT RUN, dim.
    assert_eq!(dns_bar_value(&[]), ("NOT RUN".to_owned(), Tone::Dim));
}

/// D1: the DNS-bar resolver address carries the ` (STUB)` suffix for a
/// loopback resolver and stays bare for a public one; no resolver is the
/// honest `NO RESOLVER` diagnosis.
#[test]
fn dns_bar_addr_marks_stub() {
    let stub = DnsTiming {
        server: Some("127.0.0.53".parse().unwrap()),
        kind: DnsKind::A,
        outcome: DnsOutcome::Timeout,
    };
    assert_eq!(dns_bar_addr(&[stub]), ("127.0.0.53".to_owned(), true));

    let direct = DnsTiming {
        server: Some("1.1.1.1".parse().unwrap()),
        kind: DnsKind::A,
        outcome: DnsOutcome::Timeout,
    };
    assert_eq!(dns_bar_addr(&[direct]), ("1.1.1.1".to_owned(), false));

    assert_eq!(dns_bar_addr(&[]), ("NO RESOLVER".to_owned(), false));
}
