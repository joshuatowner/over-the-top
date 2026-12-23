//! F7/O4 tests: change-driven repaint scheduling (tiered repaint steps
//! instead of the always-on 33ms re-arm; O4 adds visual-delta dirty gating
//! for the 600ms cadence), poller-thread process delivery through the shared
//! slot, and the usage-drift blob recolor that never reruns the Voronoi
//! pipeline.

use super::tests::{live_app, record};
use super::*;
use ott_core::TelemetryProvider as _;

use crate::anim::{EASE_REPAINT_MS, FADE_REPAINT_MS, WALK_REPAINT_MS};
use crate::widgets::cpu::CpuAnims;
use crate::widgets::disk_blobs::{build_cluster, DiskBlobsState};
use crate::widgets::net_status::NetStatusState;
use ott_core::voronoi::ClusteredCell;
use ott_core::{PartitionInfo, ProcessGroup, TempReading};

/// A CPU sample at a given average frequency (2 cores, fixed max) — the
/// speed walk only moves while consecutive frequencies differ.
fn cpu_at(freq: f32) -> ott_core::CpuSnapshot {
    cpu_with(freq, &[0.5, 0.4])
}

/// O4: a CPU sample at a given frequency **and** per-core usages (fixed
/// 4.0 GHz max) — the dirty gates key on the per-push core/frequency deltas.
fn cpu_with(freq: f32, cores: &[f32]) -> ott_core::CpuSnapshot {
    ott_core::CpuSnapshot {
        overall: 0.5,
        per_core: cores.to_vec(),
        avg_freq_ghz: Some(freq),
        max_freq_ghz: Some(4.0),
        temp: TempReading::Celsius(50.0),
    }
}

fn group(name: &str, cpu: f32) -> ProcessGroup {
    ProcessGroup {
        name: name.to_owned(),
        cpu,
        mem: 1024,
        processes: Vec::new(),
    }
}

/// F7/O4: the dial repaint step follows the motion tiers — 33ms while a
/// *visible* core ease runs (O4: delta-gated, so the constant usages below
/// schedule none), the 66ms walk tier while the speed arc sweeps at or above
/// one tick, the 250ms fade tier once only fades remain, snapped to an event
/// landing sooner, and `None` (no re-arm at all) once everything settles.
#[test]
fn cpu_repaint_steps_follow_the_motion_tiers() {
    let mut anims = CpuAnims::new();
    assert_eq!(anims.repaint_step_ms(0), None, "fresh: nothing moves");

    // Push 1 at t=0: the 0→0.5/0.4 core ease is visible + 5s fades arm
    // (no walk yet).
    anims.on_push(0, &cpu_at(2.0), 0);
    assert_eq!(anims.repaint_step_ms(0), Some(EASE_REPAINT_MS));

    // Push 2 at t=1000 with a new frequency: the walk spans [1000, 2000].
    // O4: the cores retarget to the *same* usages (δ=0), so the ease tier is
    // dirty-gated — the visible 2.0→3.0 GHz walk (δ/max = 0.25 ≫ one tick)
    // drives the 66ms tier from the arrival instant.
    anims.on_push(1, &cpu_at(3.0), 1_000);
    assert_eq!(anims.repaint_step_ms(1_000), Some(WALK_REPAINT_MS));
    // The walk tier holds — still ≥15Hz.
    assert_eq!(anims.repaint_step_ms(1_300), Some(WALK_REPAINT_MS));
    // Snap to the walk completion exactly (frame at 2000 renders the end).
    assert_eq!(anims.repaint_step_ms(1_999), Some(1));

    // Walk done at 2000; only the 5s fades remain → coarse 250ms tier.
    assert_eq!(anims.repaint_step_ms(2_000), Some(FADE_REPAINT_MS));
    // Snap to the last fade end (push at 1000 → fade ends at 6000).
    assert_eq!(anims.repaint_step_ms(5_999), Some(1));
    // Everything settled: no re-arm — the poller wakes the app instead.
    assert_eq!(anims.repaint_step_ms(6_000), None);
}

