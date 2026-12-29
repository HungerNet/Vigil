//! The runtime's entries: what `Vigil.dll`'s own part (the claim, the window search, the hooks: `vigil-platform`)
//! hands to the runtime. What comes before the claim is [`start`], the bootstrap's JNI [`attach`] and
//! [`schedule_pump`] (`game/bootstrap.rs`), the frame [`swap`], and the window's messages [`window_message`]. The
//! runtime asks the platform through [`Hooks`]. The JVM enters through the natives the runtime binds itself.
//!
//! Every entry runs under `catch_unwind`, and the ones with a JNI environment clear a pending Java exception
//! before returning to the JVM (a panic must never reach the game). The game entries follow the failure
//! policy (`game::failure`, D11): restart once, then stop.

use crate::cost::{self, Part};
use crate::env::Platform;
use crate::game::failure::{self, entry as e};
use crate::game::mc::{menu_host_ready, new_blank_screen};
use crate::game::mod_list::{self, Say};
use crate::game::modern::{input, picture};
use crate::game::{bootstrap, hookless, runtime, world_render};
use crate::names::{self, Named};
use crate::ui_host::VERSION;
use crate::{log, new_version, start, sys};
use std::panic::catch_unwind;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use vigil_jni::jni::{Jni, Obj, jstring_to_utf8};
use vigil_jni::record;
use vigil_jni::sys::{RawJni, forget_exception, proxy};
use vigil_jni::tape::mark::GAME_CLOSED;
use vigil_jni::tape::{tag, thread};
use vigil_jni::taps::entry;

/// What the runtime asks the platform (the answers go on the tape: `env.rs`).
#[derive(Clone, Copy, Debug)]
pub struct Hooks {
    /// Tells the launcher that Vigil runs; false when none waits.
    pub signal_launcher: fn() -> bool,
    /// How many import slots lead to the `SwapBuffers` hook.
    pub present_hook_slots: fn() -> i32,
    /// Whether Vigil's window procedure is the window's first one.
    pub window_hook_active: fn() -> bool,
    /// The game's window now.
    pub game_window: fn() -> usize,
}

impl Platform for Hooks {
    fn signal_launcher(&self) -> bool {
        (self.signal_launcher)()
    }
    fn present_hook_slots(&self) -> i32 {
        (self.present_hook_slots)()
    }
    fn window_hook_active(&self) -> bool {
        (self.window_hook_active)()
    }
    fn game_window(&self) -> usize {
        (self.game_window)()
    }
    fn jvm_attached(&self) -> bool {
        bootstrap::vm() != 0
    }
    fn with_current_env(&self, f: &mut dyn FnMut(&dyn Jni)) {
        if let Some(jni) = current_jni() {
            f(&jni);
        }
    }
}

/// Java with the game's names (`names.rs`).
///
/// # Safety
/// `env` is this thread's `JNIEnv*` or its recording proxy, valid while the result is used.
unsafe fn game(env: usize) -> Named<RawJni> {
    // SAFETY: the caller's promise.
    Named(unsafe { RawJni::new(env) })
}

/// This thread's environment (or its recording proxy), when the JVM knows the thread.
fn current_jni() -> Option<Named<RawJni>> {
    let env = bootstrap::current_env().filter(|&env| env != 0)?;
    // SAFETY: this thread's environment, valid while the native frame it was asked in lasts.
    Some(unsafe { game(tape_env(env)) })
}

/// Runs the entry `name`'s `f` with the environment under the failure policy, then clears what it left
/// pending.
fn under_policy(name: &'static str, jni: &dyn Jni, f: impl FnOnce(&dyn Jni)) {
    failure::contain(name, (), || f(jni));
    failure::release_after_stop(jni);
    if jni.exception_check() {
        jni.exception_clear();
    }
}

