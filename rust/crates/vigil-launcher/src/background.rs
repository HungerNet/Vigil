//! The Vigil that waits beside the clock and connects by itself (docs/DESIGN.md). `Background` is the logic, asked every two
//! seconds; `Icon` shows it.

use crate::flow::{self, Env, Shared};
use crate::install::{self, Installed, Places};
use crate::signals::{self, Only, Signal};
use crate::sys::tray::{Item, Owner, TrayIcon};
use crate::update::{Memory, Regular, Source};
use crate::watch::{self, Watch, Window};
use crate::{games, guard, logfile, sys, words};
use std::path::PathBuf;
use std::process::Child;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use vigil_handshake::score;

/// The product's name for `claim`, `is_waiting` and `stop`; a test takes another one.
pub const NAME: &str = "Vigil-Background";
const INTERVAL_MS: u32 = 2000;

/// The one waiting Vigil of this user's session.
#[derive(Debug)]
pub struct Claim {
    _only: Only,
    stop: Signal,
}

impl Claim {
    /// Whether it is to end: `stop` was called.
    pub fn is_over(&self) -> bool {
        self.stop.is_set()
    }
}

fn stop_name(name: &str) -> String {
    format!(r"Local\{name}-Stop")
}

/// None: another one waits already.
pub fn claim(name: &str) -> Option<Claim> {
    let only = signals::only_one(&format!(r"Local\{name}"))?;
    Some(Claim { _only: only, stop: Signal::create(&stop_name(name)) })
}

pub fn is_waiting(name: &str) -> bool {
    signals::exists(&stop_name(name))
}

/// Ends the waiting Vigil, so that its file can be replaced or removed. False: it still runs.
pub fn stop(name: &str) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        if !signals::set(&stop_name(name)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    !is_waiting(name)
}

#[derive(Debug)]
struct Busy {
    pid: u32,
    shared: Arc<Shared>,
    quit: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

/// The same text is not told again before this: whatever goes wrong in one game after the other, it is one piece of news.
const SAME_AGAIN: Duration = Duration::from_secs(30 * 60);

/// A text for the system's notifications.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub title: String,
    pub text: String,
    /// It tells of a new version, not of a game.
    pub update: bool,
}

/// How the question whether to connect is put: a program of its own (docs/DESIGN.md).
#[derive(Clone, Debug)]
pub struct Asker {
    pub program: PathBuf,
    /// In front of `--ask` and the game's process.
    pub arguments: Vec<String>,
    /// What a window that the player opened, and that will ask by itself, is known by.
    pub window: String,
}

/// The name of [`Asker::window`].
pub const WINDOW: &str = r"Local\Vigil-Window-Asks";
const NOT_CONNECTED: &str = "Not connected to this game";

/// Set to bring the question about this game to the front.
pub fn question_name(pid: u32) -> String {
    guard::object_name("Question", pid)
}

/// Whether Vigil runs in a game: `found` is what the game says now, whether its Vigil works. A game that is closing says nothing any more a moment
/// before its process has ended; then what was known holds, or the icon would say "Not connected to this game" in between.
fn runs_now(ran: bool, found: Option<bool>) -> bool {
    found.unwrap_or(ran)
}

#[derive(Debug)]
pub struct Background {
    env: Env,
    /// Only these processes are looked at: a test's, never the player's game.
    only: Option<Vec<u32>>,
    watch: Watch<games::Held>,
    busy: Option<Busy>,
    /// Asks before it connects, when the player wants that.
    pub asker: Option<Asker>,
    /// The question that is open, and its game.
    asking: Option<(u32, Child)>,
    /// The last game: its process, whether Vigil runs in it, and the headline.
    last: Option<(u32, bool, String)>,
    /// What was told of a game, and when.
    told: Vec<(Note, Instant)>,
    /// The other version that the log names.
    logged: Option<String>,
    regular: Option<Regular>,
    /// "Connect by itself" was switched off in the menu; until this Vigil ends.
    paused: bool,
}

