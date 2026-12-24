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
use crate::{logfile, paths, sha256, sys, taskbar, watch};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use vigil_handshake::score;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StepState {
    #[default]
    Pending,
    Active,
    Done,
    Failed,
}

#[derive(Clone, Debug, Default)]
pub struct Step {
    pub title: &'static str,
    pub state: StepState,
    pub detail: String,
    pub changed_at: f64,
}

/// What the worker tells the window (`Shared` without its mutex).
#[derive(Clone, Debug)]
pub struct Progress {
    pub steps: [Step; 4],
    pub finished: bool,
    pub success: bool,
    pub already_running: bool,
    pub headline: String,
    pub message: String,
    pub finished_at: f64,
    /// Without this window the Vigil beside the clock goes on.
    pub waits: bool,
    /// The game that was found, while the work waits for a yes (`Env::asks`).
    pub asks: Option<Found>,
    /// The yes. It holds while a game's window is away for a moment.
    pub yes: bool,
}

/// A game to connect to, once the player says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub pid: u32,
    pub name: String,
}

/// Whether the work asks before it connects (docs/plans/ASK_FIRST.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Asks {
    #[default]
    Never,
    /// Not for a game that is open already: then starting Vigil is the yes.
    IfItOpensLater,
    Always,
}

pub const STEP_TITLES: [&str; 4] =
    ["Preparing Vigil", "Finding Minecraft", "Starting inside the game", "Coming online"];

impl Default for Progress {
    fn default() -> Progress {
        Progress {
            steps: STEP_TITLES.map(|title| Step { title, ..Step::default() }),
            finished: false,
            success: false,
            already_running: false,
            headline: "Starting Vigil".to_string(),
            message: String::new(),
            finished_at: 0.0,
            waits: false,
            asks: None,
            yes: false,
        }
    }
}

/// The worker's state, shared with the window.
#[derive(Debug, Default)]
pub struct Shared(Mutex<Progress>);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Progress> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn snapshot(&self) -> Progress {
        self.lock().clone()
    }
    fn set_step(&self, i: usize, state: StepState, detail: &str) {
        let mut g = self.lock();
        g.steps[i].state = state;
        g.steps[i].detail = detail.to_string();
        g.steps[i].changed_at = now_sec();
    }
    fn finish(&self, success: bool, headline: &str, message: &str) {
        let mut g = self.lock();
        g.finished = true;
        g.success = success;
        g.headline = headline.to_string();
        g.message = message.to_string();
        g.finished_at = now_sec();
    }
}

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

static CLOCK: OnceLock<Mutex<Instant>> = OnceLock::new();

fn clock() -> &'static Mutex<Instant> {
    CLOCK.get_or_init(|| Mutex::new(Instant::now()))
}

/// `startClock`: seconds count from now.
pub fn start_clock() {
    *clock().lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
}

