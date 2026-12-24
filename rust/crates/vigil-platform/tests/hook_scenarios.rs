//! The input hook on real windows (P10_PLAN.md §4, I1): what happens to a message when other tools hook the game's
//! window, when the window is destroyed or replaced, and when its thread is busy.
//!
//!     hook_scenarios           runs every scenario; exit code 1 when a message did not do what it must
//!     hook_scenarios --lines   and prints what each message did
//!
//! "Vigil saw 1, the game saw 1" is what every message must do while Vigil is hooked, whoever else is. The first nine
//! scenarios are those of the C++ platform's test, line for line (docs/RUST_P10_REPORT.md).

mod common;

use common::{GAME_CHARACTER, GAME_SAW, Game, MESSAGE, Tool, tool_hooks, tool_is, tool_leaves};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, mpsc};
use std::time::Duration;
use vigil_platform::input::{InputHook, is_reached};
use vigil_platform::sys::Hwnd;
use vigil_platform::{Answer, Piece, Runtime, StartFailure};

// ── The runtime's stand-in ───────────────────────────────────────────────────────────────────

/// A stack this deep is no chain: the message goes round in circles. In the game the stack would overflow.
const ENDLESS: usize = 200 * 1024;

static VIGIL_SAW: AtomicU32 = AtomicU32::new(0);
static VIGIL_CHARACTER: AtomicU32 = AtomicU32::new(0);
static WENT_ROUND: AtomicBool = AtomicBool::new(false);
static PANICS: AtomicBool = AtomicBool::new(false);
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

thread_local! {
    /// Where this thread's stack was at its first message.
    static TOP: Cell<usize> = const { Cell::new(0) };
}

struct StandIn;

impl Runtime for StandIn {
    fn window_message(&self, msg: u32, wparam: usize, _: isize) -> Option<isize> {
        let here = &raw const wparam as usize;
        if TOP.get() == 0 {
            TOP.set(here);
        }
        match msg {
            MESSAGE => {
                VIGIL_SAW.fetch_add(1, SeqCst);
            }
            0x102 => VIGIL_CHARACTER.store(wparam as u32, SeqCst),
            _ => {}
        }
        assert!(!PANICS.load(SeqCst), "a panic in the runtime");
        if TOP.get().saturating_sub(here) < ENDLESS {
            return None;
        }
        WENT_ROUND.store(true, SeqCst);
        Some(0) // breaks the circle
    }
    fn log(&self, _: &str, line: &str) {
        let end = line.find(": hwnd=").unwrap_or(line.len()); // handles differ per run
        LOG.lock().unwrap().push(line[..end].to_string());
    }
    fn start(&self, _: &std::path::Path) -> bool {
        unreachable!()
    }
    fn attach(&self, _: bool) -> Result<(), StartFailure> {
        unreachable!()
    }
    fn detach(&self) {}
    fn initialize(&self, _: usize) -> bool {
        unreachable!()
    }
    fn add_shutdown_hook(&self) {}
    fn schedule_pump(&self) {}
    fn swap(&self, _: usize) {}
    fn begin(&self, _: Piece) {}
    fn end(&self, _: Piece, _: Answer) {}
}

// ── The scenarios ────────────────────────────────────────────────────────────────────────────

static NOW: AtomicU64 = AtomicU64::new(100_000);
static OK: AtomicBool = AtomicBool::new(true);

fn check(ok: bool) -> &'static str {
    if !ok {
        OK.store(false, SeqCst);
    }
    if ok { "" } else { "   WRONG" }
}

fn install(w: Hwnd) -> InputHook {
    InputHook::install(&StandIn, w)
}

/// The bootstrap loop for `ms`: every 50 ms, the window thread running in between.
fn run_loop(hook: &mut InputHook, game: Option<&Game>, ms: u64) {
    for _ in 0..ms / 50 {
        hook.ensure(NOW.fetch_add(50, SeqCst) + 50);
        if let Some(g) = game {
            g.settle();
        }
    }
}

fn message_of(when: &str, w: Hwnd, vigil: u32, game: u32) {
    VIGIL_SAW.store(0, SeqCst);
    GAME_SAW.store(0, SeqCst);
    common::send(w, MESSAGE, 0);
    let (saw, game_saw) = (VIGIL_SAW.load(SeqCst), GAME_SAW.load(SeqCst));
    if WENT_ROUND.swap(false, SeqCst) {
        println!("  {when:<44} ENDLESS: Vigil and the tool call each other{}", check(false));
    } else {
        println!("  {when:<44} Vigil saw {saw}, the game saw {game_saw}{}", check((saw, game_saw) == (vigil, game)));
    }
}

