//! BA5 battery target group split out of `main` for the workspace line
//! budget (pure code motion: the r2 horizon cards + the battery-bearing
//! dashboard targets).
use std::sync::{Arc, Mutex};

use eframe::egui;
use egui_kittest::Harness;
use ott_core::{
    mock_provider::PRESEED_SAMPLES, BatteryProvider, MockBatteryProvider, MockTelemetryProvider,
};
use ott_ui::app::{OverTheTopApp, ProviderHandle};

use super::PreviewApp;

/// BA5: unix seconds — the fixture history's 2h window ends at "now", the
/// same clock the app's own battery sampling stamps samples with.
pub(super) fn unix_now_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(1_700_000_000)
}

/// One fixture segment: `count` samples at 24s ticks with the given SoC,
/// signed rate (negative = discharging, the r2 convention; `None` = the
/// pack-at-rest convention of the `Full` state) and plug state.
pub(super) type Segment = (u32, u8, Option<f32>, bool);

/// BA5: dense 24s-tick fixture series over the full 2h window (the
/// `horizon/testutil` grammar, re-implemented for the example). Stepped rate
/// tiers + plug/unplug episodes make the horizon read as the r2 reference's
/// stepped trace (white charge block + ▲/▼ ticks) instead of a flat plateau;
/// constant SoC keeps the smoothed ETA untrusted so the marker falls back to
/// the raw driver value — the r2 `EMPTY IN 3h 05m` contract.
pub(super) fn fixture_history(segments: &[Segment]) -> ott_core::BatteryHistory {
    let now = unix_now_s();
    let total: u32 = segments.iter().map(|(n, ..)| n).sum();
    let mut history = ott_core::BatteryHistory::new();
    let mut idx = 0u32;
    for &(count, soc_pct, power_w, plugged) in segments {
        for _ in 0..count {
            idx += 1;
            history.push(ott_core::BatteryHistorySample {
                ts_s: now.saturating_sub((total - idx) as u64 * 24),
                soc_pct,
                power_w,
                plugged,
            });
        }
    }
    history
}

/// The r2 discharging series: two discharge tiers, one plug-in charge episode
/// (white block + ▲/▼ ticks), then unplug back to discharge.
pub(super) const DIS_SEGMENTS: &[Segment] = &[
    (120, 46, Some(-6.0), false),
    (100, 46, Some(-14.2), false),
    (40, 46, Some(30.0), true),
    (40, 46, Some(-14.2), false),
];

/// The charging series: two charge tiers (stepped white blocks).
const CHG_SEGMENTS: &[Segment] = &[(150, 78, Some(22.0), true), (150, 78, Some(34.0), true)];

/// The low series: every sample below 15% SoC → the red horizon region.
const LOW_SEGMENTS: &[Segment] = &[(300, 12, Some(-18.5), false)];

/// The full-at-rest series (QW2b): 301 samples at 24s ticks spanning exactly
/// the 2h window, every one `power_w: None` (the r2 `Full` convention) — no
/// measurable rate, so the horizon paints the rest grammar instead of the
/// blank void the bug reported.
const FULL_SEGMENTS: &[Segment] = &[(301, 100, None, true)];

/// The r2 `Full` convention: 100% SoC at rest on AC — no power source, no
/// ETA; the QW2b blank-void state.
pub(super) fn full_snapshot() -> ott_core::BatterySnapshot {
    ott_core::BatterySnapshot {
        soc_pct: 100,
        power_w: None,
        state: ott_core::BatteryState::Full,
        time_to_empty_s: None,
        time_to_full_s: None,
        health_pct: Some(94),
        cycle_count: Some(212),
    }
}

pub(super) fn build_battery_card_charging(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    build_battery_card(MockBatteryProvider::charging(), CHG_SEGMENTS)
}

pub(super) fn build_battery_card_discharging(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    build_battery_card(MockBatteryProvider::discharging(), DIS_SEGMENTS)
}

pub(super) fn build_battery_card_low(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    build_battery_card(MockBatteryProvider::low(), LOW_SEGMENTS)
}

/// QW2b: the `100% FULL` at-rest card — dense `power_w: None` coverage, the
/// solid rest floor step + bare `AT REST` caption.
pub(super) fn build_battery_card_full(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    build_battery_card(MockBatteryProvider::fixed(full_snapshot()), FULL_SEGMENTS)
}

/// QW2b: the fresh-launch card — a live `Full` snapshot over an **empty**
/// ring: the dashed unmeasured rule + `AWAITING SAMPLES`, never blank.
pub(super) fn build_battery_card_awaiting(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    ott_ui::theme::install(cc);
    PreviewApp::BatteryCard(Box::new((full_snapshot(), ott_core::BatteryHistory::new())))
}

fn build_battery_card(kind: MockBatteryProvider, segments: &[Segment]) -> PreviewApp {
    let mut provider = kind;
    let snapshot = provider.sample_battery().expect("mock battery seam");
    PreviewApp::BatteryCard(Box::new((snapshot, fixture_history(segments))))
}

/// BA5: the standalone r2 card — BG canvas, widget at the reference's exact
/// 420×120 geometry, one deterministic frame. U6: the card sits 8px below
/// the canvas top so the shared tag rule's straddling glyphs (C2 grammar —
/// the rail rides the rect top on the unclipped painter) land fully inside
/// the frame.
pub(super) fn paint_battery_card(
    ui: &mut egui::Ui,
    snap: &ott_core::BatterySnapshot,
    history: &ott_core::BatteryHistory,
) {
    let screen = ui.max_rect();
    ui.painter().rect_filled(screen, 0.0, ott_ui::theme::BG);
    let rect = egui::Rect::from_min_max(egui::pos2(0.0, 8.0), egui::pos2(420.0, 120.0));
    let input = ott_ui::widgets::battery::BatteryHeader {
        snapshot: snap,
        history: Some(history),
    };
    ott_ui::widgets::battery::paint_card(ui.ctx(), ui.painter(), rect, Some(input));
}

/// BA5 target: the standalone card is painter-only — one frame, ready.
pub(super) fn run_battery_card(harness: &mut Harness<'_, PreviewApp>) {
    harness.step();
}

/// BA5: the production dashboard on a battery-bearing mock provider — the
/// boot probe places the band; the seeded history makes the horizon rich.
pub(super) fn build_dashboard_battery_on(cc: &mut eframe::CreationContext<'_>) -> PreviewApp {
    let provider: ProviderHandle = Arc::new(Mutex::new(Box::new(
        MockTelemetryProvider::preseeded().with_battery(MockBatteryProvider::discharging()),
    )));
    PreviewApp::Production(Box::new(OverTheTopApp::with_direct_provider(cc, provider)))
}

pub(super) fn run_dashboard_battery_on(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    if let PreviewApp::Production(app) = harness.state_mut() {
        let mut provider = MockBatteryProvider::discharging();
        let snapshot = provider.sample_battery().expect("mock battery seam");
        app.seed_battery_preview(snapshot, fixture_history(DIS_SEGMENTS));
    }
    harness.step();
}

/// BA5: the battery-off dashboard — the plain production baseline; the band
/// collapses with a 0px reserved gap (E06 §4 desktop contract).
pub(super) fn run_dashboard_battery_off(harness: &mut Harness<'_, PreviewApp>) {
    while harness.state().cpu_history_len() < PRESEED_SAMPLES {
        harness.step();
    }
    harness.step();
}
