//! W2: var_c layout tests — exact cell tables for the four review viewports,
//! GPU auto-collapse reclaim, the PROCESS width cap, and the non-overlap /
//! in-bounds invariants (TASKS.md W2 test scope).

use super::var_c_panels;
use crate::layout::{lattice_margin, point_to_pixel, LayoutOptions, Panel};

/// Cell span `[cx0,cx1) x [cy0,cy1)` as passed to [`cells`].
type Span = (usize, usize, usize, usize);

fn panels(w: f32, h: f32, gpu: bool) -> Vec<(Panel, egui::Rect)> {
    let options = LayoutOptions {
        gpu_enabled: gpu,
        ..Default::default()
    };
    var_c_panels(egui::vec2(w, h), options)
}

fn rect_of(rects: &[(Panel, egui::Rect)], panel: Panel) -> egui::Rect {
    rects
        .iter()
        .find(|(p, _)| *p == panel)
        .unwrap_or_else(|| panic!("{panel:?} missing from var_c layout"))
        .1
}

fn has(rects: &[(Panel, egui::Rect)], panel: Panel) -> bool {
    rects.iter().any(|(p, _)| *p == panel)
}

/// Exact lattice rect for the cell span at a viewport (the same mapping the
/// production lattice uses: `25 + margin + 50 * point`).
fn cells(w: f32, h: f32, span: Span) -> egui::Rect {
    let (cx0, cy0, cx1, cy1) = span;
    let mx = lattice_margin(w);
    let my = lattice_margin(h);
    egui::Rect::from_min_max(
        egui::pos2(
            point_to_pixel(cx0 as f32, mx),
            point_to_pixel(cy0 as f32, my),
        ),
        egui::pos2(
            point_to_pixel(cx1 as f32, mx),
            point_to_pixel(cy1 as f32, my),
        ),
    )
}

/// The accepted 900×1400 portrait table (17×27): CPU + probes top band, the
/// Memory/Network strips (T3: the Network runs the comfortable 5c dotflow
/// floor), the 2c GPU strip, the 4c ledger, and the 4c disk remainder.
#[test]
fn var_c_portrait_900x1400_exact_layout() {
    let rects = panels(900.0, 1400.0, true);
    assert_eq!(rects.len(), 7);
    assert_eq!(
        rect_of(&rects, Panel::Cpu),
        cells(900.0, 1400.0, (0, 0, 6, 6))
    );
    assert_eq!(
        rect_of(&rects, Panel::PingWeb),
        cells(900.0, 1400.0, (7, 0, 17, 6))
    );
    assert_eq!(
        rect_of(&rects, Panel::Memory),
        cells(900.0, 1400.0, (0, 7, 17, 10))
    );
    assert_eq!(
        rect_of(&rects, Panel::Network),
        cells(900.0, 1400.0, (0, 10, 17, 15))
    );
    assert_eq!(
        rect_of(&rects, Panel::Gpu),
        cells(900.0, 1400.0, (0, 15, 17, 17))
    );
    assert_eq!(
        rect_of(&rects, Panel::Processes),
        cells(900.0, 1400.0, (0, 18, 17, 22))
    );
    assert_eq!(
        rect_of(&rects, Panel::Disk),
        cells(900.0, 1400.0, (0, 23, 17, 27))
    );
}

/// 1440×900 (27×17, 20px X-centering margin): 6c dial + 6c probes left, an
/// 11c center column, the 8c/400px ledger under a 2c GPU strip, and the 3c
/// disk band (150px — the B2 slack floor, still over the 140px Voronoi chart
/// gate). B2: the instrument band funds the Network's v1-minimum 6c/300px.
#[test]
fn var_c_standard_1440x900_exact_layout() {
    let rects = panels(1440.0, 900.0, true);
    assert_eq!(rects.len(), 7);
    assert_eq!(
        rect_of(&rects, Panel::Cpu),
        cells(1440.0, 900.0, (0, 0, 6, 6))
    );
    assert_eq!(
        rect_of(&rects, Panel::PingWeb),
        cells(1440.0, 900.0, (0, 7, 6, 13))
    );
    assert_eq!(
        rect_of(&rects, Panel::Memory),
        cells(1440.0, 900.0, (7, 0, 18, 6))
    );
    assert_eq!(
        rect_of(&rects, Panel::Network),
        cells(1440.0, 900.0, (7, 7, 18, 13))
    );
    assert_eq!(
        rect_of(&rects, Panel::Gpu),
        cells(1440.0, 900.0, (19, 0, 27, 2))
    );
    assert_eq!(
        rect_of(&rects, Panel::Processes),
        cells(1440.0, 900.0, (19, 2, 27, 13))
    );
    assert_eq!(
        rect_of(&rects, Panel::Disk),
        cells(1440.0, 900.0, (0, 14, 27, 17))
    );
}

