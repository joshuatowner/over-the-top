//! AL1 engine tests I: the golden-timeline state machine (E19 §5/§10) —
//! immediate fire, debounce reset, the canonical flapping timeline, warmup,
//! dormancy, NaN defenses, and out-of-order-tick saturation.

use std::time::{Duration, Instant};

use super::testutil::{
    at, base, engine_with, summarize, DEBOUNCED_RULE, DISK_BUSY_RULE, INSTANT_RULE, IOWAIT_RULE,
    NET_UTIL_RULE, ZOMBIE_RULE,
};
use super::{AlertEngine, AlertEvent, Metric, MetricSnapshot, MetricValue};

fn hot() -> MetricValue {
    MetricValue::F(95.0)
}

fn cold() -> MetricValue {
    MetricValue::F(50.0)
}

fn temp_snapshot(value: MetricValue) -> MetricSnapshot {
    let mut snap = MetricSnapshot::new();
    snap.set(Metric::CpuTempC, value);
    snap
}

fn resolved_duration(event: &AlertEvent) -> Duration {
    match event {
        AlertEvent::Resolved { duration, .. } => *duration,
        other => panic!("expected Resolved, got {other:?}"),
    }
}

#[test]
fn for_zero_fires_on_first_true_sample_then_cools() {
    let mut engine = engine_with(INSTANT_RULE);
    let t0 = base();

    // First true sample fires immediately (for_seconds = 0).
    let snap = temp_snapshot(hot());
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 0))),
        ["fired:hot:global"]
    );

    // Still firing: no repeat/re-notify while firing (E19 §5.3).
    assert!(engine.tick(&snap, at(t0, 5)).is_empty());

    // False sample → Resolved (exact monotonic duration) + cooldown.
    let snap = temp_snapshot(cold());
    let events = engine.tick(&snap, at(t0, 10));
    assert_eq!(summarize(&events), ["resolved:hot:global"]);
    assert_eq!(resolved_duration(&events[0]), Duration::from_secs(10));

    // Re-true during cooldown is suppressed — no event, no state change.
    let snap = temp_snapshot(hot());
    assert!(engine.tick(&snap, at(t0, 20)).is_empty(), "flap suppressed");
    assert!(engine.active_alerts().is_empty());

    // Cooldown (300 s from t10) expires at t310; the expiry tick parks in
    // Ok, the next true tick fires again (for_seconds = 0).
    assert!(engine.tick(&snap, at(t0, 301)).is_empty());
    assert!(
        engine.tick(&snap, at(t0, 311)).is_empty(),
        "cooldown expiry"
    );
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 312))),
        ["fired:hot:global"]
    );
}

#[test]
fn flapping_timeline_matches_the_e19_section_5_example() {
    // for_seconds=10, cooldown_seconds=300:
    // true@t0 … false@t4 → back to Ok silently (never fired).
    // true@t10 held → Fired@t20. false@t60 → Resolved + Cooldown until
    // t360. true@t100 → suppressed. true@t361 … held 10 s → Fired again.
    let mut engine = engine_with(DEBOUNCED_RULE);
    let t0 = base();

    let mut snap = MetricSnapshot::new();
    snap.set(Metric::RamUsedPct, hot());
    assert!(engine.tick(&snap, at(t0, 0)).is_empty());
    snap.set(Metric::RamUsedPct, cold());
    assert!(
        engine.tick(&snap, at(t0, 4)).is_empty(),
        "debounce reset is silent"
    );

    snap.set(Metric::RamUsedPct, hot());
    assert!(
        engine.tick(&snap, at(t0, 10)).is_empty(),
        "Pending, holding"
    );
    assert!(engine.tick(&snap, at(t0, 15)).is_empty());
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 20))),
        ["fired:ram_high:global"]
    );

    snap.set(Metric::RamUsedPct, cold());
    let events = engine.tick(&snap, at(t0, 60));
    assert_eq!(summarize(&events), ["resolved:ram_high:global"]);
    assert_eq!(resolved_duration(&events[0]), Duration::from_secs(40));

    snap.set(Metric::RamUsedPct, hot());
    assert!(
        engine.tick(&snap, at(t0, 100)).is_empty(),
        "cooldown suppresses"
    );
    assert!(engine.tick(&snap, at(t0, 300)).is_empty());
    assert!(
        engine.tick(&snap, at(t0, 360)).is_empty(),
        "cooldown expiry"
    );
    assert!(engine.tick(&snap, at(t0, 361)).is_empty(), "Pending again");
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 371))),
        ["fired:ram_high:global"]
    );
}

