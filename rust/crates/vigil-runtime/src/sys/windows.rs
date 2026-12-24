//! What the runtime asks Windows: folders, the clock, the command line.

use super::{LocalTime, Tm};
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

/// A path as the C++ runtime's `std::string` held it (`path::string()`: the ANSI code page), for log
/// lines and tape records that must match its bytes.
pub fn ansi(path: &std::path::Path) -> Vec<u8> {
    let wide = wide(path);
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

/// A path as the engine takes it: UTF-16.
pub fn wide(path: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().collect()
}

/// `SHGetKnownFolderPath(FOLDERID_LocalAppData)`; None on failure.
pub fn local_app_data() -> Option<PathBuf> {
    let mut p: *mut u16 = std::ptr::null_mut();
    // SAFETY: `p` receives a CoTaskMem string (freed below, also on failure, as the C++ code did).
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

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryPerformanceCounter(count: *mut i64) -> i32;
    fn QueryPerformanceFrequency(freq: *mut i64) -> i32;
    fn GetTickCount64() -> u64;
}

/// `RTL_OSVERSIONINFOW`.
#[repr(C)]
struct OsVersion {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    service_pack: [u16; 128],
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn RtlGetVersion(out: *mut OsVersion) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetCommandLineW() -> *const u16;
}

/// Windows' version (`major.minor.build`), or nothing when it cannot be read.
pub fn os_build() -> String {
    let size = size_of::<OsVersion>() as u32;
    let mut v = OsVersion { size, major: 0, minor: 0, build: 0, platform: 0, service_pack: [0; 128] };
    // SAFETY: `v` is a writable RTL_OSVERSIONINFOW that names its size.
    if unsafe { RtlGetVersion(&mut v) } != 0 {
        return String::new();
    }
    format!("{}.{}.{}", v.major, v.minor, v.build)
}

/// The process's command line (`GetCommandLineW`), without its terminator.
pub fn command_line() -> Vec<u16> {
    let p = GetCommandLineW();
    if p.is_null() {
        return Vec::new();
    }
    // SAFETY: the process's command line is a NUL-terminated string that lives as long as the process.
    let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
    // SAFETY: `len` units precede the terminator.
    unsafe { std::slice::from_raw_parts(p, len) }.to_vec()
}

unsafe extern "C" {
    fn _localtime64_s(tm: *mut Tm, time: *const i64) -> i32;
}

/// `GetTickCount64`.
pub fn tick_count64() -> u64 {
    // SAFETY: no arguments; cannot fail.
    unsafe { GetTickCount64() }
}

/// `QueryPerformanceCounter`.
pub fn perf_counter() -> i64 {
    let mut v = 0i64;
    // SAFETY: `v` is a valid i64 to write.
    unsafe { QueryPerformanceCounter(&mut v) };
    v
}

/// `QueryPerformanceFrequency`.
pub fn perf_frequency() -> i64 {
    let mut v = 0i64;
    // SAFETY: `v` is a valid i64 to write.
    unsafe { QueryPerformanceFrequency(&mut v) };
    v
}

/// `localtime_s(&tm, &t)`.
pub fn local_tm(t: i64) -> Tm {
    let mut tm = Tm::default();
    // SAFETY: valid pointers for the call; on failure `tm` stays zeroed, as C++'s `std::tm v{}` does.
    unsafe { _localtime64_s(&mut tm, &t) };
    tm
}

/// `std::chrono::steady_clock::now().time_since_epoch().count()` as MSVC's STL computes it: nanoseconds
/// from the performance counter, with the same integer arithmetic.
pub fn steady_ns() -> i64 {
    let (mut freq, mut ctr) = (0i64, 0i64);
    // SAFETY: both are valid i64s to write; the calls cannot fail on Windows XP and later.
    unsafe {
        QueryPerformanceFrequency(&mut freq);
        QueryPerformanceCounter(&mut ctr);
    }
    const TEN_MHZ: i64 = 10_000_000;
    const TWENTY_FOUR_MHZ: i64 = 24_000_000;
    if freq == TEN_MHZ {
        ctr * 100
    } else if freq == TWENTY_FOUR_MHZ {
        let whole = (ctr / TWENTY_FOUR_MHZ) * 1_000_000_000;
        let part = (ctr % TWENTY_FOUR_MHZ) * 125 / 3;
        whole + part
    } else {
        let whole = (ctr / freq) * 1_000_000_000;
        let part = (ctr % freq) * 1_000_000_000 / freq;
        whole + part
    }
}

/// `GetLocalTime`.
pub fn local_time() -> LocalTime {
    let mut st = SystemTime::default();
    // SAFETY: `st` is a valid SYSTEMTIME to write.
    unsafe { GetLocalTime(&mut st) };
    LocalTime { year: st.year, month: st.month, day: st.day, hour: st.hour, minute: st.minute, second: st.second }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetCurrentThreadId() -> u32;
}

/// `GetCurrentThreadId`.
pub fn current_thread_id() -> u64 {
    u64::from(GetCurrentThreadId())
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExA(flags: u32, name: *const u8, module: *mut *mut c_void) -> i32;
    fn FindResourceA(module: *mut c_void, name: *const u8, kind: *const u8) -> *mut c_void;
    fn LoadResource(module: *mut c_void, res: *mut c_void) -> *mut c_void;
    fn SizeofResource(module: *mut c_void, res: *mut c_void) -> u32;
    fn LockResource(data: *mut c_void) -> *const c_void;
}

/// The font `id` (201-204) that the program this code is in holds as a resource; empty when it has none.
pub fn font_resource(id: u16) -> &'static [u8] {
    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;
    const RT_RCDATA: usize = 10;
    let mut module = std::ptr::null_mut();
    let anchor = font_resource as *const u8;
    // SAFETY: the documented calls; MAKEINTRESOURCE ids are passed as integer pointers, and a resource
    // stays mapped, and as it is, for the life of the module, which is that of this code.
    unsafe {
        if GetModuleHandleExA(FROM_ADDRESS | UNCHANGED_REFCOUNT, anchor, &mut module) == 0 {
            return &[];
        }
        let res = FindResourceA(module, usize::from(id) as *const u8, RT_RCDATA as *const u8);
        if res.is_null() {
            return &[];
        }
        let data = LoadResource(module, res);
        let size = SizeofResource(module, res) as usize;
        let ptr = if data.is_null() { std::ptr::null() } else { LockResource(data) };
        if ptr.is_null() { &[] } else { std::slice::from_raw_parts(ptr.cast::<u8>(), size) }
    }
}