/// 1920×1080 (37×20): the ledger cap binds at 10c/500px; the 6c/300px disk
/// band (B2 slack) still carries the Voronoi chart well over its 140px gate.
#[test]
fn var_c_standard_1920x1080_exact_layout() {
    let rects = panels(1920.0, 1080.0, true);
    assert_eq!(rects.len(), 7);
    assert_eq!(
        rect_of(&rects, Panel::Cpu),
        cells(1920.0, 1080.0, (0, 0, 6, 6))
    );
    assert_eq!(
        rect_of(&rects, Panel::PingWeb),
        cells(1920.0, 1080.0, (0, 7, 6, 13))
    );
    assert_eq!(
        rect_of(&rects, Panel::Memory),
        cells(1920.0, 1080.0, (7, 0, 26, 6))
    );
    assert_eq!(
        rect_of(&rects, Panel::Network),
        cells(1920.0, 1080.0, (7, 7, 26, 13))
    );
    assert_eq!(
        rect_of(&rects, Panel::Gpu),
        cells(1920.0, 1080.0, (27, 0, 37, 2))
    );
    assert_eq!(
        rect_of(&rects, Panel::Processes),
        cells(1920.0, 1080.0, (27, 2, 37, 13))
    );
    assert_eq!(
        rect_of(&rects, Panel::Disk),
        cells(1920.0, 1080.0, (0, 14, 37, 20))
    );
}

/// 2400×600 (47×11, 4:1, M2 2-tier stacking): the full-height 11c CPU dial,
/// the elastic 19c Memory band (7c tall) over the 3c GPU strip, and the right
/// block — 8c Network + 6c probes on the upper row over the 15c×3c horizontal
/// PROCESS ledger strip — with **no Disk band**.
#[test]
fn var_c_ultrawide_2400x600_exact_layout() {
    let rects = panels(2400.0, 600.0, true);
    assert_eq!(rects.len(), 6);
    assert!(!has(&rects, Panel::Disk), "M2: ultra-wide has no disk band");
    assert_eq!(
        rect_of(&rects, Panel::Cpu),
        cells(2400.0, 600.0, (0, 0, 11, 11)),
        "the dial runs at the full row height (capped v1 ultra-wide rule)"
    );
    assert_eq!(
        rect_of(&rects, Panel::Memory),
        cells(2400.0, 600.0, (12, 0, 31, 7))
    );
    assert_eq!(
        rect_of(&rects, Panel::Gpu),
        cells(2400.0, 600.0, (12, 8, 31, 11)),
        "the slim GPU strip sits directly beneath MEMORY"
    );
    assert_eq!(
        rect_of(&rects, Panel::Network),
        cells(2400.0, 600.0, (32, 0, 40, 7))
    );
    assert_eq!(
        rect_of(&rects, Panel::PingWeb),
        cells(2400.0, 600.0, (41, 0, 47, 7))
    );
    assert_eq!(
        rect_of(&rects, Panel::Processes),
        cells(2400.0, 600.0, (32, 8, 47, 11)),
        "the ledger strip anchors the right block's bottom"
    );
}

