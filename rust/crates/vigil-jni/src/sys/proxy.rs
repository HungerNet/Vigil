//! The recording JNI proxy (P9_PLAN.md §3, §4.1, §4.2): a `JNIEnv` whose function table forwards every
//! call to the real JVM unchanged and records it on the tape. Both runtimes use it while a recording
//! runs (the C++ runtime's entries wrap their `JNIEnv*`; the Rust runtime calls through it), so one
//! recorder writes both kinds of tapes. It makes no JNI call of its own.
//!
//! The C++ convenience calls arrive through the `…V` functions with a `va_list`. On x64 Windows a
//! `va_list` is a pointer to 8-byte slots, one per argument, with C's default promotions: `jboolean`,
//! `jbyte`, `jchar` and `jshort` were promoted to `int`, `jfloat` to `double`. The proxy decodes them by the
//! method's signature (learned from `GetMethodID`/`GetStaticMethodID`, which is why recording starts at
//! DLL load: G11) and forwards the same `va_list` to the real function. Rust calls the `…A` functions
//! (a `jvalue` array), recorded the same way: the tape cannot tell the two apart.
//!
//! The 43 functions Vigil uses are recorded; every other slot forwards to the JVM's own function.
//! The one exception to "unchanged" is the probe's planted failures (`plant`), off everywhere else.

use super::{P, RawEnv, slots};
use crate::ops::jni as op;
use crate::plant::{self, Fault};
use crate::record::{self, Handles};
use crate::tape::{Value, tag};
use slots::idx;
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_void};
use std::sync::Mutex;

/// A proxy `JNIEnv`: its table, and the thread's real environment.
#[repr(C)]
struct ProxyEnv {
    functions: *const usize,
    real: RawEnv,
    table: Box<[usize; slots::SLOT_COUNT]>,
}

/// The slots copied from the JVM's table: every slot before `IsVirtualThread`, which JDK 19 added. Java 8-18
/// JVMs (Lunar Client runs Java 17) have no such slot, so reading it would read past their table; Vigil never
/// calls it, and the proxy leaves it null.
pub const COPIED_SLOTS: usize = slots::idx::IsVirtualThread;

static PROXIES: Mutex<Option<HashMap<RawEnv, usize>>> = Mutex::new(None);

/// The proxy for `real` (made once per real environment, i.e. per thread, and kept for the process).
pub fn wrap(real: RawEnv) -> RawEnv {
    if real == 0 {
        return 0;
    }
    let mut guard = PROXIES.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    if map.values().any(|&p| p == real) {
        return real; // already a proxy
    }
    if let Some(&p) = map.get(&real) {
        return p;
    }
    // SAFETY: `real` is a live JNIEnv*: its first member points to the JVM's function table, which has at
    // least COPIED_SLOTS entries on every JVM Vigil supports (see COPIED_SLOTS).
    let real_table = unsafe { *(real as *const *const usize) };
    let mut table = Box::new([0usize; slots::SLOT_COUNT]);
    for (i, slot) in table.iter_mut().enumerate().take(COPIED_SLOTS) {
        // SAFETY: as above; i < COPIED_SLOTS.
        *slot = unsafe { *real_table.add(i) };
    }
    install(&mut table);
    let mut env = Box::new(ProxyEnv { functions: std::ptr::null(), real, table });
    env.functions = env.table.as_ptr();
    let p = Box::into_raw(env) as usize;
    map.insert(real, p);
    p
}

/// The real environment behind `env` (itself if it is not a proxy).
pub fn unwrap(env: RawEnv) -> RawEnv {
    let guard = PROXIES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(map) = guard.as_ref()
        && map.values().any(|&p| p == env)
    {
        // SAFETY: `env` is one of the proxies made by `wrap` (never freed).
        return unsafe { (*(env as *const ProxyEnv)).real };
    }
    env
}

#[inline]
fn real(env: RawEnv) -> RawEnv {
    // SAFETY: the JVM passes back the proxy pointer it was called with; proxies live for the process.
    unsafe { (*(env as *const ProxyEnv)).real }
}

