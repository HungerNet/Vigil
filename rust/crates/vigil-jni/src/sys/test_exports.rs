//! What the C++ tests of the JNI layer call (`tests/jni`: the function table against `jni.h`, V1, and the recording
//! proxy's forwarding, V2; P9_PLAN.md §4.1), declared in `tests/jni/vigil_jni_tests.h`. Built only with the feature
//! `cpp-tests`, into `vigil_jni.lib`: `Vigil.dll` has none of it.

use super::{proxy, slots};
use crate::{record, tape};
use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

fn guard<R>(fallback: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// A buffer this library owns (`VigilRsTapeBuffer`); freed with [`vigil_rs_tape_buffer_free`].
#[repr(C)]
#[derive(Debug)]
pub struct VigilRsTapeBuffer {
    pub ptr: *mut u8,
    pub len: usize,
}

/// The proxy for `env` while a recording runs, else `env` itself.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_jni_wrap(env: usize) -> usize {
    guard(env, || if record::active() { proxy::wrap(env) } else { env })
}

/// The real environment behind a proxy (`env` itself otherwise).
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_jni_unwrap(env: usize) -> usize {
    guard(env, || proxy::unwrap(env))
}

/// The table's slot count.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_jni_slot_count() -> i32 {
    slots::SLOT_COUNT as i32
}

/// The slot of a `JNINativeInterface_` member by name, or -1 (V1).
///
/// # Safety
/// Pointer arguments are null or valid for the lengths given (C strings NUL-terminated).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_jni_slot_index(name: *const c_char) -> i32 {
    if name.is_null() {
        return -1;
    }
    // SAFETY: a NUL-terminated name.
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    slots::SLOT_NAMES.iter().position(|n| n.as_bytes() == name).map_or(-1, |i| i as i32)
}

/// Starts a recording to `path` (UTF-16, `len` units) with a JSON header. 0 when it started.
///
/// # Safety
/// Pointer arguments are null or valid for the lengths given (C strings NUL-terminated).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_tape_start(
    path: *const u16,
    len: usize,
    header: *const u8,
    header_len: usize,
    max_bytes: u64,
    max_ms: u64,
) -> i32 {
    guard(-1, || {
        if path.is_null() || len == 0 {
            return 1;
        }
        // SAFETY: `path` is readable for `len` units.
        let units = unsafe { std::slice::from_raw_parts(path, len) };
        let header = if header.is_null() {
            String::new()
        } else {
            // SAFETY: `header` is readable for `header_len` bytes.
            String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(header, header_len) }).into_owned()
        };
        let path = PathBuf::from(String::from_utf16_lossy(units));
        match record::start(&path, &header, max_bytes, max_ms) {
            Ok(()) => 0,
            Err(_) => 2,
        }
    })
}

/// Stops the recording that runs (if any).
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_tape_stop() {
    guard((), || {
        record::stop("stopped");
    })
}

/// The text of a tape (one line per record, `tape::Tape::dump`), or an error line.
///
/// # Safety
/// Pointer arguments are null or valid for the lengths given (C strings NUL-terminated).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_tape_dump(bytes: *const u8, len: usize, out: *mut VigilRsTapeBuffer) -> i32 {
    guard(-1, || {
        if out.is_null() || (bytes.is_null() && len != 0) {
            return 1;
        }
        let data = if len == 0 {
            Vec::new()
        } else {
            // SAFETY: `bytes` is readable for `len` bytes.
            unsafe { std::slice::from_raw_parts(bytes, len) }.to_vec()
        };
        let text = match tape::Tape::parse(data) {
            Ok(t) => t.dump(),
            Err(e) => format!("error: {e}\n"),
        };
        let mut b = text.into_bytes().into_boxed_slice();
        let buf = VigilRsTapeBuffer { ptr: b.as_mut_ptr(), len: b.len() };
        std::mem::forget(b);
        // SAFETY: `out` is writable.
        unsafe { out.write(buf) };
        0
    })
}

/// Frees a buffer from [`vigil_rs_tape_dump`].
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_tape_buffer_free(buf: VigilRsTapeBuffer) {
    if buf.ptr.is_null() {
        return;
    }
    // SAFETY: made by `vigil_rs_tape_dump` from a boxed slice of exactly `len` bytes.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(buf.ptr, buf.len)) });
}
