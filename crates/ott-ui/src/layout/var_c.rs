//! W2: the var_c "GPU-Included Complete HUD" production layout — the accepted
//! `layout_preview.rs` `variation_c` composition (loop `real_shape_renders`,
//! `COMPARISON.md` winner) ported into the 50px dot lattice for
//! loop `port-var-c-and-netbar` (TASKS.md W2).
//!
//! One recipe, three regimes — every rect snaps to the lattice with 1-cell
//! gutters and stays non-overlapping and in-bounds for any input size:
//!
//! * **Portrait** (`height > width`): CPU + Ping/Web top band, Memory, the
//!   bounded Network, the optional 2c GPU strip, the ledger, and the tall
//!   full-width Disk band — the accepted 900×1400 table, made parametric.
//! * **Ultra-wide** (`width > height * 3`): the M2 clean 2-tier stacking —
//!   left CPU dial (`min(ny, cap)`), center-left MEMORY (+ Swap) over the
//!   slim 3c GPU strip stacked directly beneath it, and a right block with
//!   NETWORK + PING/WEB on the upper row over the horizontal 3c PROCESS
//!   ledger strip across the block's bottom (no Disk band). GN6: the regime
//!   is fully packed — the embedded Global Network lens honestly drops here
//!   (see [`global_net`]'s module docs).
//! * **Standard / desktop** (everything else): left CPU + Ping/Web column,
//!   center Memory over the bounded (≤8c) Network dotflow, right column with
//!   the optional 2c GPU strip above the full-height PROCESS ledger —
//!   **capped at 10c / 500px** so names and numbers never drift apart across
//!   giant gaps — and the scaled bottom Disk band (Voronoi chart gate 140px,
//!   cap 360px, so chart + list coexist side-by-side).
//!
//! **GPU auto-collapse (T34):** with `LayoutOptions::gpu_enabled == false`
//! the `Panel::Gpu` rect is omitted and a neighbour seamlessly reclaims its
//! cells — the ledger grows upward over the strip's rows in standard and
//! portrait, the Memory band reclaims the GPU strip's rows on ultra-wide — so
//! GPU-off renders are the complete B recipe without a fork.
//!
//! Documented deviations from the per-viewport preview tables (the task's
//! frozen description, not the ad-hoc preview cells, is the spec): the
//! standard disk band takes the vertical slack the instrument band does not
//! want, clamped to its Voronoi-safe 3c/150px floor — 8c/400px cap — which
//! (B2) funds the Network's v1-minimum 6c/300px on both anchor sizes instead
//! of the preview's 4c/200px; the ledger cap binds first at 16:10 (8c/400px)
//! with the center column floor at 11c.

use super::v1::{Lattice, GUTTER_CELLS, MIN_PROCESSES_CELLS};
use super::{LayoutOptions, Panel};

/// BA5: the battery-band slot helpers (standard bottom-band split, portrait
/// band, ultrawide center-column reserve). GN6: the standard bottom band
/// also composes the embedded Global Network lens lane.
mod battery;
/// GN6: the embedded Global Network lens slots (portrait band above the
/// battery/disk stack + the standard lane fit predicate; the ultra-wide
/// regime honestly drops the lens — see the module docs).
mod global_net;

#[cfg(test)]
mod battery_tests;
#[cfg(test)]
mod global_net_tests;
#[cfg(test)]
mod net_dotflow_tests;
#[cfg(test)]
mod tests;

