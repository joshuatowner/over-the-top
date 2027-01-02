//! DF1 burst-lane contract tests: the jitter / loss pure helpers across
//! the 0/1/2/5-reply and partial-loss shapes, the result folding's honest
//! degrade states, and the slot-cadence pacing + capability degrade.
//! Channel-free, host-free — the pacing pin rides a recording probe.

use std::time::{Duration, Instant};

use super::{
    burst_from_results, compute_jitter_ms, compute_loss_pct, ping_burst, BurstReading, BURST_PINGS,
    BURST_SPACING,
};
use crate::probes::{PingProbe, PingResult, UnavailablePingProbe};

/// A scripted probe recording each call's start (the pacing pin).
#[derive(Default)]
struct TimedPingProbe {
    calls: usize,
    stamps: Vec<Instant>,
}

impl PingProbe for TimedPingProbe {
    fn ping(&mut self, _target: &str) -> PingResult {
        self.calls += 1;
        self.stamps.push(Instant::now());
        PingResult::Ok { latency_ms: 1.0 }
    }
}

#[test]
fn jitter_needs_two_consecutive_samples() {
    let j = compute_jitter_ms;
    assert_eq!(j(&[]), None);
    assert_eq!(j(&[1.0]), None, "a single sample has no delta");
    assert_eq!(j(&[1.0, 2.0]), Some(1.0));
    // |2-1| + |4-2| + |7-4| = 6 over 3 deltas.
    assert_eq!(j(&[1.0, 2.0, 4.0, 7.0]), Some(2.0));
    // A five-reply burst: deltas 2,1,3,1 over 4.
    assert_eq!(j(&[10.0, 12.0, 11.0, 14.0, 13.0]), Some(1.75));
}

#[test]
fn loss_is_sent_minus_received_over_sent() {
    let l = compute_loss_pct;
    assert_eq!(l(5, 5), Some(0.0));
    assert_eq!(l(5, 4), Some(20.0));
    assert_eq!(l(5, 3), Some(40.0));
    assert_eq!(l(5, 0), Some(100.0), "a fully silent burst is honest");
    assert_eq!(l(0, 0), None, "never divides by zero");
}

#[test]
fn burst_folds_results_into_the_honest_reading() {
    let ok = || PingResult::Ok { latency_ms: 1.0 };
    let err = || PingResult::Err("timed out".to_owned());
    let five = |ms: [f64; 5]| {
        ms.iter()
            .map(|m| PingResult::Ok { latency_ms: *m })
            .collect::<Vec<_>>()
    };
    // All five reply: mean RTT, jitter over the four deltas, zero loss.
    assert_eq!(
        burst_from_results(&five([10.0, 12.0, 11.0, 14.0, 13.0])),
        BurstReading::Measured {
            rtt_ms: 12.0,
            jitter_ms: Some(1.75),
            loss_pct: 0.0
        }
    );
    // One reply: no jitter (no consecutive delta), 80% loss.
    assert_eq!(
        burst_from_results(&[ok(), err(), err(), err(), err()]),
        BurstReading::Measured {
            rtt_ms: 1.0,
            jitter_ms: None,
            loss_pct: 80.0
        }
    );
    // Partial loss (3 of 5): 40%, jitter over the two identical samples.
    assert_eq!(
        burst_from_results(&[ok(), ok(), ok(), err(), err()]),
        BurstReading::Measured {
            rtt_ms: 1.0,
            jitter_ms: Some(0.0),
            loss_pct: 40.0
        }
    );
    // All silent: NO REPLY — never a zero-millisecond measurement.
    assert_eq!(
        burst_from_results(&[err(), err(), err(), err(), err()]),
        BurstReading::NoReply
    );
    // A socket that cannot open is the capability state, not a loss.
    let un = || PingResult::Unavailable {
        reason: "no socket".to_owned(),
    };
    assert_eq!(
        burst_from_results(&[un(), un(), un(), un(), un()]),
        BurstReading::Unavailable {
            reason: "no socket".to_owned()
        }
    );
}

#[test]
fn ping_burst_paces_five_pings_on_the_slot_cadence() {
    let mut probe = TimedPingProbe::default();
    let reading = ping_burst(&mut probe, "127.0.0.1");
    assert_eq!(probe.calls, BURST_PINGS, "exactly one ping per slot");
    // Healthy pings answer instantly: the cadence is the spacing alone —
    // four gaps each at least BURST_SPACING, the burst inside its bound.
    for pair in probe.stamps.windows(2) {
        assert!(pair[1] - pair[0] >= BURST_SPACING - Duration::from_millis(2));
    }
    assert!(*probe.stamps.last().unwrap() - probe.stamps[0] <= Duration::from_millis(1500));
    // Five identical replies: zero loss, zero jitter (four zero deltas).
    assert!(matches!(
        reading,
        BurstReading::Measured {
            loss_pct: 0.0,
            jitter_ms: Some(0.0),
            ..
        }
    ));
}

#[test]
fn ping_burst_reports_the_capability_state() {
    let mut probe = UnavailablePingProbe::new("permission denied");
    assert_eq!(
        ping_burst(&mut probe, "127.0.0.1"),
        BurstReading::Unavailable {
            reason: "permission denied".to_owned()
        }
    );
}
