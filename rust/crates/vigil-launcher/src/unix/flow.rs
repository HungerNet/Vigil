//! The work of Vigil Inject where there is no Windows (docs/plans/INJECT_LINUX_MACOS.md), on a worker thread while the window draws. The steps
//! and the words are those of `Vigil.exe`; the way in is Java's own (`vigil-attach`):
//!
//!   1. Puts Vigil's file where it stays.
//!   2. Finds Minecraft in a version that Vigil knows, waiting politely if it is not running yet.
//!   3. Has the game's Java start Vigil, unless one runs there already.
//!   4. Waits until Vigil reports that it is running (`vigil_handshake::elsewhere`), then closes.

use crate::guard::{self, RuntimeMatch};
pub use crate::progress::*;
use crate::{games, logfile, paths, version::version_order, watch};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use vigil_attach::attach::{self, Game};
use vigil_attach::{file, protocol, sys};
use vigil_handshake::score;

/// What the work reads from its surroundings.
#[derive(Clone, Debug)]
pub struct Env {
    pub data_dir: PathBuf,
    pub version: String,
    pub build: String,
    /// Only this process counts as the game (0: any).
    pub only_pid: u32,
    pub online_timeout: Duration,
    /// A waiting Vigil works, which connects by itself after a restart of the game.
    pub waits: bool,
    pub asks: Asks,
}

impl Env {
    /// The product's environment.
    pub fn product() -> Env {
        Env {
            data_dir: paths::data_directory(),
            version: crate::VERSION.to_string(),
            build: crate::BUILD_ID.to_string(),
            only_pid: 0,
            // Vigil is in the game before its window is: a modpack takes minutes until then.
            online_timeout: Duration::from_secs(15 * 60),
            waits: false,
            asks: Asks::Never,
        }
    }
}

/// How old a game must be before its Java is asked: one that has just begun is not ready for tools.
const YOUNG: Duration = Duration::from_secs(3);
/// A Vigil says that it is there as soon as it is loaded. Those before 1.0-dev.61 never do.
const SAYS_SO: Duration = Duration::from_secs(10);

/// The game to connect to, and another version of Minecraft that is open instead. Of several, one without a Vigil comes first.
fn find_game(only_pid: u32) -> (Option<Game>, Option<String>) {
    let (mut best, mut other): (Option<(bool, Game)>, _) = (None, None);
    for game in attach::games().into_iter().filter(|g| only_pid == 0 || g.pid == only_pid) {
        let version = &game.said.version;
        // A game whose version nobody knows counts: the player started Vigil for it.
        if !version.is_empty() && !score::SUPPORTED.contains(&version.as_str()) {
            other = Some(version.clone());
            continue;
        }
        let free = !game.said.closed && guard::find_running_runtime(game.pid).is_none();
        if best.as_ref().is_none_or(|(was_free, _)| free && !was_free) {
            best = Some((free, game));
        }
    }
    (best.map(|b| b.1), other)
}

