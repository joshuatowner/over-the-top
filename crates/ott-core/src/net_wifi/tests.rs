//! UN4 net_wifi detection tests: temp-tree driven (no host dependency),
//! pinning the three honest detection states and the auto-hide gate.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{
    detect_from, rfkill_from, MockWifiProvider, UnsupportedWifiProvider, WifiDetection,
    WifiProvider as _, WifiSample,
};
use crate::net_wifi::types::{RfkillKind, WifiSecurity, WifiSnapshot};

// `detect` (the live sysfs sweep) and the live nl80211 collector are
// only called from the Linux-gated tests below — gating the imports
// keeps the Windows/macOS cross-checks warning-free (the `mounts`
// precedent).
#[cfg(target_os = "linux")]
use super::{detect, Nl80211WifiProvider};

/// Unique temp fixture root per test (parallel-safe: pid + counter),
/// removed on drop — the workspace fixture pattern.
struct FixtureRoot {
    base: PathBuf,
}

impl FixtureRoot {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let mut base = std::env::temp_dir();
        base.push(format!(
            "ott_netwifi_fixture_{}_{}_{})",
            tag,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&base).expect("create fixture root");
        Self { base }
    }

    /// One netdev directory under the scan root; `wireless` writes the
    /// `phy80211` marker (the 802.11 membership flag).
    fn netdev(&self, name: &str, wireless: bool) {
        let dir = self.base.join(name);
        fs::create_dir_all(&dir).expect("create netdev dir");
        if wireless {
            fs::write(dir.join("phy80211"), b"").expect("write phy80211 marker");
        }
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// A confirmed radio: the scan finds every `phy80211` netdev (sorted),
/// ignores the wired ones, and `has_radio` opens the `WI-FI` tab.
#[test]
fn phy80211_entries_are_the_radios() {
    let fx = FixtureRoot::new("present");
    fx.netdev("eth0", false);
    fx.netdev("wlan0", true);
    fx.netdev("lo", false);
    fx.netdev("wlp3s0", true);
    assert_eq!(
        detect_from(&fx.base),
        WifiDetection::Present(vec!["wlan0".to_owned(), "wlp3s0".to_owned()])
    );
    assert!(detect_from(&fx.base).has_radio());
}

/// Zero `phy80211` netdevs → `Absent` (the tab disappears — never a
/// dimmed-empty stub, SYNTHESIS §4 rule 2); `has_radio` stays closed.
#[test]
fn no_phy80211_entries_is_absent() {
    let fx = FixtureRoot::new("absent");
    fx.netdev("eth0", false);
    fx.netdev("lo", false);
    let d = detect_from(&fx.base);
    assert_eq!(d, WifiDetection::Absent);
    assert!(!d.has_radio());
}

/// An empty root is `Absent` (detection ran, found nothing) — distinct
/// from an unreadable root (`Unsupported`: detection could not run).
#[test]
fn empty_root_is_absent_not_unsupported() {
    let fx = FixtureRoot::new("empty");
    let d = detect_from(&fx.base);
    assert_eq!(d, WifiDetection::Absent);
    assert!(!d.has_radio());
}

/// A missing/unreadable root degrades to `Unsupported` — never a
/// fabricated `Absent` verdict (the hub hides the tab either way).
#[test]
fn missing_root_is_unsupported() {
    let path = Path::new("/nonexistent/ott-net-wifi-scan-root");
    let d = detect_from(path);
    assert_eq!(d, WifiDetection::Unsupported);
    assert!(!d.has_radio());
}

/// `has_radio` maps the three states: only a confirmed radio opens the
/// gate; `Absent` and `Unsupported` both hide the `WI-FI` tab.
#[test]
fn has_radio_gate_maps_the_three_states() {
    assert!(WifiDetection::Present(vec!["wlan0".to_owned()]).has_radio());
    assert!(!WifiDetection::Present(Vec::new()).has_radio());
    assert!(!WifiDetection::Absent.has_radio());
    assert!(!WifiDetection::Unsupported.has_radio());
}

/// The live sweep resolves over the real sysfs on Linux without
/// panicking — and never reports `Unsupported` there (`/sys/class/net`
/// always exists). The verdict itself is host truth (zero radios on the
/// reference host → `Absent` → the 3-tab bar).
#[cfg(target_os = "linux")]
#[test]
fn linux_detect_resolves_over_real_sysfs() {
    let d = detect();
    assert_ne!(d, WifiDetection::Unsupported, "Linux sysfs always scans");
    // The live sweep and the pure seam agree over the real root.
    assert_eq!(d, detect_from(Path::new("/sys/class/net")));
}

// ── WF1: channel / band math (channel.rs) ─────────────────────────────────

/// The published 802.11 channel plans resolve exactly: 2.4 GHz ch 1–14
/// (ch 14 = 2484 the Japan outlier), 5 GHz ch 36–177, 6 GHz ch 1–233.
#[test]
fn channel_math_resolves_the_plans() {
    use crate::net_wifi::channel::channel_from_mhz;
    use crate::net_wifi::types::WifiBand;
    let c = |mhz: u32| channel_from_mhz(mhz).expect("resolves");
    assert_eq!((c(2412).number, c(2412).band), (1, WifiBand::Ghz2_4));
    assert_eq!((c(2437).number, c(2437).band), (6, WifiBand::Ghz2_4));
    assert_eq!((c(2484).number, c(2484).band), (14, WifiBand::Ghz2_4));
    assert_eq!((c(5180).number, c(5180).band), (36, WifiBand::Ghz5));
    assert_eq!((c(5745).number, c(5745).band), (149, WifiBand::Ghz5));
    assert_eq!((c(5885).number, c(5885).band), (177, WifiBand::Ghz5));
    assert_eq!((c(5955).number, c(5955).band), (1, WifiBand::Ghz6));
    assert_eq!((c(7115).number, c(7115).band), (233, WifiBand::Ghz6));
    // Off-grid / outside-every-plan frequencies drop (never guessed).
    assert!(channel_from_mhz(2413).is_none());
    assert!(channel_from_mhz(1000).is_none());
    assert!(channel_from_mhz(7200).is_none());
}

/// The `nl80211_chan_width` enum maps to the labelled widths; unknown
/// values degrade to `None`.
#[test]
fn channel_width_maps() {
    use crate::net_wifi::channel::channel_width_from_nl80211;
    assert_eq!(channel_width_from_nl80211(0).map(|w| w.mhz()), Some(20));
    assert_eq!(channel_width_from_nl80211(2).map(|w| w.mhz()), Some(40));
    assert_eq!(channel_width_from_nl80211(3).map(|w| w.mhz()), Some(80));
    assert_eq!(channel_width_from_nl80211(4).map(|w| w.mhz()), Some(160));
    assert_eq!(channel_width_from_nl80211(5).map(|w| w.mhz()), Some(160));
    assert_eq!(channel_width_from_nl80211(13).map(|w| w.mhz()), Some(320));
    assert_eq!(channel_width_from_nl80211(99), None);
}

// ── WF1: rfkill sysfs sweep (rfkill.rs) ───────────────────────────────────

/// The rfkill sweep reads `rfkillN/{type,soft,hard}` trees, drops
/// incomplete entries, and sorts by index (the `detect_from` seam
/// pattern over temp fixtures).
#[test]
fn rfkill_sweep_reads_and_sorts() {
    let fx = FixtureRoot::new("rfkill");
    for (name, kind, soft, hard) in [
        ("rfkill2", "5", "0", "0"),
        ("rfkill0", "1", "1", "0"),
        ("rfkill1", "2", "0", "1"),
    ] {
        let dir = fx.base.join(name);
        fs::create_dir_all(&dir).expect("rfkill dir");
        fs::write(dir.join("type"), kind).expect("type");
        fs::write(dir.join("soft"), soft).expect("soft");
        fs::write(dir.join("hard"), hard).expect("hard");
    }
    // An incomplete entry (no `soft` file) drops — never a guess.
    fs::create_dir_all(fx.base.join("rfkill9")).expect("incomplete dir");
    fs::write(fx.base.join("rfkill9").join("type"), "1").expect("type");
    // A non-rfkill directory is ignored.
    fs::create_dir_all(fx.base.join("notes")).expect("other dir");

    let rows = rfkill_from(&fx.base);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].index, 0);
    assert_eq!(rows[0].kind, RfkillKind::Wifi);
    assert!(rows[0].soft_blocked && !rows[0].hard_blocked);
    assert_eq!(rows[1].index, 1);
    assert_eq!(rows[1].kind, RfkillKind::Bluetooth);
    assert!(rows[1].hard_blocked);
    assert_eq!(rows[2].index, 2);
    assert_eq!(
        rows[2].kind,
        RfkillKind::Other(5),
        "unknown kinds keep their number"
    );
    // A missing root degrades to empty (detection could not run).
    assert!(rfkill_from(Path::new("/nonexistent/ott-rfkill-root")).is_empty());
}

