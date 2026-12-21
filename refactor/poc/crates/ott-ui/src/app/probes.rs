//! T28 probe plumbing for the status badges: deterministic mock probes
//! sampled on the UI thread in direct/`--demo` modes, or the real
//! `SurgePingProbe`/`ReqwestHttpProbe` on a background thread in live mode
//! (probes block for seconds — never on the UI thread).

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use ott_core::{HttpProbe, MockHttpProbe, MockPingProbe, PingProbe, PingResult, WebResult};

use super::UpdateCadence;
use crate::widgets::net_status::NetStatusState;

/// One tagged probe outcome delivered by the live probe thread.
pub enum ProbeUpdate {
    Ping(PingResult),
    Web(WebResult),
}

/// O3: the configured probe targets + cadences (v1 `network.pingIp` /
/// `webUrl` and `timing.pingUpdateInterval` / `webUpdateInterval`).
#[derive(Debug, Clone)]
pub(super) struct ProbeTiming {
    ping_target: String,
    web_target: String,
    ping_every: Duration,
    web_every: Duration,
}

impl ProbeTiming {
    fn from_config(config: &ott_core::Config) -> Self {
        Self {
            ping_target: config.ping_target.clone(),
            web_target: config.web_target.clone(),
            ping_every: Duration::from_millis(config.ping_interval_ms.max(1)),
            web_every: Duration::from_millis(config.web_interval_ms.max(1)),
        }
    }
}

/// O3: the probe thread's delivery handles — result channel, stop receiver
/// and repaint context (bundled to stay under the workspace
/// `too_many_arguments` lint).
struct ProbeDelivery {
    tx: Sender<ProbeUpdate>,
    stop_rx: Receiver<()>,
    ctx: egui::Context,
}

/// Where the status badges' probe outcomes come from.
pub enum ProbeSource {
    /// Mock probes sampled on the UI thread at the configured cadences
    /// (direct, `--demo`, and headless test modes).
    Direct {
        ping: MockPingProbe,
        web: MockHttpProbe,
        ping_cadence: UpdateCadence,
        web_cadence: UpdateCadence,
        timing: ProbeTiming,
    },
    /// Real probes on a background thread (live mode).
    Live {
        rx: Receiver<ProbeUpdate>,
        /// Held (never read) so dropping the app stops the probe thread.
        #[allow(dead_code)]
        stop: Option<Sender<()>>,
    },
}

impl ProbeSource {
    /// Deterministic mock probes at the configured ping/web targets and
    /// cadences (O3: wired from [`ott_core::Config`]).
    pub fn direct(config: &ott_core::Config) -> Self {
        let timing = ProbeTiming::from_config(config);
        Self::Direct {
            ping: MockPingProbe::new(),
            web: MockHttpProbe::new(),
            ping_cadence: UpdateCadence::new(timing.ping_every),
            web_cadence: UpdateCadence::new(timing.web_every),
            timing,
        }
    }

    /// Feed this frame's probe outcomes into `state` at `now_ms`
    /// (direct: cadence-gated mock calls; live: drain the probe thread).
    pub fn tick(&mut self, state: &mut NetStatusState, now_ms: u64) {
        match self {
            Self::Direct {
                ping,
                web,
                ping_cadence,
                web_cadence,
                timing,
            } => {
                if ping_cadence.due(now_ms) {
                    let result = ping.ping(&timing.ping_target);
                    state.push_ping(&result, now_ms);
                }
                if web_cadence.due(now_ms) {
                    let result = web.check(&timing.web_target);
                    state.push_web(&result, now_ms);
                }
            }
            Self::Live { rx, .. } => {
                while let Ok(update) = rx.try_recv() {
                    match update {
                        ProbeUpdate::Ping(result) => state.push_ping(&result, now_ms),
                        ProbeUpdate::Web(result) => state.push_web(&result, now_ms),
                    }
                }
            }
        }
    }