/// Everything the bootstrap thread does before the claim (`start.rs`): the data folder, the log, the tape's
/// header and recording, and the installation over the platform. `dll` is the DLL's own path. False when it could not
/// start (a panic, caught and logged); the log and the tape may run then.
pub fn start(dll: &Path, hooks: Hooks) -> bool {
    failure::attempt(e::START, || start::start(dll, || install(hooks))).unwrap_or(false)
}

/// Puts the runtime over the platform (once).
fn install(hooks: Hooks) -> bool {
    world_render::set_hook_natives(world_render::HookNatives {
        after_render_entities: native_after_render_entities as *const () as usize,
        install_render_global: native_install_render_global as *const () as usize,
    });
    picture::set_native(native_draw as *const () as usize);
    input::set_natives(native_input as *const () as usize, native_chat as *const () as usize);
    vigil_ui::sound::set_report(|line| crate::log::write_line(b"vigil", format!("sound: {line}").as_bytes()));
    hookless::set_native_shop(native_shop as *const () as usize);
    vigil_ui::gfx::set_backend(picture::backend);
    #[cfg(not(windows))]
    sys::java::serve();
    runtime::install(Box::new(hooks));
    true
}

/// The runtime over the found window, on the bootstrap thread. Whether it is initialized.
pub fn initialize(window: usize) -> bool {
    failure::attempt(e::INITIALIZE, || {
        if failure::planted() == Some(e::INITIALIZE) {
            panic!("planted by the probe");
        }
        let mut guard = runtime::lock();
        guard.as_mut().is_some_and(|rt| {
            rt.initialize(&start::dll_dir(), window);
            WANTS_SHUTDOWN_HOOK.store(rt.wants_shutdown_hook(), Ordering::Relaxed);
            rt.initialized()
        })
    })
    .unwrap_or(false)
}

/// The setting as it was at the start. [`add_shutdown_hook`] must not look into the runtime for it: the game may draw its first frame then, and
/// a frame that finds the runtime taken gives way.
static WANTS_SHUTDOWN_HOOK: AtomicBool = AtomicBool::new(false);

/// The thread that the game runs on, as its first scheduled pump tells. 0: not known yet.
static GAMES_THREAD: AtomicU64 = AtomicU64::new(0);

/// Whether this thread's frames are the game's. While mods load, Forge and NeoForge have another thread draw a picture into the game's window,
/// and the game itself is being built meanwhile: nothing of Vigil's may look at it or draw then. The present hook asks before
/// it records the frame, so that such frames are on no tape. (Lunar Client has no such thread.)
pub fn draws_the_game() -> bool {
    names::other_game().is_none()
        || is_the_games(GAMES_THREAD.load(Ordering::Relaxed), sys::current_thread_id(), bootstrap::has_pump())
}

fn is_the_games(known: u64, this: u64, has_pump: bool) -> bool {
    // Without the pump it would never be known.
    if known == 0 { !has_pump } else { known == this }
}

/// The present hook's frame, inside the platform's tape entry: the pump with this thread's environment, then the
/// interface (`on_swap_buffers`). The platform makes no JNI call itself.
pub fn swap(hdc: usize) {
    if picture::calls() {
        return; // the game has called Vigil for this frame (`native_draw`)
    }
    forget_exception();
    let _ = catch_unwind(|| {
        if let Some(jni) = current_jni() {
            cost::during(Part::Game, || bootstrap::frame_pump(&jni, pump));
        }
    });
    if picture::calls() {
        return; // since this very pump: the first frame of that kind comes next
    }
    cost::during(Part::Picture, || {
        failure::contain(e::SWAP_BUFFERS, (), || {
            runtime::with_runtime(|rt| rt.on_swap_buffers(hdc));
        });
    });
    cost::end_frame();
}

/// The runtime's part in a frame before its picture.
fn pump(jni: &dyn Jni, mc: Obj) {
    under_policy(e::PUMP, jni, |jni| {
        runtime::with_runtime(|rt| {
            rt.pump(jni, mc);
            rt.mark_suspects(jni, mc);
        });
    });
}

