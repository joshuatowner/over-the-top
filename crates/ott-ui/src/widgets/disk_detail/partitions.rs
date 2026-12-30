//! DD2 Space Map — the interactive horizontal partition map that replaces
//! the old repeated vertical usage-bar ledger (`comp_a1_tab_merge.png`).
//!
//! This module is the **pure contract**: the tile model, the water-filling
//! min-floor allocator and the selection/label resolvers; the painter lives
//! in [`super::spacemap`].
//!
//! Water-filling: every tile (each partition + the optional `FREE` tail when
//! the disk carries more than [`FREE_MIN_BYTES`] unallocated) gets a
//! proportional width over the band with [`TILE_GAP`] px gutters, floored at
//! [`MIN_TILE_W`] px: tiles that fall under the floor are pinned to it and
//! the remaining width is redistributed proportionally over the unfloored
//! set, iteratively until stable. When the floor cannot fit at all the map
//! degrades to pure proportional — honest, never overflowing the rect.
//!
//! Red discipline: [`theme::ERROR`] fires only on tiles whose joined usage
//! crosses [`super::CRITICAL_USAGE_PCT`]; everything else stays strictly
//! monochrome. Every missing field degrades per-field to `—` (E09 §5 rule
//! 1) — never fabricated.

use eframe::egui::{Color32, Pos2, Rect};

use ott_core::{DiskPartition, PartitionUsage, PhysicalDisk};

use crate::theme;

use super::CRITICAL_USAGE_PCT;

/// Minimum tile width the allocator floors at (the A1 mock's
/// `MIN TILE 66 PX (≈ FLOORED)`).
pub const MIN_TILE_W: f32 = 66.0;
/// Gap between tiles (the mock's 4 px gutters).
pub const TILE_GAP: f32 = 4.0;
/// Tile height (the mock's ~78 px tile band).
pub const TILE_H: f32 = 78.0;
/// Tiles narrower than this paint the compact small-tile grammar; wider
/// tiles carry the full `pN · mount` / percent / size · fs / bar layout.
pub const SMALL_TILE_W: f32 = 110.0;
/// Unallocated space above this earns the `FREE` tail tile (1 MiB).
pub const FREE_MIN_BYTES: u64 = 1_048_576;
/// Header baseline inside the map band.
pub const HEADER_CY: f32 = 14.0;
/// Tile top below the band top.
pub const TILE_TOP: f32 = 30.0;
/// Breathing room below the tiles: the band bottom is where the Selected
/// Partition Inspector's top rule lands (DD3) — the selected tile's fill
/// extends flush down to it (the A1 seamless tab merge).
pub const BAND_LEAD: f32 = 12.0;
/// The whole map band height (header + tiles + lead).
pub const MAP_BAND_H: f32 = TILE_TOP + TILE_H + BAND_LEAD;
/// Header left title (mock verbatim).
pub const HEADER_TITLE: &str = "SPACE MAP · CLICK PARTITION TO INSPECT";
/// The floor indicator glyph (≈ floored, the mock's grammar).
pub const FLOOR_MARK: &str = "≈";

/// One Space Map tile: a partition (or the `FREE` tail) with its joined
/// mount/fs/usage story (pure data — the allocator + painter stay dumb).
#[derive(Debug, Clone, PartialEq)]
pub struct SpaceTile {
    /// Partition device name — the join key + selection key (`""` for FREE).
    pub name: String,
    /// Short display label (`EFI`, `MSR`, `SWAP`, `pN`, `FREE`).
    pub label: String,
    /// Capacity in bytes (the water-fill weight).
    pub size_bytes: u64,
    /// Mount point (`None` = unmounted/unreadable).
    pub mount: Option<String>,
    /// Filesystem type (`None` = unknown).
    pub fs: Option<String>,
    /// Joined used percent (clamped 0..=100); `None` = no story.
    pub usage_pct: Option<f32>,
    /// `true` paints the usage ink [`theme::ERROR`] (≥ 90 %).
    pub critical: bool,
    /// `true` for the unallocated `FREE` tail tile (never selectable).
    pub is_free: bool,
}

