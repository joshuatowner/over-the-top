//! F6b: the Windows registry reader behind the SYSTEM MODEL and TIMEZONE
//! rows — raw `advapi32` FFI (the `battery/win32.rs` raw-`extern` pattern:
//! no `windows`/`winreg` crate in the tree, zero new deps). User-readable
//! keys only (`HKLM`); every failure degrades to `None`, never fabricated.
//!
//! Windows-only module: the `mod winreg;` declaration in [`super`] is
//! `cfg(target_os = "windows")`-gated, so no item here needs its own gate.

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(
        hKey: *mut std::ffi::c_void,
        subKey: *const u16,
        options: u32,
        samDesired: u32,
        phKey: *mut *mut std::ffi::c_void,
    ) -> i32;
    fn RegQueryValueExW(
        hKey: *mut std::ffi::c_void,
        lpValueName: *const u16,
        lpReserved: *mut u32,
        lpType: *mut u32,
        lpData: *mut u8,
        lpcbData: *mut u32,
    ) -> i32;
    fn RegCloseKey(hKey: *mut std::ffi::c_void) -> i32;
}

/// `ERROR_SUCCESS` (winerror.h).
const ERROR_SUCCESS: i32 = 0;
/// `KEY_READ` (winreg.h) — query + enumerate, no write.
const KEY_READ: u32 = 0x0002_0019;
/// `REG_SZ` — the string value type both callers expect.
const REG_SZ: u32 = 1;
/// Predefined `HKEY_LOCAL_MACHINE` (0x80000002, zero-extended on 64-bit —
/// the `winreg` crate's proven constant).
const HKEY_LOCAL_MACHINE: *mut std::ffi::c_void = 0x8000_0002_usize as *mut std::ffi::c_void;

/// One `REG_SZ` value under `sub_key` of `HKLM`: open → two-pass query
/// (size, then fill) → close; any API failure, non-`REG_SZ` type or
/// blank/undecodable content degrades to `None` (never fabricated).
pub(super) fn reg_string(sub_key: &str, value_name: &str) -> Option<String> {
    let sub_key: Vec<u16> = wide(sub_key);
    let value_name: Vec<u16> = wide(value_name);
    let mut hkey = std::ptr::null_mut();
    let opened =
        unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, sub_key.as_ptr(), 0, KEY_READ, &mut hkey) };
    if opened != ERROR_SUCCESS {
        return None;
    }
    let result = reg_query_string(hkey, value_name.as_ptr());
    unsafe { RegCloseKey(hkey) };
    result
}

/// The two-pass `RegQueryValueExW` fill over an open key: pass 1 sizes
/// the buffer, pass 2 decodes the UTF-16 payload (terminating NULs and
/// unpaired surrogates dropped, blank → `None`).
fn reg_query_string(hkey: *mut std::ffi::c_void, value_name: *const u16) -> Option<String> {
    let mut data_len = 0u32;
    let mut value_type = 0u32;
    let sized = unsafe {
        RegQueryValueExW(
            hkey,
            value_name,
            std::ptr::null_mut(),
            &mut value_type,
            std::ptr::null_mut(),
            &mut data_len,
        )
    };
    if sized != ERROR_SUCCESS || value_type != REG_SZ || data_len == 0 {
        return None;
    }
    let mut buf = vec![0u8; data_len as usize];
    let mut buf_len = data_len;
    let filled = unsafe {
        RegQueryValueExW(
            hkey,
            value_name,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            &mut buf_len,
        )
    };
    if filled != ERROR_SUCCESS {
        return None;
    }
    let decoded: String = std::char::decode_utf16(utf16_units(&buf))
        .filter_map(Result::ok)
        .collect();
    let decoded = decoded.trim().trim_end_matches('\0').trim();
    (!decoded.is_empty()).then(|| decoded.to_string())
}

/// UTF-16 code units of a byte buffer (the registry always answers even
/// lengths; a stray trailing byte is dropped, never misread).
fn utf16_units(buf: &[u8]) -> impl Iterator<Item = u16> + '_ {
    buf.as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
}

/// NUL-terminated UTF-16 encoding of a registry path/value name.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
