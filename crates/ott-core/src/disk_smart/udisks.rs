//! SA1: the real UDisks2 D-Bus SMART backend — the unprivileged client
//! the DD3 contract anticipated (E10 §3.1(d), DF4 evaluation, Mission
//! Center precedent), now wired behind the `udisks` feature.
//!
//! **Verified details** (DF4 §2 host survey + live re-verification
//! 2026-12-27, udisks2 2.12.1, all unprivileged, zero polkit prompts —
//! UDisks2 polkit-gates mutations only, every read path is open):
//!
//! - **Join:** [`SmartBackend::smart_for`] receives the DD1 kernel name
//!   (`sda`, `nvme0n1`); the block-device object
//!   `/org/freedesktop/UDisks2/block_devices/<name>` carries
//!   `Block.Device` (the authoritative NUL-terminated `/dev/<name>\0`
//!   node) whose basename must equal the requested name — with
//!   `Block.PreferredDevice` only as a fallback for hosts that expose no
//!   `Block.Device` (a `/dev/disk/by-id/...` symlink there must never
//!   falsely fail the join, W1). `Block.Drive` points at the drive
//!   object. Names outside the D-Bus object-path charset (`dm-0`-style
//!   hyphens — zvariant rejects them) answer `None` (unknown to the
//!   backend, per the trait contract). `Block.Drive == '/'` on an NVMe
//!   namespace is a **udisks2 quirk, not a missing drive** (live
//!   2026-12-28, udisks2 2.12.1): the drive object exists under
//!   `/drives/...` with `NVMe.Controller`, so the backend falls back to
//!   a `GetManagedObjects` + sysfs-identity join (`udisks_nvme`) rather
//!   than the false `SMART UNAVAILABLE`.
//! - **ATA** (`org.freedesktop.UDisks2.Drive.Ata`): `SmartSupported` /
//!   `SmartEnabled` / `SmartFailing` / `SmartPowerOnSeconds` /
//!   `SmartTemperature` (double, **Kelvin**, 0 = not collected) /
//!   `SmartNumAttributesFailing` / `SmartNumBadSectors` / `SmartUpdated`
//!   plus `SmartGetAttributes()` — `a(ysqiiixia{sv})`:
//!   `(id, name, value, worst, threshold, flags, raw, reserved, values)`
//!   (verified live: attr 9 raw = POH ms, attr 12 raw = cycles).
//! - **NVMe** (`org.freedesktop.UDisks2.NVMe.Controller`, udisks ≥ 2.10):
//!   `SmartUpdated` / `SmartCriticalWarning` (**`as` string array**,
//!   empty = healthy — *not* the log's u8 bitmask) / `SmartTemperature`
//!   (u16, Kelvin) / `SmartSelftestStatus` / `SmartPowerOnHours` plus
//!   `SmartGetAttributes()` — `a{sv}` health log (`percent_used`,
//!   `avail_spare`, `spare_thresh`, `media_errors`, `power_cycles`,
//!   `total_data_written` **in bytes** — DF4 §4.3 pinned: the host's
//!   48 685 839 360 000 reads as ≈48.7 TB over 39 514 POH; as raw
//!   1000×512-B log units it would be ~25 EB).
//! - **Critical-warning decode** (udiskslinuxnvmecontroller.c): the
//!   strings `spare` / `temperature` / `degraded` / `readonly` /
//!   `volatile_mem` / `pmr_readonly` map onto NVMe log bits 0–5.
//! - **Honest degrade** (E10 §5 rule 1, per-field never per-view): bus
//!   down → [`SmartUnavailableReason::NoUdisks`]; drive without SMART
//!   (no interface, `SmartSupported`/`SmartEnabled` false, or unknown
//!   to UDisks) → [`SmartUnavailableReason::NoSmartSupport`]; every
//!   other field degrades to `None`. `SmartUpdate()` is deliberately
//!   **not** called: reads never wake a drive and UDisks keeps its own
//!   cache fresh (`SmartUpdated` rides the snapshot); the explicit
//!   refresh wiring (E10 §3.1(d)) belongs to a future refresh seam.
//!
//! **Sleeping-drive guard:** the backend is cheap enough for on-demand
//! polls but must be wrapped in
//! [`CachedSmartBackend`](super::CachedSmartBackend) (≥60 s window) —
//! the provider seam in `crate::SysinfoProvider` does exactly that,
//! since the detail shell re-samples per frame.
//!
//! UI-free by contract: pure `ott-core` data, no `egui`. Linux-only
//! (the `zbus` dep is target-gated); the whole module never compiles
//! off Linux or without the feature.

