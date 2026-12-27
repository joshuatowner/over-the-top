//! DD5 contract tests: the 60 s dual R/W I/O band resolvers (meta
//! grammar, per-series peak scaling, chart geometry, degenerate-window
//! degrades), pinned against the r2 `disk_detail_*_1120x720.png`
//! narratives.

use ott_core::DiskIoSample;

use super::io;

/// One synthetic sample at the r2 narrative rates (MB/s in, B/s stored).
fn sample(read_mbs: f64, write_mbs: f64, busy: f64) -> DiskIoSample {
    DiskIoSample {
        ts_s: 0,
        read_bps: read_mbs * 1e6,
        write_bps: write_mbs * 1e6,
        read_iops: 0.0,
        write_iops: 0.0,
        busy_pct: busy,
    }
}

#[test]
fn series_meta_honest_now_and_peak_pair() {
    // The r2 nvme0n1 read story: NOW 96, PK 412 MB/s.
    let samples = vec![
        sample(0.0, 0.0, 0.0),
        sample(412.0, 171.0, 31.0),
        sample(96.0, 24.0, 7.0),
    ];
    assert_eq!(
        io::series_meta(&samples, |s| s.read_bps),
        "NOW 96 MB/s · PK 412 MB/s"
    );
    assert_eq!(
        io::series_meta(&samples, |s| s.write_bps),
        "NOW 24 MB/s · PK 171 MB/s"
    );
}

#[test]
fn series_meta_degrades_honestly() {
    // No samples: the dim no-data note — never a blank hole.
    assert_eq!(
        io::series_meta(&[], |s| s.read_bps),
        "NO DATA · /PROC/DISKSTATS"
    );
    // An all-zero window: the r2 sdb write story (PA5 DD-4: the `NO ACTIVITY`
    // story moved in-band, the meta stays a rate readout).
    let flat = vec![sample(0.0, 0.0, 0.0); 3];
    assert_eq!(io::series_meta(&flat, |s| s.write_bps), "FLAT 0 MB/s");
}

#[test]
fn busy_meta_tracks_the_window_peak() {
    assert_eq!(io::busy_meta(&[]), "BUSY PK 0%");
    let quiet = vec![sample(0.1, 0.0, 0.4), sample(0.0, 0.0, 0.2)];
    assert_eq!(io::busy_meta(&quiet), "BUSY PK 0%");
    let busy = vec![sample(412.0, 0.0, 31.0), sample(96.0, 24.0, 7.0)];
    assert_eq!(io::busy_meta(&busy), "BUSY PK 31%");
}

#[test]
fn chart_scales_each_series_to_its_own_peak() {
    // The r2's independent scaling: a quiet write trace is never
    // flattened by a loud read burst — each chart scales to its own
    // window peak.
    let samples = vec![sample(412.0, 100.0, 31.0), sample(96.0, 100.0, 7.0)];
    let rect = egui_rect(0.0, 0.0, 560.0, 200.0);
    let layout = io::io_layout(rect, &samples);
    let read = &layout.read.chart;
    let write = &layout.write.chart;
    assert!(read.has_trace() && write.has_trace());
    // Read: the 412 peak rides the chart top; the quiet 96 tail sits at
    // 96/412 ≈ 23% of the height (not crushed toward the baseline).
    let read_h = read.baseline - read.top;
    let tail_frac = (read.baseline - read.points[1].y) / read_h;
    assert!((tail_frac - 96.0 / 412.0).abs() < 0.01);
    // Write: both samples ARE the write peak → a flat trace at the top.
    assert!((write.points[0].y - write.top).abs() < 0.01);
    assert!((write.points[1].y - write.top).abs() < 0.01);
    // The NOW dot rides the newest sample at the right edge.
    let now = read.now_dot.expect("now dot");
    assert!((now.x - rect.max.x).abs() < 0.01);
    assert!((now.y - read.points[1].y).abs() < 0.01);
}

#[test]
fn chart_spreads_the_ring_and_keeps_gridlines() {
    let samples = vec![sample(1.0, 0.0, 0.0); 4];
    let rect = egui_rect(10.0, 20.0, 310.0, 200.0);
    let layout = io::io_layout(rect, &samples);
    let chart = &layout.read.chart;
    // Oldest left → newest right, evenly spread across the plot.
    assert!((chart.points[0].x - rect.min.x).abs() < 0.01);
    assert!((chart.points[3].x - rect.max.x).abs() < 0.01);
    assert!(chart.points[1].x > chart.points[0].x);
    // The r2's ⅓/⅔ vertical time gridlines.
    assert_eq!(chart.grid_xs.len(), 2);
    assert!((chart.grid_xs[0] - (rect.min.x + rect.width() / 3.0)).abs() < 0.01);
    assert!((chart.grid_xs[1] - (rect.min.x + 2.0 * rect.width() / 3.0)).abs() < 0.01);
}