/// One allocated tile slot from [`water_fill`] (pure data — unit-testable).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileSlot {
    /// Allocated tile width in px.
    pub width: f32,
    /// `true` when the tile hit the [`MIN_TILE_W`] floor (≈ floored).
    pub floored: bool,
}

/// Partition display name: the NVMe/`mmcblk` `p<N>` suffix stays
/// (`nvme0n1p1` → `p1`), every other family keeps its full name
/// (`sda1` → `sda1`) — the r2 partition-name grammar.
pub fn short_name(disk: &PhysicalDisk, part: &DiskPartition) -> String {
    match part.name.strip_prefix(disk.name.as_str()) {
        Some(rest)
            if rest.len() > 1
                && rest.starts_with('p')
                && rest[1..].chars().all(|c| c.is_ascii_digit()) =>
        {
            rest.to_owned()
        }
        _ => part.name.clone(),
    }
}

/// The joined usage row for one partition, or `None` when the host join
/// carries no row for it (per-field degrade, E09 §5 rule 1).
fn usage_row<'a>(usage: &'a [PartitionUsage], part: &DiskPartition) -> Option<&'a PartitionUsage> {
    usage.iter().find(|u| u.name == part.name)
}

/// Trimmed non-empty field of a joined row (`None` when missing/blank).
fn field(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|t| !t.is_empty())
}

/// The small-tile label grammar: the reported fields name the tile
/// honestly — `/boot/efi` → `EFI`, `msftres` → `MSR`, `swap` → `SWAP` —
/// anything else keeps the partition's short name (`pN` / `sdaN`). DF5:
/// the fs story falls back to the partition's cached UDisks2 `IdType`
/// when no mounted usage row carries one, so an *unmounted* `msftres`/
/// `swap` partition still earns its honest name.
pub fn tile_label(
    disk: &PhysicalDisk,
    part: &DiskPartition,
    usage: Option<&PartitionUsage>,
) -> String {
    let mount = field(usage.and_then(|u| u.mount.as_deref()));
    let fs =
        field(usage.and_then(|u| u.fs_type.as_deref())).or_else(|| field(part.fs_type.as_deref()));
    match (mount, fs) {
        (Some("/boot/efi"), _) => "EFI".to_owned(),
        (_, Some("msftres")) => "MSR".to_owned(),
        (_, Some("swap")) | (Some("[SWAP]"), _) => "SWAP".to_owned(),
        _ => short_name(disk, part),
    }
}

/// The Space Map tiles for one disk: every partition in LBA order plus the
/// `FREE` unallocated tail when the disk carries more than
/// [`FREE_MIN_BYTES`] of it (the mock's right-hand hatched tile).
pub fn space_tiles(disk: &PhysicalDisk, usage: &[PartitionUsage]) -> Vec<SpaceTile> {
    let mut tiles: Vec<SpaceTile> = disk
        .partitions
        .iter()
        .map(|part| {
            let row = usage_row(usage, part);
            let usage_pct = row
                .and_then(|u| u.usage_pct)
                .filter(|p| p.is_finite())
                .map(|p| p.clamp(0.0, 100.0));
            SpaceTile {
                name: part.name.clone(),
                label: tile_label(disk, part, row),
                size_bytes: part.size_bytes,
                mount: row
                    .and_then(|u| field(u.mount.as_deref()))
                    .map(str::to_owned),
                // DF5: the kernel's live mount fs outranks the cached
                // UDisks2 `IdType` enrichment — an unmounted partition
                // still shows its real fs instead of a bare `—`.
                fs: row
                    .and_then(|u| field(u.fs_type.as_deref()))
                    .or_else(|| field(part.fs_type.as_deref()))
                    .map(str::to_owned),
                usage_pct,
                critical: usage_pct.is_some_and(|p| p >= CRITICAL_USAGE_PCT),
                is_free: false,
            }
        })
        .collect();
    let (_, unallocated) = allocated_and_free(disk);
    if unallocated > FREE_MIN_BYTES {
        tiles.push(SpaceTile {
            name: String::new(),
            label: "FREE".to_owned(),
            size_bytes: unallocated,
            mount: None,
            fs: None,
            usage_pct: None,
            critical: false,
            is_free: true,
        });
    }
    tiles
}

