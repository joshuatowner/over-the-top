//! W1a unit tests: the 12/24-hour grammar, the pure UTC arithmetic and
//! the well-formedness of the local resolver's composed read.

use super::*;

/// The 12-hour grammar: `h:mm AM/PM` — no leading zero on the hour,
/// midnight = 12 AM, noon = 12 PM.
#[test]
fn twelve_hour_formatting() {
    let cases = [
        ((0, 0), "12:00 AM"),
        ((0, 5), "12:05 AM"),
        ((5, 15), "5:15 AM"),
        ((11, 59), "11:59 AM"),
        ((12, 0), "12:00 PM"),
        ((12, 30), "12:30 PM"),
        ((13, 0), "1:00 PM"),
        ((17, 15), "5:15 PM"),
        ((23, 59), "11:59 PM"),
    ];
    for ((hour, minute), want) in cases {
        assert_eq!(
            format_wall_clock(hour, minute, false),
            want,
            "{hour}:{minute:02} must read {want}"
        );
    }
}

/// The 24-hour grammar: zero-padded `HH:MM`.
#[test]
fn twenty_four_hour_formatting() {
    let cases = [
        ((0, 0), "00:00"),
        ((0, 5), "00:05"),
        ((5, 15), "05:15"),
        ((12, 0), "12:00"),
        ((17, 15), "17:15"),
        ((23, 59), "23:59"),
    ];
    for ((hour, minute), want) in cases {
        assert_eq!(
            format_wall_clock(hour, minute, true),
            want,
            "{hour}:{minute:02} must read {want}"
        );
    }
}

/// Out-of-range inputs fold into the clock instead of panicking.
#[test]
fn out_of_range_hours_fold_into_the_clock() {
    assert_eq!(format_wall_clock(24, 15, true), "00:15");
    assert_eq!(format_wall_clock(25, 15, false), "1:15 AM");
    assert_eq!(format_wall_clock(17, 75, true), "17:15");
}

/// The honest UTC degrade: pure epoch arithmetic.
#[test]
fn utc_hour_minute_is_epoch_arithmetic() {
    assert_eq!(utc_hour_minute(0), (0, 0));
    assert_eq!(utc_hour_minute(3_661), (1, 1));
    assert_eq!(utc_hour_minute(86_399), (23, 59));
    assert_eq!(utc_hour_minute(86_400), (0, 0));
}

/// The local resolver stays in range, and an epoch beyond `i64::MAX`
/// (no platform `time_t` fit) degrades to the UTC arithmetic instead of
/// panicking.
#[test]
fn local_resolver_stays_in_range_and_degrades_honestly() {
    for epoch in [0, 1_700_000_000, u64::MAX] {
        let (hour, minute) = local_hour_minute(epoch);
        assert!(hour < 24 && minute < 60, "{epoch} → {hour}:{minute}");
    }
    let (hour, minute) = local_hour_minute(u64::MAX);
    assert_eq!(
        (hour, minute),
        utc_hour_minute(u64::MAX),
        "an unfittable epoch must degrade to UTC"
    );
}

/// The composed read stays well-formed in both grammars — the host
/// timezone is whatever the test machine runs, so the grammar (not the
/// value) is the contract: `h:mm AM/PM` with a bare 1-12 hour, or
/// zero-padded `HH:MM`.
#[test]
fn format_local_clock_grammar() {
    for epoch in [0, 1_700_000_000] {
        let s12 = format_local_clock(epoch, false);
        let (rest, suffix) = s12.split_once(' ').expect("12h suffix");
        assert!(
            suffix == "AM" || suffix == "PM",
            "12h read {s12} must carry AM/PM"
        );
        let (h, m) = rest.split_once(':').expect("12h colon");
        let h12: u32 = h.parse().expect("12h hour digits");
        assert!(
            (1..=12).contains(&h12) && !h.starts_with('0'),
            "12h hour {h:?} must be a bare 1-12"
        );
        assert_eq!(m.len(), 2, "12h minutes must be zero-padded: {s12}");

        let s24 = format_local_clock(epoch, true);
        assert_eq!(s24.len(), 5, "24h read {s24} must be HH:MM");
        let (hh, mm) = s24.split_once(':').expect("24h colon");
        assert!(hh.parse::<u32>().unwrap_or(99) < 24, "24h hour: {s24}");
        assert!(mm.parse::<u32>().unwrap_or(99) < 60, "24h minute: {s24}");
    }
}
