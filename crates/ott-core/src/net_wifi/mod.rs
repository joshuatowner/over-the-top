//! UN4: the 802.11 radio detection for the hub's `WI-FI` tab auto-hide
//! (NP1 §5/§6 P1, SYNTHESIS §4) — zero-dep, zero-fabrication, UI-free.
//!
//! Linux truth: a netdev is 802.11 **iff** `/sys/class/net/<if>/phy80211`
//! exists (the symlink to the wiphy) — host-verified: zero such dirs on
//! the reference host, so the hub renders the 3-tab bar
//! `[GLOBAL │ PORTS │ DIAG]`. WireGuard tunnels (`wg0`, `ARPHRD_NONE`)
//! carry no `phy80211` and are never counted (WIFI_FEASIBILITY §2).
//!
//! The Windows (`WlanEnumInterfaces`) and macOS (`CoreWLAN
//! interfaceNames()`) detection seams are P3 (WIFI_FEASIBILITY §6). Until
//! they land, non-Linux builds report [`WifiDetection::Unsupported`] —
//! an undetectable radio never earns a stub tab, so the hub treats
//! `Unsupported` exactly like [`WifiDetection::Absent`]: the tab
//! disappears, never a dimmed-empty frame.
//!
//! WF1 adds the **data lane** over the same contract (WIFI_FEASIBILITY
//! §1.2/§1.6): a hand-rolled, zero-shell, zero-new-crate Linux
//! `nl80211` generic-netlink collector ([`nl80211`] + [`parse`] +
//! [`channel`] + [`rfkill`]) reading the four unprivileged dumps
//! (`GET_INTERFACE` / `GET_STATION` / `GET_SCAN` cache / `GET_SURVEY`)
//! plus the rfkill sysfs switches — with a deterministic
//! [`MockWifiProvider`] for `--demo` / snapshots and an honest
//! [`WifiSample::Unavailable`] degrade off-Linux. `TRIGGER_SCAN` is
//! never sent: OTT reads the kernel's scan cache and carries its age.

mod channel;
mod mock;
#[cfg(target_os = "linux")]
mod nl80211;
mod parse;
mod rfkill;
mod rows;
mod types;

pub use channel::{band_from_mhz, channel_from_mhz};
pub use mock::MockWifiProvider;
#[cfg(target_os = "linux")]
pub use nl80211::Nl80211WifiProvider;
pub use rfkill::{live_rfkill, rfkill_from};
pub use types::{
    RfkillEntry, RfkillKind, WifiAssociation, WifiBand, WifiChannel, WifiChannelWidth, WifiIfType,
    WifiNeighbor, WifiRadio, WifiSecurity, WifiSnapshot, WifiStationStats, WifiSurveyEntry,
};

use std::path::Path;

/// The result of one 802.11 radio detection sweep (SYNTHESIS §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WifiDetection {
    /// One or more 802.11 interfaces confirmed — the `WI-FI` tab shows
    /// (the interface names ride for the P3 radio lane).
    Present(Vec<String>),
    /// Detection ran and found zero 802.11 interfaces — the tab
    /// disappears from the bar (SYNTHESIS §4 rule 2: never a dimmed-empty
    /// tab, never a fake or stub radio).
    Absent,
    /// The platform's detection source is not available in this build
    /// (P1: the Linux `phy80211` sysfs lane only). The hub hides the tab
    /// exactly like [`WifiDetection::Absent`] — a radio that cannot be
    /// confirmed never earns a stub tab.
    Unsupported,
}

impl WifiDetection {
    /// `true` when at least one 802.11 interface was confirmed — the
    /// hub's auto-hide gate.
    pub fn has_radio(&self) -> bool {
        matches!(self, Self::Present(names) if !names.is_empty())
    }
}

/// Detect the host's 802.11 radios — the hub's auto-hide input.
///
/// Linux scans `/sys/class/net/*/phy80211` (zero-dep sysfs, no netlink,
/// no shell); every other platform returns [`WifiDetection::Unsupported`]
/// (the nl80211 / wlanapi / CoreWLAN lanes are P3) — this lane never
/// fabricates a radio it cannot verify.
pub fn detect() -> WifiDetection {
    detect_from(Path::new("/sys/class/net"))
}

/// The pure detection seam: scans a `/sys/class/net`-style `root` for
/// entries carrying a `phy80211` child. Unit tests drive this over temp
/// trees; a missing or unreadable root degrades to
/// [`WifiDetection::Unsupported`] (detection could not run — never a
/// fabricated `Absent` verdict), while an empty root is [`Absent`]
/// (detection ran, found nothing). Interface names sort deterministically.
pub fn detect_from(root: &Path) -> WifiDetection {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return WifiDetection::Unsupported,
    };
    let mut radios: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if entry.path().join("phy80211").exists() {
            radios.push(name.to_string_lossy().into_owned());
        }
    }
    radios.sort();
    if radios.is_empty() {
        WifiDetection::Absent
    } else {
        WifiDetection::Present(radios)
    }
}

/// One Wi-Fi sweep's honest outcome (the [`RttReading`] capability
/// grammar, UN1/NP2 §1.3): real data, or a capability state — never an
/// empty-but-real frame standing in for a lane that could not run.
#[derive(Debug, Clone, PartialEq)]
pub enum WifiSample {
    /// Real readings from the host (sections degrade per driver
    /// honesty — e.g. an empty survey lane is `NO SURVEY DATA`, never
    /// a zero).
    Data(WifiSnapshot),
    /// The collection lane could not run on this host (non-Linux build,
    /// netlink socket refused, nl80211 family absent) — a capability
    /// state, never fabricated radios or zeros.
    Unavailable { reason: String },
}

/// Source of the Wi-Fi radio lane (the [`SocketProvider`] /
/// [`crate::probes::PingProbe`] seam pattern): the app layer drives one
/// per tick; implementations stay cheap and blocking-work-free on the
/// caller's thread.
pub trait WifiProvider: Send {
    /// One sweep of every 802.11 interface + the rfkill switches.
    /// Default: the honest capability state (a build with no lane).
    fn sample(&mut self) -> WifiSample {
        WifiSample::Unavailable {
            reason: "no Wi-Fi collection lane in this build".to_owned(),
        }
    }
}

/// The provider the app layer ships: the live `nl80211` collector on
/// Linux, the honest [`UnsupportedWifiProvider`] everywhere else (the
/// wlanapi / CoreWLAN lanes are P3, WIFI_FEASIBILITY §6).
pub fn live_wifi_provider() -> Box<dyn WifiProvider + Send> {
    #[cfg(target_os = "linux")]
    {
        Box::new(Nl80211WifiProvider::new())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Box::new(UnsupportedWifiProvider)
    }
}

/// The off-Linux seam: every sample reports the honest capability
/// state (the hub hides the `WI-FI` tab via [`WifiDetection`] anyway —
/// this is the belt-and-suspenders half).
#[derive(Debug, Clone, Copy)]
pub struct UnsupportedWifiProvider;

impl WifiProvider for UnsupportedWifiProvider {
    fn sample(&mut self) -> WifiSample {
        WifiSample::Unavailable {
            reason: "the nl80211 Wi-Fi lane is Linux-only".to_owned(),
        }
    }
}

#[cfg(test)]
mod parse_tests;
#[cfg(test)]
mod tests;
