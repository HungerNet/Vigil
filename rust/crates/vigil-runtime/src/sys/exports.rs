//! The runtime's C ABI (ABI 9, P9_PLAN.md §3), declared in `src/shadow/vigil_runtime_abi.h`:
//!
//! * `vigil_rs_log_*`: the one log writer (D10); C++ `core/log` forwards to it in `Vigil.dll`;
//! * `vigil_rs_data_directory`: the data folder with the `VIGIL_DATA_DIR` override (G8).
//!
//! Strings come in as (pointer, length) pairs: paths as UTF-16, log text as bytes. Buffers go out as
//! `VigilRsBuffer`s released with `vigil_rs_buffer_free`. Every function runs under `catch_unwind`; a
//! panic is swallowed (a log line or a folder is not worth ending the game).

use crate::{log, paths};
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use vigil_rs::abi::{VigilRsBuffer, into_buffer};

/// The bytes at `ptr`, or none for a null pointer.
///
/// # Safety
/// `ptr` is null or valid for `len` reads.
unsafe fn bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if ptr.is_null() || len == 0 {
        return &[];
    }
    // SAFETY: the caller's contract.
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

/// The UTF-16 path at `ptr`.
///
/// # Safety
/// `ptr` is null or valid for `len` reads of u16.
pub(super) unsafe fn wide_path(ptr: *const u16, len: usize) -> PathBuf {
    if ptr.is_null() || len == 0 {
        return PathBuf::new();
    }
    // SAFETY: the caller's contract.
    let units = unsafe { std::slice::from_raw_parts(ptr, len) };
    PathBuf::from(OsString::from_wide(units))
}

/// `log::init(dir)` (`dir`: UTF-16, `len` units).
///
/// # Safety
/// `dir` is null or valid for `len` reads.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_log_init(dir: *const u16, len: usize) {
    // SAFETY: the caller's contract, passed on.
    let path = unsafe { wide_path(dir, len) };
    let _ = catch_unwind(AssertUnwindSafe(|| log::init(&path)));
}

/// `log::write(channel, message)`: both as bytes.
///
/// # Safety
/// Each pointer is null or valid for its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_log_write(channel: *const u8, channel_len: usize, message: *const u8, len: usize) {
    // SAFETY: the caller's contract, passed on.
    let (c, m) = unsafe { (bytes(channel, channel_len), bytes(message, len)) };
    if channel.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| log::write(c, m)));
}

/// `log::recent(max)` into `out`: each line as a little-endian u32 length and its bytes, newest last.
/// Returns 0, or -1 when `out` is null or a panic was caught (then `out` is a null buffer).
///
/// # Safety
/// `out` is null or valid for one write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_log_recent(max: usize, out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return -1;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut v = Vec::new();
        for line in log::recent(max) {
            v.extend_from_slice(&u32::try_from(line.len()).unwrap_or(u32::MAX).to_le_bytes());
            v.extend_from_slice(&line);
        }
        v
    }));
    let (buffer, status) = match result {
        Ok(v) => (into_buffer(v), 0),
        Err(_) => (VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 }, -1),
    };
    // SAFETY: `out` is valid for one write.
    unsafe { out.write(buffer) };
    status
}

/// `paths::dataDirectory(fallback)` into `out` as UTF-16LE bytes (no terminator). Returns 0, or -1 when
/// `out` is null or a panic was caught.
///
/// # Safety
/// `fallback` is null or valid for `len` reads; `out` is null or valid for one write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_data_directory(fallback: *const u16, len: usize, out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return -1;
    }
    // SAFETY: the caller's contract, passed on.
    let fallback = unsafe { wide_path(fallback, len) };
    let result = catch_unwind(AssertUnwindSafe(|| {
        paths::data_directory(&fallback).as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect::<Vec<u8>>()
    }));
    let (buffer, status) = match result {
        Ok(v) => (into_buffer(v), 0),
        Err(_) => (VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 }, -1),
    };
    // SAFETY: `out` is valid for one write.
    unsafe { out.write(buffer) };
    status
}