/// Left column width / CPU dial side in lattice cells (v1 `min(6, …)` rule).
const LEFT_CELLS: usize = 6;
/// PROCESS ledger width cap in cells (~500px): names and numbers never drift
/// apart across giant gaps on wide desktop canvases.
const LEDGER_MAX_CELLS: usize = 10;
/// Center-column floor in cells whenever the ledger column is present — the
/// Network dotflow keeps its ≥11c (550px) Alt 2 legend headroom.
const CENTER_MIN_CELLS: usize = 11;
/// Probe column: tallest share of the band below the dial (spare lattice
/// stays breathing room).
const PING_MAX_ROWS: usize = 8;
/// B2: the readable minimum height of the Ping/Web probe pair in px — below
/// it the stroked hexagons + titles + subtitles smush, so the layout omits
/// the panel instead (< 180px ≡ < 4 lattice rows).
const PING_MIN_HEIGHT_PX: f32 = 180.0;
/// Bounded Network dotflow: ≤8c tall (the Alt 2 bar + lanes stay dense) and
/// ≥3c before the widget degrades to a legend-only strip.
const NET_MAX_ROWS: usize = 8;
const NET_MIN_ROWS: usize = 3;
/// T3: the comfortable dotflow floor in rows. The 15 lane rows ride a
/// `(band − 10)` guide span at a `span/16` pitch, so the 4px dots need a
/// ≥5px pitch to stay clear of their neighbours: 2·(10 + 16·5) + 24 (content
/// inset) + 40 (legend) = 244px, i.e. 5 lattice rows — 250px funds 93px
/// lane bands at a ~5.2px pitch. The 1440×900 anchor seats 6c (118px bands);
/// the old 3c/150px strips only reached 43px bands (~2.1px — colliding dots).
const NET_COMFORT_ROWS: usize = 5;
/// Disk band floor (150px ≥ the 140px Voronoi chart gate) and cap (400px,
/// the chart's 360px cap plus margins). B2: the band takes the vertical
/// slack the instrument band does not want, clamped to this range.
const DISK_MIN_ROWS: usize = 3;
const DISK_MAX_ROWS: usize = 8;
/// B2: the instrument band target — the Network dotflow's v1-minimum 6c
/// height (the legacy band table's `NET_MIN_H_CELLS`): the dual dotflow
/// lanes need it to stay readable at the 1440×900 / 1080p anchors.
const BAND_TARGET_ROWS: usize = 6;
/// GPU strip height in cells (standard + portrait; ultra-wide runs the
/// 5c row-slot column at full row height instead).
const GPU_ROWS: usize = 2;
/// Portrait band heights: Memory and Network strips, the ledger with the GPU
/// strip present, and the Disk band target on the 27-row portrait canvas.
/// T3: the Network strip runs the comfortable [`NET_COMFORT_ROWS`] floor — on
/// the exactly-full 27-row tail the 2c battery band honestly starves out
/// (the disk keeps its floor); the dotflow wins the contested rows.
const PORTRAIT_MEM_ROWS: usize = 3;
const PORTRAIT_NET_ROWS: usize = NET_COMFORT_ROWS;
const PORTRAIT_PROC_ROWS: usize = 4;
const PORTRAIT_DISK_MIN_ROWS: usize = DISK_MIN_ROWS;
/// M2 ultra-wide 2-tier stacking lanes. The dial cap keeps the remaining
/// width clean for the Memory band and the right block; the elastic Memory
/// band takes the slack up to its cap (the Network lane widens past it);
/// the right block's fixed lanes are the 8c Network dotflow + 6c Ping/Web
/// probe column; the slim GPU strip under MEMORY and the horizontal PROCESS
/// ledger strip are 3c tall each.
const UW_CPU_MAX_CELLS: usize = 20;
const UW_MEM_MAX_CELLS: usize = 24;
const UW_NET_CELLS: usize = 8;
const UW_PING_CELLS: usize = 6;
const UW_GPU_ROWS: usize = 3;
const UW_PROC_ROWS: usize = 3;

