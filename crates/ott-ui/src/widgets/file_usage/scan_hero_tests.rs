//! DF9 contract tests: the honest approximate completion percent (the
//! `bytes_seen` / statvfs `used_bytes` ratio, clamped to 0..=99 and hidden
//! without a denominator) and the headless scanning-strip paint — the
//! `GB SCANNED` hero + `∼<pct>%` bar fire only when the mount-root scan
//! knows its denominator, and the terminal strip keeps the volume story
//! with no approximation leaking into it.

use eframe::egui::{self, Color32, Pos2, Rect};

use ott_core::{Progress, ScanEvent};

use crate::{
    theme,
    widgets::file_usage::{chrome, partition, scan_hero, FileUsageState},
};

/// DF9: the honest approximate completion percent — `bytes_seen` over the
/// statvfs denominator, rounded to the nearest percent and clamped to
/// 0..=99 (the walk never claims completion before it ends, and walked
/// bytes past statvfs used — hardlinks, mid-walk deletes — saturate at 99
/// instead of lying). No denominator → the bar hides rather than guessing
/// (E09 §5 rule 1).
#[test]
fn scan_progress_pct_clamps_hides_and_rounds() {
    let gb = ott_core::MOCK_GB;
    // The honest ratio: a quarter of the volume's used bytes is 25%.
    assert_eq!(scan_hero::scan_progress_pct(32 * gb, 128 * gb), Some(25));
    // Rounded to the nearest whole percent.
    assert_eq!(scan_hero::scan_progress_pct(gb, 3 * gb), Some(33));
    // The clamp pins the ceiling at 99 — never a 100% completion claim.
    assert_eq!(scan_hero::scan_progress_pct(128 * gb, 128 * gb), Some(99));
    assert_eq!(scan_hero::scan_progress_pct(999 * gb, 128 * gb), Some(99));
    // Nothing seen yet is an honest 0%.
    assert_eq!(scan_hero::scan_progress_pct(0, 128 * gb), Some(0));
    // No denominator → nothing to approximate against.
    assert_eq!(scan_hero::scan_progress_pct(0, 0), None);
    assert_eq!(scan_hero::scan_progress_pct(32 * gb, 0), None);
}

/// One painted text: its content, ink, font size + family.
struct Inked {
    text: String,
    color: Color32,
    size: f32,
    family: String,
}

/// Every text the frame painted (content, ink, font size + family).
fn inked_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<Inked> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => {
                let fmt = &t.galley.job.sections[0].format;
                Some(Inked {
                    text: t.galley.text().to_owned(),
                    color: t.fallback_color,
                    size: fmt.font_id.size,
                    family: match &fmt.font_id.family {
                        egui::FontFamily::Name(n) => n.to_string(),
                        _ => String::new(),
                    },
                })
            }
            _ => None,
        })
        .collect()
}

/// The headless strip paint (the DF8 probe discipline, trimmed to the DF9
/// contract): `chrome::paint_stats` over the state, with every painted text
/// + the GUIDE_SECONDARY / PRIMARY filled rects harvested.
struct StripProbe {
    texts: Vec<Inked>,
    /// The GUIDE_SECONDARY bar tracks.
    tracks: Vec<egui::Rect>,
    /// The PRIMARY filled rects (the bar fill + the sweep block + the
    /// SCANNING chip's LED).
    primaries: Vec<egui::Rect>,
}

fn paint_strip(state: &mut FileUsageState) -> StripProbe {
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1080.0, chrome::STATS_H));
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let mut child = egui::Ui::new(
                ui.ctx().clone(),
                egui::Id::unique("strip_probe"),
                egui::UiBuilder::new().max_rect(rect),
            );
            chrome::paint_stats(&mut child, rect, state);
        },
    );
    // Headless: no backend applies the font-atlas delta — drop it
    // intentionally (the debug-asserted contract) before `output` drops.
    output.textures_delta.clear();
    let texts = inked_texts(&output.shapes);
    let fills = |ink: Color32| {
        output
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == ink => Some(r.rect),
                _ => None,
            })
            .collect()
    };
    StripProbe {
        texts,
        tracks: fills(theme::GUIDE_SECONDARY),
        primaries: fills(theme::PRIMARY),
    }
}

