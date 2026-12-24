//! The replay JNI (P9_PLAN.md §4.2): a `Jni` that answers every call from a tape. Each call becomes an
//! outward `jni` call of the replay session (`Exchange`): the session compares the call and its arguments
//! with the tape's next record on this thread, and returns the tape's answer. Handles are tape
//! identities dressed as addresses (`MARK | id << 3`), so the runtime passes them back unchanged.

use crate::jni::{Arg, Fid, Jni, Mid, Native, Obj, Utf};
use crate::ops::jni as op;
use crate::tape::{Value, tag};
use std::cell::RefCell;
use std::ffi::CStr;

pub use crate::session::Exchange;

/// Part of every object's address: no window has a number like this, so a window that is named in a log line is not taken for an object.
const MARK: usize = 1 << 46;

pub fn obj_of(id: u64) -> Obj {
    if id == 0 {
        return Obj(0);
    }
    ISSUED.with(|i| i.borrow_mut().insert(id));
    Obj(MARK | (id as usize) << 3)
}

thread_local! {
    /// The object identities this thread's replay environment has handed the runtime.
    static ISSUED: RefCell<std::collections::HashSet<u64>> = RefCell::new(std::collections::HashSet::new());
}

/// The identity of `ptr` when it is a reference the replay environment handed out (a log line that
/// prints a reference names it so: [`crate::record::pointer_names`]).
pub fn issued(ptr: u64) -> Option<u64> {
    let id = id_of(Obj(ptr as usize));
    (ptr as usize & MARK != 0 && ptr & 7 == 0 && id != 0 && ISSUED.with(|i| i.borrow().contains(&id))).then_some(id)
}
pub fn id_of(o: Obj) -> u64 {
    ((o.0 & !MARK) >> 3) as u64
}

/// The tape's value for a handle the runtime passes.
pub fn obj_value(o: Obj) -> Value {
    Value::Obj(id_of(o))
}

fn arg_value(a: &Arg) -> Value {
    match *a {
        Arg::Z(b) => Value::Bool(b),
        Arg::B(v) => Value::Byte(v),
        Arg::C(v) => Value::Char(v),
        Arg::S(v) => Value::Short(v),
        Arg::I(v) => Value::Int(v),
        Arg::J(v) => Value::Long(v),
        Arg::F(v) => Value::f32(v),
        Arg::D(v) => Value::f64(v),
        Arg::L(o) => obj_value(o),
    }
}

fn bytes(s: &CStr) -> Value {
    Value::Bytes(s.to_bytes().to_vec())
}

/// A `Jni` answered by a replay session.
pub struct ReplayJni<'a> {
    ex: &'a dyn Exchange,
    strings: RefCell<Vec<Vec<u8>>>,
}

impl std::fmt::Debug for ReplayJni<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReplayJni")
    }
}

impl<'a> ReplayJni<'a> {
    pub fn new(ex: &'a dyn Exchange) -> Self {
        ReplayJni { ex, strings: RefCell::new(Vec::new()) }
    }

    fn call(&self, code: u16, outs: Vec<Value>) -> Value {
        self.ex.call(tag::JNI, code, outs).into_iter().next().unwrap_or(Value::Void)
    }

    fn obj(&self, code: u16, outs: Vec<Value>) -> Obj {
        obj_of(self.call(code, outs).as_obj())
    }

    fn method_call(&self, code: u16, target: Obj, mid: Mid, args: &[Arg]) -> Value {
        let mut outs = vec![obj_value(target), Value::Mid((mid.0 >> 3) as u64)];
        outs.extend(args.iter().map(arg_value));
        self.call(code, outs)
    }
}

fn mid_of(v: &Value) -> Mid {
    match *v {
        Value::Mid(id) => Mid((id as usize) << 3),
        _ => Mid(0),
    }
}
fn fid_of(v: &Value) -> Fid {
    match *v {
        Value::Fid(id) => Fid((id as usize) << 3),
        _ => Fid(0),
    }
}
fn fid_value(f: Fid) -> Value {
    Value::Fid((f.0 >> 3) as u64)
}

