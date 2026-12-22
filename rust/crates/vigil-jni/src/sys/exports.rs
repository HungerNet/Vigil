//! The tape's C functions for the platform's own records (P9_PLAN.md §4.2; ABI 10, P9_COMPLETION_PLAN.md §3),
//! declared in `src/platform/vigil_tape.h`.

use crate::record;
use crate::tape::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// One value of a platform record (`VigilRsTapeValue`). `kind` is a tape value type (`tape::Value::type_code`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsTapeValue {
    pub kind: u8,
    pub bits: u64,
    pub ptr: *const u8,
    pub len: usize,
}

pub(super) fn guard<R>(fallback: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// The values of a record (`values` points to `n` of them, or is null when `n` is 0).
fn tap_values(values: *const VigilRsTapeValue, n: usize) -> Vec<Value> {
    if values.is_null() || n == 0 {
        return Vec::new();
    }
    // SAFETY: the caller passes `n` readable values.
    let values = unsafe { std::slice::from_raw_parts(values, n) };
    values
        .iter()
        .map(|v| {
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

/// The start of a platform record (`values`: its outputs on an outward channel, inputs on an inward one).
///
/// # Safety
/// Pointer arguments are null or valid for the lengths given (C strings NUL-terminated).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_tape_begin(tag: u8, op: u16, values: *const VigilRsTapeValue, n: usize) {
    guard((), || record::begin_with(tag, op, |_| tap_values(values, n)))
}

/// The end of a platform record.
///
/// # Safety
/// Pointer arguments are null or valid for the lengths given (C strings NUL-terminated).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_tape_end(tag: u8, values: *const VigilRsTapeValue, n: usize) {
    guard((), || record::end_with(tag, |_| tap_values(values, n)))
}