/// `VigilToasts.nativeDraw`, on the client thread: what [`swap`] is where the game draws Vigil's picture. No tape runs then.
extern "system" fn native_draw(env: usize, _cls: usize, graphics: usize) {
    forget_exception();
    let _ = catch_unwind(|| {
        // SAFETY: the JVM's environment for this native call.
        let jni = unsafe { game(env) };
        bootstrap::frame_pump(&jni, |jni, mc| {
            cost::during(Part::Game, || pump(jni, mc));
            cost::during(Part::Picture, || {
                under_policy(e::DRAW, jni, |jni| {
                    runtime::with_runtime(|rt| rt.on_game_draws(jni, mc, Obj(graphics)));
                });
            });
        });
        cost::end_frame();
    });
}

/// `VigilInputScreen.nativeInput`, on the client thread: a key, text or the mouse while the menu is the game's screen. No tape runs then.
extern "system" fn native_input(env: usize, _cls: usize, what: i32, number: i32, modifiers: i32, x: f64, y: f64) {
    forget_exception();
    let _ = catch_unwind(|| {
        // SAFETY: the JVM's environment for this native call.
        let jni = unsafe { game(env) };
        under_policy(e::INPUT, &jni, |_| {
            runtime::with_runtime(|rt| rt.on_screen_input(what, number, modifiers, x, y));
        });
    });
}

/// `VigilChatScreen.nativeChat`, on the client thread: something was entered in the chat. Whether Vigil takes it. No tape runs then.
extern "system" fn native_chat(env: usize, _cls: usize, text: usize) -> u8 {
    forget_exception();
    let taken = catch_unwind(|| {
        // SAFETY: the JVM's environment for this native call.
        let jni = unsafe { game(env) };
        let typed = jstring_to_utf8(&jni, Obj(text));
        let taken = failure::contain(e::INPUT, false, || {
            runtime::with_runtime(|rt| rt.on_chat_entered(&typed)).unwrap_or(false)
        });
        failure::release_after_stop(&jni);
        taken
    });
    u8::from(taken.unwrap_or(false))
}

/// `vigil.mod.Config.make`, on the client thread: a mod list wants the screen that is this mod's configuration (a local reference), with the
/// screen to go back to. Null when Vigil does not run. No tape runs then.
pub fn screen_for_a_mod_list(env: usize, before: usize) -> usize {
    forget_exception();
    std::panic::catch_unwind(|| {
        // SAFETY: the JVM's environment for this native call.
        let jni = unsafe { game(env) };
        let screen = failure::contain(e::INPUT, Obj::NULL, || {
            // (Vigil itself may be the one who shows the mod list again, which then asks whether there is a screen.)
            runtime::with_runtime(|rt| rt.screen_for_a_mod_list(&jni, Obj(before)))
                .unwrap_or_else(|| if menu_host_ready() { new_blank_screen(&jni, true) } else { Obj::NULL })
        });
        failure::release_after_stop(&jni);
        screen.0
    })
    .unwrap_or(0)
}

/// `VigilOldShopScreen.nativeShop`, on the client thread: whether Fast Buy has the page that is open; with a place of the chest, that this one is
/// being bought. No tape runs then.
extern "system" fn native_shop(env: usize, _cls: usize, slot: i32) -> u8 {
    forget_exception();
    let taken = catch_unwind(|| {
        // SAFETY: the JVM's environment for this native call.
        let jni = unsafe { game(env) };
        let taken =
            failure::contain(e::INPUT, false, || runtime::with_runtime(|rt| rt.on_shop_click(slot)).unwrap_or(false));
        failure::release_after_stop(&jni);
        taken
    });
    u8::from(taken.unwrap_or(false))
}

