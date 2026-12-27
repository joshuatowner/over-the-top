//! DD3: status-first SMART health contract + unprivileged NVMe hwmon
//! temperature.
//!
//! Contract per `04_disk_deep_dive/FEASIBILITY.md` §2/§3.1(c-d)/§5 (E09)
//! and the `04_disk_deep_dive_r2` reference renders:
//!
//! - **Status first, % second:** [`SmartHealth`] leads the hero band
//!   (`GOOD` / `CAUTION` / `FAILING` / `UNAVAILABLE`); the health
//!   percentage is always secondary and carries an explicit
//!   [`HealthSource`] provenance — the r2 grammar
//!   `NVMe LIFE 97% (100 − %USED)` / `WEAR ATTR 96%` /
//!   `— (NO % ON HDD)`.
//! - **Zero shell, zero new crates (default build):** full SMART tables
//!   need a privileged pass-through (ATA SG_IO = `CAP_SYS_RAWIO`, NVMe
//!   admin = `CAP_SYS_ADMIN`), so the default build is
//!   **UDisks2-or-`Unavailable`**: [`NoSmartBackend`] answers every
//!   drive with `Unavailable(NoClient)` — the honest build-lacks-client
//!   story (DF2 §3.1: true on every host, including one where
//!   `udisksd` runs) — and the view degrades **per-field, never
//!   per-view** (E10 §5 rule 1 — sysfs inventory and diskstats IO stay
//!   live). NVMe composite temperature stays available unprivileged
//!   through the kernel hwmon sysfs ([`NvmeHwmonTemp`], E10 §3.1(c)),
//!   filled at the provider seam whenever a snapshot reports none.
//! - **≥60 s cache + sleeping-drive guard:** [`CachedSmartBackend`]
//!   never touches the backend within [`SMART_CACHE_MIN_S`] of the last
//!   fetch — a SMART poll can wake a sleeping drive (E10 §4/§5 rule 4);
//!   only the explicit user refresh bypasses the window.
//! - **Deterministic mock:** [`MockSmartBackend`] carries the full E10
//!   §6 three-disk contract (`nvme0n1` Good/97 %, `sda` Good/96 % + ATA
//!   attribute table, `sdb` `Unavailable(NoUdisks)`) so DD4–DD6 render
//!   the r2 stories without D-Bus.
//!
//! **The `udisks` feature (SA1 — wired):** `udisks = ["dep:zbus"]` adds
//! [`udisks::UdisksSmartBackend`], the unprivileged UDisks2 D-Bus client
//! (E10 §3.1(d), the Mission Center precedent): ATA
//! (`org.freedesktop.UDisks2.Drive.Ata`) + NVMe
//! (`org.freedesktop.UDisks2.NVMe.Controller`) typed properties and
//! `SmartGetAttributes()` ledgers, slotted at the provider seam behind
//! [`CachedSmartBackend`]. Off in ott-core itself (standalone consumers
//! stay zero-D-Bus); `ott-ui` forwards it by default on Linux so shipped
//! builds carry real SMART, while Windows/macOS compile with zero D-Bus
//! (the `zbus` dep is Linux-only — DF4 §3: pinned to the 5.19 copy
//! already in the tree). `SmartUpdate()` is deliberately not called —
//! reads never wake a drive; the explicit refresh wiring (E10 §3.1(d))
//! belongs to a future refresh seam.
//!
//! UI-free by contract: pure `ott-core` data, no `egui`.

mod cache;
mod hwmon;
mod mock;
// T7b: the Windows unprivileged SMART lane (DE1) — the NVMe
// SMART/Health log page via the protocol-specific storage query +
// `IOCTL_STORAGE_PREDICT_FAILURE` for everything else.
mod win32;

#[cfg(all(feature = "udisks", target_os = "linux"))]
pub mod udisks;

pub use cache::{CachedSmartBackend, SMART_CACHE_MIN_S};
pub use hwmon::NvmeHwmonTemp;
pub use mock::MockSmartBackend;

#[cfg(all(feature = "udisks", target_os = "linux"))]
pub use udisks::UdisksSmartBackend;

// T7b: the Windows SMART backend, wired at the provider seam by T7c
// (`win32_smart_snapshot` in the crate root).
#[cfg(target_os = "windows")]
pub use win32::Win32SmartBackend;

/// Status-first SMART health of one physical disk (E10 §2/§5): the hero
/// chip leads, the health percentage is secondary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartHealth {
    /// SMART enabled, no failing/pre-fail attributes.
    Good,
    /// Pre-fail attributes past threshold or spare below threshold —
    /// still usable, back up now (E10 §2 derivation).
    Caution,
    /// `critical_warning != 0` (NVMe) or a failing attribute (ATA):
    /// the drive predicts failure — `#c40606` territory.
    Failing,
    /// No SMART story for this drive; the reason drives the one-line
    /// honest status (DF2 §3.1: "build without UDisks client", "needs
    /// admin", …), never an empty hole, an install plea or a panic
    /// (E10 §5 rule 1).
    Unavailable(SmartUnavailableReason),
}