/// `(allocated, unallocated)` bytes of the disk: the partition sum and the
/// honest remainder (saturating — a bogus geometry never underflows).
pub fn allocated_and_free(disk: &PhysicalDisk) -> (u64, u64) {
    let allocated: u64 = disk.partitions.iter().map(|p| p.size_bytes).sum();
    (allocated, disk.size_bytes.saturating_sub(allocated))
}

/// The water-filling min-floor allocator: `weights` share `available` px
/// proportionally with `gap` gutters, each tile floored at `min_w`; tiles
/// under the floor are pinned to it and the rest redistributed over the
/// unfloored set until stable. Widths sum to `available − gaps` exactly
/// (pure — the painter and the tests share this one math). When the floor
/// cannot fit (or the weights are empty/zero), the map degrades to pure
/// proportional — honest, never overflowing.
pub fn water_fill(available: f32, weights: &[f64], min_w: f32, gap: f32) -> Vec<TileSlot> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    let remaining = (available - (n - 1) as f32 * gap).max(0.0);
    let total: f64 = weights.iter().sum();
    if remaining <= 0.0 || total <= 0.0 || min_w as f64 * n as f64 > remaining as f64 {
        // Degrade: pure proportional (the floor cannot hold — never spill).
        return weights
            .iter()
            .map(|w| {
                let width = if remaining > 0.0 && total > 0.0 {
                    remaining as f64 * w / total
                } else {
                    0.0
                };
                TileSlot {
                    width: width as f32,
                    floored: false,
                }
            })
            .collect();
    }
    let mut floored = vec![false; n];
    let mut widths = vec![0.0f64; n];
    loop {
        let pool = (remaining as f64
            - min_w as f64 * floored.iter().filter(|f| **f).count() as f64)
            .max(0.0);
        let rem_w: f64 = weights
            .iter()
            .zip(&floored)
            .filter(|(_, f)| !**f)
            .map(|(w, _)| *w)
            .sum();
        let mut violator = false;
        for (i, (w, f)) in weights.iter().zip(&floored).enumerate() {
            if *f {
                widths[i] = min_w as f64;
                continue;
            }
            widths[i] = if rem_w > 0.0 { pool * w / rem_w } else { 0.0 };
            violator |= widths[i] < min_w as f64;
        }
        if !violator {
            break;
        }
        for (i, f) in floored.iter_mut().enumerate() {
            if widths[i] < min_w as f64 {
                *f = true;
            }
        }
    }
    widths
        .into_iter()
        .zip(floored)
        .map(|(w, floored)| TileSlot {
            width: w as f32,
            floored,
        })
        .collect()
}

/// The default selection: the **highest-usage mounted** partition (ties →
/// the first in LBA order); a mounted partition without a usage story still
/// outranks the unmounted, and a disk with nothing mounted falls back to its
/// first partition (`None` only when it has none).
pub fn default_selection(disk: &PhysicalDisk, usage: &[PartitionUsage]) -> Option<String> {
    let mut best: Option<(&str, f32)> = None;
    let mut first_mounted: Option<&str> = None;
    for part in &disk.partitions {
        let row = usage_row(usage, part);
        if field(row.and_then(|u| u.mount.as_deref())).is_none() {
            continue;
        }
        first_mounted.get_or_insert(part.name.as_str());
        if let Some(p) = row.and_then(|u| u.usage_pct).filter(|p| p.is_finite()) {
            if best.is_none_or(|(_, bp)| p > bp) {
                best = Some((part.name.as_str(), p));
            }
        }
    }
    best.map(|(name, _)| name.to_owned())
        .or_else(|| first_mounted.map(str::to_owned))
        .or_else(|| disk.partitions.first().map(|p| p.name.clone()))
}

