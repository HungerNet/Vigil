//! Minecraft's classes through its own class loader (Lunar Client loads them in a custom loader), cached as global references,
//! and member lookups that try several signatures. The order of the JNI calls is the frozen tapes', short-circuits included.

use super::jvm::globals;
use crate::log;
use std::collections::{BTreeSet, HashMap};
use std::ffi::CStr;
use std::sync::{Mutex, MutexGuard, PoisonError};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj};

#[derive(Debug, Default)]
struct Finder {
    classes: HashMap<Vec<u8>, Obj>,
    loader: Obj,
    misses: BTreeSet<Vec<u8>>,
}

static FINDER: Mutex<Option<Finder>> = Mutex::new(None);

fn finder() -> MutexGuard<'static, Option<Finder>> {
    FINDER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with<R>(f: impl FnOnce(&mut Finder) -> R) -> R {
    f(finder().get_or_insert_with(Finder::default))
}

/// `LogMiss`: once per kind and name.
fn log_miss(kind: &str, name: &[u8], detail: &[u8]) {
    let mut key = kind.as_bytes().to_vec();
    key.push(b':');
    key.extend_from_slice(name);
    if !with(|f| f.misses.insert(key)) {
        return;
    }
    let mut m = format!("JNI miss {kind} ").into_bytes();
    m.extend_from_slice(name);
    m.extend_from_slice(b" (");
    m.extend_from_slice(detail);
    m.push(b')');
    log::write(b"runtime", &m);
}

fn jni_ok(env: &dyn Jni) -> bool {
    !env.exception_check()
}

fn load_class_via_loader(env: &dyn Jni, loader: Obj, slash_path: &[u8]) -> Obj {
    if loader.is_null() {
        return Obj::NULL;
    }
    let loader_class = env.get_object_class(loader);
    if loader_class.is_null() {
        return Obj::NULL;
    }
    let mid_load = env.get_method_id(loader_class, c"loadClass", c"(Ljava/lang/String;)Ljava/lang/Class;");
    env.delete_local_ref(loader_class);
    if mid_load.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let dot: Vec<u8> = slash_path.iter().map(|&c| if c == b'/' { b'.' } else { c }).collect();
    let jname = env.new_string_utf(&dot);
    if jname.is_null() {
        return Obj::NULL;
    }
    let cls = env.call_object_method(loader, mid_load, &[Arg::L(jname)]);
    env.delete_local_ref(jname);
    if !jni_ok(env) {
        env.exception_clear();
        return Obj::NULL;
    }
    cls
}

pub(super) fn find_client_thread(env: &dyn Jni) -> Obj {
    let thread_cls = env.find_class(c"java/lang/Thread");
    if thread_cls.is_null() {
        return Obj::NULL;
    }
    let mid_all = env.get_static_method_id(thread_cls, c"getAllStackTraces", c"()Ljava/util/Map;");
    if mid_all.is_null() {
        env.exception_clear();
        env.delete_local_ref(thread_cls);
        return Obj::NULL;
    }
    let map = env.call_static_object_method(thread_cls, mid_all, &[]);
    if !jni_ok(env) || map.is_null() {
        env.exception_clear();
        env.delete_local_ref(thread_cls);
        return Obj::NULL;
    }
    let map_cls = env.get_object_class(map);
    let mid_key_set = env.get_method_id(map_cls, c"keySet", c"()Ljava/util/Set;");
    env.delete_local_ref(map_cls);
    if mid_key_set.is_null() {
        env.exception_clear();
        env.delete_local_ref(map);
        env.delete_local_ref(thread_cls);
        return Obj::NULL;
    }
    let key_set = env.call_object_method(map, mid_key_set, &[]);
    env.delete_local_ref(map);
    if !jni_ok(env) || key_set.is_null() {
        env.exception_clear();
        env.delete_local_ref(thread_cls);
        return Obj::NULL;
    }
    let set_cls = env.get_object_class(key_set);
    let mid_iterator = env.get_method_id(set_cls, c"iterator", c"()Ljava/util/Iterator;");
    env.delete_local_ref(set_cls);
    if mid_iterator.is_null() {
        env.exception_clear();
        env.delete_local_ref(key_set);
        env.delete_local_ref(thread_cls);
        return Obj::NULL;
    }
    let it = env.call_object_method(key_set, mid_iterator, &[]);
    env.delete_local_ref(key_set);
    if !jni_ok(env) || it.is_null() {
        env.exception_clear();
        env.delete_local_ref(thread_cls);
        return Obj::NULL;
    }
    let it_cls = env.get_object_class(it);
    let mid_has_next = env.get_method_id(it_cls, c"hasNext", c"()Z");
    let mid_next = env.get_method_id(it_cls, c"next", c"()Ljava/lang/Object;");
    let mid_get_name = env.get_method_id(thread_cls, c"getName", c"()Ljava/lang/String;");
    env.delete_local_ref(it_cls);
    let mut found = Obj::NULL;
    if !mid_has_next.is_null() && !mid_next.is_null() && !mid_get_name.is_null() {
        while env.call_boolean_method(it, mid_has_next, &[]) {
            if !jni_ok(env) {
                break;
            }
            let thread = env.call_object_method(it, mid_next, &[]);
            if thread.is_null() || env.exception_check() {
                env.exception_clear();
                break;
            }
            let jn = env.call_object_method(thread, mid_get_name, &[]);
            if !jn.is_null() && !env.exception_check() {
                let chars = env.get_string_utf_chars(jn);
                let matched = chars.as_ref().is_some_and(|c| {
                    let name = c.bytes.split(|&b| b == 0).next().unwrap_or_default();
                    // Not Java's own "HttpClient-…", which a modern game has as well.
                    name == b"Client thread"
                        || name == b"Render thread"
                        || (name.windows(6).any(|w| w == b"Client") && !name.starts_with(b"HttpClient"))
                });
                if let Some(c) = chars {
                    env.release_string_utf_chars(jn, &c);
                }
                if matched {
                    found = thread;
                    env.delete_local_ref(jn);
                    break;
                }
            }
            env.exception_clear();
            if !jn.is_null() {
                env.delete_local_ref(jn);
            }
            env.delete_local_ref(thread);
        }
    }
    env.delete_local_ref(it);
    env.delete_local_ref(thread_cls);
    found
}

