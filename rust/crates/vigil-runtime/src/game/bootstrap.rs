//! The bootstrap's JNI: attaching to the JVM, the Minecraft class and its loader, the client pump class and its native, and scheduling the pump. The rest of the bootstrap is the platform's (`vigil-platform`): the claim, the window search, the hooks.
//!
//! The order of the boundary calls is fixed: strict replay compares it with the frozen tapes, the JVM's invoke interface through the
//! `vm` taps, the pump's in-flight flag through the `platform` tap, and JNI through the caller's environment. [`current_env`] and
//! [`frame_pump`] are the present hook's JNI. A failed start writes its line to the log and leaves the user's message to the
//! platform ([`fail`]).

use crate::game::{class_finder, failure, jvm, runtime};
use crate::names::{self, Naming};
use crate::{log, replay};
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use vigil_app::compatibility::Loader;
use vigil_detection::rules::Game;
use vigil_jni::jni::{Arg, Jni, Mid, Native, Obj, jni_failed};
use vigil_jni::ops::vm as vop;
use vigil_jni::record;
use vigil_jni::tape::{Value, tag};
use vigil_jni::taps::platform as pop;

/// The startup failures (`sys::entries::attach`'s errors), each with its log line written.
pub mod fail {
    /// No JVM after the retries ("could not attach to the JVM").
    pub const JVM: i32 = 1;
    /// The Minecraft class was not found after the retries.
    pub const MINECRAFT_CLASS: i32 = 2;
    /// The Minecraft class could not be retained (a global reference).
    pub const RETAIN: i32 = 3;
    /// `Minecraft#getMinecraft` was not found, or the game is a version that Vigil does not know.
    pub const GET_MINECRAFT: i32 = 4;
}

const ATTEMPTS: i32 = 225;
const RETRY_MS: u64 = 200;
/// The attempts to find Minecraft's class after the game's thread has not come: both waits together are to end before Vigil.exe gives up (120 s).
const ATTEMPTS_AFTER: i32 = 25;
/// Set by [`wait_for_the_games_thread`].
static THREAD_DID_NOT_COME: AtomicBool = AtomicBool::new(false);
const JNI_OK: i32 = 0;
const JNI_EDETACHED: i32 = -2;
const JNI_VERSION_1_6: i32 = 0x0001_0006;

/// `g_jvm` (the JavaVM*, 0 while replaying).
static VM: AtomicUsize = AtomicUsize::new(0);
/// `g_pumpInflight`: set when a pump is scheduled, cleared by the client thread when it ran.
static PUMP_INFLIGHT: AtomicBool = AtomicBool::new(false);
/// When it was scheduled.
static PUMP_SENT: Mutex<Option<Instant>> = Mutex::new(None);
/// After so long without having run, a pump counts as thrown away: newer games drop all waiting tasks when the player leaves a server.
const PUMP_LOST: Duration = Duration::from_secs(10);

/// Whether the last pump may still run, `since` it was scheduled. (1.8.9 drops none.)
fn is_waited_for(inflight: bool, modern: bool, since: Duration) -> bool {
    inflight && !(modern && since >= PUMP_LOST)
}

fn pump_inflight() -> bool {
    let inflight = PUMP_INFLIGHT.load(Ordering::SeqCst);
    let sent = *PUMP_SENT.lock().unwrap_or_else(PoisonError::into_inner);
    let waited_for = is_waited_for(inflight, names::is_modern(), sent.map_or(Duration::ZERO, |t| t.elapsed()));
    if inflight && !waited_for {
        log::write_line(b"runtime", b"the game did not run Vigil's task; it gets another one"); // not on the tape: it is a matter of time
    }
    waited_for
}

/// `g_pumpClass` and `schedulePump`'s two cached method ids.
#[derive(Clone, Copy, Debug)]
struct Pump {
    class: Obj,
    schedule: Mid,
    ctor: Mid,
}