use std::collections::HashMap;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use super::{
    HealthSource, SmartAttribute, SmartBackend, SmartHealth, SmartSnapshot, SmartUnavailableReason,
};

#[path = "udisks_nvme.rs"]
mod udisks_nvme;
use udisks_nvme::{is_nvme_namespace, match_nvme_drive, nvme_candidates, sysfs_identity};

/// UDisks2 system-bus destination and object root.
const UDISKS_DEST: &str = "org.freedesktop.UDisks2";
const UDISKS_ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK_IFACE: &str = "org.freedesktop.UDisks2.Block";
const ATA_IFACE: &str = "org.freedesktop.UDisks2.Drive.Ata";
const NVME_IFACE: &str = "org.freedesktop.UDisks2.NVMe.Controller";
const DRIVE_IFACE: &str = "org.freedesktop.UDisks2.Drive";
const OBJECT_MANAGER_IFACE: &str = "org.freedesktop.DBus.ObjectManager";

/// `GetManagedObjects` reply shape (`a{oa{sa{sv}}}`): object path →
/// interface → property → value. The NVMe fallback's enumeration of
/// every managed UDisks object (drive objects included).
type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

/// NVMe `Data Units Written` scaling: UDisks reports
/// `total_data_written` in **bytes** (DF4 §4.3); the snapshot contract
/// counts 1000 × 512-B units.
const NVME_DATA_UNIT_BYTES: u64 = 512_000;

/// ATA attribute ids read off the ledger: reallocated sector count and
/// power cycle count (raw counters).
const ATA_REALLOCATED_ID: u16 = 0x05;
const ATA_POWER_CYCLE_ID: u16 = 0x0C;

/// Kelvin → whole °C (UDisks reports Kelvin on both interfaces, 0 =
/// not collected — DF4 §4.2). Outside the 0–200 °C sanity band (or
/// zero) the temperature stays `None`: a broken firmware value must
/// never render as a real reading.
fn kelvin_to_celsius(kelvin: f64) -> Option<u16> {
    if kelvin <= 0.0 {
        return None;
    }
    let celsius = kelvin - 273.15;
    if !(0.0..=200.0).contains(&celsius) {
        return None;
    }
    Some(celsius.round() as u16)
}

/// `Block.PreferredDevice` is a NUL-terminated C string (`/dev/sda\0`,
/// verified live); the basename is the DD1 kernel-name join key.
fn preferred_device_basename(raw: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(raw).ok()?.trim_end_matches('\0');
    let (_, name) = text.rsplit_once('/')?;
    (!name.is_empty()).then_some(name)
}

/// DD1 join-key resolution (W1): `Block.Device` is the authoritative
/// `/dev/<name>` node (always `/dev/nvme0n1` for an NVMe namespace), so
/// it is verified first; `Block.PreferredDevice` is only a fallback for
/// hosts that expose no `Block.Device`. A `/dev/disk/by-id/...` symlink
/// in `PreferredDevice` therefore never falsely fails the join (and thus
/// never triggers a false `SMART UNAVAILABLE`).
fn drive_matches_disk(device: Option<&[u8]>, preferred: &[u8], disk: &str) -> bool {
    match device {
        Some(raw) => preferred_device_basename(raw) == Some(disk),
        None => preferred_device_basename(preferred) == Some(disk),
    }
}