/// The real function in slot `i` (the JVM's table, through the real environment).
#[inline]
fn real_fn(env: RawEnv, i: usize) -> *const c_void {
    // SAFETY: see `super::slot`.
    unsafe { super::slot(real(env), i) }
}

macro_rules! real {
    ($env:expr, $i:expr, fn($($a:ty),*) -> $r:ty) => {{
        // SAFETY: slot $i has exactly this signature (jni.h).
        unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn(RawEnv, $($a),*) -> $r>(real_fn($env, $i)) }
    }};
}

fn cbytes(p: *const c_char) -> Value {
    if p.is_null() {
        return Value::Void;
    }
    // SAFETY: JNI string arguments are NUL-terminated.
    Value::Bytes(unsafe { CStr::from_ptr(p) }.to_bytes().to_vec())
}

/// Decodes one argument from a `va_list` slot (promoted) or a `jvalue`.
fn decode_arg(h: &mut Handles, t: u8, raw: u64, from_va: bool) -> Value {
    match t {
        b'Z' => Value::Bool((raw as u8) != 0),
        b'B' => Value::Byte(raw as u8 as i8),
        b'C' => Value::Char(raw as u16),
        b'S' => Value::Short(raw as u16 as i16),
        b'I' => Value::Int(raw as u32 as i32),
        b'J' => Value::Long(raw as i64),
        b'F' => {
            if from_va {
                Value::f32(f64::from_bits(raw) as f32)
            } else {
                Value::Float(raw as u32)
            }
        }
        b'D' => Value::Double(raw),
        _ => h.obj_arg(raw as usize),
    }
}

/// The values of a call: target, method, then each argument by the method's signature.
fn call_values(h: &mut Handles, target: usize, mid: usize, args: *const u64, from_va: bool) -> Vec<Value> {
    let mut v = vec![h.obj_arg(target), h.mid(mid)];
    match h.signature(mid).map(|s| s.0.clone()) {
        Some(params) => {
            for (i, t) in params.iter().enumerate() {
                // SAFETY: the caller passed one 8-byte slot (va_list) or jvalue per parameter.
                let raw = unsafe { *args.add(i) };
                v.push(decode_arg(h, *t, raw, from_va));
            }
        }
        None => v.push(Value::str("?unknown-signature")),
    }
    v
}

fn ret_value(h: &mut Handles, t: u8, raw: u64) -> Value {
    match t {
        b'L' => h.obj_ret(raw as usize),
        b'V' => Value::Void,
        _ => decode_arg(h, t, raw, false),
    }
}

// ── Planted failures ─────────────────────────────────────────────────────────────────────────────

/// The failure planted at this call (`plant`), never while an exception is already pending. A `Throw` is
/// raised here; the caller then returns 0 without calling the JVM.
fn planted(env: RawEnv, code: u16, member: usize, nullable: bool) -> Option<Fault> {
    let fault = plant::next(code, member, nullable)?;
    let pending = real!(env, idx::ExceptionCheck, fn() -> u8);
    // SAFETY: slot ExceptionCheck, on the calling thread's real environment.
    if unsafe { pending(real(env)) } != 0 {
        return None;
    }
    if fault == Fault::Throw {
        let find = real!(env, idx::FindClass, fn(*const c_char) -> usize);
        let throw = real!(env, idx::ThrowNew, fn(usize, *const c_char) -> i32);
        // SAFETY: as above, no exception pending; a bootstrap class and NUL-terminated strings.
        unsafe {
            let class = find(real(env), c"java/lang/RuntimeException".as_ptr());
            throw(real(env), class, c"planted by the probe".as_ptr());
        }
    }
    Some(fault)
}

/// A field read planted as null (it cannot throw: a planted `Throw` is ignored).
fn planted_null(env: RawEnv, code: u16, member: usize) -> bool {
    plant::next(code, member, true).is_some() && {
        let pending = real!(env, idx::ExceptionCheck, fn() -> u8);
        // SAFETY: slot ExceptionCheck, on the calling thread's real environment.
        unsafe { pending(real(env)) == 0 }
    }
}