/// `LunarResolveClassLoader`: Minecraft's class loader (a global reference, kept), or null.
pub fn resolve_class_loader(env: &dyn Jni) -> Obj {
    let cached = with(|f| f.loader);
    if !cached.is_null() {
        return cached;
    }
    let inject = globals().inject_class_loader;
    if !inject.is_null() {
        let l = env.new_global_ref(inject);
        with(|f| f.loader = l);
        return l;
    }
    let thread = find_client_thread(env);
    if thread.is_null() {
        return Obj::NULL;
    }
    let thread_cls = env.get_object_class(thread);
    let mid_ctx = env.get_method_id(thread_cls, c"getContextClassLoader", c"()Ljava/lang/ClassLoader;");
    env.delete_local_ref(thread_cls);
    let mut loader = Obj::NULL;
    if !mid_ctx.is_null() {
        loader = env.call_object_method(thread, mid_ctx, &[]);
        if !jni_ok(env) {
            env.exception_clear();
            loader = Obj::NULL;
        }
    }
    env.delete_local_ref(thread);
    let g = *globals();
    if loader.is_null() && !g.mc_class.is_null() && !g.mid_get_minecraft.is_null() {
        let mc = env.call_static_object_method(g.mc_class, g.mid_get_minecraft, &[]);
        if !mc.is_null() && !env.exception_check() {
            let obj_cls = env.find_class(c"java/lang/Object");
            let cls_cls = env.find_class(c"java/lang/Class");
            if !obj_cls.is_null() && !cls_cls.is_null() {
                let mid_get_class = env.get_method_id(obj_cls, c"getClass", c"()Ljava/lang/Class;");
                let mid_get_loader = env.get_method_id(cls_cls, c"getClassLoader", c"()Ljava/lang/ClassLoader;");
                if !mid_get_class.is_null() && !mid_get_loader.is_null() {
                    let mc_cls_obj = env.call_object_method(mc, mid_get_class, &[]);
                    if !mc_cls_obj.is_null() {
                        loader = env.call_object_method(mc_cls_obj, mid_get_loader, &[]);
                        env.delete_local_ref(mc_cls_obj);
                    }
                }
            }
            if !obj_cls.is_null() {
                env.delete_local_ref(obj_cls);
            }
            if !cls_cls.is_null() {
                env.delete_local_ref(cls_cls);
            }
        }
        env.exception_clear();
        if !mc.is_null() {
            env.delete_local_ref(mc);
        }
    }
    if !loader.is_null() {
        let l = env.new_global_ref(loader);
        with(|f| f.loader = l);
        if globals().inject_class_loader.is_null() {
            let i = env.new_global_ref(loader);
            globals().inject_class_loader = i;
        }
        env.delete_local_ref(loader);
    }
    with(|f| f.loader)
}

