//! Unit-tested display formatting helpers (bytes, GHz, %, °C).

/// Format a byte count as `X.XX GiB` (binary, 1024-based).
pub fn format_bytes_gib(bytes: u64) -> String {
    let gib = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    format!("{gib:.2} GiB")
}

/// Format a byte count with binary units (`B`/`KiB`/`MiB`/`GiB`/`TiB`) at 3
/// significant digits with at least one decimal place (v1 `formatBinaryBytes`
/// via `parseFloat(toPrecision(3))`, SPEC §3.2): e.g. `9.31 GiB`, `16.0 GiB`,
/// `61.8 GiB`.
pub fn format_binary_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    // 3 significant digits, never fewer than one decimal place.
    let int_digits = if value >= 1000.0 {
        4
    } else if value >= 100.0 {
        3
    } else if value >= 10.0 {
        2
    } else {
        1
    };
    let places = (3 - int_digits).max(1) as usize;
    format!("{value:.places$} {}", UNITS[unit])
}

/// Format a byte rate with v1 `formatBytes` decimal units (`B`/`kB`/`MB`/`GB`,
/// 1000-based, `parseFloat(toPrecision(3))` strips trailing zeros): e.g.
/// `6.45 kB`, `105 kB`, `1.5 MB`. Callers append `/s` for rates.
pub fn format_rate(bytes_per_sec: f64) -> String {
    let bits = bytes_per_sec * 8.0;
    let (value, unit) = if bits < 8.0e3 {
        (bits / 8.0, "B")
    } else if bits < 8.0e6 {
        (bits / 8.0e3, "kB")
    } else if bits < 8.0e9 {
        (bits / 8.0e6, "MB")
    } else {
        (bits / 8.0e9, "GB")
    };
    format!("{} {unit}", trim_three_sig(value))
}

/// T2: format a link speed in Mb/s with decimal `Mb/s`/`Gb/s` units and
/// 3 significant digits: `100` → `100 Mb/s`, `1000` → `1 Gb/s`,
/// `2500` → `2.5 Gb/s` (DATA_SPEC §2 field 2).
pub fn format_link_speed(mbps: u64) -> String {
    let (value, unit) = if mbps >= 1_000 {
        (mbps as f64 / 1e3, "Gb/s")
    } else {
        (mbps as f64, "Mb/s")
    };
    format!("{} {unit}", trim_three_sig(value))
}

/// T2: format a byte TOTAL with v1 `formatBytes` decimal units
/// (`B`/`kB`/`MB`/`GB`/`TB`, 1000-based, 3 significant digits): e.g.
/// `12.4 GB`, `812 MB`, `931 kB`. No `×8` bit conversion (unlike
/// [`format_rate`], which formats rates in bits).
pub fn format_total_bytes(bytes: u64) -> String {
    let value = bytes as f64;
    let (value, unit) = if value < 1e3 {
        (value, "B")
    } else if value < 1e6 {
        (value / 1e3, "kB")
    } else if value < 1e9 {
        (value / 1e6, "MB")
    } else if value < 1e12 {
        (value / 1e9, "GB")
    } else {
        (value / 1e12, "TB")
    };
    format!("{} {unit}", trim_three_sig(value))
}

/// v1 `formatNumber`: round to 3 significant digits, drop trailing zeros
/// (`parseFloat(value.toPrecision(3))`).
fn trim_three_sig(value: f64) -> String {
    let magnitude = if value == 0.0 {
        0.0
    } else {
        value.abs().log10().floor()
    };
    let places = (2.0 - magnitude).max(0.0) as usize;
    let s = format!("{value:.places$}");
    if !s.contains('.') {
        return s;
    }
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Format a 0.0..=1.0 usage fraction as a whole-percent string, e.g. `42%`.
pub fn format_percent(fraction: f32) -> String {
    format!("{:.0}%", (fraction * 100.0).clamp(0.0, 100.0))
}

/// Format a byte count with v1 `disk/list/entry.tsx` `formatBytes`: 1024-based
/// decimal-named units capped at TB, one decimal with the trailing zero
/// stripped (`parseFloat(toFixed(1))`): e.g. `1.8 TB`, `745.6 GB`, `1 KB`.
pub fn format_disk_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_owned();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let s = format!("{value:.1}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} {}", UNITS[unit])
}

/// Format a 0..=100 disk usage percent with one decimal (v1
/// `usagePercent.toFixed(1)}%`), e.g. `93.9%`.
pub fn format_disk_percent(pct: f32) -> String {
    format!("{:.1}%", pct.clamp(0.0, 100.0))
}

/// Format a frequency in GHz, or `—` when unavailable.
pub fn format_ghz(ghz: Option<f32>) -> String {
    match ghz {
        Some(g) if g.is_finite() => format!("{g:.1} GHz"),
        _ => em_dashes(),
    }
}

/// Format a temperature reading, or `—` when unavailable.
pub fn format_temp_celsius(temp: ott_core::TempReading) -> String {
    match temp.celsius() {
        Some(c) if c.is_finite() => format!("{c:.0} °C"),
        _ => em_dashes(),
    }
}