    /// Spawn the live probe thread with real probes (graceful mock fallback
    /// when the ICMP socket cannot open), repainting the UI per outcome.
    pub fn spawn_live(ctx: egui::Context, config: &ott_core::Config) -> Self {
        let ping: Box<dyn PingProbe + Send> = match ott_core::SurgePingProbe::new() {
            Ok(probe) => Box::new(probe),
            Err(_) => Box::new(MockPingProbe::new()),
        };
        let web: Box<dyn HttpProbe + Send> =
            Box::new(ott_core::ReqwestHttpProbe::new(Duration::from_secs(5)));
        let timing = ProbeTiming::from_config(config);
        let (tx, rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let delivery = ProbeDelivery { tx, stop_rx, ctx };
        std::thread::Builder::new()
            .name("ott-probes".into())
            .spawn(move || probe_loop(ping, web, delivery, timing))
            .expect("spawn probe thread");
        Self::Live {
            rx,
            stop: Some(stop_tx),
        }
    }
}

/// Probe-thread loop: fire each probe at its configured interval, deliver
/// outcomes, and stop when the UI drops the channel or the stop handle.
fn probe_loop(
    mut ping: Box<dyn PingProbe + Send>,
    mut web: Box<dyn HttpProbe + Send>,
    delivery: ProbeDelivery,
    timing: ProbeTiming,
) {
    let ProbeDelivery { tx, stop_rx, ctx } = delivery;
    let mut next_ping = Instant::now();
    let mut next_web = Instant::now();
    loop {
        let now = Instant::now();
        if now >= next_ping {
            let result = ping.ping(&timing.ping_target);
            if tx.send(ProbeUpdate::Ping(result)).is_err() {
                break;
            }
            ctx.request_repaint();
            next_ping = now + timing.ping_every;
        }
        if now >= next_web {
            let result = web.check(&timing.web_target);
            if tx.send(ProbeUpdate::Web(result)).is_err() {
                break;
            }
            ctx.request_repaint();
            next_web = now + timing.web_every;
        }
        let wait = next_ping
            .min(next_web)
            .saturating_duration_since(Instant::now());
        if matches!(
            stop_rx.recv_timeout(wait),
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected)
        ) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Direct mode fires both cadences on the first tick, then respects the
    /// configured intervals (O3: v1 defaults 2.5s/10s; deterministic virtual
    /// clock injected by the caller).
    #[test]
    fn direct_mode_fires_cadences_once_per_interval() {
        let config = ott_core::Config::default();
        let mut source = ProbeSource::direct(&config);
        let mut state = NetStatusState::new();

        source.tick(&mut state, 0);
        assert_eq!(state.ping().value(), "12");
        assert!(!state.ping().error());
        assert_eq!(state.web().value(), "48");

        // Inside the ping interval: no new push (value unchanged).
        source.tick(&mut state, 1_000);
        assert_eq!(state.ping().value(), "12");
        // Past it: the scripted second row (also Ok, different latency).
        source.tick(&mut state, 2_600);
        assert_eq!(state.ping().value(), "13");
        // The 10s web cadence has not fired a second time yet.
        source.tick(&mut state, 9_000);
        assert_eq!(state.web().value(), "48");
        source.tick(&mut state, 10_400);
        assert_eq!(state.web().value(), "53");
    }

    /// Live mode drains tagged results from the channel into the badges.
    #[test]
    fn live_mode_drains_tagged_probe_results() {
        let (tx, rx) = mpsc::channel();
        let mut source = ProbeSource::Live { rx, stop: None };
        let mut state = NetStatusState::new();

        tx.send(ProbeUpdate::Ping(PingResult::Err("down".into())))
            .expect("send");
        tx.send(ProbeUpdate::Web(WebResult::Ok {
            latency_ms: 61.3,
            status: 200,
        }))
        .expect("send");
        source.tick(&mut state, 500);

        assert!(state.ping().error());
        assert_eq!(state.ping().value(), "ERR");
        assert!(!state.web().error());
        assert_eq!(state.web().value(), "61");
    }
}