// ── WF1: mock provider + provider seam (mock.rs / mod.rs) ─────────────────

/// The mock sweep is byte-stable and carries the `b1` persona: an
/// associated wlan0, eight survey rows, six neighbors, one unblocked
/// rfkill switch; `primary_station` + `neighbor_by_bssid` resolve.
#[test]
fn mock_provider_is_deterministic_and_persona_shaped() {
    let mut a = MockWifiProvider::standard();
    let mut b = MockWifiProvider::standard();
    let first = a.sample();
    assert_eq!(first, b.sample(), "sampling never advances state");
    let WifiSample::Data(snapshot) = first else {
        panic!("mock hands out data");
    };
    let radio = snapshot.primary_station().expect("persona radio");
    assert_eq!(radio.name, "wlan0");
    assert!(radio.associated());
    assert_eq!(radio.survey.len(), 8);
    assert_eq!(radio.neighbors.len(), 6);
    let busy = radio.survey[0].busy_fraction().expect("busy fraction");
    assert!((busy - 0.12).abs() < 1e-9);
    let station = radio.station.as_ref().expect("station stats");
    assert_eq!(station.signal_dbm, Some(-52));
    assert_eq!(station.tx_bitrate_mbps, Some(1200.9));
    let neighbor = radio
        .neighbor_by_bssid(&[0x02, 0x00, 0x00, 0xaa, 0xbb, 0xcc])
        .expect("persona neighbor in cache");
    assert_eq!(neighbor.ssid.as_deref(), Some("PERSONA-5G"));
    assert_eq!(neighbor.security, WifiSecurity::Wpa3);
    assert_eq!(snapshot.rfkill.len(), 1);
    assert!(!snapshot.rfkill[0].soft_blocked);
    // The empty seam hands out the honest empty sweep.
    let WifiSample::Data(empty) = MockWifiProvider::empty().sample() else {
        panic!("empty mock hands out data");
    };
    assert_eq!(empty, WifiSnapshot::empty());
    assert!(empty.primary_station().is_none());
}