/// GPU auto-collapse (T34), portrait: the `Panel::Gpu` rect disappears and
/// the ledger reclaims the strip's rows (+ its gutter); the disk band stays
/// anchored to the same bottom rows.
#[test]
fn var_c_gpu_off_portrait_ledger_reclaims_strip() {
    let on = panels(900.0, 1400.0, true);
    let off = panels(900.0, 1400.0, false);
    assert!(!has(&off, Panel::Gpu));
    assert_eq!(rect_of(&off, Panel::Disk), rect_of(&on, Panel::Disk));
    assert_eq!(
        rect_of(&off, Panel::Processes),
        cells(900.0, 1400.0, (0, 16, 17, 22)),
        "portrait ledger should reclaim the GPU strip rows"
    );
    assert_eq!(
        rect_of(&off, Panel::Processes).height() - rect_of(&on, Panel::Processes).height(),
        2.0 * 50.0,
        "the ledger reclaims exactly the GPU strip's rows"
    );
}

/// GPU auto-collapse (T34), standard: the ledger grows up over the strip's
/// rows; every other panel is byte-identical between GPU states.
#[test]
fn var_c_gpu_off_standard_ledger_grows_up() {
    for (w, h, proc_off) in [
        (1440.0f32, 900.0f32, (19usize, 0, 27, 13)),
        (1920.0f32, 1080.0f32, (27, 0, 37, 13)),
    ] {
        let on = panels(w, h, true);
        let off = panels(w, h, false);
        assert!(!has(&off, Panel::Gpu));
        assert_eq!(rect_of(&off, Panel::Processes), cells(w, h, proc_off));
        assert_eq!(rect_of(&off, Panel::Cpu), rect_of(&on, Panel::Cpu));
        assert_eq!(rect_of(&off, Panel::Cpu), cells(w, h, (0, 0, 6, 6)));
        assert_eq!(rect_of(&off, Panel::Disk), rect_of(&on, Panel::Disk));
        assert_eq!(rect_of(&off, Panel::Memory), rect_of(&on, Panel::Memory));
        assert_eq!(rect_of(&off, Panel::Network), rect_of(&on, Panel::Network));
    }
}

/// GPU auto-collapse (T34), ultra-wide M2: the Memory band reclaims the GPU
/// strip's rows (+ its gutter) at the full column height; the width and every
/// right-block column stay anchored. B1/M2: neither state places a Disk band.
#[test]
fn var_c_gpu_off_ultrawide_memory_reclaims_strip_rows() {
    let on = panels(2400.0, 600.0, true);
    let off = panels(2400.0, 600.0, false);
    assert!(!has(&off, Panel::Gpu));
    assert!(!has(&off, Panel::Disk) && !has(&on, Panel::Disk));
    assert_eq!(
        rect_of(&off, Panel::Memory),
        cells(2400.0, 600.0, (12, 0, 31, 11)),
        "GPU-off Memory reclaims the strip rows at the full column height"
    );
    assert_eq!(
        rect_of(&off, Panel::Memory).height() - rect_of(&on, Panel::Memory).height(),
        4.0 * 50.0,
        "the reclaim is exactly the 3c strip + 1c gutter"
    );
    assert_eq!(
        rect_of(&off, Panel::Memory).width(),
        rect_of(&on, Panel::Memory).width()
    );
    assert_eq!(rect_of(&off, Panel::Network), rect_of(&on, Panel::Network));
    assert_eq!(rect_of(&off, Panel::PingWeb), rect_of(&on, Panel::PingWeb));
    assert_eq!(
        rect_of(&off, Panel::Processes),
        rect_of(&on, Panel::Processes)
    );
}

/// B1/M2 regression pin: the ultra-wide (`>3:1`) regime never places a Disk
/// panel at any ratio past 3:1 or in either GPU state, and the horizontal
/// PROCESS ledger strip always anchors the right block's bottom lattice edge.
#[test]
fn var_c_ultrawide_never_places_disk() {
    for (w, h) in [
        (2400.0f32, 600.0f32), // 4:1 — the review anchor
        (3200.0, 800.0),       // 4:1 taller
        (5120.0, 1440.0),      // 3.56:1 super ultrawide
        (2000.0, 600.0),       // 3.33:1 — just past the regime gate
    ] {
        let ny = crate::layout::total_cells(h);
        let row_bottom = point_to_pixel(ny as f32, lattice_margin(h));
        for gpu in [false, true] {
            let rects = panels(w, h, gpu);
            assert!(
                !has(&rects, Panel::Disk),
                "{w}x{h} gpu={gpu}: ultra-wide must not place a Disk panel"
            );
            let proc = rect_of(&rects, Panel::Processes);
            assert!(
                (proc.max.y - row_bottom).abs() < 1e-3,
                "{w}x{h} gpu={gpu}: the ledger strip must anchor the bottom edge: {:?} vs {row_bottom}",
                proc
            );
        }
    }
}

