//! T28 probe plumbing for the status badges: deterministic mock probes
//! sampled on the UI thread in direct/`--demo` modes, or the real
//! `SurgePingProbe`/`ReqwestHttpProbe` on a background thread in live mode
//! (probes block for seconds — never on the UI thread).

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use ott_core::{HttpProbe, MockHttpProbe, MockPingProbe, PingProbe, PingResult, WebResult};

use super::UpdateCadence;
use crate::widgets::net_status::{
    NetStatusState, PING_INTERVAL_MS, PING_TARGET, WEB_INTERVAL_MS, WEB_TARGET,
};

/// One tagged probe outcome delivered by the live probe thread.
pub enum ProbeUpdate {
    Ping(PingResult),
    Web(WebResult),
}

/// Where the status badges' probe outcomes come from.
pub enum ProbeSource {
    /// Mock probes sampled on the UI thread at v1's cadences (direct,
    /// `--demo`, and headless test modes).
    Direct {
        ping: MockPingProbe,
        web: MockHttpProbe,
        ping_cadence: UpdateCadence,
        web_cadence: UpdateCadence,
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
    /// Deterministic mock probes at v1's ping/web cadences.
    pub fn direct() -> Self {
        Self::Direct {
            ping: MockPingProbe::new(),
            web: MockHttpProbe::new(),
            ping_cadence: UpdateCadence::new(Duration::from_millis(PING_INTERVAL_MS)),
            web_cadence: UpdateCadence::new(Duration::from_millis(WEB_INTERVAL_MS)),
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
            } => {
                if ping_cadence.due(now_ms) {
                    let result = ping.ping(PING_TARGET);
                    state.push_ping(&result, now_ms);
                }
                if web_cadence.due(now_ms) {
                    let result = web.check(&format!("https://{WEB_TARGET}/"));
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
    pub fn spawn_live(ctx: egui::Context) -> Self {
        let ping: Box<dyn PingProbe + Send> = match ott_core::SurgePingProbe::new() {
            Ok(probe) => Box::new(probe),
            Err(_) => Box::new(MockPingProbe::new()),
        };
        let web: Box<dyn HttpProbe + Send> =
            Box::new(ott_core::ReqwestHttpProbe::new(Duration::from_secs(5)));
        let (tx, rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("ott-probes".into())
            .spawn(move || probe_loop(ping, web, tx, stop_rx, ctx))
            .expect("spawn probe thread");
        Self::Live {
            rx,
            stop: Some(stop_tx),
        }
    }
}

/// Probe-thread loop: fire each probe at its v1 interval, deliver outcomes,
/// and stop when the UI drops the channel or the stop handle.
fn probe_loop(
    mut ping: Box<dyn PingProbe + Send>,
    mut web: Box<dyn HttpProbe + Send>,
    tx: Sender<ProbeUpdate>,
    stop_rx: Receiver<()>,
    ctx: egui::Context,
) {
    let ping_every = Duration::from_millis(PING_INTERVAL_MS);
    let web_every = Duration::from_millis(WEB_INTERVAL_MS);
    let mut next_ping = Instant::now();
    let mut next_web = Instant::now();
    loop {
        let now = Instant::now();
        if now >= next_ping {
            let result = ping.ping(PING_TARGET);
            if tx.send(ProbeUpdate::Ping(result)).is_err() {
                break;
            }
            ctx.request_repaint();
            next_ping = now + ping_every;
        }
        if now >= next_web {
            let result = web.check(&format!("https://{WEB_TARGET}/"));
            if tx.send(ProbeUpdate::Web(result)).is_err() {
                break;
            }
            ctx.request_repaint();
            next_web = now + web_every;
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
    /// v1 intervals (deterministic virtual clock injected by the caller).
    #[test]
    fn direct_mode_fires_cadences_once_per_interval() {
        let mut source = ProbeSource::direct();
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
