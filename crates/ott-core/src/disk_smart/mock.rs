//! DD3 deterministic mock SMART contract (E10 §6 — the
//! `04_disk_deep_dive_r2` three-disk family): `nvme0n1` Good / 97 %
//! NVMe LIFE (hwmon 38 °C), `sda` Good / 96 % ATA wear + attribute
//! table (SMART 34 °C) and `sdb` `Unavailable(NoUdisks)` — the exact
//! hero/ledger stories the r2 renders and DD4–DD6 verify against.
//! Byte-stable: reading never advances any state.

use super::{
    HealthSource, SmartAttribute, SmartBackend, SmartHealth, SmartSnapshot, SmartUnavailableReason,
};

/// Fixed `SmartUpdated`-style epoch stamp for the available mock drives
/// — non-zero on purpose (E10 §5 rule 3: 0 means stale/unknown).
/// Arbitrary but byte-stable, mirroring the r2 renders' fixed
/// snapshot time.
const MOCK_UPDATED_EPOCH_S: u64 = 1_735_689_600;

/// Deterministic [`SmartBackend`] handing out the fixed E10 §6
/// three-disk contract — tests, `--demo` and the DD4–DD6 modal work all
/// render the same SMART stories as [`MockDiskInventory`](crate::MockDiskInventory).
#[derive(Debug, Clone)]
pub struct MockSmartBackend {
    snapshots: Vec<SmartSnapshot>,
}

impl MockSmartBackend {
    /// The E10 §6 three-disk contract (nvme0n1 → sda → sdb, the order
    /// the r2 renders and `disk_detail_*_1120x720.png` references use).
    pub fn standard() -> Self {
        Self::fixed(vec![nvme0n1(), sda(), sdb()])
    }

    /// Container seam: no SMART stories at all (every drive → `None`;
    /// the modal renders its `UNAVAILABLE` box from the empty backend).
    pub fn empty() -> Self {
        Self {
            snapshots: Vec::new(),
        }
    }

    /// Escape hatch for arbitrary fixed snapshots (DD4–DD6 tests build
    /// their own edge cases: Caution, Failing, DriveAsleep, …).
    pub fn fixed(snapshots: Vec<SmartSnapshot>) -> Self {
        Self { snapshots }
    }
}

impl SmartBackend for MockSmartBackend {
    fn smart_for(&mut self, disk: &str) -> Option<SmartSnapshot> {
        self.snapshots
            .iter()
            .find(|snapshot| snapshot.disk == disk)
            .cloned()
    }
}

/// `nvme0n1` — SAMSUNG MZVLB2T0HALB: Good, `NVMe LIFE 97 %
/// (100 − %USED 3)`, hwmon composite 38 °C, POH 14,203 h, 612 cycles,
/// 41,233,344 data units written (≈ 20.5 TiB per the r2 hero),
/// available spare 100 %, critical warning 0, media errors 0 (E10 §6).
/// NVMe health is the typed log — no ATA attribute table.
fn nvme0n1() -> SmartSnapshot {
    SmartSnapshot {
        disk: "nvme0n1".to_owned(),
        status: SmartHealth::Good,
        health_pct: Some(97),
        health_source: HealthSource::NvmePctUsed,
        temp_c: Some(38),
        power_on_hours: Some(14_203),
        power_cycle_count: Some(612),
        data_units_written: Some(41_233_344),
        percentage_used: Some(3),
        available_spare: Some(100),
        critical_warning: Some(0),
        media_errors: Some(0),
        reallocated_sectors: None,
        pending_sectors: None,
        attributes: Vec::new(),
        updated_epoch_s: MOCK_UPDATED_EPOCH_S,
    }
}

/// The r2 four-row ATA ledger for `sda` (id, name, VAL, WRST, THR,
/// RAW) — `0x05`/`0x09`/`0x0C`/`0xC2` verbatim; `0xAA` is NVMe-only
/// (the r2 footnote, never an ATA row).
const SDA_LEDGER: [(u16, &str, u8, u8, u8, u64); 4] = [
    (0x05, "Reallocated_Sector_Ct", 100, 100, 0, 0),
    (0x09, "Power_On_Hours", 100, 100, 0, 28_411),
    (0x0C, "Power_Cycle_Count", 100, 100, 0, 3_942),
    (0xC2, "Temperature_Celsius", 116, 94, 0, 34),
];

/// `sda` — Samsung SSD 870 EVO 1TB: Good, `WEAR ATTR 96 %` (vendor
/// normalized), SMART attr `0xC2` raw 34 °C, POH 28,411 h, 3,942
/// cycles, reallocated 0, pending 0, plus the r2 four-row ATA ledger
/// and the derivation state (failing 0, pending+realloc 0).
fn sda() -> SmartSnapshot {
    SmartSnapshot {
        disk: "sda".to_owned(),
        status: SmartHealth::Good,
        health_pct: Some(96),
        health_source: HealthSource::AtaWearAttr,
        temp_c: Some(34),
        power_on_hours: Some(28_411),
        power_cycle_count: Some(3_942),
        data_units_written: None,
        percentage_used: None,
        available_spare: None,
        critical_warning: None,
        media_errors: None,
        reallocated_sectors: Some(0),
        pending_sectors: Some(0),
        attributes: SDA_LEDGER
            .iter()
            .map(|&(id, name, value, worst, threshold, raw)| SmartAttribute {
                id,
                name: name.to_owned(),
                value,
                worst,
                threshold,
                raw,
            })
            .collect(),
        updated_epoch_s: MOCK_UPDATED_EPOCH_S,
    }
}

/// `sdb` — WDC WD5000LPVX HDD: **`Unavailable(NoUdisks)`** — the r2
/// collapsed-SMART-box hero (`○ UNAVAILABLE` + install hint), every
/// field `None` and the health cell `— (NO % ON HDD)` (E10 §6).
fn sdb() -> SmartSnapshot {
    SmartSnapshot::unavailable("sdb", SmartUnavailableReason::NoUdisks)
}
