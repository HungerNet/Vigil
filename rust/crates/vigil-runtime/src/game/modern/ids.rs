//! What the modules of a modern game look up in it once and keep (`bindings!`), and calls that take a null or an exception for "nothing".

use crate::game::sampler::BindingReport;
use std::ffi::CStr;
use vigil_detection::rules::Game;
use vigil_jni::jni::{Arg, Jni, Mid, Obj, jni_failed, jstring_to_utf8};

/// How a class is found: `class_finder::find_class`, or a test's.
pub type Find = fn(&dyn Jni, &CStr) -> Obj;

/// The versions that have a member.
#[derive(Clone, Copy, Debug, Default)]
pub struct Span {
    pub since: Option<Game>,
    pub before: Option<Game>,
}

impl Span {
    pub fn has(self, game: Game) -> bool {
        self.since.is_none_or(|v| game >= v) && self.before.is_none_or(|v| game < v)
    }
}

/// One class, and what is asked of it: the kind, the name, the type, the versions. (Name and type are empty for the class itself.)
#[cfg(test)]
pub type Asked = (&'static CStr, &'static [(&'static str, &'static CStr, &'static CStr, Span)]);

/// What is looked up once: classes and what they declare. `class` keeps the class itself, `value` a static field's value, both as global
/// references. Not every version has everything: `[since V26_1_2]`, `[before V26_1_2]`, `[since V26_1_2 before V26_4]`. What the game's version does not have stays null and
/// does not count as missing.
macro_rules! bindings {
    ($($class:literal { $($kind:ident $id:ident $(= $name:literal $sig:literal)? $([$($when:tt)+])?;)* })*) => {
        #[derive(Clone, Copy, Debug, Default)]
        struct Ids { $($($id: bindings!(@type $kind),)*)* }

        impl Ids {
            fn find(env: &dyn Jni, find: $crate::game::modern::ids::Find, report: &mut BindingReport) -> Ids {
                let mut ids = Ids::default();
                let game = $crate::names::game();
                $({
                    let mut class = Obj::NULL;
                    let mut asked = false;
                    $(
                        if bindings!(@when $($($when)+)?).has(game) {
                            if !std::mem::replace(&mut asked, true) {
                                class = find(env, $class);
                            }
                            ids.$id = bindings!(@find $kind env class $($name $sig)?);
                            $crate::game::modern::ids::note(report, ids.$id.is_null(), stringify!($id));
                        }
                    )*
                    if !class.is_null() {
                        env.delete_local_ref(class);
                    }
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
        pub(in crate::game::modern) const ASKED: &[$crate::game::modern::ids::Asked] =
            &[$(($class, &[$((
                stringify!($kind),
                bindings!(@or_none $($name)?),
                bindings!(@or_none $($sig)?),
                bindings!(@when $($($when)+)?),
            ),)*]),)*];
    };
    (@or_none) => { c"" };
    (@or_none $text:literal) => { $text };
    (@when) => { $crate::game::modern::ids::Span { since: None, before: None } };
    (@when since $v:ident) => {
        $crate::game::modern::ids::Span { since: Some(vigil_detection::rules::Game::$v), before: None }
    };
    (@when since $v:ident before $w:ident) => {
        $crate::game::modern::ids::Span {
            since: Some(vigil_detection::rules::Game::$v),
            before: Some(vigil_detection::rules::Game::$w),
        }
    };
    (@when before $v:ident) => {
        $crate::game::modern::ids::Span { since: None, before: Some(vigil_detection::rules::Game::$v) }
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

/// As [`object`], of a class.
pub fn static_object(env: &dyn Jni, class: Obj, method: Mid, args: &[Arg]) -> Obj {
    if class.is_null() || method.is_null() {
        return Obj::NULL;
    }
    let value = env.call_static_object_method(class, method, args);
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

/// Whether `class.method(args)` says yes.
pub fn static_yes(env: &dyn Jni, class: Obj, method: Mid, args: &[Arg]) -> bool {
    !class.is_null() && !method.is_null() && env.call_static_boolean_method(class, method, args) & !jni_failed(env)
}

/// The text of a Java string, which is given back.
pub fn text(env: &dyn Jni, string: Obj) -> Vec<u8> {
    let bytes = jstring_to_utf8(env, string);
    env.delete_local_ref(string);
    bytes
}
