//! What the runtime asks the system where there is no Windows (`windows.rs` has the same functions).

use super::{LocalTime, Tm, time_now};
use std::cell::Cell;
use std::ffi::{c_char, c_long};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// A path for log lines: its bytes.
pub fn ansi(path: &Path) -> Vec<u8> {
    path.as_os_str().as_encoded_bytes().to_vec()
}

/// A path as the engine takes it: UTF-16.
pub fn wide(path: &Path) -> Vec<u16> {
    path.to_string_lossy().encode_utf16().collect()
}

/// Where programs keep what belongs to one user.
pub fn local_app_data() -> Option<PathBuf> {
    let home = std::env::home_dir().filter(|h| h.is_absolute());
    if cfg!(target_os = "macos") {
        return Some(home?.join("Library/Application Support"));
    }
    let named = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    named.or_else(|| Some(home?.join(".local/share")))
}

/// The system and its version, or its name alone.
pub fn os_build() -> String {
    let version = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    format!("{} {}", std::env::consts::OS, version.trim()).trim_end().to_owned()
}

/// The process's command line.
pub fn command_line() -> Vec<u16> {
    let all: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    all.join(" ").encode_utf16().collect()
}

/// Nanoseconds on a clock that only goes forward. It starts at a day: whoever keeps 0 for "never" finds it long ago, as on Windows, where
/// this clock starts with the computer.
pub fn steady_ns() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    86_400_000_000_000 + i64::try_from(START.get_or_init(Instant::now).elapsed().as_nanos()).unwrap_or(i64::MAX / 2)
}

/// Milliseconds on that clock.
pub fn tick_count64() -> u64 {
    steady_ns() as u64 / 1_000_000
}

pub fn perf_counter() -> i64 {
    steady_ns()
}

/// How far `perf_counter` goes in a second.
pub fn perf_frequency() -> i64 {
    1_000_000_000
}

/// The C library's `struct tm`, the same on Linux and macOS.
#[repr(C)]
struct CTm {
    fields: Tm,
    from_utc: c_long,
    zone: *const c_char,
}

unsafe extern "C" {
    fn localtime_r(t: *const i64, tm: *mut CTm) -> *mut CTm;
}

pub fn local_tm(t: i64) -> Tm {
    let mut tm = CTm { fields: Tm::default(), from_utc: 0, zone: std::ptr::null() };
    // SAFETY: a `time_t` (64 bits on every system Vigil is built for) to read and a `struct tm` to write.
    let known = !unsafe { localtime_r(&t, &mut tm) }.is_null();
    if known { tm.fields } else { Tm::default() }
}

pub fn local_time() -> LocalTime {
    let t = local_tm(time_now());
    LocalTime {
        year: (t.year + 1900) as u16,
        month: (t.mon + 1) as u16,
        day: t.mday as u16,
        hour: t.hour as u16,
        minute: t.min as u16,
        second: t.sec as u16,
    }
}

/// A number of its own for each thread, never 0.
pub fn current_thread_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    thread_local! {
        static MINE: Cell<u64> = const { Cell::new(0) };
    }
    MINE.with(|mine| {
        if mine.get() == 0 {
            mine.set(NEXT.fetch_add(1, Ordering::Relaxed));
        }
        mine.get()
    })
}

/// Without Windows' resources the library brings its fonts (`parts::interface::set_fonts`).
pub fn font_resource(_id: u16) -> &'static [u8] {
    &[]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_goes_forward_and_never_starts_at_nothing() {
        let (a, b) = (steady_ns(), steady_ns());
        assert!(a >= 86_400_000_000_000 && b >= a);
        assert!(tick_count64() >= 86_400_000);
        let (now, tm) = (local_time(), local_tm(0));
        assert!(now.year >= 2025 && (1..=12).contains(&now.month) && (69..=70).contains(&tm.year));
    }

    #[test]
    fn every_thread_has_its_number() {
        let (mine, other) = (current_thread_id(), std::thread::spawn(current_thread_id).join().unwrap());
        assert!(mine != 0 && other != 0 && mine != other && mine == current_thread_id());
    }
}