/// The em-dash placeholder used for unavailable values.
pub fn em_dashes() -> String {
    "—".to_string()
}

/// Format an uptime in seconds as `Xd HH:MM:SS` (the D2 System Info mock's
/// header run), or `Unavailable` when the source is unknown.
pub fn format_uptime(secs: Option<u64>) -> String {
    match secs {
        Some(s) => format!(
            "{}D {:02}:{:02}:{:02}",
            s / 86_400,
            (s % 86_400) / 3_600,
            (s % 3_600) / 60,
            s % 60
        ),
        None => "Unavailable".to_owned(),
    }
}

/// Format a duration in seconds as the compact `Hh MMm` battery-ETA grammar
/// (the `03_battery_r2` header: `ETA 3h 05m`, `FULL IN 1h 42m`), collapsing
/// to `MMm` below an hour (`38m`). Minutes floor; hours keep their natural
/// width (no zero pad).
pub fn format_duration_hm(secs: u32) -> String {
    let hours = secs / 3_600;
    let minutes = (secs % 3_600) / 60;
    if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else {
        format!("{minutes}m")
    }
}

/// Format a byte rate with decimal units (`B`/`kB`/`MB`/`GB`, 1000-based,
/// 3 significant digits, zeros stripped) — **bytes, not bits** (no `×8`):
/// the r2 disk-detail I/O grammar (`NOW 96 MB/s · PK 412 MB/s`,
/// `PK 1.2 MB/s`). [`format_rate`] is the network bit-rate twin.
pub fn format_rate_bytes(bytes_per_sec: f64) -> String {
    let (value, unit) = if bytes_per_sec < 1e3 {
        (bytes_per_sec, "B")
    } else if bytes_per_sec < 1e6 {
        (bytes_per_sec / 1e3, "kB")
    } else if bytes_per_sec < 1e9 {
        (bytes_per_sec / 1e6, "MB")
    } else {
        (bytes_per_sec / 1e9, "GB")
    };
    format!("{} {unit}", trim_three_sig(value))
}

