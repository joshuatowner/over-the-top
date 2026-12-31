//! v0137 NC2 unit tests: the prebaked 1° / 0.5° LOD land-mask tiers —
//! grid dimensions & tight bitset packing, the any-of-sub-cell nesting
//! contract against the shipped 2° base (a land cell at a tier implies its
//! parent at the coarser tier is land, full-grid sweep), land coverage (the
//! QW5a city + centroid anchors stay on land at every tier, the pinned ocean
//! cells stay ocean down to 0.5°), and the honest out-of-range degrade of
//! the shared [`mask::is_land_in`] seam the tiers ride.

use super::{land_mesh_lod, mask, mask_1deg, mask_halfdeg, LAT_BOT, LAT_TOP};

/// The cell `(col, row)` of a `step`-degree grid holding `(lat, lon)` — the
/// generator's convention (`col = (lon+180)//step`, `row = (90−lat)//step`,
/// the same truncation [`super::tests`] applies through `mask::STEP`).
fn cell_of(lat: f64, lon: f64, step: f64) -> (usize, usize) {
    (
        ((lon + 180.0) / step) as usize,
        ((90.0 - lat) / step) as usize,
    )
}

/// The QW5a coastline-legibility city set (the union of every on-land
/// assertion the mask contract makes — same list as the generator's CHECKS).
const CITIES: [(&str, f64, f64); 9] = [
    ("New York", 40.7, -74.0),
    ("London", 51.5, -0.1),
    ("Tokyo", 35.7, 139.7),
    ("Sydney", -33.9, 151.2),
    ("San Francisco", 37.8, -122.4),
    ("São Paulo", -23.5, -46.6),
    ("Dublin", 53.35, -6.26),
    ("Osaka", 34.69, 135.5),
    ("Rome", 41.89, 12.49),
];

/// The marker centroid table (`cc → (lat, lon)`) — every resolvable country
/// must stay on a land cell at every tier, or a zoomed lens would strand a
/// centroid on ocean.
const CENTROIDS: [(&str, f64, f64); 14] = [
    ("US", 39.8, -98.6),
    ("CA", 56.1, -106.3),
    ("BR", -10.8, -52.0),
    ("GB", 54.0, -2.5),
    ("FR", 46.6, 2.2),
    ("DE", 51.2, 10.4),
    ("NL", 52.1, 5.3),
    ("IE", 53.4, -8.2),
    ("SG", 1.35, 103.8),
    ("JP", 36.2, 138.3),
    ("KR", 36.5, 127.8),
    ("CN", 35.9, 104.2),
    ("IN", 22.4, 78.9),
    ("AU", -25.3, 133.8),
];

/// The tier dimensions are the full-globe grid and the bitset packs exactly
/// `ceil(cols·rows / 128)` `u128` words (the `mask.rs` convention).
#[test]
fn lod_tiers_carry_their_grid_dimensions() {
    assert_eq!(mask_1deg::COLS, 360);
    assert_eq!(mask_1deg::ROWS, 180);
    assert_eq!(mask_1deg::STEP, 1.0);
    assert_eq!(mask_halfdeg::COLS, 720);
    assert_eq!(mask_halfdeg::ROWS, 360);
    assert_eq!(mask_halfdeg::STEP, 0.5);
    // Every tier spans the full globe: cols·step = 360°, rows·step = 180°.
    for (name, cols, rows, step) in [
        ("2°", mask::COLS, mask::ROWS, mask::STEP),
        ("1°", mask_1deg::COLS, mask_1deg::ROWS, mask_1deg::STEP),
        (
            "0.5°",
            mask_halfdeg::COLS,
            mask_halfdeg::ROWS,
            mask_halfdeg::STEP,
        ),
    ] {
        assert!((cols as f32 * step - 360.0).abs() < 1e-3, "{name} lon span");
        assert!((rows as f32 * step - 180.0).abs() < 1e-3, "{name} lat span");
    }
    // Tight packing: the bitset is exactly `ceil(bits/128)` words — no
    // wasted word, no overflow (the 2° tier's 127th word is partial).
    for (name, cols, rows, words) in [
        ("2°", mask::COLS, mask::ROWS, mask::LAND_BITS.len()),
        (
            "1°",
            mask_1deg::COLS,
            mask_1deg::ROWS,
            mask_1deg::LAND_BITS.len(),
        ),
        (
            "0.5°",
            mask_halfdeg::COLS,
            mask_halfdeg::ROWS,
            mask_halfdeg::LAND_BITS.len(),
        ),
    ] {
        let bits = cols * rows;
        assert!(
            words * 128 >= bits && (words - 1) * 128 < bits,
            "{name} tier packs {bits} bits into {words} words"
        );
    }
}