impl Jni for ReplayJni<'_> {
    fn find_class(&self, name: &CStr) -> Obj {
        self.obj(op::FIND_CLASS, vec![bytes(name)])
    }
    fn get_object_class(&self, obj: Obj) -> Obj {
        self.obj(op::GET_OBJECT_CLASS, vec![obj_value(obj)])
    }
    fn get_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid {
        mid_of(&self.call(op::GET_METHOD_ID, vec![obj_value(cls), bytes(name), bytes(sig)]))
    }
    fn get_static_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid {
        mid_of(&self.call(op::GET_STATIC_METHOD_ID, vec![obj_value(cls), bytes(name), bytes(sig)]))
    }
    fn get_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid {
        fid_of(&self.call(op::GET_FIELD_ID, vec![obj_value(cls), bytes(name), bytes(sig)]))
    }
    fn get_static_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid {
        fid_of(&self.call(op::GET_STATIC_FIELD_ID, vec![obj_value(cls), bytes(name), bytes(sig)]))
    }
    fn call_object_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> Obj {
        obj_of(self.method_call(op::CALL_OBJECT_METHOD, obj, mid, args).as_obj())
    }
    fn call_boolean_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> bool {
        self.method_call(op::CALL_BOOLEAN_METHOD, obj, mid, args).as_bool()
    }
    fn call_int_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> i32 {
        self.method_call(op::CALL_INT_METHOD, obj, mid, args).as_i64() as i32
    }
    fn call_float_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f32 {
        self.method_call(op::CALL_FLOAT_METHOD, obj, mid, args).as_f32()
    }
    fn call_double_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f64 {
        self.method_call(op::CALL_DOUBLE_METHOD, obj, mid, args).as_f64()
    }
    fn call_void_method(&self, obj: Obj, mid: Mid, args: &[Arg]) {
        self.method_call(op::CALL_VOID_METHOD, obj, mid, args);
    }
    fn call_static_object_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj {
        obj_of(self.method_call(op::CALL_STATIC_OBJECT_METHOD, cls, mid, args).as_obj())
    }
    fn call_static_int_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> i32 {
        self.method_call(op::CALL_STATIC_INT_METHOD, cls, mid, args).as_i64() as i32
    }
    fn call_static_void_method(&self, cls: Obj, mid: Mid, args: &[Arg]) {
        self.method_call(op::CALL_STATIC_VOID_METHOD, cls, mid, args);
    }
    fn new_object(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj {
        obj_of(self.method_call(op::NEW_OBJECT, cls, mid, args).as_obj())
    }
    fn get_object_field(&self, obj: Obj, fid: Fid) -> Obj {
        self.obj(op::GET_OBJECT_FIELD, vec![obj_value(obj), fid_value(fid)])
    }
    fn get_boolean_field(&self, obj: Obj, fid: Fid) -> bool {
        self.call(op::GET_BOOLEAN_FIELD, vec![obj_value(obj), fid_value(fid)]).as_bool()
    }
    fn get_int_field(&self, obj: Obj, fid: Fid) -> i32 {
        self.call(op::GET_INT_FIELD, vec![obj_value(obj), fid_value(fid)]).as_i64() as i32
    }
    fn get_float_field(&self, obj: Obj, fid: Fid) -> f32 {
        self.call(op::GET_FLOAT_FIELD, vec![obj_value(obj), fid_value(fid)]).as_f32()
    }
    fn get_double_field(&self, obj: Obj, fid: Fid) -> f64 {
        self.call(op::GET_DOUBLE_FIELD, vec![obj_value(obj), fid_value(fid)]).as_f64()
    }
    fn get_static_object_field(&self, cls: Obj, fid: Fid) -> Obj {
        self.obj(op::GET_STATIC_OBJECT_FIELD, vec![obj_value(cls), fid_value(fid)])
    }
    fn set_object_field(&self, obj: Obj, fid: Fid, value: Obj) {
        self.call(op::SET_OBJECT_FIELD, vec![obj_value(obj), fid_value(fid), obj_value(value)]);
    }
    fn new_global_ref(&self, obj: Obj) -> Obj {
        self.obj(op::NEW_GLOBAL_REF, vec![obj_value(obj)])
    }
    fn delete_global_ref(&self, obj: Obj) {
        self.call(op::DELETE_GLOBAL_REF, vec![obj_value(obj)]);
    }
    fn delete_local_ref(&self, obj: Obj) {
        self.call(op::DELETE_LOCAL_REF, vec![obj_value(obj)]);
    }
    fn new_local_ref(&self, obj: Obj) -> Obj {
        self.obj(op::NEW_LOCAL_REF, vec![obj_value(obj)])
    }
    fn new_weak_global_ref(&self, obj: Obj) -> Obj {
        self.obj(op::NEW_WEAK_GLOBAL_REF, vec![obj_value(obj)])
    }
    fn delete_weak_global_ref(&self, obj: Obj) {
        self.call(op::DELETE_WEAK_GLOBAL_REF, vec![obj_value(obj)]);
    }
    fn is_same_object(&self, a: Obj, b: Obj) -> bool {
        self.call(op::IS_SAME_OBJECT, vec![obj_value(a), obj_value(b)]).as_bool()
    }
    fn is_instance_of(&self, obj: Obj, cls: Obj) -> bool {
        self.call(op::IS_INSTANCE_OF, vec![obj_value(obj), obj_value(cls)]).as_bool()
    }
    fn exception_check(&self) -> bool {
        self.call(op::EXCEPTION_CHECK, vec![]).as_bool()
    }
    fn exception_clear(&self) {
        self.call(op::EXCEPTION_CLEAR, vec![]);
    }
    fn exception_occurred(&self) -> Obj {
        self.obj(op::EXCEPTION_OCCURRED, vec![])
    }
    fn new_string_utf(&self, b: &[u8]) -> Obj {
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        self.obj(op::NEW_STRING_UTF, vec![Value::Bytes(b[..end].to_vec())])
    }
    fn get_string_utf_chars(&self, s: Obj) -> Option<Utf> {
        match self.call(op::GET_STRING_UTF_CHARS, vec![obj_value(s)]) {
            Value::Bytes(b) => {
                let mut strings = self.strings.borrow_mut();
                strings.push(b.clone());
                Some(Utf { ptr: strings.len(), bytes: b })
            }
            _ => None,
        }
    }
    fn release_string_utf_chars(&self, s: Obj, _chars: &Utf) {
        self.call(op::RELEASE_STRING_UTF_CHARS, vec![obj_value(s)]);
    }
    fn get_array_length(&self, arr: Obj) -> i32 {
        self.call(op::GET_ARRAY_LENGTH, vec![obj_value(arr)]).as_i64() as i32
    }
    fn get_object_array_element(&self, arr: Obj, index: i32) -> Obj {
        self.obj(op::GET_OBJECT_ARRAY_ELEMENT, vec![obj_value(arr), Value::Int(index)])
    }
    fn define_class(&self, name: &CStr, loader: Obj, b: &[u8]) -> Obj {
        self.obj(op::DEFINE_CLASS, vec![bytes(name), obj_value(loader), Value::Bytes(b.to_vec())])
    }
    fn register_natives(&self, cls: Obj, methods: &[Native]) -> i32 {
        let mut outs = vec![obj_value(cls)];
        for m in methods {
            outs.push(bytes(m.name));
            outs.push(bytes(m.sig));
        }
        self.call(op::REGISTER_NATIVES, outs).as_i64() as i32
    }
    fn push_local_frame(&self, capacity: i32) -> i32 {
        self.call(op::PUSH_LOCAL_FRAME, vec![Value::Int(capacity)]).as_i64() as i32
    }
    fn pop_local_frame(&self, result: Obj) -> Obj {
        self.obj(op::POP_LOCAL_FRAME, vec![obj_value(result)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_is_known_by_its_address_and_a_window_is_no_object() {
        for id in [1, 49_156, 1 << 40] {
            let o = obj_of(id);
            assert_eq!((id_of(o), issued(o.0 as u64)), (id, Some(id)));
            assert_eq!(issued(id << 3), None, "a window of that number");
        }
        assert_eq!((obj_of(0).0, id_of(Obj(0)), issued(0)), (0, 0, None));
        assert_eq!(issued((MARK | 7 << 3) as u64), None, "never handed out");
    }
}