/// A message for the game's window, inside the platform's tape entry: its result when Vigil took it.
pub fn window_message(msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
    // Stopped (or failing), every message passes to the game.
    let (handled, result) = failure::contain(e::WINDOW_MESSAGE, (false, 0), || {
        runtime::with_runtime(|rt| rt.on_window_message(msg, wparam, lparam)).unwrap_or((false, 0))
    });
    handled.then_some(result)
}

/// The bootstrap thread's environment (`attachJvm`'s, as recorded), for [`schedule_pump`].
static BOOT_ENV: AtomicUsize = AtomicUsize::new(0);

/// `tapeEnv`: the recording proxy for `env` while a tape records, else `env`.
fn tape_env(env: usize) -> usize {
    if record::active() { proxy::wrap(env) } else { env }
}

/// `VigilClientPump.nativeClientPump`, bound by [`attach`]: the scheduled pump on the
/// client thread, in its tape entry.
extern "system" fn native_client_pump(env: usize, _cls: usize) {
    GAMES_THREAD.store(sys::current_thread_id(), Ordering::Relaxed);
    record::set_thread(thread::CLIENT);
    record::begin(tag::ENTRY, entry::CLIENT_PUMP, vec![]);
    forget_exception();
    let env = tape_env(env);
    if env != 0 {
        // SAFETY: the JVM's environment for this native call (or its recording proxy).
        let jni = unsafe { game(env) };
        // Exceptions are looked at only after a failure, as before the policy (the tape's calls).
        let ran = cost::during(Part::Game, || {
            failure::contain(e::CLIENT_PUMP, false, || {
                bootstrap::client_pump(&jni);
                true
            })
        });
        failure::release_after_stop(&jni);
        if !ran && jni.exception_check() {
            jni.exception_clear();
        }
    }
    record::end(tag::ENTRY, vec![]);
}

/// A native of the world pass's hook classes, on the client thread in the tape entry `op`: `f` with its environment
/// under the failure policy.
fn hook_native(op: u16, name: &'static str, env: usize, f: impl FnOnce(&dyn Jni)) {
    record::set_thread(thread::CLIENT);
    record::begin(tag::ENTRY, op, vec![]);
    forget_exception();
    let env = tape_env(env);
    if env != 0 {
        // SAFETY: the JVM's environment for this native call (or its recording proxy).
        let jni = unsafe { game(env) };
        cost::during(Part::World, || under_policy(name, &jni, f));
    }
    record::end(tag::ENTRY, vec![]);
}

/// `VigilRenderGlobal.nativeAfterRenderEntities` (the world pass).
extern "system" fn native_after_render_entities(env: usize, _cls: usize) {
    hook_native(entry::AFTER_RENDER_ENTITIES, e::RENDER_ENTITIES, env, |jni| {
        world_render::after_render_entities(jni, &mut |jni: &dyn Jni, mc: Obj, mc_class: Obj| {
            runtime::with_runtime(|rt| rt.on_render_entities(jni, mc, mc_class));
        });
    });
}

/// `VigilHitboxInstaller.nativeInstallRenderGlobal`.
extern "system" fn native_install_render_global(env: usize, _cls: usize) {
    hook_native(entry::INSTALL_RENDER_GLOBAL, e::INSTALL_RENDER_GLOBAL, env, world_render::install_render_global);
}