/// A scanning state over the mount root `/` with an optional statvfs
/// denominator and one live progress tick.
fn scanning(used: Option<u64>, seen: u64) -> FileUsageState {
    let mut state = FileUsageState::new("/");
    if let Some(used) = used {
        state.set_partition(used, 512 * ott_core::MOCK_GB);
    }
    state.apply(&ScanEvent::Progress(Progress {
        dirs_done: 312,
        files_done: 41_982,
        bytes_seen: seen,
        dirs_per_sec: 132,
    }));
    state
}

/// DF9: the scanning strip with a known denominator tells the live scanned
/// story — the bold-white `GB SCANNED` hero, the `∼<pct>%` approximation in
/// quiet ink (an estimate, not a verdict), and the completion bar in the
/// volume bar's seat geometry with its fill at the honest fraction.
#[test]
fn scanning_strip_paints_the_scanned_hero_and_the_honest_bar() {
    let gb = ott_core::MOCK_GB;
    let mut state = scanning(Some(128 * gb), 32 * gb);
    let probe = paint_strip(&mut state);
    let hero = probe
        .texts
        .iter()
        .find(|t| t.text == "32.0 GB SCANNED")
        .expect("the live scanned hero");
    assert_eq!(hero.color, theme::PRIMARY, "bold white headline");
    assert_eq!(hero.size, theme::TITLE_SIZE);
    assert_eq!(hero.family, "Exo-Bold");
    let pct = probe.texts.iter().find(|t| t.text == "∼25%").expect("∼25%");
    assert_eq!(pct.color, theme::INK_SUB, "quiet ink — an estimate");
    assert_eq!(pct.size, theme::LABEL_SIZE);
    assert_eq!(pct.family, "Exo");
    // The bar: one GUIDE_SECONDARY track in the volume bar's seat, its
    // PRIMARY fill the honest fraction of the track (the sweep block +
    // the chip LED ride different heights/x, never this lane).
    assert_eq!(probe.tracks.len(), 1, "one track, no stray lanes");
    let track = probe.tracks[0];
    assert!((track.width() - partition::PART_BAR_W).abs() < 0.05);
    assert!((track.height() - partition::PART_BAR_H).abs() < 0.05);
    let fill = probe
        .primaries
        .iter()
        .find(|r| {
            (r.min.x - track.min.x).abs() < 0.05
                && (r.height() - partition::PART_BAR_H).abs() < 0.05
        })
        .expect("the bar fill rides the track");
    assert!(
        (fill.width() - partition::PART_BAR_W * 0.25).abs() < 0.5,
        "fill = 25% of the track"
    );
}

/// DF9: no statvfs denominator → the hero stays live-honest (bytes seen,
/// no percentage, no bar) — the right-zone sweep carries the indeterminate
/// story alone (E14 §3: never a fake completion).
#[test]
fn scanning_strip_without_a_denominator_paints_no_percentage() {
    let mut state = scanning(None, 32 * ott_core::MOCK_GB);
    let probe = paint_strip(&mut state);
    assert!(
        probe.texts.iter().any(|t| t.text == "32.0 GB SCANNED"),
        "the live hero still tells the bytes seen"
    );
    assert!(
        probe.texts.iter().all(|t| !t.text.contains('%')),
        "no percentage without the denominator"
    );
    assert!(probe.tracks.is_empty(), "no bar without the denominator");
}

/// DF9: the terminal strip is untouched — the §9 mock's completed frame
/// still tells the volume story once (`25%` used, one track), and no `∼`
/// (or ASCII `~`) approximation leaks into the settled state.
#[test]
fn completed_strip_keeps_the_volume_story_and_no_approximation() {
    let mut state = FileUsageState::mock_completed();
    let probe = paint_strip(&mut state);
    assert!(
        probe
            .texts
            .iter()
            .all(|t| !t.text.contains('~') && !t.text.contains('∼')),
        "no scan approximation in the terminal state"
    );
    assert!(
        probe.texts.iter().any(|t| t.text == "25%"),
        "the volume pct readout survives"
    );
    assert_eq!(probe.tracks.len(), 1, "the volume bar's track only");
}