/// Drops the object of a call planted as null: the runtime never sees the reference.
fn drop_object(env: RawEnv, obj: usize) {
    let delete = real!(env, idx::DeleteLocalRef, fn(usize) -> ());
    // SAFETY: `obj` is null or the local reference the JVM just returned on this thread.
    unsafe { delete(real(env), obj) };
}

// ── Lookups ──────────────────────────────────────────────────────────────────────────────────────

unsafe extern "system" fn find_class(env: RawEnv, name: *const c_char) -> usize {
    record::begin_with(tag::JNI, op::FIND_CLASS, |_| vec![cbytes(name)]);
    let r = real!(env, idx::FindClass, fn(*const c_char) -> usize);
    // SAFETY: forwarded unchanged to the JVM.
    let out = unsafe { r(real(env), name) };
    record::end_with(tag::JNI, |h| vec![h.obj_ret(out)]);
    out
}

unsafe extern "system" fn get_object_class(env: RawEnv, obj: usize) -> usize {
    record::begin_with(tag::JNI, op::GET_OBJECT_CLASS, |h| vec![h.obj_arg(obj)]);
    let r = real!(env, idx::GetObjectClass, fn(usize) -> usize);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), obj) };
    record::end_with(tag::JNI, |h| vec![h.obj_ret(out)]);
    out
}

fn member_id(
    env: RawEnv,
    slot: usize,
    code: u16,
    cls: usize,
    name: *const c_char,
    sig: *const c_char,
    method: bool,
) -> usize {
    record::begin_with(tag::JNI, code, |h| vec![h.obj_arg(cls), cbytes(name), cbytes(sig)]);
    let r = real!(env, slot, fn(usize, *const c_char, *const c_char) -> usize);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), cls, name, sig) };
    record::end_with(tag::JNI, |h| {
        if method {
            if !sig.is_null() {
                // SAFETY: NUL-terminated signature.
                h.note_signature(out, unsafe { CStr::from_ptr(sig) }.to_bytes());
            }
            vec![h.mid(out)]
        } else {
            vec![h.fid(out)]
        }
    });
    out
}

unsafe extern "system" fn get_method_id(env: RawEnv, cls: usize, name: *const c_char, sig: *const c_char) -> usize {
    member_id(env, idx::GetMethodID, op::GET_METHOD_ID, cls, name, sig, true)
}
unsafe extern "system" fn get_static_method_id(
    env: RawEnv,
    cls: usize,
    name: *const c_char,
    sig: *const c_char,
) -> usize {
    member_id(env, idx::GetStaticMethodID, op::GET_STATIC_METHOD_ID, cls, name, sig, true)
}
unsafe extern "system" fn get_field_id(env: RawEnv, cls: usize, name: *const c_char, sig: *const c_char) -> usize {
    member_id(env, idx::GetFieldID, op::GET_FIELD_ID, cls, name, sig, false)
}
unsafe extern "system" fn get_static_field_id(
    env: RawEnv,
    cls: usize,
    name: *const c_char,
    sig: *const c_char,
) -> usize {
    member_id(env, idx::GetStaticFieldID, op::GET_STATIC_FIELD_ID, cls, name, sig, false)
}

// ── Calls (V and A) ──────────────────────────────────────────────────────────────────────────────

/// `$call`'s result, unless a failure is planted at it. `NewObject` never gives null without an exception.
macro_rules! failing {
    ($env:expr, $code:expr, $member:expr, $ret:expr, $rty:ty, $to_raw:expr, $call:expr) => {
        match planted($env, $code, $member, $ret == b'L' && $code != op::NEW_OBJECT) {
            None => $call,
            Some(Fault::Throw) => <$rty>::default(),
            Some(Fault::Null) => {
                #[allow(clippy::redundant_closure_call)]
                let dropped: u64 = ($to_raw)($call);
                drop_object($env, dropped as usize);
                <$rty>::default()
            }
        }
    };
}

