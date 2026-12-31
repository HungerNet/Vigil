//! The JVM's C interfaces — the only module of `vigil-jni` with `unsafe` code: the
//! `JNINativeInterface_` function table by slot (`slots.rs`, checked against the JDK's `jni.h`), the
//! `JNIInvokeInterface_` (attach, environment), `JNI_GetCreatedJavaVMs`, and the recording proxy
//! (`proxy.rs`). What crosses out of this module is plain Rust data and opaque handles.
#![allow(unsafe_code)]
#![allow(clippy::missing_safety_doc)]

macro_rules! jfn {
    ($env:expr, $i:expr, fn($($a:ty),*) -> $r:ty) => {{
        // SAFETY: slot $i of a JNI function table has exactly this signature (jni.h); see `slot`.
        unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn(RawEnv, $($a),*) -> $r>(slot($env, $i)) }
    }};
}

mod held;
pub mod proxy;
pub mod slots;
#[cfg(feature = "cpp-tests")]
pub mod test_exports;

pub use held::forget as forget_exception;

use crate::jni::{Arg, Fid, Jni, Mid, Native, Obj, Utf, print_of_longs};
use slots::idx;
use std::ffi::{CStr, c_char, c_void};

/// `JNIEnv*` as an address: a pointer to a pointer to the function table.
pub type RawEnv = usize;

type P = *mut c_void;

/// The function in slot `i` of the table `env` points to.
///
/// SAFETY (callers): `env` is a live `JNIEnv*` (or a table-compatible proxy) of the calling thread.
#[inline]
unsafe fn slot(env: RawEnv, i: usize) -> *const c_void {
    // SAFETY: a JNIEnv* points to a struct whose first member is the table pointer; the table has SLOT_COUNT entries and `i` is
    // a valid index (slots.rs, checked against jni.h by a test).
    unsafe {
        let table = *(env as *const *const *const c_void);
        *table.add(i)
    }
}

/// A `jvalue` (8 bytes, the member in the low bytes).
pub fn jvalue(a: &Arg) -> u64 {
    match *a {
        Arg::Z(b) => u64::from(u8::from(b)),
        Arg::B(v) => u64::from(v as u8),
        Arg::C(v) => u64::from(v),
        Arg::S(v) => u64::from(v as u16),
        Arg::I(v) => u64::from(v as u32),
        Arg::J(v) => v as u64,
        Arg::F(v) => u64::from(v.to_bits()),
        Arg::D(v) => v.to_bits(),
        Arg::L(o) => o.0 as u64,
    }
}

fn jvalues(args: &[Arg]) -> Vec<u64> {
    args.iter().map(jvalue).collect()
}

/// A real `JNIEnv*` (the JVM's, or the recording proxy's for this thread).
#[derive(Clone, Copy, Debug)]
pub struct RawJni {
    pub env: RawEnv,
}

impl RawJni {
    /// SAFETY: `env` must be the calling thread's `JNIEnv*` (or a proxy for it) and stay valid while used.
    pub unsafe fn new(env: RawEnv) -> RawJni {
        RawJni { env }
    }

    /// After a call that can throw: when it threw, Java forgets the exception and [`held`] keeps it.
    #[inline]
    fn settle(&self) {
        held::settle(proxy::behind(self.env));
    }

    /// The same with what the call gave: after an exception that is 0, so that anything else needs no look (half of all calls).
    #[inline]
    fn settled<T: Default + PartialEq>(&self, out: T) -> T {
        if out == T::default() {
            self.settle();
        }
        out
    }
}

