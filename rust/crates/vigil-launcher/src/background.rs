//! The Vigil that waits beside the clock and connects by itself (docs/plans/INSTALLING.md, I2–I4). `Background` is the logic, asked every two
//! seconds; `Icon` shows it.

use crate::flow::{self, Env, Shared};
use crate::install::{self, Installed, Places};
use crate::sys::tray::{Item, Owner, TrayIcon};
use crate::update::{Memory, Regular, Source};
use crate::watch::{self, Process, Watch, Window};
use crate::{guard, logfile, sys};
use std::path::PathBuf;
use std::process::Child;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use vigil_handshake::score;
use vigil_handshake::sys::{create_event, create_mutex, open_event};

/// The product's name for `claim`, `is_waiting` and `stop`; a test takes another one.
pub const NAME: &str = "Vigil-Background";
const INTERVAL_MS: u32 = 2000;

/// The one waiting Vigil of this user's session.
#[derive(Debug)]
pub struct Claim {
    _mutex: sys::OwnedHandle,
    stop: sys::OwnedHandle,
}

impl Claim {
    /// Whether it is to end: `stop` was called.
    pub fn is_over(&self) -> bool {
        vigil_handshake::sys::is_set(&self.stop)
    }
}

fn stop_name(name: &str) -> String {
    format!(r"Local\{name}-Stop")
}

/// None: another one waits already.
pub fn claim(name: &str) -> Option<Claim> {
    let (mutex, existed) = create_mutex(&format!(r"Local\{name}"));
    (!existed).then(|| Claim { _mutex: mutex, stop: create_event(&stop_name(name)) })
}

pub fn is_waiting(name: &str) -> bool {
    open_event(&stop_name(name)).is_valid()
}

/// Ends the waiting Vigil, so that its file can be replaced or removed. False: it still runs.
pub fn stop(name: &str) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        let event = open_event(&stop_name(name));
        if !event.is_valid() {
            return true;
        }
        vigil_handshake::sys::SetEvent(event.get());
        drop(event);
        std::thread::sleep(Duration::from_millis(50));
    }
    !is_waiting(name)
}

impl Process for sys::OwnedHandle {
    fn ended(&self) -> bool {
        sys::WaitForSingleObject(self.get(), 0) == sys::WAIT_OBJECT_0
    }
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

/// A text for Windows' notifications.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub title: String,
    pub text: String,
    /// It tells of a new version, not of a game.
    pub update: bool,
}

/// How the question whether to connect is put: a program of its own (docs/plans/ASK_FIRST.md, Q3).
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

#[derive(Debug)]
pub struct Background {
    env: Env,
    /// Only these processes are looked at: a test's, never the player's game.
    only: Option<Vec<u32>>,
    watch: Watch<sys::OwnedHandle>,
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
        logfile::launcher(&format!("Vigil.exe {} (build {}) waits for the game", env.version, env.build));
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

    fn windows(&self) -> Vec<Window> {
        let mut all = Vec::new();
        sys::enum_windows(|hwnd| {
            if sys::IsWindowVisible(hwnd) == 0 {
                return;
            }
            let class = sys::class_name_a(hwnd);
            if !score::is_game_class(&class) {
                return;
            }
            let pid = sys::window_pid(hwnd);
            if self.only.as_ref().is_none_or(|only| only.contains(&pid)) {
                let title = watch::title_of(hwnd, &class);
                all.push(Window { pid, class, title });
            }
        });
        all
    }

    /// This game was refused already, in a window.
    pub fn leave(&mut self, pid: u32) {
        self.watch.leave(pid, hold(pid));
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
        if open_event(&asker.window).is_valid() {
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
        sys::AllowSetForegroundWindow(child.id());
        let event = open_event(&question_name(*pid));
        event.is_valid() && vigil_handshake::sys::SetEvent(event.get()) != 0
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
            let windows = if self.paused { Vec::new() } else { self.windows() };
            self.watch.next(&windows, hold).map(|pid| (pid, self.ask(pid, &windows)))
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
    pub fn status(&self) -> String {
        match (&self.busy, &self.last, &self.watch.other) {
            (Some(_), _, _) => "Connecting to the game".to_string(),
            _ if self.asking.is_some() => "Asks whether to connect".to_string(),
            _ if self.paused => "Paused".to_string(),
            (_, Some((pid, true, _)), _) if self.watch.has(*pid) => "Running in the game".to_string(),
            (_, Some((pid, false, headline)), _) if self.watch.has(*pid) => {
                // The window that asked, or one that the player opened later, may have connected.
                let runs = headline == NOT_CONNECTED && guard::find_running_runtime(*pid).is_some_and(|r| !r.failed);
                if runs { "Running in the game".to_string() } else { headline.clone() }
            }
            (_, _, Some(v)) => format!("Minecraft {v} is open. Vigil is for {}", score::SUPPORTED_WORDS),
            _ => format!("Waiting for Minecraft {}", score::SUPPORTED_WORDS),
        }
    }
}

fn hold(pid: u32) -> Option<sys::OwnedHandle> {
    let process = sys::OwnedHandle(sys::OpenProcess(sys::SYNCHRONIZE, 0, pid));
    process.is_valid().then_some(process)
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
const WITH_WINDOWS: u32 = 2;
const REMOVE: u32 = 3;
const QUIT: u32 = 4;
const LOOK_NOW: u32 = 5;
const LOOK_REGULARLY: u32 = 6;
const CONNECT: u32 = 7;
const ASK_FIRST: u32 = 8;

/// Starts Vigil.exe again, with other work.
pub fn start(exe: &std::path::Path, arguments: &[&str]) {
    if let Err(e) = std::process::Command::new(exe).args(arguments).spawn() {
        logfile::launcher(&format!("could not start {}: {e}", exe.display()));
    }
}

/// `Vigil.exe --background`: until someone ends it, or at once if one waits already. `refused`: a game that is not to be connected to.
pub fn run(refused: Option<u32>) {
    let Some(claim) = claim(NAME) else { return };
    let env = Env::product();
    let exe = sys::exe_path().1;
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
    sys::tray::run(Box::new(icon), crate::res::APP_ICON, INTERVAL_MS);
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
        let item = |id, text: &str| Item { id, text: text.to_string(), checked: false };
        let mut all = vec![item(0, &self.background.status()), Item::default(), item(OPEN, "Open Vigil")];
        all.push(Item { checked: !self.background.paused, ..item(CONNECT, "Connect by itself") });
        let checked = Memory::read(&self.background.env.data_dir).asks;
        all.push(Item { checked, ..item(ASK_FIRST, "Ask before connecting") });
        if let Some(places) = &self.places {
            let checked = install::starts_with_windows(places);
            all.push(Item { checked, ..item(WITH_WINDOWS, "Start with Windows") });
            if self.updates {
                let checked = Memory::read(&places.data).looks;
                all.push(Item { checked, ..item(LOOK_REGULARLY, "Look for a new version every few hours") });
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
            WITH_WINDOWS => {
                let Some(places) = &self.places else { return };
                let on = !install::starts_with_windows(places);
                if let Err(e) = install::set_start_with_windows(places, on) {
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