/// One `Call…Method` family: records with the decoded arguments, forwards, records the result.
/// `ret` is the JNI return type (`L`, `Z`, `I`, `F`, `D`, `V`); the forwarded function returns its value
/// in an integer or floating register, so each family has its own forwarders below.
macro_rules! call_family {
    ($v:ident, $a:ident, $code:expr, $slot_v:expr, $slot_a:expr, $rty:ty, $ret:expr, $to_raw:expr) => {
        unsafe extern "system" fn $v(env: RawEnv, target: usize, mid: usize, args: P) -> $rty {
            record::begin_with(tag::JNI, $code, |h| call_values(h, target, mid, args as *const u64, true));
            let r = real!(env, $slot_v, fn(usize, usize, P) -> $rty);
            // SAFETY: forwarded unchanged (the same va_list; decoding only read it).
            let out = failing!(env, $code, mid, $ret, $rty, $to_raw, unsafe { r(real(env), target, mid, args) });
            #[allow(clippy::redundant_closure_call)]
            let raw: u64 = ($to_raw)(out);
            record::end_with(tag::JNI, |h| vec![ret_value(h, $ret, raw)]);
            out
        }
        unsafe extern "system" fn $a(env: RawEnv, target: usize, mid: usize, args: *const u64) -> $rty {
            record::begin_with(tag::JNI, $code, |h| call_values(h, target, mid, args, false));
            let r = real!(env, $slot_a, fn(usize, usize, *const u64) -> $rty);
            // SAFETY: forwarded unchanged.
            let out = failing!(env, $code, mid, $ret, $rty, $to_raw, unsafe { r(real(env), target, mid, args) });
            #[allow(clippy::redundant_closure_call)]
            let raw: u64 = ($to_raw)(out);
            record::end_with(tag::JNI, |h| vec![ret_value(h, $ret, raw)]);
            out
        }
    };
}

call_family!(
    call_object_v,
    call_object_a,
    op::CALL_OBJECT_METHOD,
    idx::CallObjectMethodV,
    idx::CallObjectMethodA,
    usize,
    b'L',
    |o: usize| o as u64
);
call_family!(
    call_boolean_v,
    call_boolean_a,
    op::CALL_BOOLEAN_METHOD,
    idx::CallBooleanMethodV,
    idx::CallBooleanMethodA,
    u8,
    b'Z',
    |o: u8| u64::from(o)
);
call_family!(
    call_int_v,
    call_int_a,
    op::CALL_INT_METHOD,
    idx::CallIntMethodV,
    idx::CallIntMethodA,
    i32,
    b'I',
    |o: i32| u64::from(o as u32)
);
call_family!(
    call_float_v,
    call_float_a,
    op::CALL_FLOAT_METHOD,
    idx::CallFloatMethodV,
    idx::CallFloatMethodA,
    f32,
    b'F',
    |o: f32| u64::from(o.to_bits())
);
call_family!(
    call_double_v,
    call_double_a,
    op::CALL_DOUBLE_METHOD,
    idx::CallDoubleMethodV,
    idx::CallDoubleMethodA,
    f64,
    b'D',
    |o: f64| o.to_bits()
);
call_family!(
    call_void_v,
    call_void_a,
    op::CALL_VOID_METHOD,
    idx::CallVoidMethodV,
    idx::CallVoidMethodA,
    (),
    b'V',
    |_o: ()| 0u64
);
call_family!(
    call_static_object_v,
    call_static_object_a,
    op::CALL_STATIC_OBJECT_METHOD,
    idx::CallStaticObjectMethodV,
    idx::CallStaticObjectMethodA,
    usize,
    b'L',
    |o: usize| o as u64
);
call_family!(
    call_static_int_v,
    call_static_int_a,
    op::CALL_STATIC_INT_METHOD,
    idx::CallStaticIntMethodV,
    idx::CallStaticIntMethodA,
    i32,
    b'I',
    |o: i32| u64::from(o as u32)
);
call_family!(
    call_static_void_v,
    call_static_void_a,
    op::CALL_STATIC_VOID_METHOD,
    idx::CallStaticVoidMethodV,
    idx::CallStaticVoidMethodA,
    (),
    b'V',
    |_o: ()| 0u64
);
call_family!(new_object_v, new_object_a, op::NEW_OBJECT, idx::NewObjectV, idx::NewObjectA, usize, b'L', |o: usize| o
    as u64);

// ── Fields ───────────────────────────────────────────────────────────────────────────────────────

