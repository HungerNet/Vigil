//! The C ABI of the JNI proxy and the tape (ABI 9, P9_PLAN.md §3, §4.2): what the C++ runtime's taps and
//! the C++ instruments call. Declared in `src/shadow/vigil_rs.h`.
//!
//! * `vigil_rs_jni_*`: the proxy (`wrap` while a recording runs, `wrap_always` for the forwarding test),
//!   the slot table (V1);
//! * `vigil_rs_tape_*`: start and stop a recording, the thread tag, one record of a C++ tap, the text of
//!   a tape (the instruments and `vigil-runtime-harness dump` read it).

use super::proxy;
use super::slots;
use crate::record;
use crate::tape::{self, Value};
use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

/// One value of a C++ tap (`VigilRsTapeValue`). `kind` is a tape value type
/// (`tape::Value::type_code`), or [`RAW_OBJECT`]: a live `jobject` that the recorder turns into its tape
/// identity, as the proxy does for an argument.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsTapeValue {
    pub kind: u8,
    pub bits: u64,
    pub ptr: *const u8,
    pub len: usize,
}

/// A buffer this library owns (`VigilRsTapeBuffer`); freed with [`vigil_rs_tape_buffer_free`].
#[repr(C)]
#[derive(Debug)]
pub struct VigilRsTapeBuffer {
    pub ptr: *mut u8,
    pub len: usize,
}

pub const RAW_OBJECT: u8 = 100;

fn guard<R>(fallback: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// The values of a tap (`values` points to `n` of them, or is null when `n` is 0).
fn tap_values(h: &mut record::Handles, values: *const VigilRsTapeValue, n: usize) -> Vec<Value> {
    if values.is_null() || n == 0 {
        return Vec::new();
    }
    // SAFETY: the caller passes `n` readable values.
    let values = unsafe { std::slice::from_raw_parts(values, n) };
    values
        .iter()
        .map(|v| {
            if v.kind == RAW_OBJECT {
                return h.obj_arg(v.bits as usize);
            }
            let bytes = if v.ptr.is_null() || v.len == 0 {
                &[][..]
            } else {
                // SAFETY: `ptr` is readable for `len` bytes.
                unsafe { std::slice::from_raw_parts(v.ptr, v.len) }
            };
            Value::from_parts(v.kind, v.bits, bytes)
        })
        .collect()
}

/// The proxy for `env` while a recording runs, else `env` itself.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_jni_wrap(env: usize) -> usize {
    guard(env, || if record::active() { proxy::wrap(env) } else { env })
}

/// The proxy for `env`, recording or not (the forwarding test).
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_jni_wrap_always(env: usize) -> usize {
    guard(env, || proxy::wrap(env))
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

/// 1 while a recording runs.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_tape_active() -> i32 {
    i32::from(record::active())
}

/// Tags the calling thread's records (`tape::thread`).
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_tape_set_thread(thread: u8) {
    record::set_thread(thread);
}

/// The start of a C++ tap's call (`values`: its outputs on an outward channel, inputs on an inward one).
///
/// # Safety
/// Pointer arguments are null or valid for the lengths given (C strings NUL-terminated).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_tape_begin(tag: u8, op: u16, values: *const VigilRsTapeValue, n: usize) {
    guard((), || record::begin_with(tag, op, |h| tap_values(h, values, n)))
}

/// The end of a C++ tap's call.
///
/// # Safety
/// Pointer arguments are null or valid for the lengths given (C strings NUL-terminated).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_tape_end(tag: u8, values: *const VigilRsTapeValue, n: usize) {
    guard((), || record::end_with(tag, |h| tap_values(h, values, n)))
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