impl SmartHealth {
    /// Whether the snapshot carries a real SMART story (vs. the
    /// per-field-degrade [`SmartHealth::Unavailable`] contract).
    pub fn is_available(&self) -> bool {
        !matches!(self, SmartHealth::Unavailable(_))
    }
}

/// Why a drive has no SMART story (E10 §2 sketch, full variant set).
/// DF2 §3.1 splits the old blanket `NoUdisks` answer so the UI line is
/// always true: the default build says *its own* build lacks the
/// client, never blames a daemon that may well be running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartUnavailableReason {
    /// The build carries **no UDisks2 D-Bus client** (the default
    /// build): the honest answer for every drive on every host,
    /// including one where `udisksd` runs — a compile-time truth, zero
    /// runtime cost (DF2 §3.1).
    NoClient,
    /// A client is built but the UDisks2 bus/daemon is stopped or
    /// absent (the DF4 feature's bus probe said no).
    NoUdisks,
    /// The direct pass-through path would need privileges
    /// (`CAP_SYS_RAWIO` / `CAP_SYS_ADMIN`); ott-core never escalates.
    NeedRoot,
    /// The drive/firmware reports no SMART support.
    NoSmartSupport,
    /// The bus cannot carry SMART reads (e.g. some USB bridges, RAID).
    BusUnsupported,
    /// The drive is asleep/spun down — polling would wake it, so the
    /// view shows cached values with a dim `SLEEPING` tag (E10 §5
    /// rule 4; the [`CachedSmartBackend`] window is the default-build
    /// guard).
    DriveAsleep,
    /// The backend call timed out (the UDisks path's 5 s budget,
    /// E10 §4).
    Timeout,
}

/// Which heuristic produced [`SmartSnapshot::health_pct`] — every
/// percentage carries its provenance (r2 design decision 2: "honest %
/// provenance"; health % is a vendor heuristic, never averaged across
/// disks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthSource {
    /// NVMe SMART/Health log: `health = 100 − percentage_used`
    /// (r2: `NVMe LIFE 97% (100 − %USED)`).
    NvmePctUsed,
    /// ATA vendor normalized wear attribute when present (231 SSD Life
    /// Left, 233 Media Wearout, 177 Wear Range Delta, 0xAA Available
    /// Spare — E10 §2 derivation; r2: `WEAR ATTR 96%`).
    AtaWearAttr,
    /// No trustworthy percentage exists — spinning rust has no
    /// meaningful wear % (r2: `— (NO % ON HDD)`), and it doubles as
    /// "no source established" for [`SmartHealth::Unavailable`]
    /// snapshots (the view renders `—` either way, E10 §5 rule 1).
    NoneOnHdd,
}

/// One ATA SMART attribute ledger row (UDisks `SmartGetAttributes()`
/// shape, E10 §3.1(d); DD5 renders the table — `0xAA` is NVMe-only and
/// never appears on ATA disks, per the r2 footnote).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartAttribute {
    /// Attribute id (`0x05`, `0x09`, `0x0C`, `0xC2`, …).
    pub id: u16,
    /// Vendor attribute name (`Reallocated_Sector_Ct`, …).
    pub name: String,
    /// Normalized current value (0–255).
    pub value: u8,
    /// Normalized worst value (0–255).
    pub worst: u8,
    /// Failure threshold (0 = none reported).
    pub threshold: u8,
    /// Raw vendor counter (hours, cycles, sector counts, …).
    pub raw: u64,
}