/// F7: a speed walk between *equal* frequencies changes nothing on screen,
/// so it schedules no walk-tier frames — only the (snapped) fade tier.
#[test]
fn static_speed_walk_schedules_no_walk_frames() {
    let mut anims = CpuAnims::new();
    anims.on_push(0, &cpu_at(2.5), 0);
    anims.on_push(1, &cpu_at(2.5), 1_000);
    // Past the ease: next event is the first fade end (t=5000), not a walk.
    assert_eq!(anims.next_event_ms(1_300), Some(5_000));
    assert_eq!(anims.repaint_step_ms(1_300), Some(FADE_REPAINT_MS));
}

// -- O4: smart frequent-update scheduling (visual-delta dirty gating) -------

/// O4: a per-core ease whose total move is below the visual floor (stable
/// cores retargeting to the same usage, δ=0) arms no 33ms frames — not even
/// inside its nominal 250ms window; the fade tier drives and the next event
/// is the first fade end. A 1%-scale move (the floor) is visible and
/// re-arms the ease tier, snapped to its end.
#[test]
fn stable_cores_do_not_arm_the_ease_tier() {
    let mut anims = CpuAnims::new();
    anims.on_push(0, &cpu_at(2.0), 0);
    anims.on_push(1, &cpu_at(2.0), 1_000); // cores retarget 0.5/0.4 → δ=0
                                           // Mid "ease window" (t=100 < 250): no ease frames — fade tier only.
    assert_eq!(anims.repaint_step_ms(100), Some(FADE_REPAINT_MS));
    // The gated ease end (1250) is not an event; the first fade end is.
    assert_eq!(anims.next_event_ms(100), Some(5_000));

    // A move at the visual floor keeps the 33ms tier, snapped to the ease
    // end: a fresh ease (from = 0) retargeted to exactly `EASE_VISUAL_DELTA`
    // (bitwise equal to the constant — `0.51 − 0.5` would fall *below* it in
    // f32) is visible by construction.
    let mut anims = CpuAnims::new();
    anims.on_push(0, &cpu_with(2.0, &[0.01, 0.0]), 2_000);
    assert_eq!(anims.repaint_step_ms(2_000), Some(EASE_REPAINT_MS));
    assert_eq!(anims.repaint_step_ms(2_249), Some(1));
}

/// O4: a speed walk that moves the tick boundary by less than one of the
/// arc's 76 quantization steps is under its own resolution — no walk-tier
/// frames, only the snapped fade tier. One full tick step re-arms the 66ms
/// walk tier, snapped to the walk completion.
#[test]
fn sub_tick_speed_walk_schedules_no_walk_frames() {
    let mut anims = CpuAnims::new();
    // 2.00 → 2.04 GHz over a 4.0 GHz max: 0.01 of the arc < 1/75 ≈ 0.0133.
    anims.on_push(0, &cpu_at(2.0), 0);
    anims.on_push(1, &cpu_at(2.04), 1_000);
    assert_eq!(anims.next_event_ms(1_300), Some(5_000));
    assert_eq!(anims.repaint_step_ms(1_300), Some(FADE_REPAINT_MS));

    // 2.00 → 2.06 GHz: 0.015 of the arc ≥ 1/75 → the walk tier arms and
    // snaps to the completion at 2000.
    let mut anims = CpuAnims::new();
    anims.on_push(0, &cpu_at(2.0), 0);
    anims.on_push(1, &cpu_at(2.06), 1_000);
    assert_eq!(anims.repaint_step_ms(1_300), Some(WALK_REPAINT_MS));
    assert_eq!(anims.repaint_step_ms(1_999), Some(1));
}