// SAFETY (whole impl): every call passes this thread's JNIEnv and handles the runtime obtained from the same JVM. Nulls are
// checked where the JVM does not check them; an invalid handle is a fault in the runtime (the probe game runs under -Xcheck:jni
// to find such).
impl Jni for RawJni {
    fn find_class(&self, name: &CStr) -> Obj {
        let f = jfn!(self.env, idx::FindClass, fn(*const c_char) -> usize);
        // SAFETY: see the impl note.
        Obj(self.settled(unsafe { f(self.env, name.as_ptr()) }))
    }
    fn get_object_class(&self, obj: Obj) -> Obj {
        let f = jfn!(self.env, idx::GetObjectClass, fn(usize) -> usize);
        // SAFETY: see the impl note.
        Obj(unsafe { f(self.env, obj.0) })
    }
    fn get_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid {
        let f = jfn!(self.env, idx::GetMethodID, fn(usize, *const c_char, *const c_char) -> usize);
        // SAFETY: see the impl note.
        Mid(self.settled(unsafe { f(self.env, cls.0, name.as_ptr(), sig.as_ptr()) }))
    }
    fn get_static_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid {
        let f = jfn!(self.env, idx::GetStaticMethodID, fn(usize, *const c_char, *const c_char) -> usize);
        // SAFETY: see the impl note.
        Mid(self.settled(unsafe { f(self.env, cls.0, name.as_ptr(), sig.as_ptr()) }))
    }
    fn get_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid {
        let f = jfn!(self.env, idx::GetFieldID, fn(usize, *const c_char, *const c_char) -> usize);
        // SAFETY: see the impl note.
        Fid(self.settled(unsafe { f(self.env, cls.0, name.as_ptr(), sig.as_ptr()) }))
    }
    fn get_static_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid {
        let f = jfn!(self.env, idx::GetStaticFieldID, fn(usize, *const c_char, *const c_char) -> usize);
        // SAFETY: see the impl note.
        Fid(self.settled(unsafe { f(self.env, cls.0, name.as_ptr(), sig.as_ptr()) }))
    }
    fn call_object_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> Obj {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallObjectMethodA, fn(usize, usize, *const u64) -> usize);
        // SAFETY: see the impl note; `v` holds one jvalue per parameter of `mid`.
        Obj(self.settled(unsafe { f(self.env, obj.0, mid.0, v.as_ptr()) }))
    }
    fn call_boolean_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> bool {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallBooleanMethodA, fn(usize, usize, *const u64) -> u8);
        // SAFETY: see the impl note.
        self.settled(unsafe { f(self.env, obj.0, mid.0, v.as_ptr()) }) != 0
    }
    fn call_int_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> i32 {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallIntMethodA, fn(usize, usize, *const u64) -> i32);
        // SAFETY: see the impl note.
        self.settled(unsafe { f(self.env, obj.0, mid.0, v.as_ptr()) })
    }
    fn call_float_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f32 {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallFloatMethodA, fn(usize, usize, *const u64) -> f32);
        // SAFETY: see the impl note.
        self.settled(unsafe { f(self.env, obj.0, mid.0, v.as_ptr()) })
    }
    fn call_double_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f64 {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallDoubleMethodA, fn(usize, usize, *const u64) -> f64);
        // SAFETY: see the impl note.
        self.settled(unsafe { f(self.env, obj.0, mid.0, v.as_ptr()) })
    }
    fn call_void_method(&self, obj: Obj, mid: Mid, args: &[Arg]) {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallVoidMethodA, fn(usize, usize, *const u64) -> ());
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0, mid.0, v.as_ptr()) };
        self.settle();
    }
    fn call_static_object_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallStaticObjectMethodA, fn(usize, usize, *const u64) -> usize);
        // SAFETY: see the impl note.
        Obj(self.settled(unsafe { f(self.env, cls.0, mid.0, v.as_ptr()) }))
    }
    fn call_static_int_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> i32 {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallStaticIntMethodA, fn(usize, usize, *const u64) -> i32);
        // SAFETY: see the impl note.
        self.settled(unsafe { f(self.env, cls.0, mid.0, v.as_ptr()) })
    }
    fn call_static_boolean_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> bool {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallStaticBooleanMethodA, fn(usize, usize, *const u64) -> u8);
        // SAFETY: see the impl note.
        self.settled(unsafe { f(self.env, cls.0, mid.0, v.as_ptr()) }) != 0
    }
    fn call_static_void_method(&self, cls: Obj, mid: Mid, args: &[Arg]) {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::CallStaticVoidMethodA, fn(usize, usize, *const u64) -> ());
        // SAFETY: see the impl note.
        unsafe { f(self.env, cls.0, mid.0, v.as_ptr()) };
        self.settle();
    }
    fn new_object(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj {
        let v = jvalues(args);
        let f = jfn!(self.env, idx::NewObjectA, fn(usize, usize, *const u64) -> usize);
        // SAFETY: see the impl note.
        Obj(self.settled(unsafe { f(self.env, cls.0, mid.0, v.as_ptr()) }))
    }
    fn get_object_field(&self, obj: Obj, fid: Fid) -> Obj {
        let f = jfn!(self.env, idx::GetObjectField, fn(usize, usize) -> usize);
        // SAFETY: see the impl note.
        Obj(unsafe { f(self.env, obj.0, fid.0) })
    }
    fn get_boolean_field(&self, obj: Obj, fid: Fid) -> bool {
        let f = jfn!(self.env, idx::GetBooleanField, fn(usize, usize) -> u8);
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0, fid.0) != 0 }
    }
    fn get_int_field(&self, obj: Obj, fid: Fid) -> i32 {
        let f = jfn!(self.env, idx::GetIntField, fn(usize, usize) -> i32);
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0, fid.0) }
    }
    fn get_float_field(&self, obj: Obj, fid: Fid) -> f32 {
        let f = jfn!(self.env, idx::GetFloatField, fn(usize, usize) -> f32);
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0, fid.0) }
    }
    fn get_double_field(&self, obj: Obj, fid: Fid) -> f64 {
        let f = jfn!(self.env, idx::GetDoubleField, fn(usize, usize) -> f64);
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0, fid.0) }
    }
    fn get_static_object_field(&self, cls: Obj, fid: Fid) -> Obj {
        let f = jfn!(self.env, idx::GetStaticObjectField, fn(usize, usize) -> usize);
        // SAFETY: see the impl note.
        Obj(unsafe { f(self.env, cls.0, fid.0) })
    }
    fn set_object_field(&self, obj: Obj, fid: Fid, value: Obj) {
        let f = jfn!(self.env, idx::SetObjectField, fn(usize, usize, usize) -> ());
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0, fid.0, value.0) }
    }
    fn new_global_ref(&self, obj: Obj) -> Obj {
        let f = jfn!(self.env, idx::NewGlobalRef, fn(usize) -> usize);
        // SAFETY: see the impl note.
        Obj(unsafe { f(self.env, obj.0) })
    }
    fn delete_global_ref(&self, obj: Obj) {
        let f = jfn!(self.env, idx::DeleteGlobalRef, fn(usize) -> ());
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0) }
    }
    fn delete_local_ref(&self, obj: Obj) {
        let f = jfn!(self.env, idx::DeleteLocalRef, fn(usize) -> ());
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0) }
    }
    fn new_local_ref(&self, obj: Obj) -> Obj {
        let f = jfn!(self.env, idx::NewLocalRef, fn(usize) -> usize);
        // SAFETY: see the impl note.
        Obj(unsafe { f(self.env, obj.0) })
    }
    fn new_weak_global_ref(&self, obj: Obj) -> Obj {
        let f = jfn!(self.env, idx::NewWeakGlobalRef, fn(usize) -> usize);
        // SAFETY: see the impl note.
        Obj(unsafe { f(self.env, obj.0) })
    }
    fn delete_weak_global_ref(&self, obj: Obj) {
        let f = jfn!(self.env, idx::DeleteWeakGlobalRef, fn(usize) -> ());
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0) }
    }
    fn is_same_object(&self, a: Obj, b: Obj) -> bool {
        let f = jfn!(self.env, idx::IsSameObject, fn(usize, usize) -> u8);
        // SAFETY: see the impl note.
        unsafe { f(self.env, a.0, b.0) != 0 }
    }
    fn is_instance_of(&self, obj: Obj, cls: Obj) -> bool {
        let f = jfn!(self.env, idx::IsInstanceOf, fn(usize, usize) -> u8);
        // SAFETY: see the impl note.
        unsafe { f(self.env, obj.0, cls.0) != 0 }
    }
    fn exception_check(&self) -> bool {
        if !proxy::is_one(self.env) {
            return held::check(self.env);
        }
        let f = jfn!(self.env, idx::ExceptionCheck, fn() -> u8);
        // SAFETY: see the impl note.
        unsafe { f(self.env) != 0 }
    }
    fn exception_clear(&self) {
        if !proxy::is_one(self.env) {
            return held::clear(self.env);
        }
        let f = jfn!(self.env, idx::ExceptionClear, fn() -> ());
        // SAFETY: see the impl note.
        unsafe { f(self.env) }
    }
    fn exception_occurred(&self) -> Obj {
        if !proxy::is_one(self.env) {
            return Obj(held::occurred(self.env));
        }
        let f = jfn!(self.env, idx::ExceptionOccurred, fn() -> usize);
        // SAFETY: see the impl note.
        Obj(unsafe { f(self.env) })
    }
    fn new_string_utf(&self, bytes: &[u8]) -> Obj {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let mut s = Vec::with_capacity(end + 1);
        s.extend_from_slice(&bytes[..end]);
        s.push(0);
        let f = jfn!(self.env, idx::NewStringUTF, fn(*const c_char) -> usize);
        // SAFETY: see the impl note; `s` is NUL-terminated.
        Obj(self.settled(unsafe { f(self.env, s.as_ptr().cast()) }))
    }
    fn get_string_utf_chars(&self, s: Obj) -> Option<Utf> {
        let f = jfn!(self.env, idx::GetStringUTFChars, fn(usize, *mut u8) -> *const c_char);
        // SAFETY: see the impl note; the result is a NUL-terminated buffer valid until released.
        let p = unsafe { f(self.env, s.0, std::ptr::null_mut()) };
        if p.is_null() {
            self.settle();
            return None;
        }
        // SAFETY: `p` is NUL-terminated (GetStringUTFChars).
        let bytes = unsafe { CStr::from_ptr(p) }.to_bytes().to_vec();
        Some(Utf { ptr: p as usize, bytes })
    }
    fn release_string_utf_chars(&self, s: Obj, chars: &Utf) {
        let f = jfn!(self.env, idx::ReleaseStringUTFChars, fn(usize, *const c_char) -> ());
        // SAFETY: see the impl note; `chars.ptr` came from GetStringUTFChars on `s`.
        unsafe { f(self.env, s.0, chars.ptr as *const c_char) }
    }
    fn get_array_length(&self, arr: Obj) -> i32 {
        let f = jfn!(self.env, idx::GetArrayLength, fn(usize) -> i32);
        // SAFETY: see the impl note.
        unsafe { f(self.env, arr.0) }
    }
    fn get_object_array_element(&self, arr: Obj, index: i32) -> Obj {
        let f = jfn!(self.env, idx::GetObjectArrayElement, fn(usize, i32) -> usize);
        // SAFETY: see the impl note.
        Obj(self.settled(unsafe { f(self.env, arr.0, index) }))
    }
    fn new_int_array(&self, numbers: &[i32]) -> Obj {
        let Ok(count) = i32::try_from(numbers.len()) else { return Obj::NULL };
        let new = jfn!(self.env, idx::NewIntArray, fn(i32) -> usize);
        let set = jfn!(self.env, idx::SetIntArrayRegion, fn(usize, i32, i32, *const i32) -> ());
        // SAFETY: see the impl note; the array has as many places as there are numbers, which outlive the call.
        unsafe {
            let array = new(self.env, count);
            if array != 0 {
                set(self.env, array, 0, count, numbers.as_ptr());
            }
            Obj(self.settled(array))
        }
    }
    fn get_chars(&self, arr: Obj, into: &mut [u16]) -> bool {
        let Ok(count) = i32::try_from(into.len()) else { return false };
        if self.get_array_length(arr) < count {
            return false;
        }
        // (While a tape is recorded, `env` is not Java's own, and Java would take it for that.)
        let env = proxy::behind(self.env);
        let f = jfn!(env, idx::GetCharArrayRegion, fn(usize, i32, i32, *mut u16) -> ());
        // SAFETY: see the impl note; the array has as many characters, and there is room for them.
        unsafe { f(env, arr.0, 0, count, into.as_mut_ptr()) };
        !self.exception_check()
    }
    fn get_bytes(&self, arr: Obj, into: &mut [u8]) -> bool {
        let Ok(count) = i32::try_from(into.len()) else { return false };
        if self.get_array_length(arr) < count {
            return false;
        }
        // (While a tape is recorded, `env` is not Java's own, and Java would take it for that.)
        let env = proxy::behind(self.env);
        let f = jfn!(env, idx::GetByteArrayRegion, fn(usize, i32, i32, *mut u8) -> ());
        // SAFETY: see the impl note; the array has as many bytes, and there is room for them.
        unsafe { f(env, arr.0, 0, count, into.as_mut_ptr()) };
        !self.exception_check()
    }
    fn longs_print(&self, arr: Obj) -> Option<u64> {
        // (While a tape is recorded, `env` is not Java's own, and Java would take it for that.)
        let env = proxy::behind(self.env);
        let length = jfn!(env, idx::GetArrayLength, fn(usize) -> i32);
        // SAFETY: see the impl note.
        let count = usize::try_from(unsafe { length(env, arr.0) }).ok().filter(|n| *n > 0)?;
        let get = jfn!(env, idx::GetPrimitiveArrayCritical, fn(usize, *mut u8) -> *const u64);
        let give_back = jfn!(env, idx::ReleasePrimitiveArrayCritical, fn(usize, *const u64, i32) -> ());
        // SAFETY: see the impl note; between the two calls nothing is asked of Java and nothing waits, and the array has `count` longs. It is
        // given back as it was (2: JNI_ABORT, nothing is written into it).
        unsafe {
            let longs = get(env, arr.0, std::ptr::null_mut());
            if longs.is_null() {
                self.exception_check().then(|| self.exception_clear());
                return None;
            }
            let print = print_of_longs(std::slice::from_raw_parts(longs, count));
            give_back(env, arr.0, longs, 2);
            Some(print)
        }
    }
    fn define_class(&self, name: &CStr, loader: Obj, bytes: &[u8]) -> Obj {
        let f = jfn!(self.env, idx::DefineClass, fn(*const c_char, usize, *const u8, i32) -> usize);
        // SAFETY: see the impl note; the bytes outlive the call.
        Obj(self.settled(unsafe { f(self.env, name.as_ptr(), loader.0, bytes.as_ptr(), bytes.len() as i32) }))
    }
    fn register_natives(&self, cls: Obj, methods: &[Native]) -> i32 {
        let table: Vec<[usize; 3]> =
            methods.iter().map(|m| [m.name.as_ptr() as usize, m.sig.as_ptr() as usize, m.fn_ptr]).collect();
        let f = jfn!(self.env, idx::RegisterNatives, fn(usize, *const [usize; 3], i32) -> i32);
        // SAFETY: see the impl note; JNINativeMethod is {char* name; char* signature; void* fnPtr}.
        let result = unsafe { f(self.env, cls.0, table.as_ptr(), table.len() as i32) };
        self.settle(); // it gives a number below 0 then
        result
    }
    fn push_local_frame(&self, capacity: i32) -> i32 {
        let f = jfn!(self.env, idx::PushLocalFrame, fn(i32) -> i32);
        // SAFETY: see the impl note.
        let result = unsafe { f(self.env, capacity) };
        self.settle(); // it gives a number below 0 then
        result
    }
    fn pop_local_frame(&self, result: Obj) -> Obj {
        let f = jfn!(self.env, idx::PopLocalFrame, fn(usize) -> usize);
        // SAFETY: see the impl note.
        Obj(unsafe { f(self.env, result.0) })
    }
}

