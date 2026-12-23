//! BA1 contract tests: aggregation semantics, mock state values and the
//! provider seams (fixture-tree sysfs parsing lives in `sysfs_tests`).

use super::sysfs::{aggregate, pack_state, RawPack};
use super::{BatteryProvider, BatteryState, MockBatteryProvider, LOW_SOC_PCT};
use crate::battery::SysfsBatteryProvider;

/// Minimal discharging pack: 23.0 Wh of 50.0 Wh (46 %), −14.2 W, 3h 05m
/// left, 50/53 Wh health (94 %), 212 cycles — the r2 header values.
fn r2_pack() -> RawPack {
    RawPack {
        status: "Discharging".to_string(),
        energy_now: Some(23_000_000),
        energy_full: Some(50_000_000),
        energy_full_design: Some(53_000_000),
        power_now: Some(-14_200_000),
        time_to_empty_now: Some(11_100),
        cycle_count: Some(212),
        ..RawPack::default()
    }
}

/// BA1: the r2 discharging header aggregates exactly — 46 % SoC, signed
/// −14.2 W, Discharging, 11 100 s to empty, 94 % health, 212 cycles.
#[test]
fn aggregate_single_pack_energy_family() {
    let snap = aggregate(&[r2_pack()]).expect("readable pack");
    assert_eq!(snap.soc_pct, 46);
    assert_eq!(snap.power_w, Some(-14.2));
    assert_eq!(snap.state, BatteryState::Discharging);
    assert_eq!(snap.time_to_empty_s, Some(11_100));
    assert_eq!(snap.time_to_full_s, None);
    assert_eq!(snap.health_pct, Some(94)); // 50/53 = 94.3 % → 94
    assert_eq!(snap.cycle_count, Some(212));
}

/// Charge-family fallback (µAh gauges): same 46 % math without energy
/// files; `capacity` is ignored while a derived pair exists.
#[test]
fn aggregate_charge_family_fallback() {
    let pack = RawPack {
        status: "Discharging".to_string(),
        charge_now: Some(2_300_000),
        charge_full: Some(5_000_000),
        charge_full_design: Some(5_300_000),
        capacity: Some(99), // must NOT win over the derived pair
        ..RawPack::default()
    };
    let snap = aggregate(&[pack]).expect("readable pack");
    assert_eq!(snap.soc_pct, 46);
    assert_eq!(snap.health_pct, Some(94));
    assert_eq!(snap.power_w, None); // no power source → hidden row
}

/// `capacity`-attribute fallback: no derived pair anywhere → mean of the
/// reported attributes (63 % + 47 % → 55 %).
#[test]
fn aggregate_capacity_attr_fallback() {
    let pack = |cap: u32| RawPack {
        status: "Discharging".to_string(),
        capacity: Some(cap),
        ..RawPack::default()
    };
    let snap = aggregate(&[pack(63), pack(47)]).expect("readable packs");
    assert_eq!(snap.soc_pct, 55);
}

/// No SoC source anywhere (garbage files, no capacity) → no snapshot:
/// the widget hides instead of rendering a blank (E06 §3).
#[test]
fn aggregate_without_soc_source_is_none() {
    let pack = RawPack {
        status: "Discharging".to_string(),
        ..RawPack::default()
    };
    assert!(aggregate(&[pack]).is_none());
    assert!(aggregate(&[]).is_none(), "empty root = desktop auto-hide");
}

/// Multi-battery aggregation (E06 §2): Σnow/Σfull across slice packs —
/// (30 + 10) Wh of (60 + 40) Wh = 40 %; charging state wins the priority;
/// time-to-full takes the max (pack that fills last), time-to-empty is
/// gated off while charging; cycles take the max.
#[test]
fn aggregate_multi_pack() {
    let bat0 = RawPack {
        status: "Charging".to_string(),
        energy_now: Some(30_000_000),
        energy_full: Some(60_000_000),
        time_to_full_now: Some(6_120),
        time_to_empty_now: Some(9_999), // stale — must be ignored while charging
        cycle_count: Some(212),
        ..RawPack::default()
    };
    let bat1 = RawPack {
        status: "Discharging".to_string(),
        energy_now: Some(10_000_000),
        energy_full: Some(40_000_000),
        time_to_full_now: Some(8_800),
        cycle_count: Some(198),
        ..RawPack::default()
    };
    let snap = aggregate(&[bat0, bat1]).expect("readable packs");
    assert_eq!(snap.soc_pct, 40);
    assert_eq!(snap.state, BatteryState::Charging);
    assert_eq!(snap.time_to_full_s, Some(8_800)); // max, not 6 120
    assert_eq!(snap.time_to_empty_s, None); // gated off while charging
    assert_eq!(snap.cycle_count, Some(212));
}

/// ETAs are gated on the matching state and on positive driver values
/// (0 = unknown): discharging keeps min time-to-empty, drops zeros;
/// a Full pack reports neither ETA nor power.
#[test]
fn aggregate_eta_and_power_gating() {
    let mut pack = r2_pack();
    pack.time_to_empty_now = Some(0); // unknown → ignored
    let mut other = r2_pack();
    other.time_to_empty_now = Some(7_200);
    let snap = aggregate(&[pack, other]).expect("readable packs");
    assert_eq!(snap.time_to_empty_s, Some(7_200)); // min positive

    let full = RawPack {
        status: "Full".to_string(),
        energy_now: Some(50_000_000),
        energy_full: Some(50_000_000),
        power_now: Some(0),
        time_to_empty_now: Some(5_000), // stale — gated off at Full
        time_to_full_now: Some(4_000),
        ..RawPack::default()
    };
    let snap = aggregate(&[full]).expect("readable pack");
    assert_eq!(snap.state, BatteryState::Full);
    assert_eq!(snap.power_w, None);
    assert_eq!(snap.time_to_empty_s, None);
    assert_eq!(snap.time_to_full_s, None);
}

