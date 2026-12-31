//! A Java exception that Vigil has not looked at yet, kept outside Java.
//!
//! JNI allows few calls while an exception is pending. Vigil sometimes makes the next call and asks afterwards whether one of them
//! failed, and the frozen tapes hold that order. So the call that failed clears the exception in Java at once ([`settle`]) and this
//! thread remembers it until Vigil asks: the runtime and its tapes see what they always saw, and Java gets no call that it does not
//! allow.
//!
//! What nobody asked about goes when the game calls Vigil the next time ([`forget`]). The game itself never sees it.

use super::{RawEnv, slot, slots::idx};
use std::cell::Cell;
use std::ffi::c_void;

thread_local! {
    /// Whether an exception waits, and the exception (a global reference: a local frame may end meanwhile).
    static HELD: Cell<(bool, usize)> = const { Cell::new((false, 0)) };
}

/// After a call that can throw. `env` is the real environment, not the recording proxy.
#[inline]
pub fn settle(env: RawEnv) {
    let check = jfn!(env, idx::ExceptionCheck, fn() -> u8);
    // SAFETY: this thread's JNIEnv (the module's rule); allowed at any time.
    if unsafe { check(env) } != 0 {
        hold(env);
    }
}

#[cold]
fn hold(env: RawEnv) {
    let occurred = jfn!(env, idx::ExceptionOccurred, fn() -> usize);
    let clear = jfn!(env, idx::ExceptionClear, fn() -> ());
    let keep = jfn!(env, idx::NewGlobalRef, fn(usize) -> usize);
    let delete = jfn!(env, idx::DeleteLocalRef, fn(usize) -> ());
    // SAFETY: this thread's JNIEnv; the first two are allowed while an exception is pending, and none is after them.
    let kept = unsafe {
        let thrown = occurred(env);
        clear(env);
        let kept = keep(env, thrown);
        delete(env, thrown);
        kept
    };
    let (_, before) = HELD.replace((true, kept));
    let_go(env, before);
}

fn let_go(env: RawEnv, kept: usize) {
    if kept != 0 {
        let delete = jfn!(env, idx::DeleteGlobalRef, fn(usize) -> ());
        // SAFETY: this thread's JNIEnv; `hold` made the reference, and it is given back once.
        unsafe { delete(env, kept) }
    }
}

pub fn pending() -> bool {
    HELD.get().0
}

/// `ExceptionCheck`, `ExceptionClear` and `ExceptionOccurred` with what is held.
pub fn check(env: RawEnv) -> bool {
    let f = jfn!(env, idx::ExceptionCheck, fn() -> u8);
    // SAFETY: this thread's JNIEnv.
    pending() || unsafe { f(env) } != 0
}

pub fn clear(env: RawEnv) {
    let f = jfn!(env, idx::ExceptionClear, fn() -> ());
    // SAFETY: this thread's JNIEnv.
    unsafe { f(env) };
    let_go(env, HELD.replace((false, 0)).1);
}

pub fn occurred(env: RawEnv) -> usize {
    match HELD.get() {
        (true, kept) if kept != 0 => {
            let f = jfn!(env, idx::NewLocalRef, fn(usize) -> usize);
            // SAFETY: this thread's JNIEnv and the reference `hold` made.
            unsafe { f(env, kept) }
        }
        _ => {
            let f = jfn!(env, idx::ExceptionOccurred, fn() -> usize);
            // SAFETY: this thread's JNIEnv.
            unsafe { f(env) }
        }
    }
}

