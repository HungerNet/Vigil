//! What the worker that connects to a game tells the window, on every system: the four steps, the end, the question; and what both say.

use crate::logfile;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;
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
    pub fn set_step(&self, i: usize, state: StepState, detail: &str) {
        let mut g = self.lock();
        g.steps[i].state = state;
        g.steps[i].detail = detail.to_string();
        g.steps[i].changed_at = now_sec();
    }
    pub fn finish(&self, success: bool, headline: &str, message: &str) {
        let mut g = self.lock();
        g.finished = true;
        g.success = success;
        g.headline = headline.to_string();
        g.message = message.to_string();
        g.finished_at = now_sec();
    }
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

/// The log's line for a game of another version.
pub fn left_alone(version: &str) -> String {
    format!("Minecraft {version} is open: left alone, this Vigil is for {}", score::SUPPORTED_WORDS)
}

/// What to do when only a new start of the game helps, after another sentence.
pub fn restart(waits: bool, version: &str) -> String {
    if waits {
        " Close the game and start it again. Vigil then connects by itself.".to_string()
    } else {
        format!(" Close the game, start it again, then run Vigil {version}.")
    }
}

/// The menu key's name from config.json (`settings."ui.menuKey"`, Right Shift by default).
pub fn menu_key_name(data: &Path) -> String {
    const VK_RSHIFT: f64 = 161.0;
    let text = std::fs::read(data.join("config.json")).unwrap_or_default();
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