// ── The invoke interface ─────────────────────────────────────────────────────────────────────────

/// A `JavaVM*` as an address.
pub type RawVm = usize;

const JNI_VERSION_1_6: i32 = 0x0001_0006;

unsafe fn vm_slot(vm: RawVm, i: usize) -> *const c_void {
    // SAFETY: a JavaVM* points to a struct whose first member is the invoke table pointer.
    unsafe {
        let table = *(vm as *const *const *const c_void);
        *table.add(i)
    }
}

/// `JavaVM::GetEnv(&env, JNI_VERSION_1_6)`: this thread's environment, or None (not attached).
pub fn vm_get_env(vm: RawVm) -> (i32, RawEnv) {
    if vm == 0 {
        return (-1, 0);
    }
    // SAFETY: slot 6 of JNIInvokeInterface_ is GetEnv(JavaVM*, void**, jint).
    let f: unsafe extern "system" fn(RawVm, *mut RawEnv, i32) -> i32 = unsafe { std::mem::transmute(vm_slot(vm, 6)) };
    let mut env: RawEnv = 0;
    // SAFETY: `vm` is the process's JavaVM; `env` is a valid out pointer.
    let r = unsafe { f(vm, &mut env, JNI_VERSION_1_6) };
    (r, env)
}

/// `JavaVM::AttachCurrentThreadAsDaemon(&env, nullptr)`: a game whose `main` returns does not wait for this thread.
pub fn vm_attach_current_thread(vm: RawVm) -> (i32, RawEnv) {
    // SAFETY: slot 7 is AttachCurrentThreadAsDaemon(JavaVM*, void**, void*).
    let f: unsafe extern "system" fn(RawVm, *mut RawEnv, P) -> i32 = unsafe { std::mem::transmute(vm_slot(vm, 7)) };
    let mut env: RawEnv = 0;
    // SAFETY: `vm` is the process's JavaVM; null args = default attach.
    let r = unsafe { f(vm, &mut env, std::ptr::null_mut()) };
    (r, env)
}