/// M2: at the ultra-wide anchors (2400×600, 2560×733, 3840×1100) in both GPU
/// states, every required panel is present in the gated active layout and
/// clears its `panel_min_size` floor — no crushed Memory/Network slivers and
/// no dropped widgets at the HDMI-1 `3840×1100` / `2560×733pt` display.
#[test]
fn m2_ultrawide_anchors_all_panels_legible() {
    for (w, h) in [(2400.0f32, 600.0f32), (2560.0, 733.0), (3840.0, 1100.0)] {
        for gpu in [false, true] {
            let options = LayoutOptions {
                gpu_enabled: gpu,
                ..Default::default()
            };
            let rects = crate::layout::active_panels(egui::vec2(w, h), options);
            let mut required = vec![
                Panel::Cpu,
                Panel::Memory,
                Panel::Network,
                Panel::PingWeb,
                Panel::Processes,
            ];
            if gpu {
                required.push(Panel::Gpu);
            }
            for panel in required {
                let (_, rect) = rects
                    .iter()
                    .find(|(p, _)| *p == panel)
                    .unwrap_or_else(|| panic!("{panel:?} missing at {w}x{h} gpu={gpu}"));
                let min = crate::layout::panel_min_size(panel);
                assert!(
                    rect.width() >= min.x && rect.height() >= min.y,
                    "{panel:?} {rect:?} is below its {min:?} floor at {w}x{h} gpu={gpu}"
                );
            }
        }
    }
}

/// The PROCESS ledger never exceeds the 10c/500px cap on standard canvases
/// (names and numbers never drift apart), and the Network dotflow stays
/// bounded at ≤8c everywhere.
#[test]
fn var_c_process_cap_and_network_bound() {
    for (w, h) in [
        (1440.0f32, 900.0f32),
        (1920.0f32, 1080.0f32),
        (3840.0f32, 2160.0f32),
    ] {
        for gpu in [false, true] {
            let rects = panels(w, h, gpu);
            let proc_w = rect_of(&rects, Panel::Processes).width();
            assert!(
                proc_w <= 500.0 + f32::EPSILON,
                "{w}x{h} gpu={gpu}: ledger {proc_w}px exceeds the 500px cap"
            );
            let net_h = rect_of(&rects, Panel::Network).height();
            assert!(
                net_h <= 400.0 + f32::EPSILON,
                "{w}x{h} gpu={gpu}: network {net_h}px exceeds the 8c bound"
            );
        }
    }
    // The cap anchors: 400px at 16:10, 500px at 16:9 and 4K.
    assert_eq!(
        rect_of(&panels(1440.0, 900.0, false), Panel::Processes).width(),
        400.0
    );
    assert_eq!(
        rect_of(&panels(1920.0, 1080.0, false), Panel::Processes).width(),
        500.0
    );
    assert_eq!(
        rect_of(&panels(3840.0, 2160.0, false), Panel::Processes).width(),
        500.0
    );
}