/// The provider seam: the off-Linux provider always reports the honest
/// capability state (a reason, never fake data), and the trait default
/// does the same for builds without a lane.
#[test]
fn provider_seam_degrades_honestly() {
    let mut unsupported = UnsupportedWifiProvider;
    let WifiSample::Unavailable { reason } = unsupported.sample() else {
        panic!("off-lane provider reports a capability state");
    };
    assert!(!reason.is_empty());
}

/// The live Linux sweep runs without panicking and reports either data
/// or an honest capability state — and when it reports data, the rows
/// are deterministic-shaped (names sorted, rfkill entries well-formed).
#[cfg(target_os = "linux")]
#[test]
fn linux_live_sweep_is_honest() {
    let mut provider = Nl80211WifiProvider::new();
    match provider.sample() {
        WifiSample::Data(snapshot) => {
            let names: Vec<&str> = snapshot.radios.iter().map(|r| r.name.as_str()).collect();
            let mut sorted = names.clone();
            sorted.sort_unstable();
            assert_eq!(names, sorted, "radio rows sort by name");
            for entry in &snapshot.rfkill {
                assert!(entry.index < 1024);
            }
        }
        WifiSample::Unavailable { reason } => {
            assert!(!reason.is_empty(), "capability states carry a reason");
        }
    }
}