impl Background {
    pub fn new(env: Env, only: Option<Vec<u32>>, regular: Option<Regular>) -> Background {
        logfile::init(env.data_dir.join("logs"));
        logfile::launcher(&format!("{} {} (build {}) waits for the game", words::PROGRAM, env.version, env.build));
        let env = Env { waits: true, ..env };
        Background {
            env,
            only,
            watch: Watch::default(),
            busy: None,
            asker: None,
            asking: None,
            last: None,
            told: Vec::new(),
            logged: None,
            regular,
            paused: false,
        }
    }

    /// Other processes to look at from now on: a test's games.
    pub fn look_only_at(&mut self, pids: Vec<u32>) {
        self.only = Some(pids);
    }

    /// This game was refused already, in a window.
    pub fn leave(&mut self, pid: u32) {
        self.watch.leave(pid, games::hold(pid));
        self.last = Some((pid, false, NOT_CONNECTED.to_string()));
    }

    /// Puts the question instead of connecting. None: Vigil connects at once.
    fn ask(&mut self, pid: u32, windows: &[Window]) -> Option<Note> {
        let asker = self.asker.as_ref().filter(|_| Memory::read(&self.env.data_dir).asks)?;
        // With a Vigil in the game there is nothing to decide.
        if guard::find_running_runtime(pid).is_some() {
            return None;
        }
        self.last = Some((pid, false, NOT_CONNECTED.to_string()));
        let name = windows.iter().find(|w| w.pid == pid).map(|w| watch::name_of(&w.title)).unwrap_or_default();
        let mut note = Note { title: format!("{name} is open"), text: String::new(), update: false };
        if signals::exists(&asker.window) {
            return Some(note); // Without a text it is not shown: the open window asks.
        }
        let mut command = std::process::Command::new(&asker.program);
        match command.args(&asker.arguments).arg("--ask").arg(pid.to_string()).spawn() {
            Ok(child) => {
                self.asking = Some((pid, child));
                note.text = "Click to decide whether Vigil connects.".to_string();
            }
            Err(e) => {
                logfile::launcher(&format!("could not start {}: {e}", asker.program.display()));
                note.text = "Vigil could not ask whether to connect. Open Vigil to connect.".to_string();
            }
        }
        Some(note)
    }

    /// Brings the open question to the front. False: none is open.
    pub fn show_question(&self) -> bool {
        let Some((pid, child)) = &self.asking else { return false };
        sys::let_come_to_front(child.id());
        signals::set(&question_name(*pid))
    }

    /// The note, unless it was told a short time ago.
    fn news(&mut self, note: Note) -> Option<Note> {
        self.told.retain(|(_, at)| at.elapsed() < SAME_AGAIN);
        if self.told.iter().any(|(n, _)| *n == note) {
            return None;
        }
        self.told.push((note.clone(), Instant::now()));
        Some(note)
    }

    /// Looks for a game and connects to it, on another thread. What comes back is to be shown to the player.
    pub fn tick(&mut self) -> Option<Note> {
        let mut note = None;
        if let Some(b) = &self.busy {
            if self.watch.ended(b.pid) {
                b.quit.store(true, Ordering::SeqCst); // Its window closed before it was found again.
            }
            if !b.thread.is_finished() {
                return None;
            }
            let (pid, end) = (b.pid, b.shared.snapshot());
            // Closed by the player meanwhile: nothing to tell.
            if end.finished && !end.success && !self.watch.ended(pid) {
                note = self.news(Note { title: end.headline.clone(), text: end.message, update: false });
            }
            self.last = end.finished.then_some((pid, end.success, end.headline));
            self.busy = None;
        }
        if self.asking.as_mut().is_some_and(|(_, child)| !matches!(child.try_wait(), Ok(None))) {
            self.asking = None;
        }
        // One question after the other.
        let found = if self.asking.is_some() {
            None
        } else {
            let windows = if self.paused { Vec::new() } else { games::windows(self.only.as_deref()) };
            self.watch.next(&windows, games::hold).map(|pid| (pid, self.ask(pid, &windows)))
        };
        if let Some((_, Some(question))) = found {
            note = note.or(Some(question).filter(|q| !q.text.is_empty()));
        } else if let Some((pid, None)) = found {
            let env = Env { only_pid: pid, ..self.env.clone() };
            let (shared, quit) = (Arc::new(Shared::default()), Arc::new(AtomicBool::new(false)));
            let thread = {
                let (shared, quit) = (Arc::clone(&shared), Arc::clone(&quit));
                std::thread::spawn(move || flow::work_guarded(&env, &shared, &quit))
            };
            self.busy = Some(Busy { pid, shared, quit, thread });
        }
        if self.watch.other != self.logged {
            self.logged = self.watch.other.clone();
            if let Some(v) = &self.logged {
                logfile::launcher(&flow::left_alone(v));
            }
        }
        note.or_else(|| {
            let offer = self.regular.as_mut()?.tick()?;
            let title = format!("Vigil {} is available", offer.version);
            Some(Note { title, text: "Click to see what is new.".to_string(), update: true })
        })
    }