/// Decode UDisks' NVMe critical-warning string array (empty = healthy)
/// onto the NVMe SMART/Health log bitmask (DF4 §4.3 gotcha; strings per
/// `udiskslinuxnvmecontroller.c`). An unknown future string keeps the
/// mask at zero — the `!warnings.is_empty()` Failing trigger still
/// fires in [`nvme_health`].
fn decode_critical_warning(warnings: &[String]) -> u8 {
    let mut mask = 0_u8;
    for warning in warnings {
        mask |= match warning.as_str() {
            "spare" => 0x01,
            "temperature" => 0x02,
            "degraded" => 0x04,
            "readonly" => 0x08,
            "volatile_mem" => 0x10,
            "pmr_readonly" => 0x20,
            _ => 0x00,
        };
    }
    mask
}

/// One ATA `SmartGetAttributes` tuple — `a(ysqiiixia{sv})`:
/// `(id, name, value, worst, threshold, flags, raw, reserved, values)`.
/// The 8th/9th fields carry no contract data (verified live).
type AtaTuple = (
    u8,
    String,
    u16,
    i32,
    i32,
    i32,
    i64,
    i32,
    HashMap<String, OwnedValue>,
);

/// Ledger tuple → [`SmartAttribute`]; normalized values clamp into the
/// 0–255 contract range, negative raw counters saturate to 0.
fn ata_attribute(tuple: &AtaTuple) -> SmartAttribute {
    SmartAttribute {
        id: u16::from(tuple.0),
        name: tuple.1.clone(),
        value: tuple.2.min(255) as u8,
        worst: tuple.3.clamp(0, 255) as u8,
        threshold: tuple.4.clamp(0, 255) as u8,
        raw: tuple.6.max(0) as u64,
    }
}

/// Typed `a{sv}` health-log reads (missing key or wrong type → `None`,
/// the per-field degrade).
fn log_u8(log: &HashMap<String, OwnedValue>, key: &str) -> Option<u8> {
    log.get(key).and_then(|value| value.try_into().ok())
}

fn log_u64(log: &HashMap<String, OwnedValue>, key: &str) -> Option<u64> {
    log.get(key).and_then(|value| value.try_into().ok())
}

/// D-Bus object-path charset: kernel names outside it (`dm-0` hyphens)
/// cannot be joined (zvariant rejects the path — verified), so they
/// answer `None` rather than a wrong-drive story.
fn valid_device_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// ATA health ladder (E10 §2): SMART unsupported/disabled → honest
/// `Unavailable(NoSmartSupport)`; `SmartFailing` or failing attributes
/// → `Failing` (the drive predicts failure); bad sectors (UDisks
/// `SmartNumBadSectors` aggregates pending + reallocated) → `Caution`
/// (back up now); else `Good`.
fn ata_health(
    supported: bool,
    enabled: bool,
    failing: bool,
    num_failing: i32,
    bad_sectors: i64,
) -> SmartHealth {
    if !supported || !enabled {
        return SmartHealth::Unavailable(SmartUnavailableReason::NoSmartSupport);
    }
    if failing || num_failing > 0 {
        return SmartHealth::Failing;
    }
    if bad_sectors > 0 {
        return SmartHealth::Caution;
    }
    SmartHealth::Good
}

/// NVMe health ladder (E10 §2): any critical-warning string or a failed
/// self-test (`failed: …`) → `Failing`; available spare below the
/// device's own threshold → `Caution`; else `Good`.
fn nvme_health(
    warnings: &[String],
    selftest: &str,
    avail_spare: Option<u8>,
    spare_thresh: Option<u8>,
) -> SmartHealth {
    if !warnings.is_empty() || selftest.starts_with("failed") {
        return SmartHealth::Failing;
    }
    if let (Some(spare), Some(thresh)) = (avail_spare, spare_thresh) {
        if spare < thresh {
            return SmartHealth::Caution;
        }
    }
    SmartHealth::Good
}

