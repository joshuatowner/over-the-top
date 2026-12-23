//! DD5: the r2 I/O narratives for the §6 mock disks — fixture data for
//! the `disk_detail_*_1120x720` preview targets (traced from the
//! `04_disk_deep_dive_r2` polyline geometry), split out of `main.rs` for
//! the line budget.

/// DD5: one 1 Hz I/O sample from the r2 narrative rates (MB/s read/write
/// + busy %) at `ts_s`.
fn io_sample(ts_s: u64, read: f64, write: f64, busy: f64) -> ott_core::DiskIoSample {
    ott_core::DiskIoSample {
        ts_s,
        read_bps: read * 1e6,
        write_bps: write * 1e6,
        read_iops: read * 120.0,
        write_iops: write * 120.0,
        busy_pct: busy,
    }
}

/// DD5: the r2 I/O narratives per §6 mock disk: `nvme0n1` read ramp
/// 0→412→96 MB/s + write 0→171→24 (busy pk 31%), `sda` idle blips
/// (rd pk 9 / wr pk 41, busy ≤4%), `sdb` two 1.2 MB/s seek blips over a
/// flat write (busy ~0%).
pub fn io_samples(name: &str, now_s: u64) -> Vec<ott_core::DiskIoSample> {
    let (reads, writes): (&[f64], &[f64]) = match name {
        "nvme0n1" => (
            &[
                0.0, 35.0, 95.0, 180.0, 280.0, 360.0, 405.0, 412.0, 390.0, 340.0, 290.0, 245.0,
                205.0, 170.0, 145.0, 125.0, 112.0, 104.0, 99.0, 97.0, 96.0,
            ],
            // DD6: full 21-sample window ending at the r2 `NOW 24 MB/s`
            // (the short array used to zero-pad the tail to the read
            // length, reading `NOW 0 B/s` against the reference).
            &[
                0.0, 20.0, 55.0, 95.0, 135.0, 160.0, 171.0, 150.0, 120.0, 95.0, 72.0, 55.0, 42.0,
                33.0, 27.0, 24.0, 22.0, 21.0, 22.0, 23.0, 24.0,
            ],
        ),
        "sda" => (
            &[1.0, 2.0, 9.0, 3.0, 2.0, 1.0, 8.0, 2.0, 2.0, 9.0, 3.0, 2.0],
            &[
                1.0, 2.0, 5.0, 28.0, 41.0, 33.0, 18.0, 6.0, 2.0, 1.0, 1.0, 1.0,
            ],
        ),
        _ => (&[0.0, 0.1, 1.2, 0.2, 0.1, 0.1, 1.2, 0.2, 0.0], &[0.0; 9]),
    };
    let n = reads.len();
    reads
        .iter()
        .enumerate()
        .map(|(i, &r)| {
            let w = writes.get(i).copied().unwrap_or(0.0);
            let busy = match name {
                "nvme0n1" => (r / 412.0 * 31.0).round(),
                "sda" => (r / 9.0 * 4.0).round(),
                _ => 0.4,
            };
            io_sample(now_s.saturating_sub((n - 1 - i) as u64), r, w, busy)
        })
        .collect()
}