/// O4: with no rated max frequency the walk's fraction size is unknown —
/// stay conservative and keep the walk tier armed (F7 behavior) even for a
/// sub-tick GHz delta.
#[test]
fn unknown_max_freq_keeps_the_walk_tier_conservative() {
    let mut first = cpu_at(2.0);
    first.max_freq_ghz = None;
    let mut second = cpu_at(2.02); // δ = 0.02 GHz — sub-tick *if* max known
    second.max_freq_ghz = None;
    let mut anims = CpuAnims::new();
    anims.on_push(0, &first, 0);
    anims.on_push(1, &second, 1_000);
    assert_eq!(anims.repaint_step_ms(1_300), Some(WALK_REPAINT_MS));
}

/// O4 test seam: walk the live repaint chain the way the app does — deliver
/// every sample due at `t` (the poller's `request_repaint` wakes one frame
/// that drains it), count the frame, then re-arm exactly like
/// `repaint_delay_ms`: the scheduled step snapped against the next arrival;
/// nothing left = the app sleeps. Counts frames at t ≤ horizon.
fn simulate_repaint_frames(
    anims: &mut CpuAnims,
    arrivals: &[(u64, ott_core::CpuSnapshot)],
    horizon_ms: u64,
) -> usize {
    let mut t = 0u64;
    let mut next = 0usize;
    let mut frames = 0usize;
    loop {
        while next < arrivals.len() && arrivals[next].0 <= t {
            anims.on_push(next, &arrivals[next].1, arrivals[next].0);
            next += 1;
        }
        if t > horizon_ms {
            return frames;
        }
        frames += 1;
        let step = anims.repaint_step_ms(t).unwrap_or(u64::MAX);
        let to_arrival = arrivals
            .get(next)
            .map_or(u64::MAX, |a| a.0.saturating_sub(t));
        let wake = step.min(to_arrival);
        if wake == u64::MAX {
            return frames; // settled + no arrivals left: the app sleeps.
        }
        t += wake.max(1);
    }
}

/// O4 headline property: on the 600ms cadence, *stable* data (constant core
/// usages + frequency) collapses to arrival + fade-tier frames (~6 Hz over
/// 6s, down from the ~22 Hz the ungated tier stack held), while *moving*
/// data keeps the full ease+walk stack — buttery where it matters, quiet
/// where it doesn't.
#[test]
fn steady_state_frame_budget_collapses_when_nothing_visually_moves() {
    let arrivals = |vary: bool| -> Vec<(u64, ott_core::CpuSnapshot)> {
        (0..10)
            .map(|k| {
                let cpu = if vary && k % 2 == 1 {
                    cpu_with(3.2, &[0.8, 0.3])
                } else {
                    cpu_with(2.0, &[0.5, 0.4])
                };
                (k * 600, cpu)
            })
            .collect()
    };
    let stable =
        simulate_repaint_frames(&mut CpuAnims::with_capacity(100), &arrivals(false), 6_000);
    let moving = simulate_repaint_frames(&mut CpuAnims::with_capacity(100), &arrivals(true), 6_000);
    // Stable: 10 arrival frames + one warmup ease burst + a ~2/cycle fade
    // trickle — a fraction of the ungated ~15 frames/cycle.
    assert!(
        stable <= 45,
        "stable 600ms cadence must collapse to ~6 Hz, got {stable} frames/6s"
    );
    // Moving: the full ease+walk tier stack every cycle.
    assert!(
        moving >= 90,
        "visible motion must keep the smooth tiers, got {moving} frames/6s"
    );
    assert!(
        moving >= 2 * stable,
        "dirty gating must cut at least half the frames ({stable} vs {moving})"
    );
}

/// F7: the hexagon badges schedule their own repaints from the fade clocks —
/// the scheduled fade start and the active fade end, capped at the coarse
/// fade tier and snapped to an event landing sooner.
#[test]
fn badge_fades_schedule_their_own_repaints() {
    let mut state = NetStatusState::new();
    assert_eq!(state.repaint_step_ms(0), None, "fresh: no probe landed");

    // Ping push at t=0: fade starts due at 250ms (v1 `interval / 10`).
    state.push_ping(&ott_core::PingResult::Ok { latency_ms: 12.0 }, 0);
    assert_eq!(state.repaint_step_ms(0), Some(FADE_REPAINT_MS));
    assert_eq!(state.repaint_step_ms(249), Some(1), "snapped to the due");

    // The paint at the due instant arms the fade; from then the fade end
    // (2500 = one full ping interval) is the next event.
    state.tick_fades_for_test(250);
    assert_eq!(state.repaint_step_ms(250), Some(FADE_REPAINT_MS));
    assert_eq!(state.repaint_step_ms(2_499), Some(1));
    // Fade hits 0 exactly at the next expected refresh: nothing left.
    state.tick_fades_for_test(2_500);
    assert_eq!(state.repaint_step_ms(2_500), None);
}