/// Format an integer count with thousands separators (`14,203`,
/// `41,233,344`) — the r2 disk-detail hero/ledger grammar (power-on
/// hours, raw SMART counters, exact byte totals).
pub fn format_thousands(value: u64) -> String {
    let digits = value.to_string();
    let bytes = digits.as_bytes();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ott_core::TempReading;

    #[test]
    fn thousands_separators() {
        assert_eq!(format_thousands(0), "0");
        assert_eq!(format_thousands(999), "999");
        assert_eq!(format_thousands(1_000), "1,000");
        assert_eq!(format_thousands(14_203), "14,203");
        assert_eq!(format_thousands(41_233_344), "41,233,344");
        assert_eq!(format_thousands(2_000_398_934_016), "2,000,398,934,016");
        assert_eq!(format_thousands(u64::MAX), "18,446,744,073,709,551,615");
    }

    #[test]
    fn bytes_to_gib() {
        assert_eq!(format_bytes_gib(0), "0.00 GiB");
        assert_eq!(format_bytes_gib(16 * 1024 * 1024 * 1024), "16.00 GiB");
        assert_eq!(
            format_bytes_gib(8 * 1024 * 1024 * 1024 + 512 * 1024 * 1024),
            "8.50 GiB"
        );
    }

    #[test]
    fn binary_bytes_use_three_significant_digits() {
        assert_eq!(format_binary_bytes(0), "0.00 B");
        assert_eq!(format_binary_bytes(512), "512.0 B");
        assert_eq!(format_binary_bytes(1024), "1.00 KiB");
        assert_eq!(format_binary_bytes(1536), "1.50 KiB");
        assert_eq!(format_binary_bytes(1024 * 1024), "1.00 MiB");
        // SPEC §3.2 / T15 header examples.
        assert_eq!(format_binary_bytes(16 * 1024 * 1024 * 1024), "16.0 GiB");
        assert_eq!(
            format_binary_bytes((9.31 * 1024.0 * 1024.0 * 1024.0) as u64),
            "9.31 GiB"
        );
        assert_eq!(
            format_binary_bytes((61.8 * 1024.0 * 1024.0 * 1024.0) as u64),
            "61.8 GiB"
        );
        // Values beyond the top unit keep it instead of overflowing.
        assert_eq!(
            format_binary_bytes(1024u64.pow(4) + 512 * 1024u64.pow(3)),
            "1.50 TiB"
        );
        assert_eq!(format_binary_bytes(5 * 1024u64.pow(5)), "5120.0 TiB");
    }

    #[test]
    fn rate_formatting_strips_trailing_zeros_like_v1() {
        // v1 formatBytes: decimal units, 3 significant digits, zeros stripped.
        assert_eq!(format_rate(0.0), "0 B");
        assert_eq!(format_rate(6450.0), "6.45 kB");
        assert_eq!(format_rate(104_857.0), "105 kB");
        assert_eq!(format_rate(1.5e6), "1.5 MB");
        assert_eq!(format_rate(6.4e6), "6.4 MB");
        assert_eq!(format_rate(2e9), "2 GB");
    }

    #[test]
    fn rate_bytes_uses_decimal_bytes_units() {
        // The r2 disk I/O grammar: bytes (no ×8), 3 sig digits, zeros stripped.
        assert_eq!(format_rate_bytes(0.0), "0 B");
        assert_eq!(format_rate_bytes(960.0), "960 B");
        assert_eq!(format_rate_bytes(1_200_000.0), "1.2 MB");
        assert_eq!(format_rate_bytes(96_000_000.0), "96 MB");
        assert_eq!(format_rate_bytes(412_000_000.0), "412 MB");
        assert_eq!(format_rate_bytes(24_000_000.0), "24 MB");
        assert_eq!(format_rate_bytes(6_450_000.0), "6.45 MB");
        assert_eq!(format_rate_bytes(1.5e9), "1.5 GB");
    }

    #[test]
    fn link_speed_uses_decimal_mbps_gbps() {
        assert_eq!(format_link_speed(100), "100 Mb/s");
        assert_eq!(format_link_speed(1_000), "1 Gb/s");
        assert_eq!(format_link_speed(2_500), "2.5 Gb/s");
        assert_eq!(format_link_speed(950), "950 Mb/s");
    }

    #[test]
    fn total_bytes_use_decimal_units_without_the_bit_shift() {
        // T2 session totals: byte totals in decimal units, no `×8`.
        assert_eq!(format_total_bytes(0), "0 B");
        assert_eq!(format_total_bytes(512), "512 B");
        assert_eq!(format_total_bytes(931_000), "931 kB");
        assert_eq!(format_total_bytes(812_000_000), "812 MB");
        assert_eq!(format_total_bytes(12_400_000_000), "12.4 GB");
        assert_eq!(format_total_bytes(2_000_000_000_000), "2 TB");
    }

    #[test]
    fn disk_bytes_use_one_decimal_capped_at_tb() {
        // v1 `disk/list/entry.tsx` formatBytes (k=1024, toFixed(1), zeros
        // stripped) — the reference `disk_list.png` values.
        assert_eq!(format_disk_bytes(0), "0 B");
        assert_eq!(format_disk_bytes(512), "512 B");
        assert_eq!(format_disk_bytes(1024), "1 KB");
        assert_eq!(format_disk_bytes(1536), "1.5 KB");
        assert_eq!(format_disk_bytes(1024 * 1024), "1 MB");
        assert_eq!(format_disk_bytes(2_000_000_000_000), "1.8 TB");
        assert_eq!(format_disk_bytes(800_581_903_974), "745.6 GB");
        // TB is the cap: values above it keep the TB unit.
        assert_eq!(format_disk_bytes(5 * 1024u64.pow(4)), "5 TB");
    }

    #[test]
    fn disk_percent_keeps_one_decimal() {
        assert_eq!(format_disk_percent(93.9), "93.9%");
        assert_eq!(format_disk_percent(64.06), "64.1%");
        assert_eq!(format_disk_percent(100.0), "100.0%");
        assert_eq!(format_disk_percent(150.0), "100.0%");
    }

    #[test]
    fn percent_rounding_and_clamping() {
        assert_eq!(format_percent(0.0), "0%");
        assert_eq!(format_percent(0.42), "42%");
        assert_eq!(format_percent(1.0), "100%");
        assert_eq!(format_percent(1.5), "100%");
        assert_eq!(format_percent(-0.1), "0%");
    }

    #[test]
    fn ghz_formatting() {
        assert_eq!(format_ghz(Some(3.65)), "3.7 GHz");
        assert_eq!(format_ghz(None), "—");
        assert_eq!(format_ghz(Some(f32::NAN)), "—");
    }

    #[test]
    fn temp_formatting() {
        assert_eq!(format_temp_celsius(TempReading::Celsius(62.4)), "62 °C");
        assert_eq!(format_temp_celsius(TempReading::Unavailable), "—");
    }

    #[test]
    fn uptime_formatting() {
        // The S2 mock uptime: 273_900s = 3D 04:05:00.
        assert_eq!(format_uptime(Some(273_900)), "3D 04:05:00");
        assert_eq!(format_uptime(Some(0)), "0D 00:00:00");
        assert_eq!(format_uptime(Some(90_061)), "1D 01:01:01");
        assert_eq!(format_uptime(None), "Unavailable");
    }

    #[test]
    fn duration_hm_formatting() {
        // The r2 battery-ETA grammar: `3h 05m` (discharging mock),
        // `1h 42m` (charging mock), `38m` (low mock, sub-hour).
        assert_eq!(format_duration_hm(11_100), "3h 05m");
        assert_eq!(format_duration_hm(6_120), "1h 42m");
        assert_eq!(format_duration_hm(2_280), "38m");
        assert_eq!(format_duration_hm(0), "0m");
        assert_eq!(format_duration_hm(59), "0m");
        assert_eq!(format_duration_hm(3_600), "1h 00m");
        assert_eq!(format_duration_hm(3_660), "1h 01m");
        assert_eq!(format_duration_hm(86_399), "23h 59m");
    }
}
