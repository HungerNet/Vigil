//! The JNI the runtime is written against: the functions Vigil uses, each returning what Vigil checks (a null handle, a jboolean as
//! `bool`, a pending exception left pending), never a `Result`. What is called, and in which order, is what a tape records and a
//! strict replay compares.
//!
//! Implementations: `sys::RawJni` (a real `JNIEnv*`: the JVM, or the recording proxy in front of it)
//! and `replay::ReplayJni` (answers from a tape).

use std::ffi::CStr;

/// A JNI object reference (`jobject`, `jclass`, `jstring`, …); 0 = null. Opaque: only passed back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Obj(pub usize);

impl Obj {
    pub const NULL: Obj = Obj(0);
    pub fn is_null(self) -> bool {
        self.0 == 0
    }
    pub fn some(self) -> Option<Obj> {
        if self.0 == 0 { None } else { Some(self) }
    }
}

/// A method id (`jmethodID`); 0 = null.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mid(pub usize);

impl Mid {
    pub const NULL: Mid = Mid(0);
    pub fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// A field id (`jfieldID`); 0 = null.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fid(pub usize);

impl Fid {
    pub const NULL: Fid = Fid(0);
    pub fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// One argument of a `Call*Method`/`NewObject` call (a `jvalue`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arg {
    Z(bool),
    B(i8),
    C(u16),
    S(i16),
    I(i32),
    J(i64),
    F(f32),
    D(f64),
    L(Obj),
}

/// The characters `GetStringUTFChars` returned (modified UTF-8, without the NUL), and the pointer
/// `ReleaseStringUTFChars` takes back.
#[derive(Debug)]
pub struct Utf {
    pub ptr: usize,
    pub bytes: Vec<u8>,
}

/// A native method to bind (`JNINativeMethod`).
#[derive(Clone, Copy, Debug)]
pub struct Native {
    pub name: &'static CStr,
    pub sig: &'static CStr,
    pub fn_ptr: usize,
}

/// The JNI functions Vigil uses.
pub trait Jni {
    fn find_class(&self, name: &CStr) -> Obj;
    fn get_object_class(&self, obj: Obj) -> Obj;
    fn get_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid;
    fn get_static_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid;
    fn get_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid;
    fn get_static_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid;

