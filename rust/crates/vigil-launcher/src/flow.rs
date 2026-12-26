//! The launcher's work (the C++ `launcher_core.cpp`, removed at the P8 completion), on a worker thread while the window draws:
//!
//!   1. Prepares Vigil: writes the embedded Vigil.dll to `%LOCALAPPDATA%\Vigil\runtime\` (once per
//!      version, verified by content hash; never to Temp, never under a random name).
//!   2. Finds Minecraft in a version that Vigil knows, waiting politely if it is not running yet.
//!   3. Loads Vigil.dll into the game with the standard LoadLibrary technique — unless a Vigil runtime is
//!      already there: the same build is "already running", another one means restarting the game. The Vigil mod's is
//!      left to its work whatever its version: a restart would load the same one again.
//!   4. Waits until Vigil reports that it is running (first frame rendered in game), then closes.
//!
//! Every message, log line, file and kernel object is the C++ launcher's; the launcher instruments
//! compare the two on the same scenarios (P8_PLAN.md §4).

use crate::guard::{self, RuntimeInfo, RuntimeMatch};
use crate::install::version_order;
pub use crate::progress::*;
use crate::{games, logfile, paths, sha256, sys, taskbar, watch};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use vigil_handshake::score;

/// What the work reads from its surroundings (the C++ `Env`): the product's, or a test's.
#[derive(Clone, Debug)]
pub struct Env {
    pub data_dir: PathBuf,
    pub runtime_dir: PathBuf,
    /// Empty: this executable.
    pub exe_path: PathBuf,
    /// Empty: `%APPDATA%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar`.
    pub pinned_dir: PathBuf,
    pub embedded: Option<&'static [u8]>,
    pub version: String,
    pub build: String,
    /// Only this process's windows count as the game (0: any).
    pub only_pid: u32,
    pub inject_timeout_ms: u32,
    pub online_timeout_ms: u32,
    /// The Vigil beside the clock works, which connects by itself after a restart of the game.
    pub waits: bool,
    pub asks: Asks,
}

impl Env {
    /// The product's environment (`productEnv`).
    pub fn product() -> Env {
        Env {
            data_dir: paths::data_directory(),
            runtime_dir: paths::runtime_directory(),
            exe_path: PathBuf::new(),
            pinned_dir: PathBuf::new(),
            embedded: embedded_runtime(),
            version: crate::VERSION.to_string(),
            build: crate::BUILD_ID.to_string(),
            only_pid: 0,
            inject_timeout_ms: 20_000,
            online_timeout_ms: 120_000,
            waits: false,
            asks: Asks::Never,
        }
    }
}

/// The runtime embedded in this executable (RCDATA 301).
pub fn embedded_runtime() -> Option<&'static [u8]> {
    sys::rcdata(crate::res::EMBEDDED_DLL)
}

/// The game's window, 0 without one, and another version of Minecraft that is open instead.
fn find_game_window(only_pid: u32) -> (sys::Handle, Option<String>) {
    let (mut best, mut best_score, mut other) = (0, -1000, None);
    sys::enum_windows(|hwnd| {
        if sys::IsWindowVisible(hwnd) == 0 {
            return;
        }
        if only_pid != 0 && sys::window_pid(hwnd) != only_pid {
            return;
        }
        let class = sys::class_name_a(hwnd);
        // The class first: the title of a window of this process (the launcher's own) is never asked for.
        if !score::is_game_class(&class) {
            return;
        }
        let title = games::title_of(hwnd, &class);
        // Another version is left alone. A title without one counts: the player started Vigil for it.
        if let Some(version) = score::other_version(&class, &title) {
            other = Some(version);
            return;
        }
        let score = score::for_launcher(&class, &title);
        // A GLFW or SDL window whose title says nothing of the game is another program's; LWJGL is Minecraft's own library.
        if score > i32::from(class != b"LWJGL") && score > best_score {
            best_score = score;
            best = hwnd;
        }
    });
    (best, other)
}