/// One drive's SMART snapshot (E10 §2 `SmartData` sketch, flattened
/// status-first): every field is `Option` and degrades per-field, never
/// per-view (E10 §5 rule 1). `updated_epoch_s` mirrors UDisks
/// `SmartUpdated` — **0 means stale/unknown** (E10 §5 rule 3).
#[derive(Debug, Clone, PartialEq)]
pub struct SmartSnapshot {
    /// Physical-disk name (the DD1 inventory join key: `nvme0n1`,
    /// `sda`, `sdb`).
    pub disk: String,
    /// Status-first health verdict (the hero chip).
    pub status: SmartHealth,
    /// Health percentage heuristic — `None` when no trustworthy
    /// attribute exists; always paired with [`health_source`](Self::health_source).
    pub health_pct: Option<u8>,
    /// Provenance of [`health_pct`](Self::health_pct) (never guessed).
    pub health_source: HealthSource,
    /// Composite temperature in °C — NVMe from hwmon
    /// ([`NvmeHwmonTemp`], unprivileged), ATA from SMART attr `0xC2`;
    /// `None` when neither source exists (the r2 `(SMART UNAVAILABLE)`
    /// cells).
    pub temp_c: Option<u16>,
    /// Power-on hours (UDisks `PowerOnSeconds` / 3600; ATA attr `0x09`).
    pub power_on_hours: Option<u32>,
    /// Power cycle count (ATA attr `0x0C`).
    pub power_cycle_count: Option<u32>,
    /// NVMe `Data Units Written` — raw count in 1000 × 512-B units
    /// (NVMe SMART/Health log); the TBW rendering is a DD4 concern.
    pub data_units_written: Option<u64>,
    /// NVMe `Percentage Used` (0–255 log field).
    pub percentage_used: Option<u8>,
    /// NVMe `Available Spare` percentage (below threshold → Caution,
    /// E10 §2 derivation).
    pub available_spare: Option<u8>,
    /// NVMe `Critical Warning` bitmask — `!= 0` means
    /// [`SmartHealth::Failing`] (E10 §2 derivation).
    pub critical_warning: Option<u8>,
    /// NVMe `Media and Data Integrity Errors`.
    pub media_errors: Option<u64>,
    /// ATA reallocated sector count (attr `0x05`).
    pub reallocated_sectors: Option<u64>,
    /// ATA pending sector count (UDisks `NumBadSectors` aggregates
    /// pending + reallocated; the r2 derivation row sums both).
    pub pending_sectors: Option<u64>,
    /// ATA attribute ledger rows (empty for NVMe — its health log is
    /// the typed fields above; DD5 renders the table).
    pub attributes: Vec<SmartAttribute>,
    /// Fetch epoch (s), the `SmartUpdated` analogue; 0 = stale/unknown.
    pub updated_epoch_s: u64,
}

impl SmartSnapshot {
    /// Deterministic all-`None` fallback shape for a drive with no
    /// SMART story (E10 §5 rule 5 — the
    /// [`SystemInfoSnapshot::unavailable`](crate::SystemInfoSnapshot::unavailable)
    /// contract): [`SmartHealth::Unavailable`] status, `NoneOnHdd`
    /// source, every field `None`/empty, `updated_epoch_s = 0`.
    pub fn unavailable(disk: &str, reason: SmartUnavailableReason) -> Self {
        Self {
            disk: disk.to_owned(),
            status: SmartHealth::Unavailable(reason),
            health_pct: None,
            health_source: HealthSource::NoneOnHdd,
            temp_c: None,
            power_on_hours: None,
            power_cycle_count: None,
            data_units_written: None,
            percentage_used: None,
            available_spare: None,
            critical_warning: None,
            media_errors: None,
            reallocated_sectors: None,
            pending_sectors: None,
            attributes: Vec::new(),
            updated_epoch_s: 0,
        }
    }
}

/// Source of per-disk SMART snapshots (DD3 seam; DD4–DD6 wire the
/// detail-modal hero + ledger to it).
///
/// Implementations must be cheap enough for a slow on-demand poll and
/// wrapped in [`CachedSmartBackend`] for the ≥60 s / sleeping-drive
/// guard; blocking D-Bus work belongs on the caller's thread. Default:
/// no story for any drive (the container/chroot seam — the modal simply
/// renders its `UNAVAILABLE` box).
pub trait SmartBackend: Send {
    /// SMART snapshot for one physical disk (DD1 inventory name).
    ///
    /// `None` = the backend has no story for the device (unknown to the
    /// inventory); `Some(snapshot)` is the full contract — a snapshot
    /// may itself carry [`SmartHealth::Unavailable`] (the per-field
    /// degrade story, E10 §5 rule 1), never a bare `None` for a drive
    /// the backend knows.
    fn smart_for(&mut self, disk: &str) -> Option<SmartSnapshot> {
        let _ = disk;
        None
    }
}

/// Default-build SMART backend: **zero D-Bus**.
///
/// Every drive answers `Unavailable(NoClient)` — this build carries no
/// UDisks2 D-Bus client, which is true on every host whether or not
/// `udisksd` runs (DF2 §3.1: never blame the daemon for our own
/// build). The view degrades per-field, never per-view (E10 §5 rule 1:
/// the `UNAVAILABLE` chip + one calm status line; sysfs inventory and
/// diskstats IO stay live; the NVMe hwmon temp fills at the provider
/// seam). The `udisks` feature (SA1, module header) carries the real
/// unprivileged UDisks2 client — `ott-ui` forwards it by default on
/// Linux and the provider seam routes through it — while this backend
/// stays the zero-D-Bus answer for feature-less builds (ott-core
/// standalone, Windows/macOS, `--no-default-features`).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoSmartBackend;

impl SmartBackend for NoSmartBackend {
    fn smart_for(&mut self, disk: &str) -> Option<SmartSnapshot> {
        Some(SmartSnapshot::unavailable(
            disk,
            SmartUnavailableReason::NoClient,
        ))
    }
}

#[cfg(test)]
mod hwmon_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod win32_tests;