/// The complete var_c layout for `size` with optional feature gates.
///
/// Returns ordered `(Panel, Rect)` spans in points relative to the viewport
/// top-left — non-overlapping, in-bounds, and empty for sub-lattice sizes.
/// Dispatch regimes mirror [`super::Layout::compute_with_options`]: portrait
/// (`h > w`), ultra-wide (`w > h * 3`), standard otherwise.
///
/// P0.2: with `options.top_bar_enabled`, [`super::top_bar_reservation`] px are
/// reserved at the top for the toggleable app bar — the lattice reflows into
/// the remaining height and every rect translates down below the band, so the
/// chrome never overlaps the bar. Off ⇒ exactly 0px reservation ⇒ the exact
/// bar-free layout. The regime class stays the full viewport's shape (the
/// physical display class does not change with chrome).
pub fn var_c_panels(size: egui::Vec2, options: LayoutOptions) -> Vec<(Panel, egui::Rect)> {
    let w = size.x.max(0.0);
    let h = size.y.max(0.0);
    let top = super::top_bar_reservation(options.top_bar_enabled);
    let content_h = h - top;
    let grid = (super::total_cells(w), super::total_cells(content_h));
    if grid.0 == 0 || grid.1 == 0 {
        return Vec::new();
    }
    let lat = Lattice {
        width: w,
        height: content_h,
        margin_x: super::lattice_margin(w),
        margin_y: super::lattice_margin(content_h),
    };
    let mut rects = if h > w {
        portrait_panels(&lat, grid, &options)
    } else if w > h * 3.0 {
        ultrawide_panels(&lat, grid, options.gpu_enabled, options.battery_enabled)
    } else {
        standard_panels(&lat, grid, &options)
    };
    if top > 0.0 {
        for (_, rect) in &mut rects {
            *rect = rect.translate(egui::vec2(0.0, top));
        }
    }
    rects
}

/// B2: push the Ping/Web panel only when the rect fits the lattice and its
/// height clears [`PING_MIN_HEIGHT_PX`] — a starved probe band is omitted
/// instead of rendering smushed hexagon badges. Returns whether the panel
/// landed (the ultra-wide row uses that to decide whether the column is
/// consumed; when not, the elastic Memory band absorbs its cells).
fn push_ping(rects: &mut Vec<(Panel, egui::Rect)>, lat: &Lattice, ping: egui::Rect) -> bool {
    let readable = lat.fits(ping) && ping.height() >= PING_MIN_HEIGHT_PX;
    if readable {
        rects.push((Panel::PingWeb, ping));
    }
    readable
}

/// Portrait band stack: CPU + Ping/Web, Memory, Network, optional GPU strip,
/// ledger, tall Disk band. Bands that cannot fit the grid drop gracefully;
/// with the GPU off the ledger reclaims the strip's rows (plus its gutter)
/// and the Disk band stays anchored to the same bottom rows.
fn portrait_panels(
    lat: &Lattice,
    grid: (usize, usize),
    options: &LayoutOptions,
) -> Vec<(Panel, egui::Rect)> {
    let (nx, ny) = grid;
    let gpu = options.gpu_enabled;
    let cpu = LEFT_CELLS.min(nx).min(ny);
    let mut rects = Vec::new();
    if cpu < 1 {
        return rects;
    }
    let cpu_rect = lat.rect((0, 0), (cpu, cpu));
    if !lat.fits(cpu_rect) {
        return rects;
    }
    rects.push((Panel::Cpu, cpu_rect));
    if nx > cpu + GUTTER_CELLS {
        let ping = lat.rect((cpu + GUTTER_CELLS, 0), (nx - cpu - GUTTER_CELLS, cpu));
        push_ping(&mut rects, lat, ping);
    }

    // Memory + Network strips below the top band.
    let mut y = cpu + GUTTER_CELLS;
    if y + PORTRAIT_MEM_ROWS <= ny {
        let mem = lat.rect((0, y), (nx, PORTRAIT_MEM_ROWS));
        if lat.fits(mem) {
            rects.push((Panel::Memory, mem));
            y += PORTRAIT_MEM_ROWS;
        }
    }
    if y + PORTRAIT_NET_ROWS <= ny {
        let net = lat.rect((0, y), (nx, PORTRAIT_NET_ROWS));
        if lat.fits(net) {
            rects.push((Panel::Network, net));
            y += PORTRAIT_NET_ROWS;
        }
    }

    // Optional GPU strip; without it the ledger reclaims strip + gutter.
    let mut proc_rows = PORTRAIT_PROC_ROWS;
    if gpu && y + GPU_ROWS <= ny {
        let gpu_rect = lat.rect((0, y), (nx, GPU_ROWS));
        if lat.fits(gpu_rect) {
            rects.push((Panel::Gpu, gpu_rect));
            y += GPU_ROWS;
        }
    } else {
        proc_rows += GPU_ROWS;
    }
    y += GUTTER_CELLS;
    let proc_bottom = (y + proc_rows).min(ny);
    if y < ny && proc_bottom - y >= MIN_PROCESSES_CELLS {
        let proc = lat.rect((0, y), (nx, proc_bottom - y));
        if lat.fits(proc) {
            rects.push((Panel::Processes, proc));
            y = proc_bottom;
        }
    }

    // GN6/BA5: the lens band (GN6) stacks above the battery band (BA5),
    // which stacks above the disk band; the lens only lands when the tail
    // seats it *and* the battery's existing fit (the BA5 band is never
    // displaced). Off (or starved) the stack keeps the whole tail untouched.
    let disk_y = y + GUTTER_CELLS;
    let (gn, stack_y) = global_net::portrait_band(lat, nx, disk_y, ny, options);
    if let Some(gn) = gn {
        rects.push((Panel::GlobalNet, gn));
    }
    let (bat, disk_top) =
        battery::portrait_battery_band(lat, nx, stack_y, ny, options.battery_enabled);
    if let Some(bat) = bat {
        rects.push((Panel::Battery, bat));
    }
    if ny >= disk_top + PORTRAIT_DISK_MIN_ROWS {
        let disk = lat.rect((0, disk_top), (nx, ny - disk_top));
        if lat.fits(disk) {
            rects.push((Panel::Disk, disk));
        }
    }
    rects
}

