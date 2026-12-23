//! The runtime's calls of the system and its entries from the platform and the JVM: the only module of the crate with
//! unsafe code. Every unsafe block carries a SAFETY comment. What Windows is asked has a counterpart for the systems without it
//! (`elsewhere.rs`, `win_elsewhere.rs`, `http/java.rs`; docs/plans/LINUX_MACOS.md).

#![allow(unsafe_code)]

pub mod engine;
pub mod entries;
pub mod http;
pub mod java;
pub mod services;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "elsewhere.rs")]
mod system;
pub mod ui;
#[cfg_attr(not(windows), path = "win_elsewhere.rs")]
pub mod win;

pub use system::*;

/// The local wall-clock time to the second (what `localtime_s(time(nullptr))` gave the C++ log).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// The C runtime's `struct tm`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tm {
    pub sec: i32,
    pub min: i32,
    pub hour: i32,
    pub mday: i32,
    pub mon: i32,
    pub year: i32,
    pub wday: i32,
    pub yday: i32,
    pub isdst: i32,
}

/// `std::time(nullptr)`: seconds since 1970.
pub fn time_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// `clock::systemEpochMs()`: `duration_cast<milliseconds>(system_clock::now().time_since_epoch())`.
pub fn system_epoch_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}