/// `JavaVM::DetachCurrentThread()`.
pub fn vm_detach_current_thread(vm: RawVm) -> i32 {
    // SAFETY: slot 5 is DetachCurrentThread(JavaVM*).
    let f: unsafe extern "system" fn(RawVm) -> i32 = unsafe { std::mem::transmute(vm_slot(vm, 5)) };
    // SAFETY: `vm` is the process's JavaVM.
    unsafe { f(vm) }
}

/// The machine that has loaded this library (`JNI_OnLoad`): elsewhere than on Windows it hands itself over.
#[cfg(not(windows))]
static LOADED_BY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(not(windows))]
pub fn set_java_vm(vm: RawVm) {
    LOADED_BY.store(vm, std::sync::atomic::Ordering::Release);
}

/// As the function for Windows answers.
#[cfg(not(windows))]
pub fn get_created_java_vms() -> (i32, RawVm, i32) {
    match LOADED_BY.load(std::sync::atomic::Ordering::Acquire) {
        0 => (-1000, 0, 0),
        vm => (0, vm, 1),
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleA(name: *const c_char) -> P;
    fn GetProcAddress(module: P, name: *const c_char) -> P;
}

/// `GetModuleHandleA("jvm.dll")` + `JNI_GetCreatedJavaVMs(&vm, 1, &count)`: (result, vm, count); result
/// -1000 when jvm.dll or the export is not there yet.
#[cfg(windows)]
pub fn get_created_java_vms() -> (i32, RawVm, i32) {
    // SAFETY: plain Win32 calls with NUL-terminated names.
    let module = unsafe { GetModuleHandleA(c"jvm.dll".as_ptr()) };
    if module.is_null() {
        return (-1000, 0, 0);
    }
    // SAFETY: as above.
    let proc_ = unsafe { GetProcAddress(module, c"JNI_GetCreatedJavaVMs".as_ptr()) };
    if proc_.is_null() {
        return (-1000, 0, 0);
    }
    // SAFETY: JNI_GetCreatedJavaVMs(JavaVM**, jsize, jsize*) per jni.h.
    let f: unsafe extern "system" fn(*mut RawVm, i32, *mut i32) -> i32 = unsafe { std::mem::transmute(proc_) };
    let mut vm: RawVm = 0;
    let mut count = 0i32;
    // SAFETY: valid out pointers, buffer of 1.
    let r = unsafe { f(&mut vm, 1, &mut count) };
    (r, vm, count)
}