/// Unprivileged UDisks2 SMART backend (SA1). The system-bus connection
/// is established lazily on the first query and memoized; a failed
/// connect is **not** sticky (a later `udisksd` start self-heals — the
/// [`CachedSmartBackend`](super::CachedSmartBackend) wrapper rate-limits
/// retries to the ≥60 s window).
#[derive(Debug, Clone)]
pub struct UdisksSmartBackend {
    /// Memoized system-bus connection (`None` until the first probe).
    conn: Option<Connection>,
    /// Test seam (mirrors the cache tests' `CountingBackend`): forces
    /// the bus-down answer without touching D-Bus.
    #[cfg(test)]
    bus_down: bool,
}

impl Default for UdisksSmartBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl UdisksSmartBackend {
    /// New backend — no bus contact until the first
    /// [`smart_for`](SmartBackend::smart_for).
    pub fn new() -> Self {
        Self {
            conn: None,
            #[cfg(test)]
            bus_down: false,
        }
    }

    /// Test seam: the bus is down (no `udisksd`) — every drive answers
    /// `Unavailable(NoUdisks)` without a D-Bus attempt.
    #[cfg(test)]
    pub(super) fn with_bus_down() -> Self {
        Self {
            conn: None,
            bus_down: true,
        }
    }

    /// The memoized connection; `None` when the bus probe failed (the
    /// honest `NoUdisks` story — DF2 §3.1's true middle state).
    fn connection(&mut self) -> Option<&Connection> {
        #[cfg(test)]
        if self.bus_down {
            return None;
        }
        if self.conn.is_none() {
            self.conn = Connection::system().ok();
        }
        self.conn.as_ref()
    }
}

impl SmartBackend for UdisksSmartBackend {
    fn smart_for(&mut self, disk: &str) -> Option<SmartSnapshot> {
        if !valid_device_name(disk) {
            // Not joinable via a D-Bus object path (dm-N style names).
            return None;
        }
        let Some(conn) = self.connection() else {
            return Some(SmartSnapshot::unavailable(
                disk,
                SmartUnavailableReason::NoUdisks,
            ));
        };
        let Some(drive) = drive_object_path(conn, disk) else {
            // Unknown to UDisks or no drive object: no SMART story.
            return Some(SmartSnapshot::unavailable(
                disk,
                SmartUnavailableReason::NoSmartSupport,
            ));
        };
        if let Some(snapshot) = ata_snapshot(conn, disk, drive.as_str()) {
            return Some(snapshot);
        }
        if let Some(snapshot) = nvme_snapshot(conn, disk, drive.as_str()) {
            return Some(snapshot);
        }
        Some(SmartSnapshot::unavailable(
            disk,
            SmartUnavailableReason::NoSmartSupport,
        ))
    }
}