/// The bootstrap's JNI up to the window search (`game/bootstrap.rs`), on the bootstrap thread inside its tape
/// entry. Err: a startup failure ([`bootstrap::fail`]; its log line is written, the user's message is the platform's).
/// `game_starts`: the game may have only begun (the mod), so its thread is waited for longer. That is outside the tape.
pub fn attach(game_starts: bool) -> Result<(), i32> {
    let done = failure::attempt(e::ATTACH, || {
        let real_env = std::cell::Cell::new(0);
        let make = |real: usize| {
            real_env.set(real);
            // SAFETY: the environment AttachCurrentThread gave this thread.
            bootstrap::wait_for_the_games_thread(&unsafe { game(real) }, game_starts);
            // Not on the tape: it changes nothing that Vigil sees.
            // SAFETY: the environment AttachCurrentThread gave this thread.
            bootstrap::load_classes_as_the_game_does(&unsafe { game(real) });
            let env = tape_env(real);
            BOOT_ENV.store(env, Ordering::Relaxed);
            // SAFETY: the environment AttachCurrentThread gave this thread (or its recording proxy).
            unsafe { game(env) }
        };
        names::note_mod(game_starts);
        bootstrap::attach(make, native_client_pump as *const () as usize)?;
        // Not on the tape either: only Status says it.
        // SAFETY: the environment AttachCurrentThread gave this thread, which is still attached.
        bootstrap::note_the_loader(&unsafe { RawJni::new(real_env.get()) });
        Ok(())
    })
    .unwrap_or(Err(bootstrap::fail::JVM));
    if done.is_err() && game_starts {
        let _ = catch_unwind(look_for_a_version_that_works);
    }
    done
}

/// The mod cannot run in this game. A newer version may, so it is looked for as if this one ran; and the list of mods is the only place
/// where the player can read why there is no Vigil.
fn look_for_a_version_that_works() {
    let data = start::data_dir();
    let config = std::fs::read(data.join("config.json")).unwrap_or_default();
    let game = bootstrap::unknown_version();
    if !game.is_empty() {
        new_version::forgive(&data);
        let help = if new_version::wanted(&config).1 {
            "It gets a version that does by itself, once there is one."
        } else {
            "Look for a newer version on github.com/HungerNet/Vigil/releases."
        };
        let text = format!("Vigil {VERSION} does not know Minecraft {game} yet, so it is not running. {help}");
        // (Not on the tape, whose start has ended with the failure.)
        let vm = bootstrap::vm();
        let (rc, env) = vigil_jni::sys::vm_attach_current_thread(vm);
        if rc == 0 && env != 0 {
            // SAFETY: the environment AttachCurrentThread has just given this thread.
            tell_the_mod_list(&unsafe { RawJni::new(env) }, Some(&text));
            vigil_jni::sys::vm_detach_current_thread(vm);
        }
    }
    new_version::look_without_a_runtime(&data, &config);
}

/// Has the game's list of mods name the Vigil that runs: its own file can be of an earlier version.
fn tell_the_mod_list(env: &dyn Jni, description: Option<&str>) {
    let of_the_file = new_version::of_the_file(&start::data_dir());
    let version = (!of_the_file.is_empty() && of_the_file != VERSION).then_some(VERSION);
    if version.is_none() && description.is_none() {
        return;
    }
    let line = match mod_list::say(env, Say { version, description }) {
        Ok(()) => format!("the list of mods names version {VERSION} (the mod's file: {of_the_file})"),
        Err(why) => format!("the list of mods stays as it is: {why}"),
    };
    log::write_line(b"vigil", line.as_bytes()); // not on the tape: it changes nothing that Vigil sees
}

/// Detaches the bootstrap thread, when the bootstrap ends after a successful attach.
pub fn detach() {
    let _ = catch_unwind(|| {
        BOOT_ENV.store(0, Ordering::Relaxed);
        bootstrap::detach();
    });
}

/// `schedulePump`, from the bootstrap loop (every 50 ms) on the thread [`attach`] attached.
pub fn schedule_pump() {
    let env = BOOT_ENV.load(Ordering::Relaxed);
    if env == 0 {
        return;
    }
    // SAFETY: the bootstrap thread's environment, valid while it stays attached (the loop never ends).
    let jni = unsafe { game(env) };
    let ran = failure::contain(e::SCHEDULE_PUMP, false, || {
        bootstrap::schedule_pump(&jni);
        true
    });
    if !ran && jni.exception_check() {
        jni.exception_clear();
    }
}