fn bytes(c: &CStr) -> &[u8] {
    c.to_bytes()
}

/// `LunarGetFieldIDFlexible`: the first signature that resolves; a miss is logged once.
pub fn field_id_flexible(env: &dyn Jni, cls: Obj, name: &CStr, sigs: &[&CStr]) -> Fid {
    if cls.is_null() || sigs.is_empty() {
        return Fid::default();
    }
    for sig in sigs {
        let fid = env.get_field_id(cls, name, sig);
        if !fid.is_null() && !env.exception_check() {
            return fid;
        }
        env.exception_clear();
    }
    log_miss("field", bytes(name), bytes(sigs[0]));
    Fid::default()
}

/// `LunarGetMethodIDFlexible`.
pub fn method_id_flexible(env: &dyn Jni, cls: Obj, name: &CStr, sigs: &[&CStr]) -> Mid {
    if cls.is_null() || sigs.is_empty() {
        return Mid::default();
    }
    for sig in sigs {
        let mid = env.get_method_id(cls, name, sig);
        if !mid.is_null() && !env.exception_check() {
            return mid;
        }
        env.exception_clear();
    }
    log_miss("method", bytes(name), bytes(sigs[0]));
    Mid::default()
}

/// `LunarGetStaticMethodIDFlexible` (a miss is not logged).
pub fn static_method_id_flexible(env: &dyn Jni, cls: Obj, name: &CStr, sigs: &[&CStr]) -> Mid {
    if cls.is_null() || sigs.is_empty() {
        return Mid::default();
    }
    for sig in sigs {
        let mid = env.get_static_method_id(cls, name, sig);
        if !mid.is_null() && !env.exception_check() {
            return mid;
        }
        env.exception_clear();
    }
    Mid::default()
}

/// A class as the loader of the game's thread has it, a local reference, or null; not kept.
pub fn find_in_the_games_loader(env: &dyn Jni, slash_path: &CStr) -> Obj {
    let loader = resolve_class_loader(env);
    load_class_via_loader(env, loader, slash_path.to_bytes())
}

/// The same with the loader that was found before, and nothing is kept: for a look outside the tape.
pub fn find_in_the_known_loader(env: &dyn Jni, slash_path: &CStr) -> Obj {
    load_class_via_loader(env, with(|f| f.loader), slash_path.to_bytes())
}

/// `LunarFindClass`: a local reference to the class (cached as a global one), or null.
pub fn find_class(env: &dyn Jni, slash_path: &CStr) -> Obj {
    let key = slash_path.to_bytes();
    if let Some(&g) = with(|f| f.classes.get(key).copied()).as_ref().filter(|g| !g.is_null()) {
        return env.new_local_ref(g);
    }
    let mut loaded = Obj::NULL;
    let mut via = String::new();
    let loader = resolve_class_loader(env);
    if !loader.is_null() {
        let cls = load_class_via_loader(env, loader, key);
        if !cls.is_null() {
            loaded = cls;
            via = "ClassLoader".into();
        } else {
            env.exception_clear();
            via = "ClassLoader (miss)".into();
        }
    }
    if loaded.is_null() {
        let direct = env.find_class(slash_path);
        if !direct.is_null() && !env.exception_check() {
            loaded = direct;
            via = if via.is_empty() { "FindClass".into() } else { via + "+FindClass" };
        } else {
            env.exception_clear();
        }
    }
    if via.is_empty() {
        via = "none".into();
    }
    if loaded.is_null() {
        log_miss("class", key, via.as_bytes());
        return Obj::NULL;
    }
    let global = env.new_global_ref(loaded);
    env.delete_local_ref(loaded);
    if global.is_null() {
        return Obj::NULL;
    }
    with(|f| f.classes.insert(key.to_vec(), global));
    env.new_local_ref(global)
}

/// `LunarClassFinderShutdown`: the cached classes and the loader released.
pub fn shutdown(env: &dyn Jni) {
    let (classes, loader) = with(|f| (std::mem::take(&mut f.classes), std::mem::take(&mut f.loader)));
    for g in classes.values().filter(|g| !g.is_null()) {
        env.delete_global_ref(*g);
    }
    if !loader.is_null() {
        env.delete_global_ref(loader);
    }
}