/// The any-of-sub-cell bake contract, full-grid sweep: a land cell at a tier
/// implies its parent at the coarser tier is land (1° → 2°, 0.5° → 1°). The
/// generator asserts this in Python before emitting; the sweep pins it in
/// Rust so a hand edit or a regeneration drift can never ship a floating
/// coast.
#[test]
fn lod_tiers_nest_into_their_parents() {
    for row in 0..mask_1deg::ROWS {
        for col in 0..mask_1deg::COLS {
            if mask_1deg::is_land(col, row) {
                assert!(
                    mask::is_land(col / 2, row / 2),
                    "1° cell ({col}, {row}) has no 2° parent"
                );
            }
        }
    }
    for row in 0..mask_halfdeg::ROWS {
        for col in 0..mask_halfdeg::COLS {
            if mask_halfdeg::is_land(col, row) {
                assert!(
                    mask_1deg::is_land(col / 2, row / 2),
                    "0.5° cell ({col}, {row}) has no 1° parent"
                );
            }
        }
    }
}

/// Land coverage: the counts rise with resolution within the exact nesting
/// bound — each coarser land cell donates 1..=4 land children and an ocean
/// cell none, so `coarse ≤ fine ≤ 4·coarse` — and the 2° raster stays the
/// verbatim 6287-dot budget the base tests pin.
#[test]
fn lod_land_counts_rise_within_the_nesting_bound() {
    let d2 = mask::land_dots();
    let d1 = mask_1deg::land_dots();
    let d05 = mask_halfdeg::land_dots();
    assert!(d2 > 5500 && d2 < 7000, "the 2° raster stays verbatim: {d2}");
    assert!(d1 >= d2 && d1 <= 4 * d2, "1° = {d1} vs 2° = {d2}");
    assert!(d05 >= d1 && d05 <= 4 * d1, "0.5° = {d05} vs 1° = {d1}");
}

/// The lens anchors stay on land at every tier: the QW5a city set and the
/// centroid table land on land cells at 1° and 0.5° alike (nesting does NOT
/// imply this — a coastal 2° land cell can hold an ocean 0.5° cell — so the
/// anchors are checked per tier, exactly as the generator's CHECKS bake).
#[test]
fn anchor_cities_and_centroids_stay_on_land_at_every_tier() {
    for (name, lat, lon) in CITIES {
        let (c1, r1) = cell_of(lat, lon, 1.0);
        assert!(
            mask_1deg::is_land(c1, r1),
            "{name} ({lat}°, {lon}°) strands on an ocean 1° cell ({r1}, {c1})"
        );
        let (c05, r05) = cell_of(lat, lon, 0.5);
        assert!(
            mask_halfdeg::is_land(c05, r05),
            "{name} ({lat}°, {lon}°) strands on an ocean 0.5° cell ({r05}, {c05})"
        );
    }
    for (cc, lat, lon) in CENTROIDS {
        let (c1, r1) = cell_of(lat, lon, 1.0);
        assert!(
            mask_1deg::is_land(c1, r1),
            "{cc} centroid ({lat}°, {lon}°) strands on an ocean 1° cell"
        );
        let (c05, r05) = cell_of(lat, lon, 0.5);
        assert!(
            mask_halfdeg::is_land(c05, r05),
            "{cc} centroid ({lat}°, {lon}°) strands on an ocean 0.5° cell"
        );
    }
}

/// The nesting contrapositive: an ocean 2° cell donates no land child, so
/// all four 1° / sixteen 0.5° children of the pinned mid-Pacific and
/// mid-Atlantic cells stay ocean at every finer tier.
#[test]
fn ocean_cells_stay_ocean_down_to_the_fine_tiers() {
    for (col2, row2) in [(20, 44), (65, 44)] {
        for dr in 0..2usize {
            for dc in 0..2usize {
                assert!(
                    !mask_1deg::is_land(2 * col2 + dc, 2 * row2 + dr),
                    "2° ocean ({col2}, {row2}) leaked land into 1°"
                );
            }
        }
        for dr in 0..4usize {
            for dc in 0..4usize {
                assert!(
                    !mask_halfdeg::is_land(4 * col2 + dc, 4 * row2 + dr),
                    "2° ocean ({col2}, {row2}) leaked land into 0.5°"
                );
            }
        }
    }
}