macro_rules! get_field {
    ($name:ident, $code:expr, $slot:expr, $rty:ty, $ret:expr, $to_raw:expr) => {
        unsafe extern "system" fn $name(env: RawEnv, obj: usize, fid: usize) -> $rty {
            record::begin_with(tag::JNI, $code, |h| vec![h.obj_arg(obj), h.fid(fid)]);
            let r = real!(env, $slot, fn(usize, usize) -> $rty);
            // SAFETY: forwarded unchanged.
            let out = unsafe { r(real(env), obj, fid) };
            // A field read cannot throw; only an object field is ever planted, as null.
            let out = if $ret == b'L' && planted_null(env, $code, fid) {
                #[allow(clippy::redundant_closure_call)]
                let dropped: u64 = ($to_raw)(out);
                drop_object(env, dropped as usize);
                <$rty>::default()
            } else {
                out
            };
            #[allow(clippy::redundant_closure_call)]
            let raw: u64 = ($to_raw)(out);
            record::end_with(tag::JNI, |h| vec![ret_value(h, $ret, raw)]);
            out
        }
    };
}

get_field!(get_object_field, op::GET_OBJECT_FIELD, idx::GetObjectField, usize, b'L', |o: usize| o as u64);
get_field!(get_boolean_field, op::GET_BOOLEAN_FIELD, idx::GetBooleanField, u8, b'Z', |o: u8| u64::from(o));
get_field!(get_int_field, op::GET_INT_FIELD, idx::GetIntField, i32, b'I', |o: i32| u64::from(o as u32));
get_field!(get_float_field, op::GET_FLOAT_FIELD, idx::GetFloatField, f32, b'F', |o: f32| u64::from(o.to_bits()));
get_field!(get_double_field, op::GET_DOUBLE_FIELD, idx::GetDoubleField, f64, b'D', |o: f64| o.to_bits());
get_field!(get_static_object_field, op::GET_STATIC_OBJECT_FIELD, idx::GetStaticObjectField, usize, b'L', |o: usize| o
    as u64);

unsafe extern "system" fn set_object_field(env: RawEnv, obj: usize, fid: usize, value: usize) {
    record::begin_with(tag::JNI, op::SET_OBJECT_FIELD, |h| vec![h.obj_arg(obj), h.fid(fid), h.obj_arg(value)]);
    let r = real!(env, idx::SetObjectField, fn(usize, usize, usize) -> ());
    // SAFETY: forwarded unchanged.
    unsafe { r(real(env), obj, fid, value) };
    record::end_with(tag::JNI, |_| vec![]);
}

// ── References ───────────────────────────────────────────────────────────────────────────────────

macro_rules! ref_new {
    ($name:ident, $code:expr, $slot:expr) => {
        unsafe extern "system" fn $name(env: RawEnv, obj: usize) -> usize {
            record::begin_with(tag::JNI, $code, |h| vec![h.obj_arg(obj)]);
            let r = real!(env, $slot, fn(usize) -> usize);
            // SAFETY: forwarded unchanged.
            let out = unsafe { r(real(env), obj) };
            record::end_with(tag::JNI, |h| vec![h.obj_ret(out)]);
            out
        }
    };
}
macro_rules! ref_delete {
    ($name:ident, $code:expr, $slot:expr) => {
        unsafe extern "system" fn $name(env: RawEnv, obj: usize) {
            record::begin_with(tag::JNI, $code, |h| vec![h.obj_arg(obj)]);
            let r = real!(env, $slot, fn(usize) -> ());
            // SAFETY: forwarded unchanged.
            unsafe { r(real(env), obj) };
            record::end_with(tag::JNI, |_| vec![]);
        }
    };
}

ref_new!(new_global_ref, op::NEW_GLOBAL_REF, idx::NewGlobalRef);
ref_new!(new_local_ref, op::NEW_LOCAL_REF, idx::NewLocalRef);
ref_new!(new_weak_global_ref, op::NEW_WEAK_GLOBAL_REF, idx::NewWeakGlobalRef);
ref_delete!(delete_global_ref, op::DELETE_GLOBAL_REF, idx::DeleteGlobalRef);
ref_delete!(delete_local_ref, op::DELETE_LOCAL_REF, idx::DeleteLocalRef);
ref_delete!(delete_weak_global_ref, op::DELETE_WEAK_GLOBAL_REF, idx::DeleteWeakGlobalRef);

