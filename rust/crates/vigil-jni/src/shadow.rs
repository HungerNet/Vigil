//! The live shadow's JNI (P9_PLAN.md §4.3): the real JVM, read only. The Rust adapter reads the game at
//! the C++ runtime's read points through it; it never writes. `SetObjectField`, `DefineClass`,
//! `RegisterNatives` and every call of a method that is an effect in the C++ code (chat, sounds, screens,
//! clicks, scheduled tasks, the render-hook swap, team suffixes) are **refused**: nothing reaches the
//! game, the call answers null/0, and the refusal is kept for the shadow to report (a refusal is a
//! failure: the shadow stops).

use crate::jni::{Arg, Fid, Jni, Mid, Native, Obj, Utf};
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::CStr;

/// The methods the C++ runtime calls for their effect, by name and signature (MCP and obfuscated).
pub const EFFECTS: &[(&str, &str)] = &[
    ("printChatMessage", "(Lnet/minecraft/util/IChatComponent;)V"),
    ("a", "(Leu;)V"),
    ("sendChatMessage", "(Ljava/lang/String;)V"),
    ("e", "(Ljava/lang/String;)V"),
    ("addToSentMessages", "(Ljava/lang/String;)V"),
    ("playSound", "(Lnet/minecraft/client/audio/ISound;)V"),
    ("a", "(Lnet/minecraft/client/audio/ISound;)V"),
    ("displayGuiScreen", "(Lnet/minecraft/client/gui/GuiScreen;)V"),
    ("a", "(Lnet/minecraft/client/gui/GuiScreen;)V"),
    ("windowClick", "(IIIILnet/minecraft/entity/player/EntityPlayer;)Lnet/minecraft/item/ItemStack;"),
    ("a", "(IIIILnet/minecraft/entity/player/EntityPlayer;)Lnet/minecraft/item/ItemStack;"),
    ("addScheduledTask", "(Ljava/lang/Runnable;)Lcom/google/common/util/concurrent/ListenableFuture;"),
    (
        "copyRenderGlobalFields",
        "(Lnet/minecraft/client/renderer/RenderGlobal;Lnet/minecraft/client/renderer/RenderGlobal;)V",
    ),
    ("copyBfrFields", "(Lnet/minecraft/client/renderer/RenderGlobal;Lnet/minecraft/client/renderer/RenderGlobal;)V"),
    ("setSuffix", "(Ljava/lang/String;)V"),
    ("drawOutlinedBoundingBox", "(Lnet/minecraft/util/AxisAlignedBB;IIII)V"),
    ("a", "(Lnet/minecraft/util/AxisAlignedBB;IIII)V"),
    ("renderDebugBoundingBox", "(Lnet/minecraft/entity/Entity;DDDFF)V"),
];

/// A read-only view of a real `Jni`.
pub struct ShadowJni<'a> {
    inner: &'a dyn Jni,
    effects: RefCell<HashSet<usize>>,
    refusal: RefCell<Option<String>>,
}

impl std::fmt::Debug for ShadowJni<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ShadowJni")
    }
}

impl<'a> ShadowJni<'a> {
    pub fn new(inner: &'a dyn Jni) -> Self {
        ShadowJni { inner, effects: RefCell::new(HashSet::new()), refusal: RefCell::new(None) }
    }
    /// The first refused write since the last call (and clears it).
    pub fn take_refusal(&self) -> Option<String> {
        self.refusal.borrow_mut().take()
    }
    fn refuse(&self, what: &str) {
        let mut r = self.refusal.borrow_mut();
        if r.is_none() {
            *r = Some(what.to_string());
        }
    }
    fn note(&self, mid: Mid, name: &CStr, sig: &CStr) -> Mid {
        let (n, s) = (name.to_bytes(), sig.to_bytes());
        if !mid.is_null() && EFFECTS.iter().any(|(en, es)| en.as_bytes() == n && es.as_bytes() == s) {
            self.effects.borrow_mut().insert(mid.0);
        }
        mid
    }
    fn effect(&self, mid: Mid) -> bool {
        if self.effects.borrow().contains(&mid.0) {
            self.refuse("a call of a method with an effect on the game");
            return true;
        }
        false
    }
}

