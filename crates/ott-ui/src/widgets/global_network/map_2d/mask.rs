//! GN4 land mask: the 180×90 dot-grid rasterisation of the Natural Earth
//! 110m land polygons (public domain), sampled on 2° equirectangular cells
//! over −180..180 / 90..−90 (bit set = land dot). Derived once, offline, by
//! a 0.5° sub-cell rasterisation (`gen_mask.py` under
//! `refactor/research/qa_polish_wave/mask_gen/`): a cell counts as land when
//! any of its 16 sub-cells touches land, so coastal cities (San Francisco,
//! Rome, Singapore…) never strand on an ocean dot — no hand-repaired cells,
//! the coastline is the data's own. Pure lens-decoration data: zero runtime
//! cost, zero new crates, zero shell.

/// Dot-grid columns (2° per column over the full −180..180 longitude span).
pub const COLS: usize = 180;
/// Dot-grid rows (2° per row over the full 90..−90 latitude span).
pub const ROWS: usize = 90;
/// Degrees per mask cell on both axes — the grid's single source of truth
/// (both dot-matrix painters resample their rows/lon centres through it).
pub const STEP: f32 = 2.0;

/// Land bitset, row-major (row 0 = 90..88°N, north at the top); bit index
/// `row * COLS + col`, LSB-first inside each word, so word 0 bit 0 is the
/// north-west corner cell. 16200 bits pack into 127 `u128` words.
pub const LAND_BITS: [u128; 127] = [
    0x00000000000000000000000000000000,
    0x00000000000000000000000000000000,
    0x00000000000000000000000000000000,
    0x00000000000000000000000000000000,
    0x00000ffff07ffc000000000000000000,
    0xfe000000000000000000000000000000,
    0x000000000f00000e00fc000fffffffff,
    0x00000ff8001ffffffffffe4000000000,
    0xffffc7ffcff00000000000000007f000,
    0x00000000000007f8001f0000360001ff,
    0x7ffe007e000000001fffff003ffdfb80,
    0x0000ffffc01ffffff80000000001fc00,
    0xf7ffc00fe030001f87fffffff0700000,
    0x3fffffffffff87803e000007fffc0fff,
    0xfb3ffe00007fffc1fbbfffffffffc380,
    0xf87fbffffffffff9ffffffffffffffff,
    0xffdffffffffffffffffffffff000643f,
    0xffffffffffff8007c07f87ffffffffff,
    0x003803f03ffdfffffffffb0fffffffff,
    0xffffffffc0ffffffffffffffffffffff,
    0xfffffffffffffffffff000001e00fc0f,
    0xfffeff180000007fc0ffffff8fe003ff,
    0x0ff87fffff803e0001efffffffffffff,
    0x78000f80fffffffffffffff7c1800000,
    0xfffffffffffc3e000003ffdffffff000,
    0xe000007ffffffffe800000007807ffff,
    0xffc00000000303fffffffffffffffff7,
    0x3ffffffffffffffffffa000007ffffff,
    0xffffff800000f7fffffffc0000000010,
    0xffffffff800000000007ffffffffffff,
    0x0000002ffffffffffffffffff000000f,
    0xfffffffdfffe0000000ffffffff00000,
    0x00000027ffffff8000000000077fffff,
    0xf8000000000073fffffffffffe1ffffe,
    0x07ffffffffffffff4fe00000007fffff,
    0xfb643e00000001ffffff000000000001,
    0x1ffffff00000000000187fffffffffff,
    0x000001c6ffffffffffffb3ffe0000000,
    0xffffffce0ffc00000000fffffe000000,
    0x00000007ffffc000000000001fe7ffff,
    0x0000000000003c7ffffffffff833ffe0,
    0x87fffffffffffffffe000000003ffff8,
    0xfffff000000003bfff00000000000000,
    0xf03ff0000000000000007fffffffffff,
    0x00000007ffffffff7fffffffc0000000,
    0xffeffffffffc0000000e03fc00000000,
    0x000000f83fc0000000000000007fffff,
    0x00080000000005ffffff0fffffffffe0,
    0x07ff7ff0fffffffffe0000001c73e000,
    0xffffe000003fc7fe0000010000000000,
    0x3f80000000000000000c37f1fc07fdff,
    0x000000c0fe0fc03fbffffffe00000008,
    0x00ffffffffe00000001fa00000000000,
    0x000041e000000000000000000c1fe07c,
    0x000000000001c1f8078003fffffffe00,
    0x1e803800ffffffffe00000ff1c000000,
    0xfff800001fff8000000000000000001a,
    0x000000000000000003a0d807000fffff,
    0x000039018040007fffffff800003ffe0,
    0x07fffff7e00001fff800000000000000,
    0x1fffc0000000000000000001383e0000,
    0x000000000001e3c000003ffffc000000,
    0x38000001ffffc0000001fffc00000000,
    0x000000ffffe0000000000000000007ff,
    0x000000000000000deff78000000ffffc,
    0x23fefe700000007fffc000007ffffe00,
    0x03fff800001fffffe000000000000000,
    0xfffe000000000000000ffe0e06000000,
    0x000003bfa00fc00000003fff000001ff,
    0x00000003fff000001fffffc000000000,
    0x0000fffff80000000000000061bc3fe0,
    0x00000000000c321080000000007fff00,
    0x37800000000047fff0000007ffff8000,
    0x7fff0000007ffff00000000000000000,
    0xfe0000000000000020077f000000000e,
    0x00c2007ff80000000073fff8000007ff,
    0x0000071fff0000007fffc00000000000,
    0x0003fff800000000000000000fffc000,
    0x000000000301ffff8000000078fff000,
    0xfffc000000038ffe0000003fffc00000,
    0xffe00000007ffc00000000000000203f,
    0xc00000000000000007ffffc000000038,
    0x00007ffffc0000000007fe00000003ff,
    0x0000007fc00000003ffc000000000000,
    0x0001ffc00000000000000007ffff8000,
    0x00000000007ffff80000000003fc0000,
    0x3f80000000001f800000000ffc000000,
    0x1800000000ffe00000000000000007ff,
    0x00000000000003003fe0380000000000,
    0xe001f8000000000000000000000003fe,
    0x00000000000000001fe0000000000000,
    0x00007e0000000000000e000f00000000,
    0x0000007801c000000000000000000000,
    0x000000000000000000000007e0000000,
    0x00000000003f00000000000001c00c00,
    0x0000000000000e000000000000000000,
    0x600000000000000000000000000003f0,
    0x00000000000000001f00000000000000,
    0x0018f000000000000000000000000003,
    0x00000000000000000000000000000000,
    0x00000000000000000000008f00000000,
    0x0000000003e000000000000000000000,
    0x00000000000000000000000000000000,
    0x00000000000000000000000000000000,
    0x00000000000000000000000000000000,
    0x00000000000000000000000000000000,
    0x00000000000000000000000000000000,
    0x00000000000000000000300000000000,
    0x00000001e00000000000000000000000,
    0x00000000000000020002000000000000,
    0x0ffffffffc07fe000000000000070000,
    0xffe000000000007c0000000000000000,
    0x0ff0008000000000003ffffffffff9ff,
    0x0000fffffffffffffffffffffff00000,
    0xffffffffffffffe00000fffffc078000,
    0xff80000fffffffffff00000fffffffff,
    0xffffffc0003fffffffffffffffffffff,
    0xffffffffffffffffffffffe00007ffff,
    0xffffffffff1f080fffffffffff0000ff,
    0xffffffffffff00003fffffffffffffff,
    0x00007ffffffffffffffffffffffffff9,
    0xffffffffffffffffffffffffffffffe0,
    0xfffffffffffffffffffff07fffffffff,
    0xffffffffffffffffffffffffffffffff,
    0xffffffffffffffffffffffffffffffff,
    0xffffffffffffffffffffffffffffffff,
    0x00000000000000ffffffffffffffffff,
];

/// Whether cell `(col, row)` is land (defensive out-of-range → `false`).
pub fn is_land(col: usize, row: usize) -> bool {
    is_land_in(&LAND_BITS, COLS, ROWS, col, row)
}

/// The shared land-bitset probe: whether cell `(col, row)` of a `cols`-wide,
/// `rows`-tall row-major LSB-first `[u128]` bitset is land (defensive
/// out-of-range → `false`). The 2° base grid and the v0137 NC2 LOD tiers
/// ([`super::mask_1deg`] / [`super::mask_halfdeg`]) all read through this
/// one seam.
pub fn is_land_in(bits: &[u128], cols: usize, rows: usize, col: usize, row: usize) -> bool {
    if row >= rows || col >= cols {
        return false;
    }
    let idx = row * cols + col;
    (bits[idx / 128] >> (idx % 128)) & 1 == 1
}

/// Total land-dot count (test seam for the mask contract).
pub fn land_dots() -> usize {
    LAND_BITS.iter().map(|w| w.count_ones() as usize).sum()
}