/// The game calls Vigil: what an earlier visit left unasked is over. Its reference goes with the next exception.
pub fn forget() {
    HELD.set((false, HELD.get().1));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jni::{Jni, Mid, Obj};
    use crate::sys::{RawJni, proxy, slots::SLOT_COUNT};
    use std::cell::RefCell;

    thread_local! {
        static PENDING: Cell<bool> = const { Cell::new(false) };
        static CALLS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }

    /// A call that JNI does not allow with an exception pending.
    fn strict(name: &'static str) {
        assert!(!PENDING.get(), "{name} with an exception pending");
        CALLS.with_borrow_mut(|c| c.push(name));
    }
    fn loose(name: &'static str) {
        CALLS.with_borrow_mut(|c| c.push(name));
    }
    /// The method 1 throws, every other one gives 7.
    extern "system" fn call(_env: usize, _obj: usize, mid: usize, _args: *const u64) -> usize {
        strict("call");
        PENDING.set(mid == 1);
        if mid == 1 { 0 } else { 7 }
    }
    extern "system" fn check(_env: usize) -> u8 {
        u8::from(PENDING.get())
    }
    extern "system" fn clear(_env: usize) {
        PENDING.set(false);
    }
    extern "system" fn occurred(_env: usize) -> usize {
        if PENDING.get() { 0xE1 } else { 0 }
    }
    extern "system" fn new_global(_env: usize, obj: usize) -> usize {
        strict("global");
        assert_eq!(obj, 0xE1);
        0xE2
    }
    extern "system" fn new_local(_env: usize, obj: usize) -> usize {
        strict("local");
        assert_eq!(obj, 0xE2);
        0xE3
    }
    extern "system" fn delete_global(_env: usize, obj: usize) {
        assert_eq!(obj, 0xE2);
        loose("global gone");
    }
    extern "system" fn delete_local(_env: usize, obj: usize) {
        assert_eq!(obj, 0xE1);
        loose("local gone");
    }

    #[test]
    fn java_gets_no_call_with_an_exception_pending_and_vigil_sees_it_until_it_clears_it() {
        let mut table = vec![0usize; SLOT_COUNT];
        table[idx::CallObjectMethodA] = call as *const () as usize;
        table[idx::ExceptionCheck] = check as *const () as usize;
        table[idx::ExceptionClear] = clear as *const () as usize;
        table[idx::ExceptionOccurred] = occurred as *const () as usize;
        table[idx::NewGlobalRef] = new_global as *const () as usize;
        table[idx::NewLocalRef] = new_local as *const () as usize;
        table[idx::DeleteGlobalRef] = delete_global as *const () as usize;
        table[idx::DeleteLocalRef] = delete_local as *const () as usize;
        let env: *const usize = table.as_ptr();
        let real = &raw const env as usize;
        // Directly, and through the recording proxy (no tape runs): the same to both sides.
        for env in [real, proxy::wrap(real)] {
            // SAFETY: a table with every function that is called here.
            let jni = unsafe { RawJni::new(env) };
            let taken = || CALLS.with_borrow_mut(std::mem::take);
            assert_eq!(jni.call_object_method(Obj(5), Mid(2), &[]), Obj(7));
            assert!(!jni.exception_check() && jni.exception_occurred().is_null());
            assert_eq!(taken(), ["call"]);

            assert!(jni.call_object_method(Obj(5), Mid(1), &[]).is_null());
            assert!(!PENDING.get(), "cleared in Java");
            assert_eq!(jni.call_object_method(Obj(5), Mid(2), &[]), Obj(7), "the next call is made, and works");
            assert!(jni.exception_check(), "and Vigil still learns of the failure");
            assert_eq!(jni.exception_occurred(), Obj(0xE3));
            jni.exception_clear();
            assert!(!jni.exception_check());
            assert_eq!(taken(), ["call", "global", "local gone", "call", "local", "global gone"]);

            // Two failures: the later one. What nobody asked about is forgotten, and its reference goes later.
            jni.call_object_method(Obj(5), Mid(1), &[]);
            jni.call_object_method(Obj(5), Mid(1), &[]);
            forget();
            assert!(!jni.exception_check() && jni.exception_occurred().is_null());
            assert_eq!(taken(), ["call", "global", "local gone", "call", "global", "local gone", "global gone"]);
            jni.exception_clear();
            assert_eq!(taken(), ["global gone"]);
        }
    }

    thread_local! {
        static LONGS: Cell<[u64; 7]> = const { Cell::new([1, 2, 3, 4, 5, 6, 7]) };
        static ASKED_WITH: Cell<usize> = const { Cell::new(0) };
        static GIVEN_BACK: Cell<i32> = const { Cell::new(-1) };
    }
    extern "system" fn length(_env: usize, arr: usize) -> i32 {
        if arr == 1 { 0 } else { 7 }
    }
    extern "system" fn in_place(env: usize, _arr: usize, _copied: *mut u8) -> *const u64 {
        ASKED_WITH.set(env);
        LONGS.with(|l| l.as_ptr().cast_const().cast())
    }
    extern "system" fn give_back(env: usize, _arr: usize, at: *const u64, how: i32) {
        assert!(env == ASKED_WITH.get() && at == LONGS.with(|l| l.as_ptr().cast_const().cast()));
        GIVEN_BACK.set(how);
    }
    extern "system" fn some_bytes(env: usize, _arr: usize, _from: i32, _count: i32, _into: *mut u8) {
        ASKED_WITH.set(env);
    }

    /// Java knows the thread by the environment itself: what the recording proxy does not record must not get the proxy.
    #[test]
    fn java_gets_its_own_environment_for_what_is_in_an_array() {
        let mut table = vec![0usize; SLOT_COUNT];
        table[idx::ExceptionCheck] = check as *const () as usize;
        table[idx::GetArrayLength] = length as *const () as usize;
        table[idx::GetPrimitiveArrayCritical] = in_place as *const () as usize;
        table[idx::ReleasePrimitiveArrayCritical] = give_back as *const () as usize;
        table[idx::GetByteArrayRegion] = some_bytes as *const () as usize;
        table[idx::GetCharArrayRegion] = some_bytes as *const () as usize;
        let env: *const usize = table.as_ptr();
        let real = &raw const env as usize;
        for env in [real, proxy::wrap(real)] {
            // SAFETY: a table with every function that is called here.
            let jni = unsafe { RawJni::new(env) };
            let with = || ASKED_WITH.replace(0);
            LONGS.set([1, 2, 3, 4, 5, 6, 7]);
            let print = jni.longs_print(Obj(2));
            assert_eq!((with(), GIVEN_BACK.replace(-1)), (real, 2), "nothing is written back");
            assert!(print.is_some() && jni.longs_print(Obj(2)) == print);
            for changed in 0..7 {
                let mut longs = [1, 2, 3, 4, 5, 6, 7];
                longs[changed] ^= 1 << 40;
                LONGS.set(longs);
                assert_ne!(jni.longs_print(Obj(2)), print, "{changed}");
            }
            with();
            assert_eq!((jni.longs_print(Obj(1)), with()), (None, 0), "an empty one");
            assert!(jni.get_bytes(Obj(2), &mut [0; 7]) && with() == real);
            assert!(jni.get_chars(Obj(2), &mut [0; 7]) && with() == real);
            assert!(!jni.get_bytes(Obj(2), &mut [0; 8]) && with() == 0, "it is shorter than that");
        }
    }
}