/// M2: the ultra-wide clean 2-tier stacking. **Left:** the CPU dial capped so
/// the remaining width fits everything cleanly. **Center-left:** MEMORY (+
/// Swap) on top with the slim GPU strip stacked directly beneath it (Memory
/// reclaims the full column height when the GPU is absent). **Right:**
/// NETWORK + PING/WEB on the upper row over a horizontal PROCESS ledger
/// strip across the block's bottom. No Disk band — the row reclaims the whole
/// canvas height.
fn ultrawide_panels(
    lat: &Lattice,
    grid: (usize, usize),
    gpu: bool,
    battery: bool,
) -> Vec<(Panel, egui::Rect)> {
    let (nx, ny) = grid;
    let mut rects = Vec::new();
    if nx < 1 || ny < 1 {
        return rects;
    }
    // Left: the dial, capped (`min(ny, cap)`) so the remaining width fits the
    // Memory band and the right block cleanly.
    let cpu = ny.min(nx).min(UW_CPU_MAX_CELLS);
    let cpu_rect = lat.rect((0, 0), (cpu, cpu));
    if cpu < 1 || !lat.fits(cpu_rect) {
        return rects;
    }
    rects.push((Panel::Cpu, cpu_rect));

    // Column budget: the fixed right-block lanes anchor first; the elastic
    // Memory band takes the slack up to its cap and the Network lane widens
    // past the cap.
    let x1 = cpu + GUTTER_CELLS;
    let right_fixed = UW_NET_CELLS + GUTTER_CELLS + UW_PING_CELLS;
    let (mem_w, net_w, right_x) = if nx > x1 + GUTTER_CELLS + right_fixed {
        let slack = nx - x1 - GUTTER_CELLS - right_fixed;
        let mem = slack.min(UW_MEM_MAX_CELLS);
        let net = UW_NET_CELLS + slack - mem;
        (mem, net, x1 + mem + GUTTER_CELLS)
    } else {
        (nx.saturating_sub(x1), 0, 0)
    };

    // Center-left: MEMORY (+ Swap) on top, the slim GPU strip directly
    // beneath it; with the GPU off Memory reclaims the full column height.
    // BA5: the battery band reserves the column's bottom rows (the GPU strip
    // rides above it); off (or starved) the column keeps its full stack.
    let (bat, bat_reserve) = battery::ultrawide_battery_band(lat, x1, mem_w, ny, battery);
    let mem_rows = if gpu {
        ny.saturating_sub(UW_GPU_ROWS + GUTTER_CELLS + bat_reserve)
    } else {
        ny.saturating_sub(bat_reserve)
    };
    if mem_w >= 1 && mem_rows >= 1 {
        let mem = lat.rect((x1, 0), (mem_w, mem_rows));
        if lat.fits(mem) {
            rects.push((Panel::Memory, mem));
        }
        if gpu && mem_rows + GUTTER_CELLS + UW_GPU_ROWS + bat_reserve <= ny {
            let gpu_rect = lat.rect((x1, ny - UW_GPU_ROWS - bat_reserve), (mem_w, UW_GPU_ROWS));
            if lat.fits(gpu_rect) {
                rects.push((Panel::Gpu, gpu_rect));
            }
        }
    }
    if let Some(bat) = bat {
        rects.push((Panel::Battery, bat));
    }

    // Right block: NETWORK + PING/WEB on the upper row over the horizontal
    // PROCESS ledger strip. The probe column's readable-height gate (B2)
    // decides whether it keeps its lane or the Network lane stretches over
    // it; the ledger strip always anchors the block's bottom rows.
    if right_x > 0 && nx > right_x {
        let right_w = nx - right_x;
        let top_h = ny.saturating_sub(UW_PROC_ROWS + GUTTER_CELLS);
        if top_h >= 1 {
            let ping = lat.rect((right_x + net_w + GUTTER_CELLS, 0), (UW_PING_CELLS, top_h));
            let ping_ok = lat.fits(ping) && ping.height() >= PING_MIN_HEIGHT_PX;
            let net = lat.rect((right_x, 0), (if ping_ok { net_w } else { right_w }, top_h));
            if lat.fits(net) {
                rects.push((Panel::Network, net));
            }
            if ping_ok {
                rects.push((Panel::PingWeb, ping));
            }
        }
        let proc = lat.rect((right_x, ny - UW_PROC_ROWS), (right_w, UW_PROC_ROWS));
        if ny >= UW_PROC_ROWS && lat.fits(proc) {
            rects.push((Panel::Processes, proc));
        }
    }
    rects
}

