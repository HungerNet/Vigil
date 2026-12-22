//! What the C interface's entries share (ABI 10, P9_COMPLETION_PLAN.md §3; `src/platform/vigil_runtime_abi.h`), and
//! the platform's log lines. Strings come in as (pointer, length) pairs: paths as UTF-16, log text as bytes.

use crate::log;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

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