fn message(when: &str, w: Hwnd) {
    message_of(when, w, 1, 1);
}

/// What the Status page says about the hook: nothing here when it is right.
fn status(reached: bool) {
    if is_reached() != reached {
        println!("  Status calls the hook {}{}", if reached { "missing" } else { "active" }, check(false));
    }
}

/// How often Vigil hooked a window after the first time. Once too often would do no harm to a message, but the chain
/// would grow.
fn hooked_later(times: usize) {
    let n = LOG.lock().unwrap().iter().filter(|l| *l == "window procedure hooked").count();
    if n != times {
        println!("  Vigil hooked {n} times more{}", check(false));
    }
}

const TITLE: &str = "Minecraft 1.8.9";

type Scenario = (&'static str, fn(&Game));

const ALL: &[Scenario] = &[
    ("alone", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        message("hooked", a);
        status(true);
        run_loop(&mut hook, Some(g), 6000);
        message("6 s later", a);
        status(true);
    }),
    ("tool-on-top", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        tool_hooks(a, Tool::Forwards);
        status(true);
        run_loop(&mut hook, Some(g), 6000);
        message("a tool on top that forwards", a);
        status(true);
        hooked_later(0);
    }),
    ("tool-replaces", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        tool_hooks(a, Tool::Replaces);
        run_loop(&mut hook, Some(g), 6000);
        message("a tool that does not forward, 6 s later", a);
        status(true);
    }),
    ("new-window", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        g.destroy(a);
        status(false);
        let b = g.window(TITLE);
        run_loop(&mut hook, Some(g), 3000);
        message("a new window", b);
        status(true);
        tool_hooks(b, Tool::Forwards);
        run_loop(&mut hook, Some(g), 6000);
        message("a tool on top of it", b);
        status(true);
    }),
    // The old window ends before it reads the probe; its silence says nothing about the new one.
    ("new-window-open-probe", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        run_loop(&mut hook, Some(g), 50); // the search for a window, once a second, asks every window for its title
        tool_hooks(a, Tool::Forwards);
        g.busy(|| run_loop(&mut hook, None, 50), false, move || common::destroy_here(a));
        let b = g.window(TITLE);
        run_loop(&mut hook, Some(g), 1100);
        tool_hooks(b, Tool::Forwards);
        run_loop(&mut hook, Some(g), 3000);
        message("a tool on top of the new window", b);
        hooked_later(1);
    }),
    ("frozen-game", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        run_loop(&mut hook, Some(g), 50);
        tool_hooks(a, Tool::Forwards);
        let (back, bootstrap) = mpsc::channel(); // waits in the search until the game answers
        g.busy(
            || {
                std::thread::spawn(move || {
                    run_loop(&mut hook, None, 1100);
                    back.send(hook).unwrap();
                });
                std::thread::sleep(Duration::from_millis(300));
                NOW.fetch_add(3000, SeqCst);
            },
            false,
            || {},
        );
        let mut hook = bootstrap.recv().unwrap();
        run_loop(&mut hook, Some(g), 3000);
        message("the game stood still for 3 s", a);
        hooked_later(0);
    }),
    ("busy-game", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        run_loop(&mut hook, Some(g), 50);
        tool_hooks(a, Tool::Forwards);
        g.busy(|| run_loop(&mut hook, None, 3000), true, || {});
        run_loop(&mut hook, Some(g), 3000);
        message("the game took no posted message for 3 s", a);
        hooked_later(0);
    }),
    ("window-gone", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        tool_hooks(a, Tool::Forwards);
        g.destroy(a);
        run_loop(&mut hook, Some(g), 10_000);
        let quiet = LOG.lock().unwrap().len() == 1; // the first hook's line
        let answer = if quiet { "yes" } else { "no" };
        println!("  nothing to hook, and nothing said about it: {answer}{}", check(quiet));
        status(false);
    }),
    ("back-to-the-first", |g| {
        let a = g.window("Minecraft 1.8.9 Lunar");
        let mut hook = install(a);
        tool_hooks(a, Tool::Forwards);
        g.show(a, false);
        let b = g.window(TITLE);
        run_loop(&mut hook, Some(g), 1100);
        message("the second window", b);
        g.show(a, true);
        run_loop(&mut hook, Some(g), 1100);
        message("the first window again", a);
        message("the second window, still open", b);
    }),
    // ── What the C++ platform did not do ─────────────────────────────────────────────────────
    // The tool passes the game's messages on but not Vigil's question: Vigil hooks again on top of a tool that
    // calls it. With one procedure they would call each other for ever.
    ("tool-swallows-unknown", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        tool_hooks(a, Tool::SwallowsUnknown);
        run_loop(&mut hook, Some(g), 6000);
        message("a tool that swallows what it does not know", a);
        tool_leaves(a);
        message_of("it leaves, and takes Vigil's newer hook along", a, 0, 1);
        run_loop(&mut hook, Some(g), 50);
        message("50 ms later", a);
        status(true);
    }),
    // GitHub issue 7: while the tool's menu is open Vigil hooks again on top of it; when it closes, the tool calls
    // Vigil's first procedure again.
    ("tool-menu", |g| {
        let a = g.window(TITLE);
        let mut hook = install(a);
        tool_hooks(a, Tool::Forwards);
        for i in ["first", "second", "third"] {
            tool_is(Tool::Swallows);
            run_loop(&mut hook, Some(g), 6000);
            message_of(&format!("the tool's menu is open, the {i} time"), a, 1, 0);
            tool_is(Tool::Forwards);
            message("it was closed just now", a);
            run_loop(&mut hook, Some(g), 6000);
            message("6 s later", a);
        }
        hooked_later(1);
    }),
    // P10_PLAN.md F11: a Unicode window stays one, and a character outside of the code page stays itself.
    ("characters", |g| {
        let a = g.window(TITLE);
        let _hook = install(a);
        for c in [0x41, 0xE9, 0x4E2D, 0xD83D] {
            common::send_character(a, c);
            let (vigil, game) = (VIGIL_CHARACTER.load(SeqCst), GAME_CHARACTER.load(SeqCst));
            println!("  U+{c:04X}: Vigil U+{vigil:04X}, the game U+{game:04X}{}", check((vigil, game) == (c, c)));
        }
        let unicode = common::is_unicode(a);
        println!("  the window is a Unicode window: {unicode}{}", check(unicode));
    }),
    // P10_PLAN.md D8.
    ("panic", |g| {
        let a = g.window(TITLE);
        let _hook = install(a);
        std::panic::set_hook(Box::new(|_| {}));
        PANICS.store(true, SeqCst);
        message("the runtime panics", a);
        PANICS.store(false, SeqCst);
        message("the next message", a);
    }),
    // More windows than Vigil has procedures.
    ("two-hundred-windows", |g| {
        let mut w = g.window(TITLE);
        let mut hook = install(w);
        for _ in 0..200 {
            g.destroy(w);
            w = g.window(TITLE);
            NOW.fetch_add(1000, SeqCst);
            run_loop(&mut hook, Some(g), 50);
        }
        message("the last of 200 windows", w);
        LOG.lock().unwrap().truncate(3);
    }),
];

fn main() -> std::process::ExitCode {
    let wanted = std::env::args().nth(1).unwrap_or_default();
    if let Some((name, run)) = ALL.iter().find(|(name, _)| *name == wanted) {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(30));
            println!("  did not end{}", check(false));
            std::process::exit(2);
        });
        println!("{name}");
        run(&Game::start());
        LOG.lock().unwrap().iter().for_each(|l| println!("    log: {l}"));
        return u8::from(!OK.load(SeqCst)).into();
    }
    // Each in a process of its own (the hooks' state is the process's), at the same time.
    let me = std::env::current_exe().unwrap();
    let runs: Vec<_> = ALL
        .iter()
        .map(|(name, _)| {
            std::process::Command::new(&me).arg(name).stdout(std::process::Stdio::piped()).spawn().unwrap()
        })
        .collect();
    let mut ok = true;
    for run in runs {
        let out = run.wait_with_output().unwrap();
        ok &= out.status.success();
        if !out.status.success() || wanted == "--lines" {
            print!("{}", String::from_utf8_lossy(&out.stdout));
        }
    }
    println!("{}", if ok { "every message did what it must" } else { "FAIL: see WRONG" });
    u8::from(!ok).into()
}