/// Asks whether to connect to the game of this window, and waits. False: its window is gone, or `quit` was set.
fn said_yes(hwnd: sys::Handle, g: &Shared, quit: &AtomicBool) -> bool {
    let found =
        Found { pid: sys::window_pid(hwnd), name: watch::name_of(&games::title_of(hwnd, &sys::class_name_a(hwnd))) };
    logfile::launcher(&format!("asks whether to connect to {} (process {})", found.name, found.pid));
    g.set_step(1, StepState::Active, "Asks whether to connect");
    let pid = found.pid;
    g.lock().asks = Some(found);
    let mut looks = 0;
    // The window is looked at again each half second, and with the yes: Windows gives its number and its process's to others after them.
    let yes = loop {
        if quit.load(Ordering::SeqCst) {
            break false;
        }
        let yes = g.lock().yes;
        if (yes || looks % 10 == 0) && find_game_window(pid).0 == 0 {
            break false;
        }
        if yes {
            break true;
        }
        looks += 1;
        std::thread::sleep(Duration::from_millis(50));
    };
    g.lock().asks = None;
    yes
}

fn file_sha256(p: &Path, expected_size: u64) -> String {
    match std::fs::metadata(p) {
        Ok(m) if m.is_file() && m.len() == expected_size => {}
        _ => return String::new(),
    }
    match std::fs::read(p) {
        Ok(bytes) if bytes.len() as u64 == expected_size => sha256::hex(&bytes),
        _ => String::new(),
    }
}

/// The version resource of a runtime file must name this executable's version and build.
fn runtime_matches_exe(env: &Env, p: &Path, info: &mut RuntimeInfo) -> bool {
    guard::read_module_version(p, info) && info.version == env.version && info.build == env.build
}

fn display(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Writes the embedded runtime to `runtime\Vigil-<version>.dll`. Verified three ways (PLAN.md §10): the
/// embedded runtime names this exe's version and build, the file on disk has the embedded bytes
/// (SHA-256), and an existing file is reused only when both hold.
fn extract_runtime(env: &Env) -> Result<PathBuf, String> {
    let bytes = match env.embedded {
        Some(b) if !b.is_empty() => b,
        _ => return Err("This copy of Vigil.exe is incomplete. Download it again.".to_string()),
    };
    let embedded_sha = sha256::hex(bytes);
    let dir = &env.runtime_dir;
    let _ = std::fs::create_dir_all(dir);
    let target = dir.join(format!("Vigil-{}.dll", env.version));
    let mut info = RuntimeInfo::default();
    // Reuse an identical file; rewrite only when missing or different.
    if file_sha256(&target, bytes.len() as u64) == embedded_sha && runtime_matches_exe(env, &target, &mut info) {
        return Ok(target);
    }
    let tmp = dir.join(format!("Vigil-{}.dll.partial", env.version));
    if std::fs::write(&tmp, bytes).is_err() {
        return Err(format!("Vigil could not write to {}.", display(dir)));
    }
    if !runtime_matches_exe(env, &tmp, &mut info) {
        let _ = std::fs::remove_file(&tmp);
        logfile::launcher(&format!(
            "embedded runtime mismatch: exe {}/{}, runtime {}/{}",
            env.version, env.build, info.version, info.build
        ));
        return Err(
            "This copy of Vigil.exe is damaged: the runtime inside it belongs to another build. Download it again."
                .to_string(),
        );
    }
    if !sys::move_file_replace(&tmp, &target) {
        // The existing file is loaded by a running game. It is only usable if it is this build.
        let _ = std::fs::remove_file(&tmp);
        let mut existing = RuntimeInfo::default();
        if target.exists() && runtime_matches_exe(env, &target, &mut existing) {
            return Ok(target);
        }
        return Err(
            "Vigil could not update its runtime file because a game is using an older copy. Close the game and \
                    start Vigil again."
                .to_string(),
        );
    }
    // Remove runtimes of older versions that are no longer in use (ignore files in use). The name test
    // is the C++ one: case-sensitive "Vigil-" and ".dll".
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            let is_dll = path.extension().is_some_and(|x| x == "dll");
            if path != target && name.starts_with("Vigil-") && is_dll {
                // fs::remove: a file, or an empty folder.
                if std::fs::remove_file(&path).is_err() {
                    let _ = std::fs::remove_dir(&path);
                }
            }
        }
    }
    Ok(target)
}