#[test]
fn warmup_absorbs_boot_transients() {
    // Warmup 5 s (the bundled default), for_seconds = 0: a true sample at
    // t1 parks in Pending but cannot fire; still-true at t6 fires at once.
    let bundled = format!("[engine]\nwarmup_seconds = 5.0\n\n{INSTANT_RULE}");
    let mut engine = AlertEngine::load(&bundled, None);
    let t0 = base();
    let snap = temp_snapshot(hot());
    assert!(
        engine.tick(&snap, at(t0, 1)).is_empty(),
        "warmup holds the fire"
    );
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 6))),
        ["fired:hot:global"],
        "post-warmup still-true fires immediately"
    );
}

#[test]
fn warmup_pending_accumulates_then_fires() {
    // Warmup 5 s, for_seconds = 10: true@0 → Pending@0; @3 still holding
    // (held 3 < 10); @12 → held 12 ≥ 10 and warmup over → fires.
    let bundled = format!("[engine]\nwarmup_seconds = 5.0\n\n{DEBOUNCED_RULE}");
    let mut engine = AlertEngine::load(&bundled, None);
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set(Metric::RamUsedPct, hot());
    assert!(engine.tick(&snap, at(t0, 0)).is_empty());
    assert!(engine.tick(&snap, at(t0, 3)).is_empty());
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 12))),
        ["fired:ram_high:global"]
    );
}

#[test]
fn unavailable_metric_is_dormant_and_recovers() {
    let mut engine = engine_with(INSTANT_RULE);
    let t0 = base();
    let snap = temp_snapshot(MetricValue::Unavailable);
    for t in [0, 5, 10] {
        assert!(engine.tick(&snap, at(t0, t)).is_empty(), "dormant at t{t}");
    }
    assert!(engine.active_alerts().is_empty());

    // The sensor appears (hotplug) still hot → fires (for_seconds = 0).
    let snap = temp_snapshot(hot());
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 15))),
        ["fired:hot:global"]
    );

    // The sensor dies while firing → Resolved + cooldown: an unavailable
    // metric can no longer confirm the condition true.
    let snap = temp_snapshot(MetricValue::Unavailable);
    let events = engine.tick(&snap, at(t0, 20));
    assert_eq!(summarize(&events), ["resolved:hot:global"]);
    assert!(engine.active_alerts().is_empty());
}

#[test]
fn nan_readings_never_fire_or_sustain() {
    let mut engine = engine_with(INSTANT_RULE);
    let t0 = base();
    let snap = temp_snapshot(MetricValue::F(f64::NAN));
    assert!(engine.tick(&snap, at(t0, 0)).is_empty(), "NaN never fires");
    assert!(engine.active_alerts().is_empty());

    let snap = temp_snapshot(hot());
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 5))),
        ["fired:hot:global"]
    );
    let snap = temp_snapshot(MetricValue::F(f64::NAN));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 10))),
        ["resolved:hot:global"],
        "NaN resolves a firing alert like any false sample"
    );
}