/// The 2° probe now delegates to the shared [`mask::is_land_in`] seam the
/// LOD tiers ride: pin the two against each other (pinned continent/ocean
/// cells included) and the out-of-range degrade on both.
#[test]
fn the_base_probe_rides_the_shared_seam() {
    for (col, row) in [
        (95, 19),
        (40, 25),
        (156, 57),
        (20, 44),
        (65, 44),
        (0, 0),
        (179, 89),
    ] {
        assert_eq!(
            mask::is_land(col, row),
            mask::is_land_in(&mask::LAND_BITS, mask::COLS, mask::ROWS, col, row),
            "is_land and is_land_in disagree at ({col}, {row})"
        );
    }
    assert!(!mask::is_land_in(
        &mask::LAND_BITS,
        mask::COLS,
        mask::ROWS,
        mask::COLS,
        0
    ));
    assert!(!mask::is_land_in(
        &mask::LAND_BITS,
        mask::COLS,
        mask::ROWS,
        0,
        mask::ROWS
    ));
    assert!(!mask_1deg::is_land(mask_1deg::COLS, 0));
    assert!(!mask_1deg::is_land(0, mask_1deg::ROWS));
    assert!(!mask_halfdeg::is_land(mask_halfdeg::COLS, 0));
    assert!(!mask_halfdeg::is_land(0, mask_halfdeg::ROWS));
}

/// F3: the nested lattice's skip rules — a slot rides only when no coarser
/// tier paints it. Tier 1 (÷2) skips the base-occupied odd/odd slots (the
/// base dots sit there exactly); Tier 2 (÷4) skips every even/even slot
/// (Tier 1 paints those — the base dots take the `(≡2, ≡2) mod 4` ones
/// among them). The union at full alpha is the complete 4× grid: one
/// lattice, no double-paint, no hole.
#[test]
fn nested_skip_rules_ride_only_uncovered_slots() {
    // Tier 1 (÷2): everything but the odd/odd base slots rides.
    assert!(land_mesh_lod::slot_rides(2, 0, 0), "corner midpoints ride");
    assert!(
        land_mesh_lod::slot_rides(2, 1, 0),
        "vertical midpoints ride"
    );
    assert!(
        land_mesh_lod::slot_rides(2, 0, 1),
        "horizontal midpoints ride"
    );
    assert!(
        !land_mesh_lod::slot_rides(2, 1, 1),
        "base-occupied slots never double"
    );
    assert!(!land_mesh_lod::slot_rides(2, 3, 5));
    // Tier 2 (÷4): everything but the even/even Tier-0/1 territory rides.
    assert!(land_mesh_lod::slot_rides(4, 1, 0), "odd columns ride");
    assert!(land_mesh_lod::slot_rides(4, 0, 1), "odd rows ride");
    assert!(
        land_mesh_lod::slot_rides(4, 1, 1),
        "odd/odd rides (no coarser tier touches it)"
    );
    assert!(!land_mesh_lod::slot_rides(4, 0, 0), "even/even is Tier 1's");
    assert!(
        !land_mesh_lod::slot_rides(4, 2, 2),
        "even/even base slots are Tier 0's"
    );
    assert!(!land_mesh_lod::slot_rides(4, 2, 6));
}

/// F3: the nested lattice samples each tier's mask exactly at the slot's
/// `(lon, lat)` — the column index IS the slot index (the tier lattice's
/// column pitch equals the mask's step, so slot k's longitude falls in the
/// tier's cell k), and every slot latitude stays strictly inside the lens
/// crop for any base row count, so the row truncation never leaves the
/// tier's row band.
#[test]
fn nested_slot_lattices_sample_their_tiers_exactly() {
    // Columns: slot k's longitude lands in cell k exactly (f32-exact:
    // k·STEP is exact for the tier counts, and the round trip lands on k).
    for k in 0..mask_1deg::COLS {
        let lon = -180.0 + k as f32 * mask_1deg::STEP;
        assert_eq!(
            ((lon + 180.0) / mask_1deg::STEP) as usize,
            k,
            "1° slot {k} samples its own cell"
        );
    }
    for m in 0..mask_halfdeg::COLS {
        let lon = -180.0 + m as f32 * mask_halfdeg::STEP;
        assert_eq!(
            ((lon + 180.0) / mask_halfdeg::STEP) as usize,
            m,
            "0.5° slot {m} samples its own cell"
        );
    }
    // Rows: any base row count keeps the slot latitudes inside the crop
    // `(LAT_BOT, LAT_TOP]`, so the mask row truncation stays in the band.
    for rows0 in [1usize, 87, 127, 128] {
        for (step, lattice_rows, mask_rows) in [
            (mask_1deg::STEP, 2 * rows0, mask_1deg::ROWS),
            (mask_halfdeg::STEP, 4 * rows0, mask_halfdeg::ROWS),
        ] {
            let dlat = (LAT_TOP - LAT_BOT) / lattice_rows as f32;
            for row in 0..lattice_rows {
                let lat = LAT_TOP - row as f32 * dlat;
                assert!(
                    lat <= LAT_TOP && lat > LAT_BOT,
                    "slot latitude {lat} leaves the crop"
                );
                let mrow = ((90.0 - lat) / step) as usize;
                assert!(
                    mrow < mask_rows,
                    "row {row} truncates out of the {step}° band"
                );
            }
        }
    }
}