    fn call_object_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> Obj;
    fn call_boolean_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> bool;
    fn call_int_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> i32;
    fn call_float_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f32;
    fn call_double_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f64;
    fn call_void_method(&self, obj: Obj, mid: Mid, args: &[Arg]);
    fn call_static_object_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj;
    fn call_static_int_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> i32;
    fn call_static_void_method(&self, cls: Obj, mid: Mid, args: &[Arg]);
    fn new_object(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj;

    fn get_object_field(&self, obj: Obj, fid: Fid) -> Obj;
    fn get_boolean_field(&self, obj: Obj, fid: Fid) -> bool;
    fn get_int_field(&self, obj: Obj, fid: Fid) -> i32;
    fn get_float_field(&self, obj: Obj, fid: Fid) -> f32;
    fn get_double_field(&self, obj: Obj, fid: Fid) -> f64;
    fn get_static_object_field(&self, cls: Obj, fid: Fid) -> Obj;
    fn set_object_field(&self, obj: Obj, fid: Fid, value: Obj);

    fn new_global_ref(&self, obj: Obj) -> Obj;
    fn delete_global_ref(&self, obj: Obj);
    fn delete_local_ref(&self, obj: Obj);
    fn new_local_ref(&self, obj: Obj) -> Obj;
    fn new_weak_global_ref(&self, obj: Obj) -> Obj;
    fn delete_weak_global_ref(&self, obj: Obj);
    fn is_same_object(&self, a: Obj, b: Obj) -> bool;
    fn is_instance_of(&self, obj: Obj, cls: Obj) -> bool;

    fn exception_check(&self) -> bool;
    fn exception_clear(&self);
    fn exception_occurred(&self) -> Obj;

    /// `NewStringUTF`: the bytes up to the first NUL.
    fn new_string_utf(&self, bytes: &[u8]) -> Obj;
    fn get_string_utf_chars(&self, s: Obj) -> Option<Utf>;
    fn release_string_utf_chars(&self, s: Obj, chars: &Utf);
    fn get_array_length(&self, arr: Obj) -> i32;
    fn get_object_array_element(&self, arr: Obj, index: i32) -> Obj;
    /// No from a tape: 1.8.9 needs none.
    fn call_static_boolean_method(&self, _cls: Obj, _mid: Mid, _args: &[Arg]) -> bool {
        false
    }
    /// An `int[]` with these numbers. Null from a tape: 1.8.9 needs none.
    fn new_int_array(&self, _numbers: &[i32]) -> Obj {
        Obj::NULL
    }

    /// The first characters of a `char[]`, as many as `into` has room for; no where it has fewer. No from a tape: nothing on one needs it.
    fn get_chars(&self, _arr: Obj, _into: &mut [u16]) -> bool {
        false
    }

    /// As [`Jni::get_chars`], of a `byte[]`.
    fn get_bytes(&self, _arr: Obj, _into: &mut [u8]) -> bool {
        false
    }

    /// Tells one `long[]` from another ([`print_of_longs`]), without a copy of it. None where it is empty, and from a tape: nothing on one needs it.
    fn longs_print(&self, _arr: Obj) -> Option<u64> {
        None
    }

    fn define_class(&self, name: &CStr, loader: Obj, bytes: &[u8]) -> Obj;
    fn register_natives(&self, cls: Obj, methods: &[Native]) -> i32;
    fn push_local_frame(&self, capacity: i32) -> i32;
    fn pop_local_frame(&self, result: Obj) -> Obj;
}

/// Tells these numbers from others. (Four at once: the processor waits for each multiplication.)
pub fn print_of_longs(all: &[u64]) -> u64 {
    let mix = |all: u64, piece: u64| (all ^ piece).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
    let mut four = [all.len() as u64, 1, 2, 3];
    let pieces = all.chunks_exact(4);
    let rest = pieces.remainder();
    for p in pieces {
        for (one, piece) in four.iter_mut().zip(p) {
            *one = mix(*one, *piece);
        }
    }
    let [first, others @ ..] = four;
    others.iter().chain(rest).fold(first, |all, piece| mix(all, *piece))
}

/// `jniFailed(env)`: clears and reports a pending exception.
pub fn jni_failed(env: &dyn Jni) -> bool {
    if env.exception_check() {
        env.exception_clear();
        return true;
    }
    false
}

/// `jstringToUtf8(env, s)`: the string's modified UTF-8 bytes (empty for null), copied and released.
pub fn jstring_to_utf8(env: &dyn Jni, s: Obj) -> Vec<u8> {
    if s.is_null() {
        return Vec::new();
    }
    match env.get_string_utf_chars(s) {
        Some(c) => {
            let out = c.bytes.clone();
            env.release_string_utf_chars(s, &c);
            out
        }
        None => Vec::new(),
    }
}

/// The parameter types of a method signature (`(Ljava/lang/String;IZ)V` → `[b'L', b'I', b'Z']`) and its
/// return type; arrays count as `L`. None for a malformed signature.
pub fn parse_signature(sig: &[u8]) -> Option<(Vec<u8>, u8)> {
    if sig.first() != Some(&b'(') {
        return None;
    }
    let mut i = 1;
    let mut params = Vec::new();
    while i < sig.len() && sig[i] != b')' {
        let mut c = sig[i];
        let mut array = false;
        while c == b'[' {
            array = true;
            i += 1;
            c = *sig.get(i)?;
        }
        if c == b'L' {
            while *sig.get(i)? != b';' {
                i += 1;
            }
        }
        i += 1;
        params.push(if array { b'L' } else { c });
    }
    let ret = *sig.get(i + 1)?;
    Some((params, if ret == b'[' { b'L' } else { ret }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        assert_eq!(parse_signature(b"()V"), Some((vec![], b'V')));
        assert_eq!(
            parse_signature(b"(Ljava/lang/String;IZ[[DLfoo;F)[Ljava/lang/Object;"),
            Some((vec![b'L', b'I', b'Z', b'L', b'L', b'F'], b'L'))
        );
        assert_eq!(
            parse_signature(b"(IIIILnet/minecraft/entity/player/EntityPlayer;)Lnet/minecraft/item/ItemStack;")
                .unwrap()
                .0
                .len(),
            5
        );
        assert_eq!(parse_signature(b"x"), None);
    }
}