/// F7 app wiring: a fresh live app re-arms nothing; once a sample lands the
/// dial's ease tier drives the delay (the badges' direct-probe fade tier is
/// coarser, so the min picks the dial).
#[test]
fn live_repaint_delay_is_none_until_something_moves() {
    let (mut app, cpu_log, _net_log) = live_app();
    let now = app.anim_now_ms();
    assert_eq!(app.repaint_delay_ms(now), None, "fresh live app is idle");

    record(
        &cpu_log,
        now,
        ott_core::MockTelemetryProvider::new().sample(),
    );
    app.take_frame_snapshot();
    let delay = app
        .repaint_delay_ms(app.anim_now_ms())
        .expect("a pushed sample arms the ease tier");
    assert!(
        delay <= EASE_REPAINT_MS,
        "the 250ms core ease must drive the delay, got {delay}ms"
    );
}

/// F7: the process list no longer flows through the provider mutex on the
/// UI thread — with the provider locked (poller busy), a generation stored
/// by the poller still swaps into the frame, and the newest replaces the
/// previous one (a move, never a deep clone).
#[test]
fn process_generations_swap_in_without_touching_the_provider() {
    let cpu_log = Arc::new(Mutex::new(SampleLog::new(
        ott_core::DEFAULT_HISTORY_SAMPLES,
    )));
    let net_log = Arc::new(Mutex::new(SampleLog::new(NET_LOG_CAPACITY)));
    let provider: ProviderHandle =
        Arc::new(Mutex::new(Box::new(ott_core::MockTelemetryProvider::new())));
    let config = ott_core::Config::default();
    let probes = probes::ProbeSource::direct(&config);
    let mut app = OverTheTopApp::assemble(
        provider.clone(),
        Some(TelemetryPoller::detached(cpu_log, net_log)),
        config,
        probes,
    );

    // Simulate the poller thread holding the provider lock: the frame path
    // must still swap in the stored generation without waiting on it.
    let held = provider.lock().expect("lock provider");
    let first = vec![group("cargo", 88.0)];
    app.poller
        .as_ref()
        .expect("live poller")
        .store_processes(first.clone());
    app.take_frame_snapshot();
    assert_eq!(app.process_groups, first);
    drop(held);

    // The newest generation replaces the previous one.
    let second = vec![group("node", 15.5), group("cargo", 88.0)];
    app.poller
        .as_ref()
        .expect("live poller")
        .store_processes(second.clone());
    app.take_frame_snapshot();
    assert_eq!(app.process_groups, second);
}

