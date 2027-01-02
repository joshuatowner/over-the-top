//! W1a: zero-dep local-timezone wall-clock formatting.
//!
//! The top bar's clock reads the host's **local** wall time without
//! pulling a tz-database crate into the tree: Unix resolves through
//! `libc::localtime_r`, Windows through kernel32's `GetLocalTime`. A
//! failing platform call degrades honestly to UTC arithmetic (the epoch's
//! own hour/minute) — never a fabricated timezone.
//!
//! The pure [`format_wall_clock`] core carries the whole grammar
//! (`h:mm AM/PM` for 12-hour, `HH:MM` for 24-hour) so the formatter is
//! unit-testable on every host regardless of its timezone.

/// The epoch's own hour/minute — pure UTC arithmetic, no platform call.
///
/// This is the honest degrade [`local_hour_minute`] falls back to when
/// the platform's local-time resolver fails.
pub fn utc_hour_minute(epoch_secs: u64) -> (u32, u32) {
    (
        ((epoch_secs / 3600) % 24) as u32,
        ((epoch_secs / 60) % 60) as u32,
    )
}

/// The host-local wall-clock hour/minute for `epoch_secs`.
///
/// Unix resolves through `libc::localtime_r`, Windows through
/// `GetLocalTime`; when the platform call fails (or the target has no
/// resolver) the read degrades honestly to [`utc_hour_minute`].
pub fn local_hour_minute(epoch_secs: u64) -> (u32, u32) {
    local_hour_minute_impl(epoch_secs).unwrap_or_else(|| utc_hour_minute(epoch_secs))
}

/// The wall-clock read for `epoch_secs` in the configured format:
/// `h:mm AM/PM` when `clock_24h` is `false`, `HH:MM` when `true`.
pub fn format_local_clock(epoch_secs: u64, clock_24h: bool) -> String {
    let (hour, minute) = local_hour_minute(epoch_secs);
    format_wall_clock(hour, minute, clock_24h)
}

/// The pure 12/24-hour grammar core: one hour/minute pair to a readout
/// string. Out-of-range inputs fold into the clock (`hour % 24`,
/// `minute % 60`) rather than panicking.
///
/// * 12-hour (`clock_24h == false`): `h:mm AM/PM` — no leading zero on
///   the hour, midnight reads `12:xx AM`, noon `12:xx PM`.
/// * 24-hour (`clock_24h == true`): zero-padded `HH:MM`.
pub fn format_wall_clock(hour: u32, minute: u32, clock_24h: bool) -> String {
    let hour = hour % 24;
    let minute = minute % 60;
    if clock_24h {
        format!("{hour:02}:{minute:02}")
    } else {
        let (h12, suffix) = match hour {
            0 => (12, "AM"),
            12 => (12, "PM"),
            h @ 1..=11 => (h, "AM"),
            h => (h - 12, "PM"),
        };
        format!("{h12}:{minute:02} {suffix}")
    }
}

/// Unix: `libc::localtime_r` over the epoch seconds. `None` when the
/// epoch does not fit the platform `time_t` or the resolver fails — the
/// caller degrades to UTC.
#[cfg(unix)]
fn local_hour_minute_impl(epoch_secs: u64) -> Option<(u32, u32)> {
    let secs = i64::try_from(epoch_secs).ok()? as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `secs` is a valid `time_t` and `tm` a valid zeroed `tm`
    // out-param; `localtime_r` is thread-local-safe and only writes `tm`.
    let out = unsafe { libc::localtime_r(&secs, &mut tm) };
    if out.is_null() {
        None
    } else {
        Some((tm.tm_hour as u32, tm.tm_min as u32))
    }
}

/// Windows: kernel32's `GetLocalTime` (the raw-FFI pattern the battery /
/// disk collectors already use — zero new crates). The epoch only feeds
/// the honest UTC fallback; `GetLocalTime` reads the live wall clock.
#[cfg(target_os = "windows")]
fn local_hour_minute_impl(epoch_secs: u64) -> Option<(u32, u32)> {
    let _ = epoch_secs;
    let mut st = win32::SystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    // SAFETY: `st` is a valid out-param; `GetLocalTime` only writes it.
    let ok = unsafe { win32::GetLocalTime(&mut st) } != 0;
    ok.then_some((st.hour as u32, st.minute as u32))
}

/// `SYSTEMTIME` (winbase.h) — only the hour/minute fields matter here.
/// (The codebase camel-cases C struct names — the `SystemPowerStatus`
/// pattern.)
#[cfg(target_os = "windows")]
mod win32 {
    #[repr(C)]
    pub struct SystemTime {
        pub year: u16,
        pub month: u16,
        pub day_of_week: u16,
        pub day: u16,
        pub hour: u16,
        pub minute: u16,
        pub second: u16,
        pub milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        /// Nonzero on success; the out param holds the local time.
        pub fn GetLocalTime(lp_system_time: *mut SystemTime) -> i32;
    }
}

/// Targets without a local-time resolver degrade the whole read to UTC.
#[cfg(not(any(unix, target_os = "windows")))]
fn local_hour_minute_impl(_epoch_secs: u64) -> Option<(u32, u32)> {
    None
}

#[cfg(test)]
mod tests;
