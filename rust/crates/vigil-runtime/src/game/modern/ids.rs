//! What the modules of 1.21.11 look up in the game once and keep (`bindings!`), and calls that take a null or an exception for "nothing".

use crate::game::sampler::BindingReport;
use std::ffi::CStr;
use vigil_jni::jni::{Arg, Jni, Mid, Obj, jni_failed, jstring_to_utf8};

/// How a class is found: `class_finder::find_class`, or a test's.
pub type Find = fn(&dyn Jni, &CStr) -> Obj;

/// What is looked up once: classes and what they declare. `class` keeps the class itself, `value` a static field's value, both as global
/// references.
macro_rules! bindings {
    ($($class:literal { $($kind:ident $id:ident $(= $name:literal $sig:literal)?;)* })*) => {
        #[derive(Clone, Copy, Debug, Default)]
        struct Ids { $($($id: bindings!(@type $kind),)*)* }

        impl Ids {
            fn find(env: &dyn Jni, find: $crate::game::modern::ids::Find, report: &mut BindingReport) -> Ids {
                let mut ids = Ids::default();
                $({
                    let class = find(env, $class);
                    $(
                        ids.$id = bindings!(@find $kind env class $($name $sig)?);
                        $crate::game::modern::ids::note(report, ids.$id.is_null(), stringify!($id));
                    )*
                    env.delete_local_ref(class);
                })*
                ids
            }

            /// The global references.
            #[allow(dead_code, reason = "the client's stay until the game ends")]
            fn kept(&self) -> Vec<Obj> {
                [$($(bindings!(@kept $kind self.$id),)*)*].into_iter().flatten().filter(|o| !o.is_null()).collect()
            }
        }

        /// Every class, name and type that is asked for.
        #[cfg(test)]
        pub(in crate::game::modern) const ASKED: &[(&std::ffi::CStr, &[(&str, &std::ffi::CStr, &std::ffi::CStr)])] =
            &[$(($class, &[$($((stringify!($kind), $name, $sig),)?)*]),)*];
    };
    (@type field) => { Fid };
    (@type method) => { Mid };
    (@type static_method) => { Mid };
    (@type class) => { Obj };
    (@type value) => { Obj };
    (@find field $env:ident $c:ident $name:literal $sig:literal) => { $crate::game::modern::ids::asked($env, $c, |e| e.get_field_id($c, $name, $sig)) };
    (@find method $env:ident $c:ident $name:literal $sig:literal) => { $crate::game::modern::ids::asked($env, $c, |e| e.get_method_id($c, $name, $sig)) };
    (@find static_method $env:ident $c:ident $name:literal $sig:literal) => {
        $crate::game::modern::ids::asked($env, $c, |e| e.get_static_method_id($c, $name, $sig))
    };
    (@find class $env:ident $c:ident) => { $crate::game::modern::ids::keep($env, $env.new_local_ref($c)) };
    (@find value $env:ident $c:ident $name:literal $sig:literal) => {{
        let field = $crate::game::modern::ids::asked($env, $c, |e| e.get_static_field_id($c, $name, $sig));
        let value = if field.is_null() { Obj::NULL } else { $env.get_static_object_field($c, field) };
        $crate::game::modern::ids::keep($env, value)
    }};
    (@kept class $id:expr) => { Some($id) };
    (@kept value $id:expr) => { Some($id) };
    (@kept $other:ident $id:expr) => { None };
}
pub(in crate::game::modern) use bindings;

pub fn asked<T: Default>(env: &dyn Jni, class: Obj, ask: impl Fn(&dyn Jni) -> T) -> T {
    if class.is_null() {
        return T::default();
    }
    let id = ask(env);
    if jni_failed(env) { T::default() } else { id }
}

/// A global reference in place of a local one.
pub fn keep(env: &dyn Jni, local: Obj) -> Obj {
    if jni_failed(env) || local.is_null() {
        return Obj::NULL;
    }
    let kept = env.new_global_ref(local);
    env.delete_local_ref(local);
    kept
}

pub fn note(report: &mut BindingReport, missing: bool, what: &str) {
    report.total += 1;
    if missing {
        report.missing += 1;
        report.notes.push(format!("missing: {what}"));
    }
}

/// `obj.method(args)`, or null: a null object or method, or an exception.
pub fn object(env: &dyn Jni, obj: Obj, method: Mid, args: &[Arg]) -> Obj {
    if obj.is_null() || method.is_null() {
        return Obj::NULL;
    }
    let value = env.call_object_method(obj, method, args);
    if jni_failed(env) { Obj::NULL } else { value }
}

pub fn yes(env: &dyn Jni, obj: Obj, method: Mid) -> bool {
    !method.is_null() && env.call_boolean_method(obj, method, &[]) & !jni_failed(env)
}

pub fn int(env: &dyn Jni, obj: Obj, method: Mid, args: &[Arg]) -> Option<i32> {
    if obj.is_null() || method.is_null() {
        return None;
    }
    let value = env.call_int_method(obj, method, args);
    if jni_failed(env) { None } else { Some(value) }
}

pub fn float(env: &dyn Jni, obj: Obj, method: Mid, args: &[Arg]) -> Option<f32> {
    if obj.is_null() || method.is_null() {
        return None;
    }
    let value = env.call_float_method(obj, method, args);
    if jni_failed(env) { None } else { Some(value) }
}

/// The text of a Java string, which is given back.
pub fn text(env: &dyn Jni, string: Obj) -> Vec<u8> {
    let bytes = jstring_to_utf8(env, string);
    env.delete_local_ref(string);
    bytes
}