unsafe extern "system" fn is_same_object(env: RawEnv, a: usize, b: usize) -> u8 {
    record::begin_with(tag::JNI, op::IS_SAME_OBJECT, |h| vec![h.obj_arg(a), h.obj_arg(b)]);
    let r = real!(env, idx::IsSameObject, fn(usize, usize) -> u8);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), a, b) };
    record::end_with(tag::JNI, |_| vec![Value::Bool(out != 0)]);
    out
}

unsafe extern "system" fn is_instance_of(env: RawEnv, obj: usize, cls: usize) -> u8 {
    record::begin_with(tag::JNI, op::IS_INSTANCE_OF, |h| vec![h.obj_arg(obj), h.obj_arg(cls)]);
    let r = real!(env, idx::IsInstanceOf, fn(usize, usize) -> u8);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), obj, cls) };
    record::end_with(tag::JNI, |_| vec![Value::Bool(out != 0)]);
    out
}

// ── Exceptions ───────────────────────────────────────────────────────────────────────────────────

unsafe extern "system" fn exception_check(env: RawEnv) -> u8 {
    record::begin_with(tag::JNI, op::EXCEPTION_CHECK, |_| vec![]);
    let r = real!(env, idx::ExceptionCheck, fn() -> u8);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env)) };
    record::end_with(tag::JNI, |_| vec![Value::Bool(out != 0)]);
    out
}

unsafe extern "system" fn exception_clear(env: RawEnv) {
    record::begin_with(tag::JNI, op::EXCEPTION_CLEAR, |_| vec![]);
    let r = real!(env, idx::ExceptionClear, fn() -> ());
    // SAFETY: forwarded unchanged.
    unsafe { r(real(env)) };
    record::end_with(tag::JNI, |_| vec![]);
}

unsafe extern "system" fn exception_occurred(env: RawEnv) -> usize {
    record::begin_with(tag::JNI, op::EXCEPTION_OCCURRED, |_| vec![]);
    let r = real!(env, idx::ExceptionOccurred, fn() -> usize);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env)) };
    record::end_with(tag::JNI, |h| vec![h.obj_ret(out)]);
    out
}

// ── Strings and arrays ───────────────────────────────────────────────────────────────────────────

unsafe extern "system" fn new_string_utf(env: RawEnv, s: *const c_char) -> usize {
    record::begin_with(tag::JNI, op::NEW_STRING_UTF, |_| vec![cbytes(s)]);
    let r = real!(env, idx::NewStringUTF, fn(*const c_char) -> usize);
    let out = match planted(env, op::NEW_STRING_UTF, 0, false) {
        // SAFETY: forwarded unchanged.
        None => unsafe { r(real(env), s) },
        Some(_) => 0,
    };
    record::end_with(tag::JNI, |h| vec![h.obj_ret(out)]);
    out
}

unsafe extern "system" fn get_string_utf_chars(env: RawEnv, s: usize, is_copy: *mut u8) -> *const c_char {
    record::begin_with(tag::JNI, op::GET_STRING_UTF_CHARS, |h| vec![h.obj_arg(s)]);
    let r = real!(env, idx::GetStringUTFChars, fn(usize, *mut u8) -> *const c_char);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), s, is_copy) };
    record::end_with(tag::JNI, |_| vec![cbytes(out)]);
    out
}

unsafe extern "system" fn release_string_utf_chars(env: RawEnv, s: usize, chars: *const c_char) {
    record::begin_with(tag::JNI, op::RELEASE_STRING_UTF_CHARS, |h| vec![h.obj_arg(s)]);
    let r = real!(env, idx::ReleaseStringUTFChars, fn(usize, *const c_char) -> ());
    // SAFETY: forwarded unchanged.
    unsafe { r(real(env), s, chars) };
    record::end_with(tag::JNI, |_| vec![]);
}