/// B2/T3: the Ping/Web readable-height gate under the dotflow funding rule —
/// a window too short for even the 3c Network minimum omits the probe pair
/// (the disk keeps its chart floor). Once the band can reach the 5c comfort
/// floor the disk band yields its rows instead (the compact anchor), so the
/// probes return together with a comfortable dotflow. The anchors then run
/// the full 6c/300px band: the dotflow lanes read at ~6px pitch and the
/// hexagon pair breathes.
#[test]
fn var_c_pingweb_hides_when_starved_vertically() {
    // 1440×650 (27×12): the band reaches only 1c — probes and dotflow omit,
    // the disk keeps its 3c Voronoi floor.
    let starved = panels(1440.0, 650.0, false);
    assert!(
        !has(&starved, Panel::PingWeb),
        "a starved band must hide Ping/Web (< the 180px floor)"
    );
    assert!(!has(&starved, Panel::Network));
    assert!(has(&starved, Panel::Disk));

    // 1440×750 (27×14): the disk floor would starve the band to 3c, so it
    // yields — the dotflow lands at 6c and the probes return with it.
    let compact = panels(1440.0, 750.0, false);
    assert!(!has(&compact, Panel::Disk));
    assert_eq!(rect_of(&compact, Panel::Network).height(), 300.0);
    assert_eq!(rect_of(&compact, Panel::PingWeb).height(), 300.0);

    // The B2 anchors: both the probe pair and the dotflow band run 6c/300px.
    for (w, h) in [(1440.0f32, 900.0f32), (1920.0, 1080.0)] {
        let rects = panels(w, h, false);
        assert_eq!(
            rect_of(&rects, Panel::PingWeb).height(),
            300.0,
            "{w}x{h}: the probe band breathes at 6c"
        );
        assert_eq!(
            rect_of(&rects, Panel::Network).height(),
            300.0,
            "{w}x{h}: the dotflow lanes get the v1-minimum 6c"
        );
    }
}

/// Non-overlap + in-bounds invariants across the four review viewports and
/// both GPU states (touching edges are allowed — the portrait strips are
/// adjacent by design — but no rect may contain area of another).
#[test]
fn var_c_invariants_non_overlap_and_in_bounds() {
    for (w, h) in [
        (900.0f32, 1400.0f32),
        (1440.0f32, 900.0f32),
        (1920.0f32, 1080.0f32),
        (2400.0f32, 600.0f32),
    ] {
        for gpu in [false, true] {
            let rects = panels(w, h, gpu);
            let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w, h));
            assert!(rects.len() >= 5, "{w}x{h} gpu={gpu} lost a widget");
            for (panel, r) in &rects {
                assert!(r.is_positive(), "{panel:?} rect not positive");
                assert!(
                    screen.contains_rect(*r),
                    "{panel:?} rect {r:?} escapes {screen:?} ({w}x{h} gpu={gpu})"
                );
                assert!(
                    r.min.x >= 15.0 && r.min.y >= 15.0,
                    "{panel:?} too close to top-left"
                );
                assert!(
                    screen.max.x - r.max.x >= 15.0 && screen.max.y - r.max.y >= 15.0,
                    "{panel:?} too close to bottom-right"
                );
            }
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    let inter = rects[i].1.intersect(rects[j].1);
                    assert!(
                        !inter.is_positive(),
                        "{:?} {:?} and {:?} {:?} overlap at {w}x{h} gpu={gpu}",
                        rects[i].0,
                        rects[i].1,
                        rects[j].0,
                        rects[j].1
                    );
                }
            }
        }
    }
}

/// Sub-lattice and degenerate sizes yield no rects and never panic.
#[test]
fn var_c_degenerate_sizes_do_not_panic() {
    for size in [
        egui::vec2(0.0, 0.0),
        egui::vec2(1.0, 1.0),
        egui::vec2(49.0, 49.0),
        egui::vec2(100.0, 0.0),
        egui::vec2(-5.0, 300.0),
        egui::vec2(0.0, 100.0),
    ] {
        let rects = var_c_panels(size, LayoutOptions::default());
        let screen =
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size.max(egui::vec2(0.0, 0.0)));
        for (panel, r) in &rects {
            assert!(
                screen.contains_rect(*r),
                "{panel:?} rect {r:?} escapes {screen:?} for size {size:?}"
            );
        }
    }
    assert!(var_c_panels(egui::vec2(0.0, 0.0), LayoutOptions::default()).is_empty());
    // Short standard windows shrink the dial instead of colliding with the
    // disk band (1200×500: 23×9 grid, 5c dial over the 3c band).
    let short = panels(1200.0, 500.0, false);
    let cpu = rect_of(&short, Panel::Cpu);
    let disk = rect_of(&short, Panel::Disk);
    assert_eq!(cpu.width(), 250.0);
    assert!(!cpu.intersect(disk).is_positive());
}