/// Asks whether to connect to this game, and waits. False: it is closed, or `quit` was set.
fn said_yes(game: &Game, g: &Shared, quit: &AtomicBool) -> bool {
    let found = Found { pid: game.pid, name: watch::name_of(games::title_of(game).as_bytes()) };
    logfile::launcher(&format!("asks whether to connect to {} (process {})", found.name, found.pid));
    g.set_step(1, StepState::Active, "Asks whether to connect");
    g.lock().asks = Some(found);
    let yes = loop {
        if quit.load(Ordering::SeqCst) || !sys::is_alive(game.pid) {
            break false;
        }
        if g.lock().yes {
            break true;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    g.lock().asks = None;
    yes
}

/// A sentence of what `vigil-attach` says.
fn sentence(why: &str) -> String {
    let mut letters = why.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("{first}{}{}", letters.as_str(), if why.ends_with(['.', ')', '?']) { "" } else { "." })
}

/// Waits this long. False: `quit` was set, or the game is closed.
fn wait(long: Duration, pid: u32, quit: &AtomicBool) -> bool {
    let start = Instant::now();
    while start.elapsed() < long {
        if quit.load(Ordering::SeqCst) || !sys::is_alive(pid) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// The work, start to end. Returns when finished or when `quit` is set while waiting for the game.
pub fn work(env: &Env, g: &Shared, quit: &AtomicBool) {
    logfile::init(env.data_dir.join("logs"));
    logfile::launcher(&format!("Vigil Inject {} (build {}) starting", env.version, env.build));
    // 1. Prepare. One at a time, here and in step 3: the window and the waiting Vigil write the same file and see the same game.
    g.set_step(0, StepState::Active, "");
    let Some(turn) = guard::take_turn("Vigil-Preparing", quit) else { return };
    let vigil = match file::bring() {
        Ok(file) => file,
        Err(why) => {
            logfile::launcher(&why);
            g.set_step(0, StepState::Failed, "");
            g.finish(false, "Vigil could not start", &sentence(&why));
            return;
        }
    };
    drop(turn);
    g.set_step(0, StepState::Done, &format!("Version {}", env.version));

    // 2. Find the game (wait for it).
    let start = format!("Start {}", score::SUPPORTED_WORDS);
    g.set_step(1, StepState::Active, &start);
    let (mut seen, mut later) = (None, false);
    let game = loop {
        if quit.load(Ordering::SeqCst) {
            return;
        }
        let (game, other) = find_game(env.only_pid);
        if let Some(game) = game {
            // (A game that this one waited for, or that the waiting Vigil has just seen, may have begun only now.)
            let is_young = later || env.waits;
            if is_young && !wait(YOUNG, game.pid, quit) {
                continue;
            }
            if env.asks == Asks::Never || (env.asks == Asks::IfItOpensLater && !later) || said_yes(&game, g, quit) {
                break game;
            }
            continue;
        }
        later = true;
        if env.only_pid != 0 && !sys::is_alive(env.only_pid) {
            g.set_step(1, StepState::Failed, "");
            g.finish(false, "The game closed", "It closed before Vigil could connect.");
            return;
        }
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
    };
    g.set_step(1, StepState::Done, "Found the game");
    let pid = game.pid;

    let Some(turn) = guard::take_turn(&format!("Vigil-Loading-{pid}"), quit) else { return };

    // 3. Start inside the game, unless a Vigil is already there.
    if let Some(running) = guard::find_running_runtime(pid) {
        already(env, g, &running);
        return;
    }
    g.set_step(2, StepState::Active, "");
    let failed = |headline: &str, message: &str| {
        logfile::launcher(&format!("{headline}: {message}"));
        g.set_step(2, StepState::Failed, "");
        g.finish(false, headline, message);
    };
    if game.said.closed {
        let name = if game.said.lunar { "Lunar Client" } else { "This game" };
        failed(
            &format!("{name} is closed to Vigil"),
            &format!("{name} lets no program in while it runs. The help page says how it starts Vigil by itself."),
        );
        return;
    }
    if let Err(why) = attach::start(pid, &vigil, "always") {
        if why == protocol::NOT_LET_IN {
            failed(
                "This game is closed to Vigil",
                "Its Java lets no program in while it runs. The help page says how it starts Vigil by itself.",
            );
        } else if !sys::is_alive(pid) {
            failed("The game closed", "It closed before Vigil could connect.");
        } else {
            failed("Vigil could not start", &sentence(&why));
        }
        return;
    }
    drop(turn);
    g.set_step(2, StepState::Done, "Loaded");

    // 4. Wait for Vigil to report that it is running.
    g.set_step(3, StepState::Active, "Waiting for the game to finish loading");
    let began = Instant::now();
    let how = format!("Press {} in game, or type /vigil in chat.", menu_key_name(&env.data_dir));
    let mut said = false;
    let (headline, message) = loop {
        if quit.load(Ordering::SeqCst) {
            return;
        }
        match attach::vigil_in(pid) {
            Some(told) if told.ready => {
                g.set_step(3, StepState::Done, "");
                logfile::launcher("Vigil runs in the game");
                g.finish(true, "Vigil is active", &how);
                return;
            }
            Some(told) if told.runtime.failed => break ("Vigil did not come online", told.why),
            Some(_) => said = true,
            None if !sys::is_alive(pid) => {
                break ("The game closed", "It closed before Vigil finished starting.".to_string());
            }
            None if !said && began.elapsed() > SAYS_SO => {
                // The game's Java was asked, and had a Vigil already that does not know how to say so.
                g.set_step(3, StepState::Done, "");
                g.lock().already_running = true;
                logfile::launcher("an older Vigil runs in this game");
                g.finish(
                    true,
                    "Vigil is already running",
                    &format!("An older version of Vigil runs in this game. {how}"),
                );
                return;
            }
            None => {}
        }
        if began.elapsed() > env.online_timeout {
            break ("Vigil did not come online", String::new());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    logfile::launcher(&format!("{headline}: {}", if message.is_empty() { "no reason given" } else { &message }));
    g.set_step(3, StepState::Failed, "");
    let unknown = "Vigil started but could not finish setting up. The log explains why.";
    g.finish(false, headline, if message.is_empty() { unknown } else { &message });
}

/// What is said of a game that has a Vigil.
fn already(env: &Env, g: &Shared, running: &guard::RuntimeInfo) {
    // (The library is built on another computer, a little later: of its build only the source counts.)
    let source = |build: &str| build.split('.').next().unwrap_or_default().to_string();
    let theirs = guard::RuntimeInfo { build: source(&running.build), ..running.clone() };
    let same = guard::compare_runtime(&theirs, &env.version, &source(&env.build));
    let build = if running.build.is_empty() { "unknown" } else { &running.build };
    logfile::launcher(&format!("a Vigil runtime is already loaded: {} (build {build})", running.version));
    if running.failed {
        logfile::launcher("that runtime could not start");
        g.set_step(2, StepState::Failed, "An earlier start failed");
        let message = format!("Vigil could not start in this game before.{}", restart(env.waits, &env.version));
        g.finish(false, "Restart the game", &message);
        return;
    }
    let newer = same == RuntimeMatch::OtherVersion && version_order(&running.version) > version_order(&env.version);
    if matches!(same, RuntimeMatch::Same | RuntimeMatch::Unknown) || running.by_mod || newer {
        let what = if running.by_mod {
            format!("The mod, Vigil {}, runs in this game. ", running.version)
        } else if newer {
            format!("Vigil {}, a newer version, runs in this game. ", running.version)
        } else {
            String::new()
        };
        g.set_step(2, StepState::Done, "Already running");
        g.set_step(3, StepState::Done, "");
        g.lock().already_running = true;
        let how = format!("Press {} in game, or type /vigil in chat.", menu_key_name(&env.data_dir));
        g.finish(true, "Vigil is already running", &format!("{what}{how}"));
        return;
    }
    // An older one: restarting the game is the update.
    g.set_step(2, StepState::Failed, &format!("Vigil {} is running", running.version));
    let what = if same == RuntimeMatch::OtherVersion {
        format!("Vigil {} is running in this game.", running.version)
    } else {
        format!("A different build of Vigil {} is running in this game.", running.version)
    };
    g.finish(false, "Restart the game to update", &format!("{what}{}", restart(env.waits, &env.version)));
}

/// `work` behind the panic boundary: a panic ends the start with an error that the window shows.
pub fn work_guarded(env: &Env, g: &Shared, quit: &AtomicBool) {
    run_guarded(g, || work(env, g, quit));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(name: &str) -> Env {
        Env {
            data_dir: std::env::temp_dir().join(format!("vigil-flow-{}-{name}", std::process::id())),
            waits: true,
            // (A build for tests has no version of its own.)
            version: "1.0-dev.2".into(),
            ..Env::product()
        }
    }

    #[test]
    fn a_game_that_has_a_vigil() {
        let env = env("already");
        let running = |version: &str, build: &str| guard::RuntimeInfo {
            version: version.into(),
            build: build.into(),
            ..guard::RuntimeInfo::default()
        };
        let end = |running: &guard::RuntimeInfo| {
            let g = Shared::default();
            already(&env, &g, running);
            let p = g.snapshot();
            assert!(p.finished && p.success == p.already_running);
            (p.success, p.headline, p.message)
        };
        let same = running(&env.version, &env.build);
        assert_eq!(end(&same).1, "Vigil is already running");
        assert!(end(&running("99.0", "x")).2.starts_with("Vigil 99.0, a newer version, runs"));
        let of_mod = guard::RuntimeInfo { by_mod: true, ..running("0.0-dev.1", "x") };
        assert!(end(&of_mod).2.starts_with("The mod, Vigil 0.0-dev.1, runs in this game. Press "));
        assert_eq!(end(&running("0.0-dev.1", "x")).1, "Restart the game to update");
        assert!(end(&running(&env.version, "other")).2.starts_with("A different build"));
        let failed = guard::RuntimeInfo { failed: true, ..same };
        assert_eq!(end(&failed).1, "Restart the game");
    }

    #[test]
    fn what_is_said_is_a_sentence() {
        assert_eq!(sentence("the game's Java did not answer"), "The game's Java did not answer.");
        assert_eq!(sentence("no Java (-Xrs)"), "No Java (-Xrs)");
        assert_eq!(sentence(""), ".");
    }
}