    /// What the menu and the icon say.
    pub fn status(&mut self) -> String {
        // The window that asked, or one that the player opened later, may have connected.
        if let Some((pid, runs, headline)) = &mut self.last
            && headline == NOT_CONNECTED
            && self.watch.has(*pid)
        {
            *runs = runs_now(*runs, guard::find_running_runtime(*pid).map(|r| !r.failed));
        }
        match (&self.busy, &self.last, &self.watch.other) {
            (Some(_), _, _) => "Connecting to the game".to_string(),
            _ if self.asking.is_some() => "Asks whether to connect".to_string(),
            _ if self.paused => "Paused".to_string(),
            (_, Some((pid, true, _)), _) if self.watch.has(*pid) => "Running in the game".to_string(),
            (_, Some((pid, false, headline)), _) if self.watch.has(*pid) => headline.clone(),
            (_, _, Some(v)) => format!("Minecraft {v} is open. Vigil is for {}", score::SUPPORTED_WORDS),
            _ => format!("Waiting for Minecraft {}", score::SUPPORTED_WORDS),
        }
    }
}

/// The icon's program.
#[derive(Debug)]
pub struct Icon {
    background: Background,
    claim: Claim,
    exe: PathBuf,
    /// Where Vigil is installed, if this is the installed one.
    places: Option<Places>,
    /// It can look for new versions.
    updates: bool,
    tip: String,
    /// The last notification told of a new version.
    told_update: bool,
}

const OPEN: u32 = 1;
const BY_ITSELF: u32 = 2;
const REMOVE: u32 = 3;
const QUIT: u32 = 4;
const LOOK_NOW: u32 = 5;
const LOOK_REGULARLY: u32 = 6;
const CONNECT: u32 = 7;
const ASK_FIRST: u32 = 8;

/// Starts Vigil again, with other work.
pub fn start(exe: &std::path::Path, arguments: &[&str]) {
    match std::process::Command::new(exe).args(arguments).spawn() {
        // Elsewhere somebody has to take note of its end.
        Ok(mut child) if cfg!(unix) => drop(std::thread::spawn(move || child.wait())),
        Ok(_) => {}
        Err(e) => logfile::launcher(&format!("could not start {}: {e}", exe.display())),
    }
}

/// `Vigil.exe --background`: until someone ends it, or at once if one waits already. `refused`: a game that is not to be connected to.
pub fn run(refused: Option<u32>) {
    let Some(claim) = claim(NAME) else { return };
    let env = Env::product();
    let exe = sys::own_program();
    let mine = |p: &Places| install::installed(p, &exe, &env.version, &env.build) == Installed::This;
    let places = Places::product().filter(mine);
    let source = places.is_some().then(Source::product);
    let updates = source.is_some();
    let regular = source.map(|s| Regular::new(s, &env.version, &env.data_dir, Duration::from_secs(90)));
    let mut background = Background::new(env, None, regular);
    background.asker = Some(Asker { program: exe.clone(), arguments: Vec::new(), window: WINDOW.to_string() });
    if let Some(pid) = refused {
        background.leave(pid);
    }
    let icon = Icon { background, claim, exe, places, updates, tip: String::new(), told_update: false };
    sys::tray::run(Box::new(icon), INTERVAL_MS);
}

