//! UN5 DIAG-driver tests: the drain contract (lane updates accumulate into
//! the render data; the trace lane closes the run and stamps its age) and
//! the unswept state. Channel-fed — no threads, no probes, no host.

use std::sync::mpsc;

use ott_core::net_diag::{BurstReading, TraceReport};

use super::diag::{test_run, DiagUpdate};

/// The drain accumulates every delivered lane; the trace (last lane)
/// clears the in-flight flag and stamps the `RUN <age> AGO` clock.
#[test]
fn drain_accumulates_lanes_and_closes_on_trace() {
    let (tx, rx) = mpsc::channel();
    let mut run = test_run(rx);
    tx.send(DiagUpdate::GatewayRtt(BurstReading::Measured {
        rtt_ms: 0.4,
        jitter_ms: None,
        loss_pct: 0.0,
    }))
    .expect("send");
    tx.send(DiagUpdate::InternetRtt(BurstReading::NoReply))
        .expect("send");
    run.drain();
    assert_eq!(
        run.data.gateway_rtt,
        Some(BurstReading::Measured {
            rtt_ms: 0.4,
            jitter_ms: None,
            loss_pct: 0.0
        })
    );
    assert_eq!(run.data.internet_rtt, Some(BurstReading::NoReply));
    assert!(run.data.probing, "the run is still in flight");
    assert!(run.data.trace_age.is_none());

    tx.send(DiagUpdate::Trace(TraceReport::Unsupported {
        reason: "off-Linux",
    }))
    .expect("send");
    run.drain();
    assert!(matches!(
        run.data.trace,
        Some(TraceReport::Unsupported { .. })
    ));
    assert!(!run.data.probing, "the trace closes the run");
    assert_eq!(run.data.trace_age.as_deref(), Some("0 S"));
    // The closed run drops its handle: a second drain is a no-op.
    run.drain();
    assert_eq!(run.data.trace_age.as_deref(), Some("0 S"));
}

/// The unswept state drains nothing and never invents a lane.
#[test]
fn unswept_run_is_inert() {
    let mut run = super::diag::DiagRun::new();
    run.drain();
    assert!(!run.has_run());
    assert!(run.data.gateway_rtt.is_none());
    assert!(run.data.dns.is_empty());
    assert!(run.data.trace.is_none());
}