/// SA3 Group A: the link-utilization metric evaluates like any numeric
/// row — a hot reading fires instantly, `Unavailable` (link speed
/// unknown) resolves the firing instance back to dormant.
#[test]
fn net_util_fires_and_degrades_without_link_speed() {
    let mut engine = engine_with(NET_UTIL_RULE);
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set(Metric::NetUtilPct, MetricValue::F(85.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 0))),
        ["fired:net_busy:global"]
    );
    snap.set(Metric::NetUtilPct, MetricValue::Unavailable);
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 5))),
        ["resolved:net_busy:global"]
    );
}

/// SA3 Group A: the disk-busy metric instantiates one scoped instance
/// per device row (only the hot device fires); a device whose row
/// disappears retires with `Resolved` (E19 §3.1).
#[test]
fn disk_busy_instantiates_one_instance_per_device() {
    let mut engine = engine_with(DISK_BUSY_RULE);
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set_scoped(Metric::DiskBusyPct, "sda", MetricValue::F(95.0));
    snap.set_scoped(Metric::DiskBusyPct, "nvme0n1", MetricValue::F(12.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 0))),
        ["fired:busy:sda"],
        "only the hot device fires"
    );
    // The hot device's row vanishes (unplug): retire with Resolved.
    let mut gone = MetricSnapshot::new();
    gone.set_scoped(Metric::DiskBusyPct, "nvme0n1", MetricValue::F(12.0));
    assert_eq!(
        summarize(&engine.tick(&gone, at(t0, 5))),
        ["resolved:busy:sda"]
    );
}

/// SA4 Group B: the procfs iowait metric evaluates like any numeric row
/// — a hot window fires instantly, and `Unavailable` (off-Linux, or no
/// valid delta window yet) keeps the rule dormant / resolves a firing one.
#[test]
fn iowait_fires_and_degrades_without_a_window() {
    let mut engine = engine_with(IOWAIT_RULE);
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set(Metric::CpuIowaitPct, MetricValue::F(45.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 0))),
        ["fired:iowait:global"]
    );
    snap.set(Metric::CpuIowaitPct, MetricValue::F(2.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 5))),
        ["resolved:iowait:global"]
    );
    // A dormant reading (no `/proc/stat` window yet) never fires.
    snap.set(Metric::CpuIowaitPct, MetricValue::Unavailable);
    assert!(engine.tick(&snap, at(t0, 10)).is_empty());
}

/// SA4 Group B: the zombie-count metric is a plain numeric row — the
/// count fires at/above the threshold and stays dormant on `Unavailable`
/// (no process walk yet, or off-Linux).
#[test]
fn zombie_count_fires_at_threshold_and_degrades() {
    let mut engine = engine_with(ZOMBIE_RULE);
    let t0 = base();
    let mut snap = MetricSnapshot::new();
    snap.set(Metric::ZombieProcCount, MetricValue::F(4.0));
    assert!(
        engine.tick(&snap, at(t0, 0)).is_empty(),
        "below the threshold stays dormant"
    );
    snap.set(Metric::ZombieProcCount, MetricValue::F(5.0));
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 5))),
        ["fired:zombies:global"]
    );
    snap.set(Metric::ZombieProcCount, MetricValue::Unavailable);
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 10))),
        ["resolved:zombies:global"]
    );
}

#[test]
fn out_of_order_ticks_saturate_instead_of_panicking() {
    let pre = Instant::now();
    let mut engine = engine_with(INSTANT_RULE);
    let t0 = base();
    let snap = temp_snapshot(hot());
    assert_eq!(
        summarize(&engine.tick(&snap, at(t0, 100))),
        ["fired:hot:global"]
    );

    // A backwards stamp saturates the duration to zero instead of panicking.
    let snap = temp_snapshot(cold());
    let events = engine.tick(&snap, at(t0, 50));
    assert_eq!(summarize(&events), ["resolved:hot:global"]);
    assert_eq!(resolved_duration(&events[0]), Duration::ZERO);

    // A stamp predating engine start takes the defensive warmup branch —
    // no panic, no state corruption.
    let _ = engine.tick(&snap, pre);
}
