//! DF6 contract tests: the compact band's spelled-out legend — `READ <n>
//! MiB/s` + `WRITE <n> MiB/s` with the explicit `MiB/s` unit on BOTH
//! directions (the old shared-suffix `R <n>  W <n> MiB/s` left the write
//! unit implicit), plus the empty-ring `NO DATA` degrade.

use ott_core::DiskIoSample;

use crate::theme;

use super::io_compact::{self, LegendSeg};

/// Bytes per MiB — the legend's honest binary rate unit.
const MIB: f64 = 1_048_576.0;

/// One synthetic sample at honest binary rates (bytes/sec).
fn sample(read_mib: f64, write_mib: f64) -> DiskIoSample {
    DiskIoSample {
        ts_s: 0,
        read_bps: read_mib * MIB,
        write_bps: write_mib * MIB,
        read_iops: 0.0,
        write_iops: 0.0,
        busy_pct: 0.0,
    }
}

/// A minimal band rect (the legend resolves identically at any size).
fn rect() -> egui::Rect {
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(500.0, 84.0))
}

fn texts(segs: &[LegendSeg]) -> Vec<String> {
    segs.iter().map(|s| s.text.clone()).collect()
}

#[test]
fn legend_spells_out_both_rates_with_explicit_units() {
    // DF6: the unit rides BOTH directions — `READ <n> MiB/s  WRITE <n>
    // MiB/s`, never a shared suffix on the write alone. The newest sample
    // wins (97.4 → 97, 32.2 → 32, rounded to whole MiB).
    let samples = vec![sample(5.0, 5.0), sample(97.4, 32.2)];
    let legend = io_compact::io_compact_layout(rect(), &samples).legend;
    assert_eq!(
        texts(&legend),
        ["READ", "97", "MiB/s", "WRITE", "32", "MiB/s"]
    );
}

#[test]
fn legend_ink_and_weights_keep_the_read_write_grammar() {
    let legend = io_compact::io_compact_layout(rect(), &[sample(97.0, 32.0)]).legend;
    // READ: dim label, WHITE bold value; WRITE: dim label, `#9A9A9A` bold
    // value; both units dim micro (the A1 ink grammar, trace-mirroring).
    assert_eq!(legend[0].ink, theme::INK_DIM);
    assert_eq!(legend[0].font, theme::exo(theme::MICRO_SIZE));
    assert_eq!(legend[1].ink, theme::PRIMARY);
    assert_eq!(legend[1].font, theme::exo_bold(theme::TAG_SIZE));
    assert_eq!(legend[2].ink, theme::INK_DIM);
    assert_eq!(legend[2].font, theme::exo(theme::MICRO_SIZE));
    assert_eq!(legend[3].ink, theme::INK_DIM);
    assert_eq!(legend[3].font, theme::exo(theme::MICRO_SIZE));
    assert_eq!(legend[4].ink, theme::INK_SUB);
    assert_eq!(legend[4].font, theme::exo_bold(theme::TAG_SIZE));
    assert_eq!(legend[5].ink, theme::INK_DIM);
    assert_eq!(legend[5].font, theme::exo(theme::MICRO_SIZE));
    // The right-anchored run ends flush at the band edge: last gap is 0.
    assert_eq!(legend[5].gap_after, 0.0);
}

#[test]
fn empty_ring_degrades_to_one_dim_no_data() {
    // Never a blank hole, never a stretched lie: one dim `NO DATA`.
    let legend = io_compact::io_compact_layout(rect(), &[]).legend;
    assert_eq!(texts(&legend), ["NO DATA"]);
    assert_eq!(legend[0].ink, theme::INK_DIM);
}

#[test]
fn negative_rates_clamp_to_zero() {
    // A negative delta (counter reset) reads `0`, never a `-n` lie.
    let samples = vec![DiskIoSample {
        read_bps: -5.0 * MIB,
        write_bps: -0.4 * MIB,
        ..sample(0.0, 0.0)
    }];
    let legend = io_compact::io_compact_layout(rect(), &samples).legend;
    assert_eq!(
        texts(&legend),
        ["READ", "0", "MiB/s", "WRITE", "0", "MiB/s"]
    );
}
