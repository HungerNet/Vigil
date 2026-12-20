//! The runtime's Win32 calls and its C ABI (ABI 9, P9_PLAN.md §3): the only module of the crate with
//! unsafe code. Every unsafe block carries a SAFETY comment.

#![allow(unsafe_code)]

pub mod exports;
pub mod http;

use std::ffi::c_void;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

/// FOLDERID_LocalAppData {F1B32785-6FBA-4FCF-9D55-7B8E7F157091}.
const FOLDERID_LOCAL_APP_DATA: Guid =
    Guid(0xF1B3_2785, 0x6FBA, 0x4FCF, [0x9D, 0x55, 0x7B, 0x8E, 0x7F, 0x15, 0x70, 0x91]);

/// `SYSTEMTIME`.
#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: *mut c_void, out: *mut *mut u16) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(p: *mut c_void);
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(out: *mut SystemTime);
    fn WideCharToMultiByte(
        page: u32,
        flags: u32,
        wide: *const u16,
        wide_len: i32,
        out: *mut u8,
        out_len: i32,
        default: *const u8,
        used_default: *mut i32,
    ) -> i32;
}

/// A path as the C++ runtime's `std::string` holds it (`path::string()`: the ANSI code page), for log
/// lines and tape records that must match its bytes.
pub fn ansi(path: &std::path::Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.is_empty() {
        return Vec::new();
    }
    let len = i32::try_from(wide.len()).unwrap_or(i32::MAX);
    // SAFETY: a size query: `wide` is valid for `len` units and no output buffer is given.
    let n = unsafe {
        WideCharToMultiByte(0, 0, wide.as_ptr(), len, std::ptr::null_mut(), 0, std::ptr::null(), std::ptr::null_mut())
    };
    let mut out = vec![0u8; usize::try_from(n).unwrap_or(0)];
    if n > 0 {
        // SAFETY: `out` has room for the `n` bytes the query reported.
        unsafe {
            WideCharToMultiByte(0, 0, wide.as_ptr(), len, out.as_mut_ptr(), n, std::ptr::null(), std::ptr::null_mut())
        };
    }
    out
}

/// `SHGetKnownFolderPath(FOLDERID_LocalAppData)`; None on failure.
pub fn local_app_data() -> Option<PathBuf> {
    let mut p: *mut u16 = std::ptr::null_mut();
    // SAFETY: `p` receives a CoTaskMem string (freed below, also on failure, as the C++ code does).
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_LOCAL_APP_DATA, 0, std::ptr::null_mut(), &mut p) };
    let mut out = None;
    if hr >= 0 && !p.is_null() {
        // SAFETY: on success `p` is a NUL-terminated string.
        let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        // SAFETY: `len` units precede the terminator.
        let wide = unsafe { std::slice::from_raw_parts(p, len) };
        out = Some(PathBuf::from(std::ffi::OsString::from_wide(wide)));
    }
    if !p.is_null() {
        // SAFETY: `p` was allocated by the shell with CoTaskMemAlloc.
        unsafe { CoTaskMemFree(p.cast::<c_void>()) };
    }
    out
}

/// The local wall-clock time to the second (what `localtime_s(time(nullptr))` gives the C++ log).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// `GetLocalTime`.
pub fn local_time() -> LocalTime {
    let mut st = SystemTime::default();
    // SAFETY: `st` is a valid SYSTEMTIME to write.
    unsafe { GetLocalTime(&mut st) };
    LocalTime { year: st.year, month: st.month, day: st.day, hour: st.hour, minute: st.minute, second: st.second }
}