static PUMP: Mutex<Pump> = Mutex::new(Pump { class: Obj(0), schedule: Mid(0), ctor: Mid(0) });

fn pump() -> std::sync::MutexGuard<'static, Pump> {
    PUMP.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the game runs the pump that [`schedule_pump`] gives it.
pub fn has_pump() -> bool {
    !pump().class.is_null()
}

const MINECRAFT: &CStr = c"net/minecraft/client/Minecraft";
const GET_MINECRAFT: (&CStr, &CStr) = (c"getMinecraft", c"()Lnet/minecraft/client/Minecraft;");
/// The same since 1.21.11.
const GET_INSTANCE: (&CStr, &CStr) = (c"getInstance", c"()Lnet/minecraft/client/Minecraft;");

/// `Sleep(ms)`, except while replaying a tape.
fn sleep(ms: u64) {
    if !record::replaying() {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

fn int(ins: &[Value], k: usize) -> i32 {
    ins.get(k).map_or(0, |v| v.as_i64() as i32)
}

fn flag(ins: &[Value], k: usize) -> bool {
    ins.get(k).is_some_and(Value::as_bool)
}

/// `attachJvm`: the JVM, attached to this thread (Lunar can finish LoadLibrary before jvm.dll is ready, so
/// it retries for ~45 s). The real `JNIEnv*` (0 while replaying), or None.
pub fn attach_vm() -> Option<usize> {
    for attempt in 0..ATTEMPTS {
        let mut vm = 0usize;
        // jvm.dll not ready yet is recorded as the call failing with JNI_EDETACHED and no VM.
        let ins = record::exchange(tag::VM, vop::GET_CREATED_JAVA_VMS, vec![Value::Int(1)], || {
            let (r, v, count) = vigil_jni::sys::get_created_java_vms();
            let (rc, count) = if r == -1000 { (JNI_EDETACHED, 0) } else { (r, count) };
            vm = v;
            vec![Value::Int(rc), Value::Int(count), Value::Bool(v != 0)]
        });
        if int(&ins, 0) == JNI_OK && int(&ins, 1) > 0 && flag(&ins, 2) {
            let mut env = 0usize;
            let ins = record::exchange(tag::VM, vop::ATTACH_CURRENT_THREAD, vec![], || {
                let (r, e) = vigil_jni::sys::vm_attach_current_thread(vm);
                env = e;
                vec![Value::Int(r), Value::Bool(e != 0)]
            });
            if int(&ins, 0) == JNI_OK && flag(&ins, 1) {
                VM.store(vm, Ordering::Relaxed);
                log::write(b"vigil", format!("attached to JVM (attempt {})", attempt + 1).as_bytes());
                return Some(env);
            }
        }
        sleep(RETRY_MS);
    }
    None
}

/// `detachThread`.
pub fn detach() {
    let vm = VM.load(Ordering::Relaxed);
    record::exchange(tag::VM, vop::DETACH_CURRENT_THREAD, vec![], || {
        vec![Value::Int(vigil_jni::sys::vm_detach_current_thread(vm))]
    });
}

/// `currentEnv()`: the calling thread's `JNIEnv*` (0 while replaying), or None when no JVM is known yet or
/// the thread is not attached to it.
pub fn current_env() -> Option<usize> {
    let vm = vm();
    if vm == 0 && !record::replaying() {
        return None;
    }
    let mut env = 0usize;
    let ins = record::exchange(tag::VM, vop::GET_ENV, vec![Value::Int(JNI_VERSION_1_6)], || {
        let (rc, e) = vigil_jni::sys::vm_get_env(vm);
        env = e;
        vec![Value::Int(rc)]
    });
    ins.first().is_some_and(|rc| rc.as_i64() == i64::from(JNI_OK)).then_some(env)
}

/// The JavaVM* (0 before [`attach_vm`] or while replaying).
pub fn vm() -> usize {
    VM.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) fn set_vm_for_test(vm: usize) {
    VM.store(vm, Ordering::Relaxed);
}

/// The bootstrap's JNI up to the window search: [`attach_vm`], then the Minecraft class (retried ~45 s),
/// its `getMinecraft`, its loader and the pump class, as the globals. `env_for` makes the environment of
/// the attached thread (the recording proxy, or the replay environment). Err: a [`fail`] code, after its
/// log line (and the detach, once attached).
pub fn attach<J: Jni>(env_for: impl FnOnce(usize) -> J, pump_native: usize) -> Result<J, i32> {
    let Some(real) = attach_vm() else {
        log::write(b"vigil", b"startup failed: could not attach to the JVM");
        return Err(fail::JVM);
    };
    let env = env_for(real);
    minecraft_globals(&env, pump_native)?;
    Ok(env)
}

/// A mod can be there before the game's thread is (NeoForge 26). Java's own loader would then give a second copy of Minecraft that nobody
/// runs, and start it. So Vigil waits for the thread: as a mod 10 minutes at the most, for many mods take their time; otherwise, where the
/// game is nearly always there already, as long as for its class.
pub fn wait_for_the_games_thread(env: &dyn Jni, by_mod: bool) {
    for attempt in 0..if by_mod { 3000 } else { ATTEMPTS } {
        if env.push_local_frame(32) != JNI_OK {
            env.exception_clear();
            return;
        }
        let found = !class_finder::find_client_thread(env).is_null();
        env.exception_clear();
        env.pop_local_frame(Obj::NULL);
        if found {
            return;
        }
        if attempt == 0 {
            log::write_line(b"vigil", b"waiting for the game to start"); // not on the tape, as all of this wait
        }
        std::thread::sleep(std::time::Duration::from_millis(RETRY_MS));
    }
    THREAD_DID_NOT_COME.store(true, Ordering::Relaxed);
}

/// Mods change a game's class when it is loaded, and some look for their own classes with the class loader of the thread that asked for it
/// (Sodium in NeoForge). Vigil's thread may be the first to ask, and a class that fails once stays broken for the game: so in a modern game
/// the thread gets the loader that the game's thread has. 1.8.9 stays as it was.
pub fn load_classes_as_the_game_does(env: &dyn Jni) {
    if env.push_local_frame(32) != JNI_OK {
        env.exception_clear();
        return;
    }
    let thread = class_finder::find_client_thread(env);
    let class = env.find_class(c"java/lang/Thread");
    if !jni_failed(env) && !thread.is_null() && !class.is_null() {
        let name = env.get_method_id(class, c"getName", c"()Ljava/lang/String;");
        let current = env.get_static_method_id(class, c"currentThread", c"()Ljava/lang/Thread;");
        let get = env.get_method_id(class, c"getContextClassLoader", c"()Ljava/lang/ClassLoader;");
        let set = env.get_method_id(class, c"setContextClassLoader", c"(Ljava/lang/ClassLoader;)V");
        let known = !jni_failed(env) && !name.is_null() && !current.is_null() && !get.is_null() && !set.is_null();
        let name = if known { env.call_object_method(thread, name, &[]) } else { Obj::NULL };
        if !jni_failed(env) && !name.is_null() && jvm::jstring_to_utf8(env, name) == b"Render thread" {
            let loader = env.call_object_method(thread, get, &[]);
            let this = if jni_failed(env) { Obj::NULL } else { env.call_static_object_method(class, current, &[]) };
            if !jni_failed(env) && !loader.is_null() && !this.is_null() {
                env.call_void_method(this, set, &[Arg::L(loader)]);
            }
        }
    }
    jni_failed(env);
    env.pop_local_frame(Obj::NULL);
}

/// Which mod loader the game has, for the user: each has a class that the others do not have. (Forge's is NeoForge's old name.) It is outside
/// the tape, so `env` must be Java's own: `names::Named` remembers what it looked up, and then later calls on the tape would differ.
pub fn note_the_loader(env: &dyn Jni) {
    if env.push_local_frame(32) != JNI_OK {
        env.exception_clear();
        return;
    }
    let has = |class: &CStr| {
        let found = !class_finder::find_in_the_known_loader(env, class).is_null();
        env.exception_clear();
        found
    };
    let loader = if has(c"net/fabricmc/loader/api/FabricLoader") {
        Loader::Fabric
    } else if has(c"net/neoforged/neoforge/common/NeoForge") {
        Loader::NeoForge
    } else if has(c"net/minecraftforge/common/MinecraftForge") {
        Loader::Forge
    } else {
        Loader::None
    };
    env.pop_local_frame(Obj::NULL);
    names::note_loader(loader);
    log::write_line(b"vigil", format!("mod loader: {}", loader.id()).as_bytes());
}

/// The game's `Minecraft` class, a local reference, or null. Not found under Vigil's name, it is looked for under the ones it has in the games
/// of `names.rs`.
fn find_minecraft(env: &dyn Jni) -> Obj {
    let class = class_finder::find_class(env, MINECRAFT);
    if !class.is_null() || !replay::knows_other_names() {
        return class;
    }
    // Where mods are loaded, Java's own loader may have the scrambled classes as well, and nobody uses those: only the loader of the game's
    // thread counts, and only a class that has the running game.
    for (naming, get) in [
        (Naming::Vanilla, GET_MINECRAFT),
        (Naming::Vanilla12111, GET_INSTANCE),
        (Naming::Fabric12111, GET_INSTANCE),
        (Naming::Fabric189, GET_MINECRAFT),
    ] {
        names::set(naming);
        let class = class_finder::find_in_the_games_loader(env, MINECRAFT);
        let runs = !class.is_null() && {
            let get = env.get_static_method_id(class, get.0, get.1);
            let game = if get.is_null() { Obj::NULL } else { env.call_static_object_method(class, get, &[]) };
            env.exception_clear();
            env.delete_local_ref(game);
            !game.is_null()
        };
        if runs {
            return class;
        }
        env.delete_local_ref(class);
    }
    names::set(Naming::Readable);
    Obj::NULL
}

/// What the game said it is, when Vigil does not know that version.
static UNKNOWN: Mutex<String> = Mutex::new(String::new());

/// The version of Minecraft that Vigil is in and does not know; empty: it knows it, or never got to ask.
pub fn unknown_version() -> String {
    UNKNOWN.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The version that a modern game says it is; empty when it does not say.
fn modern_version(env: &dyn Jni) -> String {
    let mut version = String::new();
    if env.push_local_frame(16) == JNI_OK {
        let constants = class_finder::find_class(env, c"net/minecraft/SharedConstants");
        let kind = class_finder::find_class(env, c"net/minecraft/WorldVersion");
        if !constants.is_null() && !kind.is_null() {
            let current = env.get_static_method_id(constants, c"getCurrentVersion", c"()Lnet/minecraft/WorldVersion;");
            let id = if jni_failed(env) { Mid::NULL } else { env.get_method_id(kind, c"id", c"()Ljava/lang/String;") };
            if !jni_failed(env) && !current.is_null() && !id.is_null() {
                let current = env.call_static_object_method(constants, current, &[]);
                if !jni_failed(env) && !current.is_null() {
                    let id = env.call_object_method(current, id, &[]);
                    if !jni_failed(env) && !id.is_null() {
                        version = String::from_utf8_lossy(&jvm::jstring_to_utf8(env, id)).into_owned();
                    }
                }
            }
        }
        env.pop_local_frame(Obj::NULL);
    }
    jni_failed(env);
    version
}

/// The Minecraft class, `getMinecraft`, the class loader and the pump class (`mainThread`).
fn minecraft_globals(env: &dyn Jni, pump_native: usize) -> Result<(), i32> {
    let mut mc_class = Obj::NULL;
    let mut attempt = 0;
    let attempts = if THREAD_DID_NOT_COME.load(Ordering::Relaxed) { ATTEMPTS_AFTER } else { ATTEMPTS };
    while attempt < attempts && mc_class.is_null() {
        mc_class = find_minecraft(env);
        if mc_class.is_null() {
            if attempt == 0 || (attempt + 1) % 25 == 0 {
                log::write(
                    b"vigil",
                    format!("waiting for Minecraft class (attempt {}/{attempts})", attempt + 1).as_bytes(),
                );
            }
            sleep(RETRY_MS);
        }
        attempt += 1;
    }
    if mc_class.is_null() {
        detach();
        log::write(b"vigil", b"startup failed: Minecraft class was not found after retries");
        return Err(fail::MINECRAFT_CLASS);
    }
    let mc_global = env.new_global_ref(mc_class);
    if mc_global.is_null() || env.exception_check() {
        env.exception_clear();
        env.delete_local_ref(mc_class);
        detach();
        log::write(b"vigil", b"startup failed: could not retain the Minecraft class");
        return Err(fail::RETAIN);
    }
    let first = if names::is_modern() { GET_INSTANCE } else { GET_MINECRAFT };
    let mut get_minecraft = env.get_static_method_id(mc_global, first.0, first.1);
    let mut missing = env.exception_check() || get_minecraft.is_null();
    if missing && replay::knows_other_names() {
        for (naming, get) in [(Naming::Forge, GET_MINECRAFT), (Naming::NeoForge12111, GET_INSTANCE)] {
            env.exception_clear();
            names::set(naming);
            get_minecraft = env.get_static_method_id(mc_global, get.0, get.1);
            missing = env.exception_check() || get_minecraft.is_null();
            if !missing {
                break;
            }
        }
    }
    if !missing && names::is_modern() {
        let mut version = modern_version(env);
        for attempt in 1..ATTEMPTS {
            if !version.is_empty() {
                break;
            }
            // A mod can be there before the game has looked up its own version (NeoForge 26).
            if attempt == 1 {
                log::write(b"vigil", b"waiting for the game to know its version");
            }
            sleep(RETRY_MS);
            version = modern_version(env);
        }
        // (For the test of what happens then: there is no Minecraft yet that Vigil does not know.)
        let is_known = std::env::var_os("VIGIL_UNKNOWN_MINECRAFT").is_none() && names::settle(&version);
        if !is_known {
            let known: Vec<&str> = Game::ALL.iter().map(|g| g.version()).collect();
            log::write(
                b"vigil",
                format!("the game says it is {version:?}; Vigil knows {}", known.join(", ")).as_bytes(),
            );
            *UNKNOWN.lock().unwrap_or_else(PoisonError::into_inner) = version;
            missing = true;
        }
    }
    if let Some(game) = names::other_game().filter(|_| !missing) {
        log::write(b"vigil", format!("the game has {game}'s names").as_bytes());
    }
    if missing {
        env.exception_clear();
        env.delete_local_ref(mc_class);
        env.delete_global_ref(mc_global);
        detach();
        log::write(b"vigil", b"startup failed: Minecraft#getMinecraft was not found");
        return Err(fail::GET_MINECRAFT);
    }
    let mut loader_global = Obj::NULL;
    {
        let class_class = env.get_object_class(mc_class);
        let get_loader = env.get_method_id(class_class, c"getClassLoader", c"()Ljava/lang/ClassLoader;");
        let mut loader =
            if get_loader.is_null() { Obj::NULL } else { env.call_object_method(mc_class, get_loader, &[]) };
        if env.exception_check() {
            env.exception_clear();
            loader = Obj::NULL;
        }
        if !loader.is_null() {
            loader_global = env.new_global_ref(loader);
            if !define_pump_class(env, loader, pump_native) {
                log::write(b"runtime", b"client pump unavailable; relying on frame pump");
            }
            env.delete_local_ref(loader);
        }
        env.delete_local_ref(class_class);
    }
    env.delete_local_ref(mc_class);
    let mut g = jvm::globals();
    g.mc_class = mc_global;
    g.mid_get_minecraft = get_minecraft;
    g.inject_class_loader = loader_global;
    Ok(())
}

/// `definePumpClass`: `VigilClientPump` with its native bound to `native`.
fn define_pump_class(env: &dyn Jni, loader: Obj, native: usize) -> bool {
    let native = Native { name: c"nativeClientPump", sig: c"()V", fn_ptr: native };
    let class = define_class(env, loader, c"VigilClientPump", super::bytecode::VIGIL_CLIENT_PUMP, &[native]);
    pump().class = class.unwrap_or(Obj::NULL);
    class.is_some()
}

/// A class of Vigil's in Minecraft's loader (or the one a previous injection defined) with its natives bound, as a global
/// reference.
pub fn define_class(env: &dyn Jni, loader: Obj, name: &CStr, bytes: &[u8], natives: &[Native]) -> Option<Obj> {
    let mut cls = env.define_class(name, loader, bytes);
    if env.exception_check() || cls.is_null() {
        env.exception_clear();
        // Already defined by a previous injection into this JVM.
        let loader_class = env.get_object_class(loader);
        let load = env.get_method_id(loader_class, c"loadClass", c"(Ljava/lang/String;)Ljava/lang/Class;");
        let name = env.new_string_utf(name.to_bytes());
        cls = if load.is_null() { Obj::NULL } else { env.call_object_method(loader, load, &[Arg::L(name)]) };
        if env.exception_check() {
            env.exception_clear();
            cls = Obj::NULL;
        }
        env.delete_local_ref(name);
        env.delete_local_ref(loader_class);
    }
    if cls.is_null() {
        return None;
    }
    if !natives.is_empty() && env.register_natives(cls, natives) != JNI_OK {
        env.exception_clear();
        env.delete_local_ref(cls);
        return None;
    }
    let global = env.new_global_ref(cls);
    env.delete_local_ref(cls);
    global.some()
}

/// Gives Java a thread to run when the game ends (`java/src/VigilShutdown.java`), its native bound to `native`. Err: what
/// was missing; no exception stays.
pub fn add_shutdown_hook(env: &dyn Jni, native: usize) -> Result<(), &'static str> {
    let loader = jvm::globals().inject_class_loader;
    if loader.is_null() {
        return Err("no class loader");
    }
    let native = Native { name: c"nativeShutdown", sig: c"()V", fn_ptr: native };
    let class = define_class(env, loader, c"VigilShutdown", super::bytecode::VIGIL_SHUTDOWN, &[native])
        .ok_or("its class could not be defined")?;
    let added = env.push_local_frame(8) == JNI_OK && {
        let missing = |id: Mid| jni_failed(env) || id.is_null();
        let register = || {
            let constructor = env.get_method_id(class, c"<init>", c"()V");
            if missing(constructor) {
                return false;
            }
            let hook = env.new_object(class, constructor, &[]);
            let runtime = env.find_class(c"java/lang/Runtime");
            if jni_failed(env) || hook.is_null() || runtime.is_null() {
                return false;
            }
            let get = env.get_static_method_id(runtime, c"getRuntime", c"()Ljava/lang/Runtime;");
            if missing(get) {
                return false;
            }
            let add = env.get_method_id(runtime, c"addShutdownHook", c"(Ljava/lang/Thread;)V");
            if missing(add) {
                return false;
            }
            let this = env.call_static_object_method(runtime, get, &[]);
            if jni_failed(env) || this.is_null() {
                return false;
            }
            env.call_void_method(this, add, &[Arg::L(hook)]);
            !jni_failed(env)
        };
        let added = register();
        env.pop_local_frame(Obj::NULL);
        added
    };
    env.delete_global_ref(class);
    if added { Ok(()) } else { Err("Java refused it") }
}

/// `schedulePump` (the bootstrap loop, every 50 ms): one `VigilClientPump` task on Minecraft's scheduled
/// tasks, unless the previous one has not run yet.
pub fn schedule_pump(env: &dyn Jni) {
    let mut p = *pump();
    if p.class.is_null() {
        return;
    }
    // Set by the client thread: an input of the bootstrap thread.
    let ins = record::exchange(tag::PLATFORM, pop::PUMP_INFLIGHT, vec![], || vec![Value::Bool(pump_inflight())]);
    if flag(&ins, 0) {
        return;
    }
    if p.schedule.is_null() {
        let mc_class = jvm::globals().mc_class;
        let (name, kind) = if names::is_modern() {
            (c"execute", c"(Ljava/lang/Runnable;)V")
        } else {
            (c"addScheduledTask", c"(Ljava/lang/Runnable;)Lcom/google/common/util/concurrent/ListenableFuture;")
        };
        p.schedule = env.get_method_id(mc_class, name, kind);
        p.ctor = env.get_method_id(p.class, c"<init>", c"()V");
        if env.exception_check() || p.schedule.is_null() || p.ctor.is_null() {
            env.exception_clear();
            pump().schedule = Mid::default();
            return;
        }
        let mut g = pump();
        g.schedule = p.schedule;
        g.ctor = p.ctor;
    }
    let mc = jvm::minecraft(env);
    if mc.is_null() {
        return;
    }
    let task = env.new_object(p.class, p.ctor, &[]);
    if !task.is_null() && !env.exception_check() {
        *PUMP_SENT.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        PUMP_INFLIGHT.store(true, Ordering::SeqCst);
        let mut future = Obj::NULL;
        if names::is_modern() {
            env.call_void_method(mc, p.schedule, &[Arg::L(task)]);
        } else {
            future = env.call_object_method(mc, p.schedule, &[Arg::L(task)]);
        }
        if env.exception_check() {
            env.exception_clear();
            PUMP_INFLIGHT.store(false, Ordering::SeqCst);
        }
        if !future.is_null() {
            env.delete_local_ref(future);
        }
    } else {
        env.exception_clear();
    }
    if !task.is_null() {
        env.delete_local_ref(task);
    }
    env.delete_local_ref(mc);
}

/// The present hook's pump: a swap happens on Minecraft's thread, so sampling never waits for a scheduled
/// task when the frame rate is high. `pump` runs with Minecraft's reference, which is released after it.
pub fn frame_pump(env: &dyn Jni, pump: impl FnOnce(&dyn Jni, Obj)) {
    let mc = jvm::minecraft(env);
    if !mc.is_null() {
        pump(env, mc);
        env.delete_local_ref(mc);
    }
}

/// `nativeClientPump`'s body (the scheduled pump, on the client thread): the runtime's pump, then the
/// in-flight flag cleared.
pub fn client_pump(env: &dyn Jni) {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            PUMP_INFLIGHT.store(false, Ordering::SeqCst);
        }
    }
    let _clear = Clear;
    let mc = jvm::minecraft(env);
    if !mc.is_null() {
        runtime::note_pump_source(true);
        failure::plant_inside(failure::entry::CLIENT_PUMP);
        runtime::with_runtime(|rt| rt.pump(env, mc));
        env.delete_local_ref(mc);
    }
    if env.exception_check() {
        env.exception_clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game threw a pump away as the player left a server, and Vigil waited for it until the game was closed.
    #[test]
    fn a_pump_that_the_game_threw_away_is_replaced() {
        let ago = Duration::from_secs;
        assert!(is_waited_for(true, true, ago(0)) && is_waited_for(true, true, ago(9)));
        assert!(!is_waited_for(true, true, ago(10)));
        assert!(is_waited_for(true, false, ago(1000)), "1.8.9 as ever");
        assert!(!is_waited_for(false, true, ago(0)) && !is_waited_for(false, false, ago(0)), "it ran");
    }
}