/// F7: usage-only drift recolors the cached cells without rerunning the
/// ~27ms pipeline — the assignment stays bit-identical and the used marks
/// equal exactly what a from-scratch rebuild over the drifted table produces.
#[test]
fn usage_drift_recolors_the_cached_cells_without_rebuilding() {
    let base = ott_core::mock_provider::mock_disk_partitions();
    let mut state = DiskBlobsState::default();
    state.ensure_chart(&base);
    let built = state.chart().cloned().expect("built chart");

    // Same partition set (labels + capacities), drifted usage: recolor only.
    let drifted: Vec<PartitionInfo> = base
        .iter()
        .map(|p| PartitionInfo {
            usage_percent: (p.usage_percent + 2.0).min(100.0),
            ..p.clone()
        })
        .collect();
    state.ensure_chart(&drifted);
    let recolored = state.chart().cloned().expect("chart");

    // Geometry + assignment untouched (no pipeline rerun)...
    assert_eq!(built.cells.len(), recolored.cells.len());
    for (a, b) in built.cells.iter().zip(&recolored.cells) {
        assert_eq!(a.disk_id, b.disk_id);
        assert_eq!(a.cell.polygon, b.cell.polygon);
    }
    // ...and the recolor is bit-identical to a full rebuild over the drift.
    assert_eq!(&recolored, &build_cluster(&drifted));
    // Used marks track the drifted percentages per disk.
    for disk in ["sdb2", "nvme0n1p6"] {
        let cells: Vec<&ClusteredCell> = recolored
            .cells
            .iter()
            .filter(|c| c.disk_id == disk)
            .collect();
        let pct = drifted
            .iter()
            .find(|p| p.label == disk)
            .map_or(0.0, |p| f64::from(p.usage_percent));
        let want = (cells.len() as f64 * pct / 100.0).floor() as usize;
        assert_eq!(
            cells.iter().filter(|c| c.is_used).count(),
            want,
            "{disk} used marks must track the drifted usage"
        );
    }
}

/// F7: a capacity change (a different partition *set*) still reruns the
/// full pipeline — the fingerprint keys on labels + capacities only.
#[test]
fn partition_set_change_still_reruns_the_pipeline() {
    let base = ott_core::mock_provider::mock_disk_partitions();
    let mut state = DiskBlobsState::default();
    state.ensure_chart(&base);
    let before = state.chart().cloned().expect("built chart");

    // Doubling sdb2's capacity shifts its proportional share → new targets.
    let changed: Vec<PartitionInfo> = base
        .iter()
        .map(|p| {
            if p.label == "sdb2" {
                PartitionInfo {
                    capacity: p.capacity * 2,
                    ..p.clone()
                }
            } else {
                p.clone()
            }
        })
        .collect();
    state.ensure_chart(&changed);
    let after = state.chart().cloned().expect("chart");

    assert_eq!(&after, &build_cluster(&changed));
    let count = |c: &crate::widgets::disk_blobs::Clustered, disk: &str| {
        c.cells.iter().filter(|x| x.disk_id == disk).count()
    };
    assert_ne!(
        count(&before, "sdb2"),
        count(&after, "sdb2"),
        "a doubled capacity must change the proportional assignment"
    );
}

/// N2: `note` restamps the gate without firing — an emission driven by
/// another event (a raw network sample arriving) keeps the free-running
/// `interval/3` cadence phase-locked to it.
#[test]
fn cadence_note_restamps_without_firing() {
    let mut cadence = UpdateCadence::new(Duration::from_millis(1_000));
    assert!(cadence.due(0));
    cadence.note(500);
    assert!(!cadence.due(1_000), "re-stamped by the note at 500");
    assert!(cadence.due(1_500), "a full interval after the note");
}

/// N2 wiring: a drained network sample advances the dotflow exactly once per
/// arrival — the between-sample `interval/3` tick stays inside its window on
/// the frame's clock, so one frame never doubles a column.
#[test]
fn live_net_sample_advances_the_dotflow_once_per_arrival() {
    let (mut app, _cpu_log, net_log) = live_app();
    let snap = ott_core::NetworkSnapshot {
        interface: "eth0".to_string(),
        up_bytes_per_sec: 40e6,
        down_bytes_per_sec: 15e6,
        link_speed_mbps: None,
        oper_state: None,
        session_rx_bytes: 0,
        session_tx_bytes: 0,
    };
    record(&net_log, 0, snap);
    app.take_frame_snapshot();
    assert_eq!(
        app.network.lane_values(true).len(),
        1,
        "raw arrival pushes one column"
    );
    // A second plain frame (µs later, far inside net/3): no extra column.
    app.take_frame_snapshot();
    assert_eq!(
        app.network.lane_values(true).len(),
        1,
        "tick doubled the column"
    );
    assert_eq!(app.network.interface(), "eth0");
}
