//! Unit-tested display formatting helpers (bytes, GHz, %, °C).

/// Format a byte count as `X.XX GiB` (binary, 1024-based).
pub fn format_bytes_gib(bytes: u64) -> String {
    let gib = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    format!("{gib:.2} GiB")
}

/// Format a 0.0..=1.0 usage fraction as a whole-percent string, e.g. `42%`.
pub fn format_percent(fraction: f32) -> String {
    format!("{:.0}%", (fraction * 100.0).clamp(0.0, 100.0))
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
