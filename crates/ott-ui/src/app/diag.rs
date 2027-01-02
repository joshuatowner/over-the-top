//! UN5: the DIAG probe-run driver — the blocking collectors (gateway
//! 5-ping burst, internet 5-ping burst, DNS A/AAAA, hop trace) run on a
//! background thread (probes block for seconds — never on the UI thread,
//! the `probes.rs` precedent), each lane delivered as it completes so the
//! DIAG lanes fill progressively. **Real probes only** (UN1): an ICMP
//! socket that cannot open reports the honest `Unavailable` reading —
//! never a mock latency.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use eframe::egui;
use ott_core::net_diag::{
    live_default_route_v4, live_icmp_probe, ping_burst, BurstReading, DnsKind, DnsProbe, DnsTiming,
    HopTracer, TraceReport,
};

use crate::widgets::global_network::diag::DiagData;

/// The name the resolver queries time (a real, resolvable name — the
/// documented DIAG measurement target; P1 keeps it fixed).
pub const DNS_QUERY_NAME: &str = "example.com";

/// One lane's completed outcome delivered by the DIAG run thread.
pub enum DiagUpdate {
    /// The gateway's 5-ping burst reading (only when a real next-hop exists).
    GatewayRtt(BurstReading),
    /// The internet target's 5-ping burst reading.
    InternetRtt(BurstReading),
    /// The A + AAAA resolver timings.
    Dns(Vec<DnsTiming>),
    /// The hop-trace report (the sweep's last lane — also the run's
    /// completion signal).
    Trace(TraceReport),
}

/// The app-owned DIAG lane state: the accumulating per-lane readings
/// ([`DiagData`] — the hub's DIAG tab renders it) plus the in-flight run's
/// delivery channel.
pub struct DiagRun {
    rx: Option<Receiver<DiagUpdate>>,
    /// The accumulating readings (drained from the run thread per frame).
    pub data: DiagData,
    /// A sweep is in flight (the auto-spawn guard never stacks runs).
    running: bool,
    /// A sweep has ever started (the tab-open auto-spawn fires once).
    ever_run: bool,
    /// Start of the latest sweep (the `RUN <age> AGO` chip's clock).
    started: Option<Instant>,
}

impl DiagRun {
    /// The unswept state: every lane `None`/empty (the tab renders its
    /// honest `NOT RUN` states until the first sweep lands).
    pub fn new() -> Self {
        Self {
            rx: None,
            data: DiagData::default(),
            running: false,
            ever_run: false,
            started: None,
        }
    }

    /// True once a sweep has ever started (the first-open auto-spawn
    /// guard).
    pub fn has_run(&self) -> bool {
        self.ever_run
    }

    /// Drain completed lanes from the in-flight run (call once per frame;
    /// non-blocking — the thread delivers at most one update per lane).
    pub fn drain(&mut self) {
        let Some(rx) = self.rx.as_ref() else {
            return;
        };
        while let Ok(update) = rx.try_recv() {
            match update {
                DiagUpdate::GatewayRtt(r) => self.data.gateway_rtt = Some(r),
                DiagUpdate::InternetRtt(r) => self.data.internet_rtt = Some(r),
                DiagUpdate::Dns(d) => {
                    self.data.dns_target = DNS_QUERY_NAME.to_owned();
                    self.data.dns = d;
                }
                DiagUpdate::Trace(t) => {
                    self.data.trace = Some(t);
                    self.data.probing = false;
                    self.running = false;
                    self.data.trace_age = self.started.map(age_string);
                }
            }
        }
        if !self.running {
            // The trace (last lane) landed: the thread is done, drop the
            // handle so the next sweep starts fresh.
            self.rx = None;
        }
    }

    /// Spawn one full DIAG sweep — gateway ICMP → internet ICMP → DNS
    /// A/AAAA → hop trace — each lane delivered on completion. Replaces
    /// any in-flight run (the old thread's next send fails and it exits;
    /// every probe is bounded, so the worst-case linger is one probe).
    /// `ping_target` is the shipped `ping_up` target (the internet lane +
    /// the trace destination).
    pub fn spawn(&mut self, ctx: &egui::Context, ping_target: &str) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.running = true;
        self.ever_run = true;
        self.started = Some(Instant::now());
        self.data.probing = true;
        self.data.internet_target = ping_target.to_owned();
        let target = ping_target.to_owned();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("ott-diag".into())
            .spawn(move || diag_loop(tx, ctx, target))
            .expect("spawn diag thread");
    }
}

impl Default for DiagRun {
    fn default() -> Self {
        Self::new()
    }
}

/// Test seam: a run seeded with an explicit delivery channel (no thread —
/// the drain contract is unit-tested with hand-fed lane updates).
#[cfg(test)]
pub(super) fn test_run(rx: Receiver<DiagUpdate>) -> DiagRun {
    DiagRun {
        rx: Some(rx),
        running: true,
        ever_run: true,
        started: Some(Instant::now()),
        data: DiagData {
            probing: true,
            ..DiagData::default()
        },
    }
}

/// Human age for the `RUN <age> AGO` chip (the trace is on-demand, not
/// continuous — DIAG §4 freshness).
fn age_string(started: Instant) -> String {
    let secs = started.elapsed().as_secs();
    match secs {
        0..=59 => format!("{secs} S"),
        60..=3599 => format!("{} MIN", secs / 60),
        _ => format!("{} H", secs / 3600),
    }
}

/// The DIAG run thread: bounded real probes, each lane delivered as it
/// completes (the lanes fill progressively; the UI repaints per delivery).
/// Never mocks (UN1): an ICMP socket that cannot open reports the honest
/// `Unavailable` reading; the trace degrades cleanly off-Linux.
fn diag_loop(tx: Sender<DiagUpdate>, ctx: egui::Context, target: String) {
    let deliver = |update: DiagUpdate| {
        if tx.send(update).is_err() {
            return false; // the UI went away — stop the sweep
        }
        ctx.request_repaint();
        true
    };
    let mut probe = live_icmp_probe();
    // Gateway lane: only when a real default route carries a next-hop
    // (an on-link default has no gateway to ping — never `0.0.0.0`).
    // DF1: the 5-ping burst rides the same honest ICMP wiring.
    if let Some(gw) = live_default_route_v4().and_then(|route| route.gateway) {
        let reading = ping_burst(&mut *probe, &gw.to_string());
        if !deliver(DiagUpdate::GatewayRtt(reading)) {
            return;
        }
    }
    // Internet lane (the shipped ping target), same burst grammar.
    let reading = ping_burst(&mut *probe, &target);
    if !deliver(DiagUpdate::InternetRtt(reading)) {
        return;
    }
    // DNS lane: A + AAAA against the configured resolver (the bounded,
    // stdlib-only hand-rolled UDP lane from UN3).
    let mut dns = DnsProbe::from_resolv_conf();
    let timings = vec![
        dns.query(DNS_QUERY_NAME, DnsKind::A),
        dns.query(DNS_QUERY_NAME, DnsKind::Aaaa),
    ];
    if !deliver(DiagUpdate::Dns(timings)) {
        return;
    }
    // Hop lane: the bounded errqueue trace (30 hops, 1 s/hop).
    let report = match target.parse::<std::net::Ipv4Addr>() {
        Ok(v4) => HopTracer::new().trace(v4),
        Err(_) => TraceReport::Unsupported {
            reason: "target is not an IPv4 literal",
        },
    };
    let _ = tx.send(DiagUpdate::Trace(report));
    ctx.request_repaint();
}