/// The work, start to end (`work`). Returns when finished or when `quit` is set while waiting for the game.
pub fn work(env: &Env, g: &Shared, quit: &AtomicBool) {
    logfile::init(env.data_dir.join("logs"));
    logfile::launcher(&format!("Vigil.exe {} (build {}) starting", env.version, env.build));
    taskbar::update_pinned_label(env);
    // 1. Prepare. One at a time, here and in step 3: the window and the Vigil beside the clock write the same files and see the same game.
    g.set_step(0, StepState::Active, "");
    let Some(turn) = guard::take_turn(r"Local\Vigil-Preparing", quit) else { return };
    {
        // Carry over settings from a 2.0 folder layout next to the executable.
        let exe = if env.exe_path.as_os_str().is_empty() { sys::exe_path().1 } else { env.exe_path.clone() };
        let parent = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        paths::migrate_legacy_data(&parent.join("vigil"), &env.data_dir);
    }
    let dll = match extract_runtime(env) {
        Ok(p) => p,
        Err(error) => {
            g.set_step(0, StepState::Failed, "");
            g.finish(false, "Vigil could not start", &error);
            return;
        }
    };
    drop(turn);
    g.set_step(0, StepState::Done, &format!("Version {}", env.version));

    // 2. Find the game (wait for it).
    let start = format!("Start {}", score::SUPPORTED_WORDS);
    g.set_step(1, StepState::Active, &start);
    let (mut hwnd, mut seen, mut later) = (0, None, false);
    while !quit.load(Ordering::SeqCst) {
        let other;
        (hwnd, other) = find_game_window(env.only_pid);
        if hwnd != 0 {
            if env.asks == Asks::Never || (env.asks == Asks::IfItOpensLater && !later) || said_yes(hwnd, g, quit) {
                break;
            }
            continue;
        }
        later = true;
        if other != seen {
            seen = other;
            let detail = match &seen {
                Some(v) => {
                    logfile::launcher(&left_alone(v));
                    format!("{v} is open, which Vigil does not know")
                }
                None => start.clone(),
            };
            g.set_step(1, StepState::Active, &detail);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if quit.load(Ordering::SeqCst) {
        return;
    }
    let pid = sys::window_pid(hwnd);
    g.set_step(1, StepState::Done, "Found the game");

    let Some(_turn) = guard::take_turn(&guard::object_name("Loading", pid), quit) else { return };

    // 3. Start inside the game — unless a Vigil runtime is already there (PLAN.md §10).
    if let Some(running) = guard::find_running_runtime(pid) {
        let m = guard::compare_runtime(&running, &env.version, &env.build);
        logfile::launcher(&format!(
            "a Vigil runtime is already loaded: {} (build {})",
            running.version,
            if running.build.is_empty() { "unknown" } else { &running.build }
        ));
        if running.failed {
            // It claimed the game and gave up; Windows keeps its claim until the game ends.
            logfile::launcher("that runtime could not start");
            g.set_step(2, StepState::Failed, "An earlier start failed");
            g.finish(
                false,
                "Restart the game",
                &format!("Vigil could not start in this game before.{}", restart(env.waits, &env.version)),
            );
            return;
        }
        if m == RuntimeMatch::Same || m == RuntimeMatch::Unknown || running.by_mod {
            g.set_step(2, StepState::Done, "Already running");
            g.set_step(3, StepState::Done, "");
            g.lock().already_running = true;
            let mod_says = if running.by_mod {
                format!("The mod, Vigil {}, runs in this game. ", running.version)
            } else {
                String::new()
            };
            g.finish(
                true,
                "Vigil is already running",
                &format!("{mod_says}Press {} in game, or type /vigil in chat.", menu_key_name(&env.data_dir)),
            );
            return;
        }
        // Never load a second runtime next to another version. A newer one is as good as this one: nothing to do.
        if m == RuntimeMatch::OtherVersion && version_order(&running.version) > version_order(&env.version) {
            g.set_step(2, StepState::Done, &format!("Vigil {} is running", running.version));
            g.set_step(3, StepState::Done, "");
            g.lock().already_running = true;
            let what = format!("Vigil {}, a newer version, runs in this game.", running.version);
            let how = format!("Press {} in game, or type /vigil in chat.", menu_key_name(&env.data_dir));
            g.finish(true, "Vigil is already running", &format!("{what} {how}"));
            return;
        }
        // An older one: restarting the game is the update.
        g.set_step(2, StepState::Failed, &format!("Vigil {} is running", running.version));
        let what = if m == RuntimeMatch::OtherVersion {
            format!("Vigil {} is running in this game.", running.version)
        } else {
            format!("A different build of Vigil {} is running in this game.", running.version)
        };
        g.finish(false, "Restart the game to update", &format!("{what}{}", restart(env.waits, &env.version)));
        return;
    }
    g.set_step(2, StepState::Active, "");
    let ready = vigil_handshake::sys::create_event(&guard::object_name("Ready", pid));
    let failed = vigil_handshake::sys::create_event(&guard::object_name("Failed", pid));
    let reason = guard::create_failure_channel(pid);
    let process = sys::OwnedHandle(sys::OpenProcess(
        sys::PROCESS_CREATE_THREAD
            | sys::PROCESS_QUERY_INFORMATION
            | sys::PROCESS_VM_OPERATION
            | sys::PROCESS_VM_WRITE
            | sys::PROCESS_VM_READ
            | sys::SYNCHRONIZE,
        0,
        pid,
    ));
    if process.get() == 0 {
        g.set_step(2, StepState::Failed, "");
        g.finish(
            false,
            "Vigil could not reach the game",
            "Windows denied access to the game process. If the game runs as administrator, run Vigil.exe as \
             administrator too.",
        );
        return;
    }
    let dll_wide = sys::wide_path(&dll);
    match sys::remote_load_library(process.get(), &dll_wide, env.inject_timeout_ms) {
        sys::RemoteLoad::NotPrepared => {
            g.set_step(2, StepState::Failed, "");
            g.finish(false, "Vigil could not start", "The game process could not be prepared.");
            return;
        }
        sys::RemoteLoad::NoThread => {
            g.set_step(2, StepState::Failed, "");
            g.finish(
                false,
                "Vigil could not start",
                "The game did not accept Vigil. Your antivirus may have blocked it; see the help page for how to allow Vigil.",
            );
            return;
        }
        sys::RemoteLoad::Waited { wait, exit_code } => {
            if wait != sys::WAIT_OBJECT_0 || exit_code == 0 {
                g.set_step(2, StepState::Failed, "");
                g.finish(
                    false,
                    "Vigil could not start",
                    if wait != sys::WAIT_OBJECT_0 {
                        "The game took too long to load Vigil."
                    } else {
                        "The game could not load Vigil. Make sure that it runs in 64-bit Java and that your antivirus \
                         allows Vigil."
                    },
                );
                return;
            }
        }
    }
    g.set_step(2, StepState::Done, "Loaded");

    // 4. Wait for Vigil to report that it is running.
    g.set_step(3, StepState::Active, "Waiting for the game to finish loading");
    let r = sys::wait_any(&[ready.get(), failed.get(), process.get()], env.online_timeout_ms);
    if r == sys::WAIT_OBJECT_0 {
        g.set_step(3, StepState::Done, "");
        g.finish(
            true,
            "Vigil is active",
            &format!("Press {} in game, or type /vigil in chat.", menu_key_name(&env.data_dir)),
        );
    } else {
        g.set_step(3, StepState::Failed, "");
        // The runtime says why when it can (version conflict, JVM not found, …).
        let why = guard::read_failure_reason(&reason);
        logfile::launcher(&format!(
            "runtime did not come online (wait={r}): {}",
            if why.is_empty() { "no reason given" } else { &why }
        ));
        let closed = r == sys::WAIT_OBJECT_0 + 2;
        g.finish(
            false,
            if closed { "The game closed" } else { "Vigil did not come online" },
            if closed {
                "It closed before Vigil finished starting."
            } else if !why.is_empty() {
                &why
            } else {
                "Vigil started but could not finish setting up. The log explains why."
            },
        );
    }
}

/// `work` behind the panic boundary (P8_PLAN.md §3.4): a panic in the worker ends the start with an
/// error the window shows, instead of a window that waits forever.
pub fn work_guarded(env: &Env, g: &Shared, quit: &AtomicBool) {
    run_guarded(g, || work(env, g, quit));
}
