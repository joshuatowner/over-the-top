//! Shared macOS IOKit / CoreFoundation FFI for the cross-platform
//! collectors (CG4; CG5 reuses this seam for `disk_io`/`net_sockets`).
//!
//! Zero-dep raw `extern` declarations per `XPLAT_COLLECTORS.md` §2/§3 —
//! no `core-foundation`/`mach` crates. Every fact below is pinned
//! against the Apple OSS headers (`apple-oss-distributions/IOKitUser`,
//! `IOStorageFamily/IOMedia.h`) or the vendored `core-foundation-sys`
//! 0.8.7 signatures:
//!
//! - **Ownership:** `*Copy*` functions return +1 references the caller
//!   must [`cf_release`]; `IOServiceGetMatchingServices` *always consumes*
//!   one reference of the matching dictionary (`CF_RELEASES_ARGUMENT` in
//!   `IOKitLib.h`); `IOPSGetPowerSourceDescription` returns a dictionary
//!   **owned by the blob — do NOT release it** (Apple docs).
//! - **Linking:** `#[link(kind = "framework")]` for both frameworks
//!   (the `sysinfo` 0.40 precedent).
//! - **Main port:** `kIOMainPortDefault`/`kIOMasterPortDefault` is
//!   `MACH_PORT_NULL` (0) — "pass kIOMainPortDefault to look up the
//!   default main port" (`IOKitLib.h`).
//!
//! The module is declared `cfg(target_os = "macos")` in `lib.rs`, so
//! Linux/Windows builds never see any of it.

use std::ffi::{c_char, c_void, CStr};

// --- Foundation types (pinned: core-foundation-sys 0.8.7 / CF headers) ---

pub(crate) type CFTypeRef = *const c_void;
pub(crate) type CFStringRef = *const c_void;
pub(crate) type CFArrayRef = *const c_void;
pub(crate) type CFDictionaryRef = *const c_void;
pub(crate) type CFMutableDictionaryRef = *mut c_void;
pub(crate) type CFNumberRef = *const c_void;
pub(crate) type CFBooleanRef = *const c_void;
pub(crate) type CFAllocatorRef = *const c_void;
/// `CFIndex` is `isize` on every supported Apple target (LP64).
pub(crate) type CFIndex = isize;
/// `CFNumberGetValue` target type: signed 64-bit widening read.
const CF_NUMBER_SINT64: CFIndex = 4; // kCFNumberSInt64Type
const CF_ENCODING_UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8

// --- IOKit types (mach ports are 32-bit handles on macOS) ---