/// The painter's selection: the pinned `selected` when this disk still
/// claims it, else the [`default_selection`] (a stale pin degrades, never
/// leaves the map without a selected tile).
pub fn resolve_selection(
    disk: &PhysicalDisk,
    usage: &[PartitionUsage],
    selected: Option<&str>,
) -> Option<String> {
    if let Some(name) = selected {
        if disk.partitions.iter().any(|p| p.name == name) {
            return Some(name.to_owned());
        }
    }
    default_selection(disk, usage)
}

/// Usage ink: [`theme::ERROR`] at or above [`CRITICAL_USAGE_PCT`], white
/// with a story, dim `—` without (the r2 red discipline).
pub fn usage_ink(pct: Option<f32>) -> Color32 {
    match pct {
        Some(p) if p >= CRITICAL_USAGE_PCT => theme::ERROR,
        Some(_) => theme::PRIMARY,
        None => theme::INK_DIM,
    }
}

/// Usage-fill width in px for `pct` on a `track_w` track (clamped).
pub fn bar_fill_width(pct: f32, track_w: f32) -> f32 {
    track_w * (pct.clamp(0.0, 100.0) / 100.0)
}

/// The compact small-tile size grammar (`512M`, `16M`, `16G`, `54.5G`):
/// binary units with single-letter suffixes; ≥ 100 reads whole, below it
/// keeps one decimal (trailing zero stripped) — the mock's tile captions.
pub fn compact_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let num = if value >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    format!("{num}{}", UNITS[unit])
}

/// The header's right line: `<used> / <total> USED · MIN TILE 66 PX
/// (≈ FLOORED)` — used = Σ size × joined pct over the partitions, total =
/// the map's denominator (partitions + the `FREE` tail), both in one honest
/// binary unit chosen by the total.
pub fn map_header_right(disk: &PhysicalDisk, usage: &[PartitionUsage]) -> String {
    let (allocated, unallocated) = allocated_and_free(disk);
    let mut used: f64 = 0.0;
    for part in &disk.partitions {
        if let Some(p) = usage_row(usage, part)
            .and_then(|u| u.usage_pct)
            .filter(|p| p.is_finite())
        {
            used += part.size_bytes as f64 * (p.clamp(0.0, 100.0) as f64) / 100.0;
        }
    }
    let total = allocated as f64 + unallocated as f64;
    let (div, unit) = if total >= 1024.0f64.powi(4) {
        (1024.0f64.powi(4), "TiB")
    } else if total >= 1024.0f64.powi(3) {
        (1024.0f64.powi(3), "GiB")
    } else if total >= 1024.0f64.powi(2) {
        (1024.0f64.powi(2), "MiB")
    } else {
        (1.0, "B")
    };
    format!(
        "{:.2} / {:.2} {unit} USED · MIN TILE {:.0} PX ({FLOOR_MARK} FLOORED)",
        used / div,
        total / div,
        MIN_TILE_W as f64
    )
}

/// 45° hatch segments inside `rect` (the house exact clip: every line
/// `x + y = c` intersected with the rect) — the subtle floor/hatched-tile
/// fill, pure and unit-testable.
pub fn hatch_45(rect: Rect, spacing: f32) -> Vec<[Pos2; 2]> {
    let mut out = Vec::new();
    let mut c = rect.min.x + rect.min.y;
    while c <= rect.max.x + rect.max.y {
        let xa = (rect.min.x).max(c - rect.max.y);
        let xb = (rect.max.x).min(c - rect.min.y);
        if xb > xa {
            out.push([Pos2::new(xa, c - xa), Pos2::new(xb, c - xb)]);
        }
        c += spacing;
    }
    out
}