/// `nowSec`: seconds since `start_clock`.
pub fn now_sec() -> f64 {
    clock().lock().unwrap_or_else(|e| e.into_inner()).elapsed().as_secs_f64()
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
        let title = watch::title_of(hwnd, &class);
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

/// The log's line for a game of another version.
pub fn left_alone(version: &str) -> String {
    format!("Minecraft {version} is open: left alone, this Vigil is for {}", score::SUPPORTED_WORDS)
}

/// Asks whether to connect to the game of this window, and waits. False: its window is gone, or `quit` was set.
fn said_yes(hwnd: sys::Handle, g: &Shared, quit: &AtomicBool) -> bool {
    let found =
        Found { pid: sys::window_pid(hwnd), name: watch::name_of(&watch::title_of(hwnd, &sys::class_name_a(hwnd))) };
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

/// What to do when only a new start of the game helps, after another sentence.
fn restart(env: &Env) -> String {
    if env.waits {
        " Close the game and start it again. Vigil then connects by itself.".to_string()
    } else {
        format!(" Close the game, start it again, then run Vigil {}.", env.version)
    }
}

/// The menu key's name from config.json (`settings."ui.menuKey"`, Right Shift by default).
pub fn menu_key_name(env: &Env) -> String {
    const VK_RSHIFT: f64 = 161.0;
    let text = std::fs::read(env.data_dir.join("config.json")).unwrap_or_default();
    let mut vk = VK_RSHIFT as i32;
    if !text.is_empty()
        && let Ok(root) = vigil_formats::json::parse(&text)
    {
        vk = trunc_d(root.get("settings").get("ui.menuKey").as_number_or(VK_RSHIFT));
    }
    vigil_ui::widgets::key_name(vk)
}

/// `static_cast<int>(double)` as MSVC compiles it: truncation, INT_MIN for NaN and out-of-range values.
pub fn trunc_d(v: f64) -> i32 {
    if v.is_nan() || v <= -2_147_483_649.0 || v >= 2_147_483_648.0 { i32::MIN } else { v as i32 }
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
            g.finish(false, "Restart the game", &format!("Vigil could not start in this game before.{}", restart(env)));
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
                &format!("{mod_says}Press {} in game, or type /vigil in chat.", menu_key_name(env)),
            );
            return;
        }
        // Never load a second runtime next to another version. A newer one is as good as this one: nothing to do.
        if m == RuntimeMatch::OtherVersion && version_order(&running.version) > version_order(&env.version) {
            g.set_step(2, StepState::Done, &format!("Vigil {} is running", running.version));
            g.set_step(3, StepState::Done, "");
            g.lock().already_running = true;
            let what = format!("Vigil {}, a newer version, runs in this game.", running.version);
            let how = format!("Press {} in game, or type /vigil in chat.", menu_key_name(env));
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
        g.finish(false, "Restart the game to update", &format!("{what}{}", restart(env)));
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
        g.finish(true, "Vigil is active", &format!("Press {} in game, or type /vigil in chat.", menu_key_name(env)));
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

/// The worker's panic boundary (P8_PLAN.md §3.5): a panic in `f` is logged ("internal error: …") and ends
/// the start with "Vigil could not start" / "Vigil hit an internal error. The log explains why." — the
/// window then shows the failure and its buttons instead of the process ending. (The C++ launcher had no
/// boundary: an exception on its worker thread terminated the process.)
pub fn run_guarded(g: &Shared, f: impl FnOnce()) {
    if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        logfile::launcher(&format!("internal error: {}", panic_text(e.as_ref())));
        g.finish(false, "Vigil could not start", "Vigil hit an internal error. The log explains why.");
    }
}

/// The window's panic boundary: `f` (the window and its frame loop) runs to the end → 0; a panic is logged
/// ("internal error in the window: …") → 1, the process's exit code, instead of unwinding out of `main`.
pub fn run_window_guarded(f: impl FnOnce()) -> i32 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(()) => 0,
        Err(e) => {
            logfile::launcher(&format!("internal error in the window: {}", panic_text(e.as_ref())));
            1
        }
    }
}

/// A panic's message (`&str` or `String` payloads), else "unknown".
pub fn panic_text(e: &(dyn std::any::Any + Send)) -> String {
    e.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| e.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both panic boundaries (P8_COMPLETION_PLAN.md C6), in one test: they share the log folder.
    #[test]
    fn panic_boundaries_contain_and_report() {
        let dir = std::env::temp_dir().join(format!("vigil-launcher-panic-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        logfile::init(dir.clone());
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));

        // The worker: steps as they were, the failure shown, the reason logged.
        let g = Shared::default();
        g.set_step(0, StepState::Done, "Version x");
        g.set_step(1, StepState::Active, "Start Minecraft 1.8.9");
        run_guarded(&g, || panic!("planted {}", 7));
        let p = g.snapshot();
        assert!(p.finished && !p.success && !p.already_running);
        assert_eq!(p.headline, "Vigil could not start");
        assert_eq!(p.message, "Vigil hit an internal error. The log explains why.");
        assert_eq!((p.steps[0].state, p.steps[1].state), (StepState::Done, StepState::Active));
        // Without a panic nothing changes.
        let ok = Shared::default();
        run_guarded(&ok, || {});
        assert!(!ok.snapshot().finished);

        // The window: 0 when it ends, 1 on a panic of either payload.
        assert_eq!(run_window_guarded(|| {}), 0);
        assert_eq!(run_window_guarded(|| panic!("window {}", "down")), 1);
        assert_eq!(run_window_guarded(|| std::panic::panic_any(42u8)), 1);

        std::panic::set_hook(quiet);
        let log = std::fs::read_to_string(dir.join("launcher.log")).unwrap();
        let lines: Vec<&str> = log.lines().map(|l| l.get(21..).unwrap_or("")).collect();
        assert_eq!(
            lines,
            [
                "internal error: planted 7",
                "internal error in the window: window down",
                "internal error in the window: unknown"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn msvc_double_to_int() {
        assert_eq!(trunc_d(160.7), 160);
        assert_eq!(trunc_d(-0.9), 0);
        assert_eq!(trunc_d(1e12), i32::MIN);
        assert_eq!(trunc_d(f64::NAN), i32::MIN);
        assert_eq!(trunc_d(2_147_483_647.9), 2_147_483_647);
        assert_eq!(trunc_d(-2_147_483_648.9), i32::MIN);
    }

    #[test]
    fn initial_progress_is_the_cpp_one() {
        let p = Progress::default();
        assert_eq!(p.headline, "Starting Vigil");
        assert_eq!(p.steps.clone().map(|s| s.title), STEP_TITLES);
        assert!(p.steps.iter().all(|s| s.state == StepState::Pending));
    }
}