unsafe extern "system" fn get_array_length(env: RawEnv, arr: usize) -> i32 {
    record::begin_with(tag::JNI, op::GET_ARRAY_LENGTH, |h| vec![h.obj_arg(arr)]);
    let r = real!(env, idx::GetArrayLength, fn(usize) -> i32);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), arr) };
    record::end_with(tag::JNI, |_| vec![Value::Int(out)]);
    out
}

unsafe extern "system" fn get_object_array_element(env: RawEnv, arr: usize, index: i32) -> usize {
    record::begin_with(tag::JNI, op::GET_OBJECT_ARRAY_ELEMENT, |h| vec![h.obj_arg(arr), Value::Int(index)]);
    let r = real!(env, idx::GetObjectArrayElement, fn(usize, i32) -> usize);
    let out = match planted(env, op::GET_OBJECT_ARRAY_ELEMENT, 0, false) {
        // SAFETY: forwarded unchanged.
        None => unsafe { r(real(env), arr, index) },
        Some(_) => 0,
    };
    record::end_with(tag::JNI, |h| vec![h.obj_ret(out)]);
    out
}

// ── Classes, natives, frames ─────────────────────────────────────────────────────────────────────

unsafe extern "system" fn define_class(
    env: RawEnv,
    name: *const c_char,
    loader: usize,
    buf: *const u8,
    len: i32,
) -> usize {
    record::begin_with(tag::JNI, op::DEFINE_CLASS, |h| {
        let bytes = if buf.is_null() || len <= 0 {
            Vec::new()
        } else {
            // SAFETY: the caller passed `len` bytes at `buf`.
            unsafe { std::slice::from_raw_parts(buf, len as usize) }.to_vec()
        };
        vec![cbytes(name), h.obj_arg(loader), Value::Bytes(bytes)]
    });
    let r = real!(env, idx::DefineClass, fn(*const c_char, usize, *const u8, i32) -> usize);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), name, loader, buf, len) };
    record::end_with(tag::JNI, |h| vec![h.obj_ret(out)]);
    out
}

unsafe extern "system" fn register_natives(env: RawEnv, cls: usize, methods: *const [usize; 3], n: i32) -> i32 {
    record::begin_with(tag::JNI, op::REGISTER_NATIVES, |h| {
        let mut v = vec![h.obj_arg(cls)];
        for i in 0..n.max(0) as usize {
            // SAFETY: the caller passed `n` JNINativeMethod entries.
            let m = unsafe { *methods.add(i) };
            v.push(cbytes(m[0] as *const c_char));
            v.push(cbytes(m[1] as *const c_char));
        }
        v
    });
    let r = real!(env, idx::RegisterNatives, fn(usize, *const [usize; 3], i32) -> i32);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), cls, methods, n) };
    record::end_with(tag::JNI, |_| vec![Value::Int(out)]);
    out
}

unsafe extern "system" fn push_local_frame(env: RawEnv, capacity: i32) -> i32 {
    record::begin_with(tag::JNI, op::PUSH_LOCAL_FRAME, |_| vec![Value::Int(capacity)]);
    let r = real!(env, idx::PushLocalFrame, fn(i32) -> i32);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), capacity) };
    record::end_with(tag::JNI, |_| vec![Value::Int(out)]);
    out
}

unsafe extern "system" fn pop_local_frame(env: RawEnv, result: usize) -> usize {
    record::begin_with(tag::JNI, op::POP_LOCAL_FRAME, |h| vec![h.obj_arg(result)]);
    let r = real!(env, idx::PopLocalFrame, fn(usize) -> usize);
    // SAFETY: forwarded unchanged.
    let out = unsafe { r(real(env), result) };
    record::end_with(tag::JNI, |h| vec![h.obj_ret(out)]);
    out
}

