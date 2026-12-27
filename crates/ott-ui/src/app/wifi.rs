//! WF2: the Wi-Fi lane's app-owned sampler state — the app-layer seam
//! feeding the hub's `WI-FI` tab (SYNTHESIS §4). One
//! [`ott_core::net_wifi::WifiProvider`] (the live `nl80211` collector on
//! Linux, the honest `UnsupportedWifiProvider` elsewhere) sampled at ~1 Hz
//! **while the Global Network shell is open** (the only consumer), with the
//! 60-sample signal ring the `b1` sparkline plots. The sweep is a plain
//! UI-thread netlink read (no provider mutex, no shell — the WF1
//! discipline); a busy or broken lane degrades to
//! [`WifiSample::Unavailable`], never a fake frame.

use std::collections::VecDeque;
use std::time::Duration;

use ott_core::net_wifi::{WifiProvider, WifiSample};

use super::UpdateCadence;
use crate::widgets::global_network::wifi::WifiTabData;

/// The sparkline ring capacity (the `b1` 60 s window at 1 Hz).
pub(super) const SIGNAL_RING: usize = 60;
/// The Wi-Fi sweep cadence (1 Hz — the sparkline's design rate).
pub(super) const WIFI_CADENCE: Duration = Duration::from_secs(1);

/// The app-owned Wi-Fi lane state: provider + last sweep + signal ring.
pub(super) struct WifiRun {
    provider: Box<dyn WifiProvider + Send>,
    sample: WifiSample,
    history: VecDeque<i8>,
    cadence: UpdateCadence,
}

impl WifiRun {
    /// Fresh lane: the platform's live provider, no sweep yet (the honest
    /// pre-first-sample capability state).
    pub(super) fn new() -> Self {
        Self {
            provider: ott_core::net_wifi::live_wifi_provider(),
            sample: WifiSample::Unavailable {
                reason: "WI-FI SWEEP NOT RUN YET".to_owned(),
            },
            history: VecDeque::new(),
            cadence: UpdateCadence::new(WIFI_CADENCE),
        }
    }

    /// One cadence-gated sweep: samples the provider and, on real data,
    /// pushes the primary station's last-PPDU signal into the ring (the
    /// ring only advances on a **new reading** — a driver-silent sample
    /// never fabricates a flat line).
    pub(super) fn tick(&mut self, now_ms: u64) {
        if !self.cadence.due(now_ms) {
            return;
        }
        self.sample = self.provider.sample();
        if let WifiSample::Data(snapshot) = &self.sample {
            if let Some(signal) = snapshot
                .primary_station()
                .and_then(|r| r.station.as_ref())
                .and_then(|s| s.signal_dbm)
            {
                self.history.push_back(signal);
                while self.history.len() > SIGNAL_RING {
                    self.history.pop_front();
                }
            }
        }
    }

    /// The widget-facing frame: the last sweep + the ring, cloned for the
    /// hub spec (the shell paints from an owned snapshot per frame).
    pub(super) fn view(&self) -> WifiTabData {
        WifiTabData::from_snapshot(self.sample.clone(), self.history.clone())
    }
}