/// Standard / desktop composition: left CPU + probe column, center Memory
/// over the bounded Network dotflow, right column with the optional 2c GPU
/// strip above the width-capped full-height PROCESS ledger, and the scaled
/// bottom Disk band.
fn standard_panels(
    lat: &Lattice,
    grid: (usize, usize),
    options: &LayoutOptions,
) -> Vec<(Panel, egui::Rect)> {
    let (nx, ny) = grid;
    let gpu = options.gpu_enabled;
    // B2: the disk band takes exactly the slack left of the fixed vertical
    // overhead — the dial row, the two gutters, and the [`BAND_TARGET_ROWS`]
    // instrument band — clamped to the Voronoi-safe 3c..8c range. At the
    // anchors that funds the Network's v1-minimum 6c/300px (the old growth
    // rule left the band at 4c, smushing the dual dotflow lanes to ~3px
    // pitch); the 3c floor keeps the chart over its 140px gate.
    //
    // T3: the disk band is slack — when its 3c floor would starve the band
    // below the comfortable [`NET_COMFORT_ROWS`] dotflow floor *and* yielding
    // restores it, the disk yields its rows entirely (the v1 precedent: no
    // disk band on short windows) and the dotflow lands at 5c+; windows too
    // short for either honestly keep the chart floor.
    let overhead = LEFT_CELLS + 2 * GUTTER_CELLS + BAND_TARGET_ROWS;
    let slack = ny.saturating_sub(overhead);
    let floor_starves_band = ny < DISK_MIN_ROWS + LEFT_CELLS + 2 * GUTTER_CELLS + NET_COMFORT_ROWS;
    let yielding_restores_band = ny >= LEFT_CELLS + 2 * GUTTER_CELLS + NET_COMFORT_ROWS;
    let disk_rows = if slack >= DISK_MIN_ROWS {
        slack.min(DISK_MAX_ROWS)
    } else if floor_starves_band && yielding_restores_band {
        0
    } else {
        DISK_MIN_ROWS
    };
    let rows_top = ny.saturating_sub(disk_rows + GUTTER_CELLS);
    // The dial shrinks with the column band on short windows (v1 `min(6, …)`
    // rule) so it can never grow into the gutter row above the disk band.
    let cpu = LEFT_CELLS.min(nx).min(ny).min(rows_top);
    let mut rects = Vec::new();
    if cpu < 1 || rows_top < 1 {
        return rects;
    }
    let cpu_rect = lat.rect((0, 0), (cpu, cpu));
    if !lat.fits(cpu_rect) {
        return rects;
    }
    rects.push((Panel::Cpu, cpu_rect));

    // Column budget: the ledger cap binds first, then the center floor.
    let right_w =
        LEDGER_MAX_CELLS.min(nx.saturating_sub(LEFT_CELLS + 2 * GUTTER_CELLS + CENTER_MIN_CELLS));
    let center_x = LEFT_CELLS + GUTTER_CELLS;
    let center_w =
        nx.saturating_sub(center_x + right_w + if right_w > 0 { GUTTER_CELLS } else { 0 });
    let band_rows = rows_top.saturating_sub(cpu + GUTTER_CELLS);

    // Left column: the probe pair below the dial, capped height. B2: the
    // readable-height gate omits the panel when the band is starved.
    let ping_rows = band_rows.min(PING_MAX_ROWS);
    let ping = lat.rect((0, cpu + GUTTER_CELLS), (cpu, ping_rows));
    push_ping(&mut rects, lat, ping);

    // Center column: MEMORY band over the bounded NETWORK dotflow.
    if center_w >= 1 {
        let mem = lat.rect((center_x, 0), (center_w, cpu));
        if lat.fits(mem) {
            rects.push((Panel::Memory, mem));
        }
        let net_rows = band_rows.min(NET_MAX_ROWS);
        if net_rows >= NET_MIN_ROWS {
            let net = lat.rect((center_x, cpu + GUTTER_CELLS), (center_w, net_rows));
            if lat.fits(net) {
                rects.push((Panel::Network, net));
            }
        }
    }

    // Right column: optional GPU strip over the full-height ledger. The
    // ledger reclaims the strip's rows when the GPU is off; both drop when
    // the column band is too short for the v1 ledger minimum.
    if right_w >= 1 && rows_top >= MIN_PROCESSES_CELLS {
        let ledger_x = nx - right_w;
        let mut proc_y = 0;
        if gpu && rows_top >= GPU_ROWS + MIN_PROCESSES_CELLS {
            let gpu_rect = lat.rect((ledger_x, 0), (right_w, GPU_ROWS));
            if lat.fits(gpu_rect) {
                rects.push((Panel::Gpu, gpu_rect));
                proc_y = GPU_ROWS;
            }
        }
        let proc = lat.rect((ledger_x, proc_y), (right_w, rows_top - proc_y));
        if lat.fits(proc) {
            rects.push((Panel::Processes, proc));
        }
    }

    // Bottom band: the Disk cartridge bank, one gutter row above. By
    // construction `disk_y + disk_rows == ny`, so the band is exactly the
    // scaled row count whenever any rows remain. BA5: with the battery on the
    // band splits — the battery lane rides the right edge beside the disk.
    // GN6: with the lens gate on, the lens lane seats left of the battery
    // (or takes the right edge on battery-free desktops) when the band clears
    // the floors; a cramped band drops the lens first.
    let disk_y = rows_top + GUTTER_CELLS;
    if ny > disk_y {
        rects.extend(battery::standard_bottom_band(
            lat,
            nx,
            disk_y,
            ny - disk_y,
            options,
        ));
    }
    rects
}