/// The DD1 join: block-device object → `Block.Device` basename (the
/// authoritative `/dev/<name>` node) must equal the requested kernel name,
/// falling back to `Block.PreferredDevice` only when `Block.Device` is
/// absent → follow `Block.Drive`. On an NVMe namespace answering `/` the
/// [`udisks_nvme`] fallback join takes over (udisks2 quirk, live
/// 2026-12-28); every other `/` answer is a genuine no-drive object.
fn drive_object_path(conn: &Connection, disk: &str) -> Option<OwnedObjectPath> {
    let path = format!("{UDISKS_ROOT}/block_devices/{disk}");
    let block = Proxy::new(conn, UDISKS_DEST, path.as_str(), BLOCK_IFACE).ok()?;
    // `Block.Device` is the authoritative join key; `PreferredDevice` is
    // only a fallback (a by-id symlink there must never fail the join).
    let device: Option<Vec<u8>> = block.get_property("Device").ok();
    let preferred: Vec<u8> = block.get_property("PreferredDevice").unwrap_or_default();
    if !drive_matches_disk(device.as_deref(), &preferred, disk) {
        return None;
    }
    let drive: OwnedObjectPath = block.get_property("Drive").ok()?;
    // Fast path: a real drive object path (ATA and well-behaved NVMe).
    if !matches!(drive.as_str(), "" | "/") {
        return Some(drive);
    }
    // `/` on an NVMe namespace: the drive object exists (udisks2 2.12.1
    // quirk) — enumerate the managed objects and match by sysfs identity.
    // Loop/ram/ATA devices answer `/` legitimately → no drive object.
    if !is_nvme_namespace(disk) {
        return None;
    }
    // `Block.Id` entries — the UDisks2 spec says `as`, live udisks2
    // 2.12.1 a single `s` (verified 2026-12-28): read either.
    let ids: Vec<String> = block
        .get_property::<Vec<String>>("Id")
        .or_else(|_| block.get_property::<String>("Id").map(|s| vec![s]))
        .unwrap_or_default();
    let managed = managed_objects(conn)?;
    let (serial, model) = sysfs_identity(disk);
    let matched = match_nvme_drive(
        &nvme_candidates(&managed),
        serial.as_deref(),
        model.as_deref(),
        &ids,
    )?;
    OwnedObjectPath::try_from(matched).ok()
}

/// `org.freedesktop.DBus.ObjectManager.GetManagedObjects` over the
/// UDisks2 root — the fallback's enumeration of every managed object
/// (the `/drives/*` drive objects included).
fn managed_objects(conn: &Connection) -> Option<ManagedObjects> {
    let mgr = Proxy::new(conn, UDISKS_DEST, UDISKS_ROOT, OBJECT_MANAGER_IFACE).ok()?;
    mgr.call("GetManagedObjects", &()).ok()
}

/// ATA path: `Drive.Ata` typed properties + `SmartGetAttributes()`
/// ledger. `None` = the drive has no ATA interface (NVMe or neither —
/// the caller tries NVMe next).
fn ata_snapshot(conn: &Connection, disk: &str, drive: &str) -> Option<SmartSnapshot> {
    let ata = Proxy::new(conn, UDISKS_DEST, drive, ATA_IFACE).ok()?;
    // Interface probe: a drive without `Drive.Ata` fails this read.
    let supported: bool = ata.get_property("SmartSupported").ok()?;
    let enabled: bool = ata.get_property("SmartEnabled").unwrap_or(true);
    let failing: bool = ata.get_property("SmartFailing").unwrap_or(false);
    let num_failing: i32 = ata.get_property("SmartNumAttributesFailing").unwrap_or(0);
    let bad_sectors: i64 = ata.get_property("SmartNumBadSectors").unwrap_or(0);
    let status = ata_health(supported, enabled, failing, num_failing, bad_sectors);
    if !status.is_available() {
        return Some(SmartSnapshot::unavailable(
            disk,
            SmartUnavailableReason::NoSmartSupport,
        ));
    }
    let temp_k: f64 = ata.get_property("SmartTemperature").unwrap_or(0.0);
    let poh_s: u64 = ata.get_property("SmartPowerOnSeconds").unwrap_or(0);
    let updated: u64 = ata.get_property("SmartUpdated").unwrap_or(0);
    let attrs: Vec<AtaTuple> = ata
        .call("SmartGetAttributes", &HashMap::<String, OwnedValue>::new())
        .unwrap_or_default();
    let attributes: Vec<SmartAttribute> = attrs.iter().map(ata_attribute).collect();
    let reallocated = attrs
        .iter()
        .find(|tuple| u16::from(tuple.0) == ATA_REALLOCATED_ID)
        .map(|tuple| tuple.6.max(0) as u64);
    let cycles = attrs
        .iter()
        .find(|tuple| u16::from(tuple.0) == ATA_POWER_CYCLE_ID)
        .and_then(|tuple| u32::try_from(tuple.6).ok());
    Some(SmartSnapshot {
        disk: disk.to_owned(),
        status,
        // No trusted ATA wear-% source via UDisks: attribute ids/names
        // are vendor-mapped (live 2026-12-27: id 231 reports as
        // "temperature-celsius" on a PNY CS900), so the r2 `WEAR ATTR`
        // line stays mock-only and the real view degrades to `—`
        // (E10 §5 rule 1: per-field, never per-view).
        health_pct: None,
        health_source: HealthSource::NoneOnHdd,
        temp_c: kelvin_to_celsius(temp_k),
        power_on_hours: (poh_s > 0)
            .then(|| u32::try_from(poh_s / 3600).ok())
            .flatten(),
        power_cycle_count: cycles,
        data_units_written: None,
        percentage_used: None,
        available_spare: None,
        critical_warning: None,
        media_errors: None,
        reallocated_sectors: reallocated,
        pending_sectors: (bad_sectors >= 0).then_some(bad_sectors as u64),
        attributes,
        updated_epoch_s: updated,
    })
}

