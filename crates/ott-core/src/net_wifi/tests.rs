//! UN4 net_wifi detection tests: temp-tree driven (no host dependency),
//! pinning the three honest detection states and the auto-hide gate.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{detect_from, WifiDetection};

// `detect` (the live sysfs sweep) is only called from the Linux-gated test
// below — gating the import keeps the Windows/macOS cross-checks
// warning-free (the `mounts` precedent).
#[cfg(target_os = "linux")]
use super::detect;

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
