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

#[cfg(test)]
mod tests {
    use super::*;
    use ott_core::TempReading;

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
}