/// NVMe path: `NVMe.Controller` typed properties + `SmartGetAttributes()`
/// health log. `None` = no NVMe controller interface (ATA or neither;
/// udisks < 2.10 has no NVMe typed fields — DF4 §4.5, honest degrade).
fn nvme_snapshot(conn: &Connection, disk: &str, drive: &str) -> Option<SmartSnapshot> {
    let ctrl = Proxy::new(conn, UDISKS_DEST, drive, NVME_IFACE).ok()?;
    // Interface probe: NVMe controllers expose `SmartTemperature`.
    let temp_k: u16 = ctrl.get_property("SmartTemperature").ok()?;
    let poh_h: u64 = ctrl.get_property("SmartPowerOnHours").unwrap_or(0);
    let updated: u64 = ctrl.get_property("SmartUpdated").unwrap_or(0);
    let warnings: Vec<String> = ctrl
        .get_property("SmartCriticalWarning")
        .unwrap_or_default();
    let selftest: String = ctrl.get_property("SmartSelftestStatus").unwrap_or_default();
    let log: HashMap<String, OwnedValue> = ctrl
        .call("SmartGetAttributes", &HashMap::<String, OwnedValue>::new())
        .unwrap_or_default();
    let avail_spare = log_u8(&log, "avail_spare");
    let status = nvme_health(
        &warnings,
        &selftest,
        avail_spare,
        log_u8(&log, "spare_thresh"),
    );
    let percent_used = log_u8(&log, "percent_used");
    let health_pct = percent_used.map(|used| 100_u8.saturating_sub(used));
    Some(SmartSnapshot {
        disk: disk.to_owned(),
        status,
        health_pct,
        health_source: if health_pct.is_some() {
            HealthSource::NvmePctUsed
        } else {
            HealthSource::NoneOnHdd
        },
        temp_c: kelvin_to_celsius(f64::from(temp_k)),
        power_on_hours: (poh_h > 0).then(|| u32::try_from(poh_h).ok()).flatten(),
        power_cycle_count: log_u64(&log, "power_cycles").and_then(|v| u32::try_from(v).ok()),
        data_units_written: log_u64(&log, "total_data_written")
            .map(|bytes| bytes / NVME_DATA_UNIT_BYTES),
        percentage_used: percent_used,
        available_spare: avail_spare,
        critical_warning: Some(decode_critical_warning(&warnings)),
        media_errors: log_u64(&log, "media_errors"),
        reallocated_sectors: None,
        pending_sectors: None,
        attributes: Vec::new(),
        updated_epoch_s: updated,
    })
}
#[cfg(test)]
#[path = "udisks_tests.rs"]
mod udisks_tests;