impl Owner for Icon {
    fn tick(&mut self, icon: &TrayIcon) {
        if self.claim.is_over() {
            icon.close();
            return;
        }
        if let Some(note) = self.background.tick() {
            icon.notify(&note.title, &note.text);
            self.told_update = note.update;
        }
        let tip = format!("Vigil\n{}", self.background.status());
        if tip != self.tip {
            icon.set_tip(&tip);
            self.tip = tip;
        }
    }

    fn menu(&mut self) -> Vec<Item> {
        let item = |id, text: &str| Item { id, text: text.to_string(), switch: None };
        let mut all = vec![item(0, &self.background.status()), Item::default(), item(OPEN, "Open Vigil")];
        all.push(Item { switch: Some(!self.background.paused), ..item(CONNECT, "Connect by itself") });
        let on = Memory::read(&self.background.env.data_dir).asks;
        all.push(Item { switch: Some(on), ..item(ASK_FIRST, "Ask before connecting") });
        if let Some(places) = &self.places {
            let on = install::starts_itself(places);
            all.push(Item { switch: Some(on), ..item(BY_ITSELF, words::STARTS_ITSELF) });
            if self.updates {
                let on = Memory::read(&places.data).looks;
                all.push(Item { switch: Some(on), ..item(LOOK_REGULARLY, "Look for a new version every few hours") });
                all.push(item(LOOK_NOW, "Look for a new version now"));
            }
            all.push(item(REMOVE, "Remove Vigil\u{2026}"));
        }
        all.extend([Item::default(), item(QUIT, "Quit")]);
        all
    }

    fn chosen(&mut self, id: u32, icon: &TrayIcon) {
        match id {
            OPEN if self.background.show_question() => {}
            OPEN => start(&self.exe, &[]),
            CONNECT => self.background.paused = !self.background.paused,
            LOOK_NOW => start(&self.exe, &["--update"]),
            ASK_FIRST => {
                let data = &self.background.env.data_dir;
                let memory = Memory::read(data);
                if (Memory { asks: !memory.asks, ..memory }).write(data).is_err() {
                    icon.notify("Not changed", "Vigil could not write launcher.json.");
                }
            }
            LOOK_REGULARLY => {
                let Some(places) = &self.places else { return };
                let memory = Memory::read(&places.data);
                if (Memory { looks: !memory.looks, ..memory }).write(&places.data).is_err() {
                    icon.notify("Not changed", "Vigil could not write launcher.json.");
                }
            }
            REMOVE => start(&self.exe, &["--uninstall"]),
            QUIT => icon.close(),
            BY_ITSELF => {
                let Some(places) = &self.places else { return };
                let on = !install::starts_itself(places);
                if let Err(e) = install::set_starts_itself(places, on) {
                    logfile::launcher(&e);
                    icon.notify("Not changed", &e);
                }
            }
            _ => {}
        }
    }

    /// The window shows the game, or tries again what a notification said had failed.
    fn clicked(&mut self, notification: bool) {
        if notification && self.told_update {
            start(&self.exe, &["--update"]);
        } else if !self.background.show_question() {
            start(&self.exe, &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_that_closes_was_connected_to_the_end() {
        assert!(!runs_now(false, None), "not connected");
        assert!(runs_now(false, Some(true)), "a window has connected");
        assert!(runs_now(true, None), "it is closing");
        assert!(!runs_now(true, Some(false)), "its Vigil has failed");
    }

    #[test]
    fn one_waits_and_can_be_ended() {
        let name = format!("Vigil-Background-test-{}", std::process::id());
        assert!(!is_waiting(&name));
        assert!(stop(&name), "nothing to end");
        let first = claim(&name).unwrap();
        assert!(is_waiting(&name));
        assert!(claim(&name).is_none());
        assert!(!first.is_over());
        let ends = std::thread::spawn(move || {
            while !first.is_over() {
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        assert!(stop(&name));
        ends.join().unwrap();
        assert!(claim(&name).is_some());
    }
}