/// Power magnitude sources: `power_now` µW wins; otherwise
/// |current_now| × voltage_now / 1e12 (driver sign normalized away —
/// r2: 1 A × 14.2 V discharging → −14.2 W regardless of driver sign).
#[test]
fn aggregate_power_source_fallback_and_sign() {
    let iv_pack = |status: &str, current_ua: i64| RawPack {
        status: status.to_string(),
        capacity: Some(46), // SoC source so the pack stays readable
        current_now: Some(current_ua),
        voltage_now: Some(14_200_000),
        ..RawPack::default()
    };
    // Positive-while-discharging driver sign → snapshot still −14.2 W.
    let discharging = aggregate(&[iv_pack("Discharging", 1_000_000)]).expect("readable pack");
    assert_eq!(discharging.power_w, Some(-14.2));
    // Negative-while-charging driver sign → snapshot still +14.2 W.
    let charging = aggregate(&[iv_pack("Charging", -1_000_000)]).expect("readable pack");
    assert_eq!(charging.power_w, Some(14.2));
}

/// Raw `status` strings map per the kernel battery status set; anything
/// unrecognized (including a missing file) is Unknown.
#[test]
fn pack_state_mapping() {
    assert_eq!(pack_state("Charging"), BatteryState::Charging);
    assert_eq!(pack_state("Discharging"), BatteryState::Discharging);
    assert_eq!(pack_state("Full"), BatteryState::Full);
    assert_eq!(pack_state("Not charging"), BatteryState::Full);
    assert_eq!(pack_state("Not discharging"), BatteryState::Full);
    assert_eq!(pack_state("Unknown"), BatteryState::Unknown);
    assert_eq!(pack_state(""), BatteryState::Unknown);
}

/// BA1 mock charging seam (task + r2/E06 values): 78 % SoC, `+34.0 W`,
/// 1h 42m to full, health 94 %, 212 cycles.
#[test]
fn mock_charging_state_contract() {
    let charging = MockBatteryProvider::charging()
        .sample_battery()
        .expect("charging");
    assert_eq!(charging.soc_pct, 78);
    assert_eq!(charging.power_w, Some(34.0));
    assert_eq!(charging.state, BatteryState::Charging);
    assert_eq!(charging.time_to_full_s, Some(6_120));
    assert_eq!(charging.time_to_empty_s, None);
    assert_eq!(charging.health_pct, Some(94));
    assert_eq!(charging.cycle_count, Some(212));
}

/// BA1 mock discharging seam: 46 % SoC, `−14.2 W`, 3h 05m to empty, no
/// time-to-full while discharging.
#[test]
fn mock_discharging_state_contract() {
    let discharging = MockBatteryProvider::discharging()
        .sample_battery()
        .expect("discharging");
    assert_eq!(discharging.soc_pct, 46);
    assert_eq!(discharging.power_w, Some(-14.2));
    assert_eq!(discharging.state, BatteryState::Discharging);
    assert_eq!(discharging.time_to_empty_s, Some(11_100));
    assert_eq!(discharging.time_to_full_s, None);
}

/// BA1 mock low-battery seam: 12 % SoC, `−18.5 W`, 38m to empty — below
/// the [`LOW_SOC_PCT`] band BA3/BA4 render in `#c40606`.
#[test]
fn mock_low_state_contract() {
    let low = MockBatteryProvider::low().sample_battery().expect("low");
    assert_eq!(low.soc_pct, 12);
    assert_eq!(low.power_w, Some(-18.5));
    assert_eq!(low.state, BatteryState::Discharging);
    assert_eq!(low.time_to_empty_s, Some(2_280));
    assert!(
        low.soc_pct < LOW_SOC_PCT,
        "low state must trip the LOW band"
    );
}

/// BA1 desktop seam + determinism: no battery → hard `None` (E06 §4),
/// and repeated samples are byte-stable (no frame state to advance).
#[test]
fn mock_desktop_seam_and_determinism() {
    assert!(MockBatteryProvider::desktop().sample_battery().is_none());
    assert_eq!(
        MockBatteryProvider::discharging().sample_battery(),
        MockBatteryProvider::discharging().sample_battery()
    );
}

/// The trait default keeps providers without a battery clean (desktop
/// auto-hide): `None`, never a panic or an empty snapshot.
#[test]
fn trait_default_sample_battery_is_none() {
    struct NoBattery;
    impl BatteryProvider for NoBattery {}
    let mut provider = NoBattery;
    assert!(provider.sample_battery().is_none());
}

/// Real-host smoke: sampling never panics; when a snapshot exists every
/// field is internally consistent (this dev host is a desktop → `None`).
#[test]
fn sysfs_provider_smoke_never_panics() {
    let mut provider = SysfsBatteryProvider;
    if let Some(snap) = provider.sample_battery() {
        assert!(snap.soc_pct <= 100);
        assert!(snap.health_pct.is_none_or(|h| h <= 100));
        match snap.state {
            BatteryState::Discharging => assert!(snap.power_w.is_none_or(|w| w <= 0.0)),
            BatteryState::Charging => assert!(snap.power_w.is_none_or(|w| w >= 0.0)),
            BatteryState::Full | BatteryState::Unknown => assert!(snap.power_w.is_none()),
        }
        if let Some(eta) = snap.time_to_empty_s {
            assert_eq!(snap.state, BatteryState::Discharging);
            assert!(eta > 0);
        }
    }
}