impl Jni for ShadowJni<'_> {
    fn find_class(&self, name: &CStr) -> Obj {
        self.inner.find_class(name)
    }
    fn get_object_class(&self, obj: Obj) -> Obj {
        self.inner.get_object_class(obj)
    }
    fn get_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid {
        self.note(self.inner.get_method_id(cls, name, sig), name, sig)
    }
    fn get_static_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid {
        self.note(self.inner.get_static_method_id(cls, name, sig), name, sig)
    }
    fn get_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid {
        self.inner.get_field_id(cls, name, sig)
    }
    fn get_static_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid {
        self.inner.get_static_field_id(cls, name, sig)
    }
    fn call_object_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> Obj {
        if self.effect(mid) {
            return Obj::NULL;
        }
        self.inner.call_object_method(obj, mid, args)
    }
    fn call_boolean_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> bool {
        if self.effect(mid) {
            return false;
        }
        self.inner.call_boolean_method(obj, mid, args)
    }
    fn call_int_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> i32 {
        if self.effect(mid) {
            return 0;
        }
        self.inner.call_int_method(obj, mid, args)
    }
    fn call_float_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f32 {
        if self.effect(mid) {
            return 0.0;
        }
        self.inner.call_float_method(obj, mid, args)
    }
    fn call_double_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f64 {
        if self.effect(mid) {
            return 0.0;
        }
        self.inner.call_double_method(obj, mid, args)
    }
    fn call_void_method(&self, obj: Obj, mid: Mid, args: &[Arg]) {
        if self.effect(mid) {
            return;
        }
        self.inner.call_void_method(obj, mid, args)
    }
    fn call_static_object_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj {
        if self.effect(mid) {
            return Obj::NULL;
        }
        self.inner.call_static_object_method(cls, mid, args)
    }
    fn call_static_int_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> i32 {
        if self.effect(mid) {
            return 0;
        }
        self.inner.call_static_int_method(cls, mid, args)
    }
    fn call_static_void_method(&self, cls: Obj, mid: Mid, args: &[Arg]) {
        if self.effect(mid) {
            return;
        }
        self.inner.call_static_void_method(cls, mid, args)
    }
    fn new_object(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj {
        self.inner.new_object(cls, mid, args)
    }
    fn get_object_field(&self, obj: Obj, fid: Fid) -> Obj {
        self.inner.get_object_field(obj, fid)
    }
    fn get_boolean_field(&self, obj: Obj, fid: Fid) -> bool {
        self.inner.get_boolean_field(obj, fid)
    }
    fn get_int_field(&self, obj: Obj, fid: Fid) -> i32 {
        self.inner.get_int_field(obj, fid)
    }
    fn get_float_field(&self, obj: Obj, fid: Fid) -> f32 {
        self.inner.get_float_field(obj, fid)
    }
    fn get_double_field(&self, obj: Obj, fid: Fid) -> f64 {
        self.inner.get_double_field(obj, fid)
    }
    fn get_static_object_field(&self, cls: Obj, fid: Fid) -> Obj {
        self.inner.get_static_object_field(cls, fid)
    }
    fn set_object_field(&self, _obj: Obj, _fid: Fid, _value: Obj) {
        self.refuse("SetObjectField");
    }
    fn new_global_ref(&self, obj: Obj) -> Obj {
        self.inner.new_global_ref(obj)
    }
    fn delete_global_ref(&self, obj: Obj) {
        self.inner.delete_global_ref(obj)
    }
    fn delete_local_ref(&self, obj: Obj) {
        self.inner.delete_local_ref(obj)
    }
    fn new_local_ref(&self, obj: Obj) -> Obj {
        self.inner.new_local_ref(obj)
    }
    fn new_weak_global_ref(&self, obj: Obj) -> Obj {
        self.inner.new_weak_global_ref(obj)
    }
    fn delete_weak_global_ref(&self, obj: Obj) {
        self.inner.delete_weak_global_ref(obj)
    }
    fn is_same_object(&self, a: Obj, b: Obj) -> bool {
        self.inner.is_same_object(a, b)
    }
    fn is_instance_of(&self, obj: Obj, cls: Obj) -> bool {
        self.inner.is_instance_of(obj, cls)
    }
    fn exception_check(&self) -> bool {
        self.inner.exception_check()
    }
    fn exception_clear(&self) {
        self.inner.exception_clear()
    }
    fn exception_occurred(&self) -> Obj {
        self.inner.exception_occurred()
    }
    fn new_string_utf(&self, bytes: &[u8]) -> Obj {
        self.inner.new_string_utf(bytes)
    }
    fn get_string_utf_chars(&self, s: Obj) -> Option<Utf> {
        self.inner.get_string_utf_chars(s)
    }
    fn release_string_utf_chars(&self, s: Obj, chars: &Utf) {
        self.inner.release_string_utf_chars(s, chars)
    }
    fn get_array_length(&self, arr: Obj) -> i32 {
        self.inner.get_array_length(arr)
    }
    fn get_object_array_element(&self, arr: Obj, index: i32) -> Obj {
        self.inner.get_object_array_element(arr, index)
    }
    fn define_class(&self, _name: &CStr, _loader: Obj, _bytes: &[u8]) -> Obj {
        self.refuse("DefineClass");
        Obj::NULL
    }
    fn register_natives(&self, _cls: Obj, _methods: &[Native]) -> i32 {
        self.refuse("RegisterNatives");
        -1
    }
    fn push_local_frame(&self, capacity: i32) -> i32 {
        self.inner.push_local_frame(capacity)
    }
    fn pop_local_frame(&self, result: Obj) -> Obj {
        self.inner.pop_local_frame(result)
    }
}