fn install(t: &mut [usize; slots::SLOT_COUNT]) {
    t[idx::FindClass] = find_class as *const () as usize;
    t[idx::GetObjectClass] = get_object_class as *const () as usize;
    t[idx::GetMethodID] = get_method_id as *const () as usize;
    t[idx::GetStaticMethodID] = get_static_method_id as *const () as usize;
    t[idx::GetFieldID] = get_field_id as *const () as usize;
    t[idx::GetStaticFieldID] = get_static_field_id as *const () as usize;
    t[idx::CallObjectMethodV] = call_object_v as *const () as usize;
    t[idx::CallObjectMethodA] = call_object_a as *const () as usize;
    t[idx::CallBooleanMethodV] = call_boolean_v as *const () as usize;
    t[idx::CallBooleanMethodA] = call_boolean_a as *const () as usize;
    t[idx::CallIntMethodV] = call_int_v as *const () as usize;
    t[idx::CallIntMethodA] = call_int_a as *const () as usize;
    t[idx::CallFloatMethodV] = call_float_v as *const () as usize;
    t[idx::CallFloatMethodA] = call_float_a as *const () as usize;
    t[idx::CallDoubleMethodV] = call_double_v as *const () as usize;
    t[idx::CallDoubleMethodA] = call_double_a as *const () as usize;
    t[idx::CallVoidMethodV] = call_void_v as *const () as usize;
    t[idx::CallVoidMethodA] = call_void_a as *const () as usize;
    t[idx::CallStaticObjectMethodV] = call_static_object_v as *const () as usize;
    t[idx::CallStaticObjectMethodA] = call_static_object_a as *const () as usize;
    t[idx::CallStaticIntMethodV] = call_static_int_v as *const () as usize;
    t[idx::CallStaticIntMethodA] = call_static_int_a as *const () as usize;
    t[idx::CallStaticVoidMethodV] = call_static_void_v as *const () as usize;
    t[idx::CallStaticVoidMethodA] = call_static_void_a as *const () as usize;
    t[idx::NewObjectV] = new_object_v as *const () as usize;
    t[idx::NewObjectA] = new_object_a as *const () as usize;
    t[idx::GetObjectField] = get_object_field as *const () as usize;
    t[idx::GetBooleanField] = get_boolean_field as *const () as usize;
    t[idx::GetIntField] = get_int_field as *const () as usize;
    t[idx::GetFloatField] = get_float_field as *const () as usize;
    t[idx::GetDoubleField] = get_double_field as *const () as usize;
    t[idx::GetStaticObjectField] = get_static_object_field as *const () as usize;
    t[idx::SetObjectField] = set_object_field as *const () as usize;
    t[idx::NewGlobalRef] = new_global_ref as *const () as usize;
    t[idx::DeleteGlobalRef] = delete_global_ref as *const () as usize;
    t[idx::DeleteLocalRef] = delete_local_ref as *const () as usize;
    t[idx::NewLocalRef] = new_local_ref as *const () as usize;
    t[idx::NewWeakGlobalRef] = new_weak_global_ref as *const () as usize;
    t[idx::DeleteWeakGlobalRef] = delete_weak_global_ref as *const () as usize;
    t[idx::IsSameObject] = is_same_object as *const () as usize;
    t[idx::IsInstanceOf] = is_instance_of as *const () as usize;
    t[idx::ExceptionCheck] = exception_check as *const () as usize;
    t[idx::ExceptionClear] = exception_clear as *const () as usize;
    t[idx::ExceptionOccurred] = exception_occurred as *const () as usize;
    t[idx::NewStringUTF] = new_string_utf as *const () as usize;
    t[idx::GetStringUTFChars] = get_string_utf_chars as *const () as usize;
    t[idx::ReleaseStringUTFChars] = release_string_utf_chars as *const () as usize;
    t[idx::GetArrayLength] = get_array_length as *const () as usize;
    t[idx::GetObjectArrayElement] = get_object_array_element as *const () as usize;
    t[idx::DefineClass] = define_class as *const () as usize;
    t[idx::RegisterNatives] = register_natives as *const () as usize;
    t[idx::PushLocalFrame] = push_local_frame as *const () as usize;
    t[idx::PopLocalFrame] = pop_local_frame as *const () as usize;
}

/// The slots the proxy records (the forwarding test calls every one).
pub fn recorded_slots() -> Vec<usize> {
    let mut t = [0usize; slots::SLOT_COUNT];
    install(&mut t);
    (0..slots::SLOT_COUNT).filter(|&i| t[i] != 0).collect()
}
