//! QW3 contract tests: the DD5 body split and the partition section's
//! draw plan — the non-overlap guarantees that keep `LIVE I/O` and the
//! partition row stack out of the pinned footer at 1, 6 and 12
//! partitions (the `disk_detail_live_1120x720.png` story).

use super::body_split;
use super::io;
use super::partitions;

#[test]
fn body_split_keeps_the_footer_band_clear() {
    // Whatever the row count, the two columns never sum past the body
    // height (the footer pins below it) and the I/O band keeps its
    // minimum legible height whenever the body can afford it.
    for rows in [1usize, 6, 12] {
        for body_h in [40.0, 58.0, 120.0, 325.0, 383.0, 763.0, 1200.0] {
            let (part, io_h) = body_split(body_h, rows);
            assert!(part >= 0.0 && io_h >= 0.0, "rows={rows} body={body_h}");
            assert!(
                part + io_h <= body_h + 0.01,
                "rows={rows} body={body_h}: {part}+{io_h} overflows"
            );
            assert!(
                io_h >= io::MIN_BAND_H - 0.01 || body_h < io::MIN_BAND_H,
                "rows={rows} body={body_h}: band starved at {io_h}"
            );
        }
    }
}

#[test]
fn body_split_720p_six_rows_reserves_the_io_band() {
    // 1120×720 full view: the body leaves 383 — six partition rows want
    // 336, leaving 47, below the band minimum. The split trades the
    // filter note's slot for the legible 64px caption band instead of
    // spilling `READ`/`WRITE` into the footer (the QW3 screenshot bug;
    // QW8b/N5 widened the band's bottom moat to 12px).
    let (part, io_h) = body_split(383.0, 6);
    assert!((part - 319.0).abs() < 0.01, "part={part}");
    assert!((io_h - io::MIN_BAND_H).abs() < 0.01, "io={io_h}");
    // A tall body keeps the natural split (whole map + stretched band).
    let (part, io_h) = body_split(763.0, 6);
    assert!((part - partitions::section_height(6)).abs() < 0.01);
    assert!((io_h - (763.0 - partitions::section_height(6))).abs() < 0.01);
}

#[test]
fn section_plan_never_draws_past_its_rect() {
    for rows in [0usize, 1, 6, 12] {
        for rect_h in [40.0, 58.0, 100.0, 200.0, 325.0, 383.0, 763.0] {
            let plan = partitions::section_plan(rect_h, rows);
            assert!(plan.rows <= rows, "rows={rows} rect={rect_h}");
            assert!(
                plan.drawn_bottom <= rect_h + 0.01,
                "rows={rows} rect={rect_h}: {:?} spills",
                plan.drawn_bottom
            );
            // Dropped rows always announce themselves once the rect can
            // hold a note (the house drop-guard grammar).
            if plan.rows < rows && rect_h >= 60.0 {
                let note = plan.note.expect("drop-guard note");
                assert!(note.contains("MORE PARTITIONS"), "{note}");
            }
        }
    }
}

#[test]
fn section_plan_keeps_every_row_when_the_rect_affords_them() {
    // 6 rows in the 720p remainder (325): all six rules clear (the last
    // at 304), so no row is dropped — only the filter note's slot
    // degrades (per-field, never per-row).
    let plan = partitions::section_plan(325.0, 6);
    assert_eq!(plan.rows, 6);
    assert!(plan.note.is_none());
    assert!((plan.drawn_bottom - 304.0).abs() < 0.01);
    // The taller screenshot viewport keeps the filter disclosure.
    let plan = partitions::section_plan(383.0, 6);
    assert_eq!(plan.rows, 6);
    assert!(plan.note.is_some());
    // 12 rows in 325: five rows + the honest +7 drop guard.
    let plan = partitions::section_plan(325.0, 12);
    assert_eq!(plan.rows, 5);
    assert_eq!(
        plan.note.as_deref(),
        Some("+7 MORE PARTITIONS — TALLER VIEWPORT")
    );
    assert!(plan.drawn_bottom <= 325.0);
}