/// Asks Java to call Vigil when the game ends, unless `diagnostics.shutdownHook` says no. On the thread [`attach`]
/// attached, inside the platform's tape record: the replay answers it whole, so its calls into Java are not on the tape.
pub fn add_shutdown_hook() {
    let _ = catch_unwind(|| {
        let (rc, env) = vigil_jni::sys::vm_get_env(bootstrap::vm());
        if rc == 0 && env != 0 && names::is_the_mods() {
            // SAFETY: this thread's environment, as Java just gave it.
            let env = unsafe { RawJni::new(env) };
            tell_the_mod_list(&env, None);
            // (Asked for now: when the game ends, nothing may call into Java any more.)
            new_version::note_the_file(&start::data_dir(), || mod_list::file_and_java(&env));
        }
        if !WANTS_SHUTDOWN_HOOK.load(Ordering::Relaxed) {
            log::write(b"vigil", b"shutdown hook off (diagnostics.shutdownHook)");
            new_version::the_end_is_unseen(&start::data_dir());
            return;
        }
        let (rc, env) = vigil_jni::sys::vm_get_env(bootstrap::vm());
        let added = if rc == 0 && env != 0 {
            // SAFETY: this thread's environment, as Java just gave it.
            let jni = unsafe { game(env) };
            bootstrap::add_shutdown_hook(&jni, native_shutdown as *const () as usize)
        } else {
            Err("this thread is not Java's")
        };
        if let Err(why) = added {
            new_version::the_end_is_unseen(&start::data_dir());
            log::write(
                b"vigil",
                format!("no shutdown hook ({why}): Vigil saves only when the window closes").as_bytes(),
            );
        }
    });
}

/// How long the game's end may wait for Vigil.
const CLOSE_LIMIT: Duration = Duration::from_millis(1800);
const LOG_LIMIT: Duration = Duration::from_millis(200);

/// `VigilShutdown.nativeShutdown`, on the thread Java starts when the game ends and waits for.
extern "system" fn native_shutdown(_env: usize, _cls: usize) {
    let _ = catch_unwind(|| close(CLOSE_LIMIT));
}

/// Runs `work` on a thread of its own and waits for it at most `limit`. Whether it was done in time.
fn within(limit: Duration, work: impl FnOnce() + Send + 'static) -> bool {
    let (done, finished) = mpsc::channel();
    let run = move || {
        work();
        let _ = done.send(());
    };
    std::thread::Builder::new().name("vigil-close".into()).spawn(run).is_ok() && finished.recv_timeout(limit).is_ok()
}