pub(crate) type IOObject = u32; // io_object_t / io_iterator_t / io_registry_entry_t
type KernReturn = i32;
const KERN_SUCCESS: KernReturn = 0;
const IO_SERVICE_PLANE: &std::ffi::CStr = c"IOService";
const IO_MAIN_PORT_DEFAULT: u32 = 0; // kIOMainPortDefault == MACH_PORT_NULL

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    /// +1 matching dictionary; `IOServiceGetMatchingServices` consumes it.
    fn IOServiceMatching(name: *const c_char) -> CFMutableDictionaryRef;
    /// Consumes one reference of `matching` even on failure; on success
    /// `existing` receives an iterator the caller must release.
    fn IOServiceGetMatchingServices(
        main_port: u32,
        matching: CFDictionaryRef,
        existing: *mut IOObject,
    ) -> KernReturn;
    /// 0 = iteration exhausted.
    fn IOIteratorNext(iterator: IOObject) -> IOObject;
    fn IOObjectRelease(object: IOObject) -> KernReturn;
    /// `properties` receives a +1 snapshot dictionary (caller releases).
    fn IORegistryEntryCreateCFProperties(
        entry: IOObject,
        properties: *mut CFMutableDictionaryRef,
        allocator: CFAllocatorRef,
        options: u32,
    ) -> KernReturn;
    /// `parent` receives a +1 handle (caller releases).
    fn IORegistryEntryGetParentEntry(
        entry: IOObject,
        plane: *const c_char,
        parent: *mut IOObject,
    ) -> KernReturn;
    /// OSDynamicCast test against a class name (subclasses included).
    fn IOObjectConformsTo(object: IOObject, class_name: *const c_char) -> u8;

    // IOPowerSources (same framework; ps.subproj/IOPowerSources.h).
    /// +1 opaque blob; NULL on error.
    pub(crate) fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
    /// +1 array of power-source handles.
    pub(crate) fn IOPSCopyPowerSourcesList(blob: CFTypeRef) -> CFArrayRef;
    /// Dictionary **owned by the blob — never release the result**.
    pub(crate) fn IOPSGetPowerSourceDescription(
        blob: CFTypeRef,
        source: CFTypeRef,
    ) -> CFDictionaryRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFArrayGetCount(array: CFArrayRef) -> CFIndex;
    /// Unretained element handle.
    fn CFArrayGetValueAtIndex(array: CFArrayRef, idx: CFIndex) -> CFTypeRef;
    /// Unretained value (NULL when the key is absent).
    fn CFDictionaryGetValue(dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
    /// +1 string (caller releases).
    fn CFStringCreateWithCString(
        allocator: CFAllocatorRef,
        c_str: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFStringGetLength(string: CFStringRef) -> CFIndex;
    fn CFStringGetCString(
        string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: CFIndex,
        encoding: u32,
    ) -> u8;
    fn CFNumberGetValue(number: CFNumberRef, the_type: CFIndex, value_ptr: *mut c_void) -> u8;
    static kCFAllocatorDefault: CFAllocatorRef;
    /// CFBoolean is two singleton objects — pointer equality is the safe
    /// "is this a true boolean?" test (no type-id round trip).
    static kCFBooleanTrue: CFBooleanRef;
}

/// Release a +1 CF reference (no-op on NULL).
pub(crate) fn cf_release(cf: CFTypeRef) {
    if !cf.is_null() {
        unsafe { CFRelease(cf) };
    }
}

/// CFString → owned `String`; missing/empty/unconvertible → `None`.
/// Buffer sized from the UTF-16 length (4 bytes/unit is a safe UTF-8
/// bound; surrogate pairs decode to ≤ 4 bytes per two units).
pub(crate) fn cf_string_to_string(string: CFStringRef) -> Option<String> {
    if string.is_null() {
        return None;
    }
    unsafe {
        let units = CFStringGetLength(string).max(0) as usize;
        let buffer_len = units.saturating_mul(4).saturating_add(1).max(8);
        let mut buffer = vec![0_u8; buffer_len];
        let ok = CFStringGetCString(
            string,
            buffer.as_mut_ptr().cast(),
            buffer_len as CFIndex,
            CF_ENCODING_UTF8,
        );
        if ok == 0 {
            return None;
        }
        let text = CStr::from_bytes_until_nul(&buffer).ok()?.to_string_lossy();
        (!text.is_empty()).then(|| text.into_owned())
    }
}

/// One `CFDictionaryGetValue` lookup behind a `&str` key. `pub(crate)`
/// for CG5's nested-dictionary reads (the `IOBlockStorageDriver`
/// "Statistics" sub-dict); the value is unretained (owned by `dict`).
pub(crate) fn cf_dict_value(dict: CFDictionaryRef, key: &str) -> Option<CFTypeRef> {
    if dict.is_null() {
        return None;
    }
    let c_key = unsafe {
        let c_str = std::ffi::CString::new(key).ok()?;
        let cf_key =
            CFStringCreateWithCString(kCFAllocatorDefault, c_str.as_ptr(), CF_ENCODING_UTF8);
        if cf_key.is_null() {
            return None;
        }
        let value = CFDictionaryGetValue(dict, cf_key);
        CFRelease(cf_key);
        value
    };
    (!c_key.is_null()).then_some(c_key)
}

/// String-typed dictionary field (`None` when absent or not a string).
pub(crate) fn cf_dict_string(dict: CFDictionaryRef, key: &str) -> Option<String> {
    cf_string_to_string(cf_dict_value(dict, key)? as CFStringRef)
}

/// Signed-integer dictionary field, widened via `kCFNumberSInt64Type`
/// (CF converts between integer number types on read).
pub(crate) fn cf_dict_i64(dict: CFDictionaryRef, key: &str) -> Option<i64> {
    let value = cf_dict_value(dict, key)?;
    let mut out: i64 = 0;
    let ok = unsafe {
        CFNumberGetValue(
            value.cast(),
            CF_NUMBER_SINT64,
            std::ptr::addr_of_mut!(out).cast::<c_void>(),
        )
    };
    (ok != 0).then_some(out)
}

/// Boolean dictionary field: `None` when absent or not the `kCFBooleanTrue`
/// singleton (a non-boolean value is "unknown", never a guessed `false`).
pub(crate) fn cf_dict_bool(dict: CFDictionaryRef, key: &str) -> Option<bool> {
    let value = cf_dict_value(dict, key)?;
    let is_true = unsafe { value == kCFBooleanTrue };
    is_true.then_some(true)
}

/// RAII over an `IOServiceGetMatchingServices` iterator: releases the
/// iterator on drop and yields live entry handles (caller releases each).
pub(crate) struct ServiceIterator {
    iterator: IOObject,
}

impl ServiceIterator {
    /// Matching iterator over every service of `class_name` (subclasses
    /// included); `None` when the registry lookup fails outright.
    pub(crate) fn new(class_name: &str) -> Option<Self> {
        let Ok(c_name) = std::ffi::CString::new(class_name) else {
            return None;
        };
        let mut iterator: IOObject = 0;
        let ok = unsafe {
            let matching = IOServiceMatching(c_name.as_ptr());
            if matching.is_null() {
                return None;
            }
            // The dictionary's one reference is always consumed here.
            IOServiceGetMatchingServices(IO_MAIN_PORT_DEFAULT, matching, &mut iterator)
                == KERN_SUCCESS
        };
        ok.then_some(Self { iterator })
    }
}

impl Iterator for ServiceIterator {
    type Item = IOObject;

    fn next(&mut self) -> Option<IOObject> {
        let entry = unsafe { IOIteratorNext(self.iterator) };
        (entry != 0).then_some(entry)
    }
}

impl Drop for ServiceIterator {
    fn drop(&mut self) {
        unsafe { IOObjectRelease(self.iterator) };
    }
}

/// Release one registry-entry/iterator handle (the +1 side of
/// `IOIteratorNext` / `IORegistryEntryGetParentEntry` / the matching
/// iterator).
pub(crate) fn io_object_release(object: IOObject) {
    unsafe { IOObjectRelease(object) };
}

/// First parent of `entry` in the IOService plane (+1 — caller releases);
/// `None` at the root or on lookup failure.
pub(crate) fn io_parent_of(entry: IOObject) -> Option<IOObject> {
    let mut parent: IOObject = 0;
    let ok = unsafe {
        IORegistryEntryGetParentEntry(entry, IO_SERVICE_PLANE.as_ptr(), &mut parent) == KERN_SUCCESS
    };
    ok.then_some(parent).filter(|&p| p != 0)
}

/// +1 CF-property snapshot of one registry entry; `None` on failure
/// (caller releases the dictionary via [`cf_release`]).
pub(crate) fn io_entry_properties(entry: IOObject) -> Option<CFDictionaryRef> {
    let mut properties: CFMutableDictionaryRef = std::ptr::null_mut();
    let ok = unsafe {
        IORegistryEntryCreateCFProperties(
            entry,
            &mut properties,
            kCFAllocatorDefault,
            0, // no recursive/parent iteration — object-local properties only
        ) == KERN_SUCCESS
    };
    ok.then_some(properties as CFDictionaryRef)
}

/// Whether `entry` dynamically casts to `class_name` (subclasses count).
pub(crate) fn io_conforms_to(entry: IOObject, class_name: &str) -> bool {
    let Ok(c_name) = std::ffi::CString::new(class_name) else {
        return false;
    };
    unsafe { IOObjectConformsTo(entry, c_name.as_ptr()) != 0 }
}

/// RAII over one `IOPSCopyPowerSourcesInfo` snapshot: owns the +1 blob
/// and +1 source list (both released on drop) and hands out each
/// source's description dictionary, which is **owned by the blob and
/// must never be released** (Apple docs; signatures + ownership
/// re-verified 2026-12-30 against `IOPowerSources.h` — *"NOT release
/// the returned CFDictionary - it will be released as part of the
/// CFTypeRef returned by IOPSCopyPowerSourcesInfo()"*; the two `Copy`
/// functions' +1 returns are what this guard releases).
pub(crate) struct IopsSnapshot {
    blob: CFTypeRef,
    list: CFArrayRef,
}

impl IopsSnapshot {
    /// Acquire the snapshot + source list; `None` when either FFI step
    /// fails (no power-source information at all → the collector hides).
    pub(crate) fn acquire() -> Option<Self> {
        unsafe {
            let blob = IOPSCopyPowerSourcesInfo();
            if blob.is_null() {
                return None;
            }
            let list = IOPSCopyPowerSourcesList(blob);
            if list.is_null() {
                CFRelease(blob);
                return None;
            }
            Some(Self { blob, list })
        }
    }

    /// Unretained description dictionaries — valid while `self` lives,
    /// never released by the caller. Empty when the list is empty.
    pub(crate) fn descriptions(&self) -> Vec<CFDictionaryRef> {
        let mut descriptions = Vec::new();
        if self.list.is_null() {
            return descriptions;
        }
        let count = unsafe { CFArrayGetCount(self.list) }.max(0) as usize;
        for index in 0..count {
            let source = unsafe { CFArrayGetValueAtIndex(self.list, index as CFIndex) };
            if source.is_null() {
                continue;
            }
            let description = unsafe { IOPSGetPowerSourceDescription(self.blob, source) };
            if !description.is_null() {
                descriptions.push(description);
            }
        }
        descriptions
    }
}

impl Drop for IopsSnapshot {
    fn drop(&mut self) {
        cf_release(self.list);
        cf_release(self.blob);
    }
}