#[test]
fn empty_window_charts_carry_no_trace() {
    let layout = io::io_layout(egui_rect(0.0, 0.0, 560.0, 200.0), &[]);
    assert!(!layout.read.chart.has_trace());
    assert!(!layout.write.chart.has_trace());
    assert!(layout.read.chart.now_dot.is_none());
    // Gridlines + baseline still frame the empty plot (never a blank
    // hole): the layout keeps its chrome.
    assert_eq!(layout.read.chart.grid_xs.len(), 2);
    assert!(layout.read.chart.baseline > layout.read.chart.top);
}

#[test]
fn all_zero_window_lies_flat_on_the_baseline() {
    let samples = vec![sample(0.0, 0.0, 0.0); 5];
    let layout = io::io_layout(egui_rect(0.0, 0.0, 560.0, 200.0), &samples);
    let chart = &layout.read.chart;
    assert!(chart.has_trace());
    // Every point sits exactly on the baseline — an honest flat trace.
    for p in &chart.points {
        assert!((p.y - chart.baseline).abs() < 0.01);
    }
    // PA5 DD-4 flags the window; PA5 DD-3 pins the caption row in-band.
    assert!(layout.read.flat);
    assert!(layout.read.cap_cy >= chart.top && layout.read.cap_cy <= chart.baseline);
    assert!(layout.write.cap_cy >= layout.write.chart.top);
}

#[test]
fn degenerate_rects_never_overflow_or_panic() {
    // Zero-height band: no charts, no panic.
    let layout = io::io_layout(egui_rect(0.0, 0.0, 560.0, 0.0), &[sample(1.0, 1.0, 1.0)]);
    assert!((layout.read.chart.baseline - layout.read.chart.top).abs() < 0.01);
    // Short band: charts compress below the base height, never overflow.
    let layout = io::io_layout(egui_rect(0.0, 0.0, 560.0, 120.0), &[sample(1.0, 1.0, 1.0)]);
    assert!(layout.read.chart.baseline > layout.read.chart.top);
    let write_bottom = layout.write.chart.baseline;
    assert!(
        write_bottom <= 120.0 + 0.01,
        "band overflows: {write_bottom}"
    );
}

#[test]
fn band_height_is_the_two_chart_natural() {
    // The body split stacks the band under the partition map on this.
    assert!(io::min_band_h() > 0.0);
}

#[test]
fn min_height_band_keeps_every_caption_inside() {
    // QW3: at the band minimum the charts compress to zero, yet both
    // caption rows, the header and the rule all stay inside the rect —
    // the pinned footer below never collides with the band chrome.
    // QW8b/N5: the last row's ink keeps a real moat above the band bottom
    // (the footer rule in the compressed branch), not a flush 0px.
    for h in [io::MIN_BAND_H, 80.0, 120.0, io::min_band_h(), 240.0] {
        let rect = egui_rect(0.0, 0.0, 560.0, h);
        let layout = io::io_layout(rect, &[sample(1.0, 1.0, 1.0)]);
        assert!(layout.header_cy - 6.0 >= -0.01, "h={h}");
        assert!(layout.rule_y <= h + 0.01, "h={h}");
        assert!(layout.read.cap_cy + 6.0 <= h - 5.0, "h={h}");
        assert!(layout.write.cap_cy + 6.0 <= h - 5.0, "h={h}");
        assert!(layout.write.chart.baseline <= h + 0.01, "h={h}");
    }
    // The minimum is the chrome exactly: two 40px charts at the natural
    // band, and a legible caption-only band at the minimum.
    assert!(io::MIN_BAND_H < io::min_band_h());
}

/// QW8b/N5: at the band minimum the WRITE caption's ink no longer hugs the
/// band bottom (the pinned footer rule) — the `BOTTOM_PAD` moat keeps a
/// visible breathing gap under the last row.
#[test]
fn write_row_keeps_an_ink_moat_at_the_band_minimum() {
    let rect = egui_rect(0.0, 0.0, 560.0, io::MIN_BAND_H);
    let layout = io::io_layout(rect, &[]);
    let ink_bottom = layout.write.cap_cy + 6.0;
    assert!(
        ink_bottom <= io::MIN_BAND_H - 5.0,
        "WRITE ink flush with the footer rule: {ink_bottom}"
    );
    // The READ/WRITE caption stack still reads top-down without overlap.
    assert!(layout.write.cap_cy - layout.read.cap_cy >= 16.0);
}

/// Minimal screen rect for the resolver tests.
fn egui_rect(x0: f32, y0: f32, x1: f32, y1: f32) -> egui::Rect {
    egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1))
}
