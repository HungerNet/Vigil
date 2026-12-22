//! The live JNI shadow's entries (ABI 9, P9_PLAN.md §4.3), declared in `src/shadow/vigil_runtime_abi.h`:
//! the C++ runtime calls `vigil_rs_jshadow_step` after each read point with its readout. Every entry runs
//! under `catch_unwind` (the shadow also catches its own panics and stops).

use crate::jshadow::{self, CppSide, Step};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use vigil_jni::jni::Obj;
use vigil_jni::sys::RawJni;
use vigil_jni::sys::exports::VigilRsTapeValue;
use vigil_jni::sys::proxy;
use vigil_jni::tape::Value;
use vigil_rs::abi::{VigilRsBuffer, VigilRsFrame, into_buffer, world_frame};

/// Starts the shadow; `dir` (UTF-16, `len` units) is the data folder. 0 on success.
///
/// # Safety
/// `dir` is readable for `len` units (or null with `len` 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_jshadow_start(dir: *const u16, len: usize) -> i32 {
    let wide: Vec<u16> = if dir.is_null() || len == 0 {
        Vec::new()
    } else {
        // SAFETY: the caller's contract.
        unsafe { std::slice::from_raw_parts(dir, len) }.to_vec()
    };
    let r = catch_unwind(|| {
        use std::os::windows::ffi::OsStringExt;
        jshadow::start(PathBuf::from(std::ffi::OsString::from_wide(&wide)));
    });
    if r.is_ok() { 0 } else { -1 }
}

/// 1 while the shadow compares.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_jshadow_active() -> i32 {
    catch_unwind(jshadow::active).map_or(0, i32::from)
}

/// One step (`jshadow::Step`): the C++ readout in `values` (tape values; a raw object is not allowed),
/// `cpp_ns` its cost. `aux`: S4's `VigilRsFrame` (when sampled), S5's menu screen (a global reference),
/// else null. 1 if equal, 0 if the shadow stopped or is not running.
///
/// # Safety
/// `env` is the calling thread's `JNIEnv*` (or a recording proxy of it) and `mc` a live reference; `values`
/// is readable for `n` values; `aux` as described.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_jshadow_step(
    env: *mut c_void,
    mc: *mut c_void,
    step: u32,
    now: f64,
    cpp_ns: u64,
    values: *const VigilRsTapeValue,
    n: usize,
    aux: *const c_void,
) -> i32 {
    let Some(step) = Step::of(step) else { return 0 };
    if env.is_null() || mc.is_null() {
        return 0;
    }
    let raw: &[VigilRsTapeValue] = if values.is_null() || n == 0 {
        &[]
    } else {
        // SAFETY: the caller's contract.
        unsafe { std::slice::from_raw_parts(values, n) }
    };
    let values: Vec<Value> = raw
        .iter()
        .map(|v| {
            let b = if v.ptr.is_null() || v.len == 0 {
                &[][..]
            } else {
                // SAFETY: `ptr` is readable for `len` bytes (the caller's contract).
                unsafe { std::slice::from_raw_parts(v.ptr, v.len) }
            };
            Value::from_parts(v.kind, v.bits, b)
        })
        .collect();
    let frame = if step == jshadow::Step::Sample && !aux.is_null() {
        // SAFETY: S4's `aux` is a `VigilRsFrame` valid for this call (the caller's contract).
        match unsafe { world_frame(&*aux.cast::<VigilRsFrame>()) } {
            Ok(f) => Some(f),
            Err(_) => return 0,
        }
    } else {
        None
    };
    let menu_screen = if step == jshadow::Step::Screen { Obj(aux as usize) } else { Obj::NULL };
    let r = catch_unwind(AssertUnwindSafe(|| {
        // The real environment: the shadow's calls are never on a tape.
        let real = proxy::unwrap(env as usize);
        // SAFETY: the calling thread's environment, valid for this call.
        let jni = unsafe { RawJni::new(real) };
        let mut g = jshadow::global();
        let Some(s) = g.as_mut() else { return false };
        s.step(&jni, Obj(mc as usize), step, now, cpp_ns, CppSide { values, frame: frame.as_ref(), menu_screen })
    }));
    i32::from(r.unwrap_or(false))
}

/// The Diagnostics row (host query 19): empty if no shadow started, else bool running, string value,
/// string detail (as the interface's wire). 0 on success.
///
/// # Safety
/// `out` is a valid buffer to write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_jshadow_report(out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return -1;
    }
    let bytes = catch_unwind(report).unwrap_or_default();
    // SAFETY: the caller's contract.
    unsafe { *out = into_buffer(bytes) };
    0
}

/// The report's wire bytes (empty when no shadow started).
pub fn report() -> Vec<u8> {
    let g = jshadow::global();
    let Some(s) = g.as_ref() else { return Vec::new() };
    let mut w = vigil_app::wire::Writer::new();
    w.bool(s.phase == jshadow::Phase::Running).bytes(s.value().as_bytes()).bytes(s.detail().as_bytes());
    w.finish()
}