/// Saves and stops, for at most `limit`: a thread that hangs may hold the runtime, or the disk may hang. Whether it was
/// done in time.
fn close(limit: Duration) -> bool {
    let in_time = within(limit, || {
        // Before the runtime is taken: a game that draws on finds it busy and gets nothing from it, which a replay cannot know.
        record::stop(GAME_CLOSED);
        let replaces = std::cell::Cell::new(false);
        let clean = catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut guard = runtime::lock();
            if failure::planted() == Some(e::SHUTDOWN) {
                panic!("planted by the probe");
            }
            if let Some(rt) = guard.as_mut() {
                replaces.set(rt.replaces_the_mods_file());
                rt.shutdown();
            }
        }));
        // (A Vigil that had to stop itself does not count as one that did well.)
        if clean.is_ok() && !failure::stopped() {
            let data = start::data_dir();
            if new_version::it_ended(&data, Path::new("crash-reports")) && replaces.get() {
                new_version::replace_the_file(&data);
            }
        }
        if clean.is_err() {
            log::write(b"vigil", b"Vigil could not stop cleanly when the game closed");
        }
    });
    if !in_time {
        // What hangs may hold the log too.
        within(LOG_LIMIT, || log::write(b"vigil", b"the game closed before Vigil had saved everything"));
    }
    in_time
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::jvm;
    use std::sync::Mutex;
    use vigil_jni::jni::Mid;
    use vigil_jni::sys::slots::{SLOT_COUNT, idx};

    static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn note(call: String) {
        CALLS.lock().unwrap().push(call);
    }

    extern "system" fn get_env(_vm: usize, out: *mut usize, version: i32) -> i32 {
        note(format!("GetEnv {version:#x}"));
        // SAFETY: `vm_get_env`'s out pointer.
        unsafe { *out = TEST_ENV.load(Ordering::Relaxed) };
        TEST_RC.load(Ordering::Relaxed) as i32
    }
    extern "system" fn get_minecraft(_env: usize, class: usize, method: usize, _args: *const u64) -> usize {
        note(format!("getMinecraft {class:#x} {method:#x}"));
        0x3C
    }
    extern "system" fn exception_check(_env: usize) -> u8 {
        note("ExceptionCheck".into());
        0
    }
    extern "system" fn delete_local_ref(_env: usize, obj: usize) {
        note(format!("DeleteLocalRef {obj:#x}"));
    }

    static TEST_ENV: AtomicUsize = AtomicUsize::new(0);
    static TEST_RC: AtomicUsize = AtomicUsize::new(0);

    /// The swap's JNI, call for call: the environment, Minecraft, the pump (nothing to do before the runtime is initialized;
    /// its entry's exception check), the reference released after it.
    #[test]
    fn the_swap_makes_the_hooks_calls_in_its_order() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut vm_table = [0usize; 8];
        vm_table[6] = get_env as *const () as usize;
        let vm = vm_table.as_ptr();
        let mut env_table = vec![0usize; SLOT_COUNT];
        env_table[idx::CallStaticObjectMethodA] = get_minecraft as *const () as usize;
        env_table[idx::ExceptionCheck] = exception_check as *const () as usize;
        env_table[idx::DeleteLocalRef] = delete_local_ref as *const () as usize;
        let env = env_table.as_ptr();
        let before = *jvm::globals();
        let swap = || {
            CALLS.lock().unwrap().clear();
            super::swap(1);
            CALLS.lock().unwrap().clone()
        };

        assert!(swap().is_empty(), "no JVM known: no JNI");
        bootstrap::set_vm_for_test(&raw const vm as usize);
        TEST_ENV.store(&raw const env as usize, Ordering::Relaxed);
        assert_eq!(swap(), ["GetEnv 0x10006"], "no Minecraft class yet");
        *jvm::globals() = jvm::Globals { mc_class: Obj(0xC1), mid_get_minecraft: Mid(0x1D), ..Default::default() };
        let calls =
            ["GetEnv 0x10006", "getMinecraft 0xc1 0x1d", "ExceptionCheck", "ExceptionCheck", "DeleteLocalRef 0x3c"];
        assert_eq!(swap(), calls);
        TEST_RC.store(-2i32 as usize, Ordering::Relaxed); // JNI_EDETACHED
        assert_eq!(swap(), ["GetEnv 0x10006"], "a thread the JVM does not know");

        bootstrap::set_vm_for_test(0);
        *jvm::globals() = before;
    }

    /// Another thread's frames are not the game's where a mod loader draws while it loads.
    #[test]
    fn only_the_games_thread_draws_the_game() {
        assert!(is_the_games(7, 7, true));
        assert!(!is_the_games(7, 8, true), "the loader's");
        assert!(!is_the_games(0, 8, true), "not known yet");
        assert!(is_the_games(0, 8, false), "nobody can tell");
        assert!(std::thread::spawn(draws_the_game).join().unwrap(), "Lunar Client: every frame");
    }

    /// The game's end waits for a runtime another thread holds only so long, and what waited still ends.
    #[test]
    fn the_games_end_waits_only_so_long() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let held = runtime::lock();
        let start = std::time::Instant::now();
        assert!(!close(Duration::from_millis(100)));
        assert!(start.elapsed() < Duration::from_secs(5));
        drop(held);
        assert!(close(Duration::from_secs(30)));
    }
}
