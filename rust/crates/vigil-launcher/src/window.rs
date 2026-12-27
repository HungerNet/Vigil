//! What the window is for and what happens in it, on every system: the worker's progress, or a question. The system's own window ([`Window`])
//! shows the frames and says what was clicked.

use crate::ask::{Ask, BUTTON_DO, Next, Setting};
use crate::flow::{self, Asks, Env, Shared};
use crate::install::{self, Installed, Places};
use crate::signals::{self, Signal};
use crate::view::{self, BUTTON_CLOSE, BUTTON_LOGS, ButtonHit};
use crate::watch::Process;
use crate::{background, games, sys, update};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use vigil_ui::font::Fonts;
use vigil_ui::gfx::Renderer;

/// What the window is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Connect,
    /// The same, but it asks first, and only about the game of this process.
    Ask(u32),
    Remove,
    Update,
}

/// Where it appears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Middle,
    /// Above the clock, out of the game's way.
    Corner,
}

/// Draws one frame for a mouse at this place, and says where it can be clicked.
pub type Draw<'a> = &'a mut dyn FnMut(&mut Renderer, &mut Fonts, (f32, f32)) -> Vec<ButtonHit>;

/// The system's window. It is not shown until it is told to.
pub trait Window {
    /// Takes in what happened to it. False: it was closed.
    fn pump(&mut self) -> bool;
    /// Shows it, with the keyboard.
    fn show(&mut self);
    /// Shows it above the others and leaves the keyboard to the game.
    fn show_quietly(&mut self);
    /// Brings it to the front, with the keyboard.
    fn to_front(&mut self);
    /// Puts it above the others; `stays`: also when another one is clicked.
    fn raise(&mut self, stays: bool);
    fn draw(&mut self, frame: Draw<'_>);
    /// What was clicked since the last time, and whether Enter was pressed.
    fn taken(&mut self) -> (Option<i32>, bool);
}

/// The worker that connects to the game.
struct Work {
    shared: Arc<Shared>,
    quit: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

impl Work {
    fn start(env: &Env, waits: bool) -> Work {
        let (env, shared, quit) = (env.clone(), Arc::new(Shared::default()), Arc::new(AtomicBool::new(false)));
        shared.lock().waits = waits;
        let thread = {
            let (shared, quit) = (Arc::clone(&shared), Arc::clone(&quit));
            std::thread::spawn(move || flow::work_guarded(&env, &shared, &quit))
        };
        Work { shared, quit, thread }
    }
}

/// The button at this place.
pub fn button_at(buttons: &[ButtonHit], x: f32, y: f32) -> Option<i32> {
    buttons.iter().find(|b| b.rc.contains(x, y)).map(|b| b.id)
}

/// Runs the window from its beginning to its end; the program ends after it. `open` makes the system's window; when it cannot, its reason comes
/// back, and nothing has happened.
pub fn run<W: Window>(what: What, open: impl FnOnce(Place) -> Result<W, String>) -> Result<(), String> {
    flow::start_clock();
    let mut env = Env::product();
    let exe = sys::own_program();
    let places = Places::product();
    let installed = places.as_ref().map_or(Installed::Same, |p| install::installed(p, &exe, &env.version, &env.build));
    // Without this window the waiting Vigil goes on.
    let waits = installed == Installed::This && places.as_ref().is_some_and(install::starts_itself);
    let setting = places.map(|places| {
        let waiting = background::NAME.to_string();
        let source = Some(update::Source::product());
        Setting { places, exe: exe.clone(), version: env.version.clone(), waiting, source }
    });
    let mut ask = setting.as_ref().and_then(|setting| match what {
        What::Remove => Some(Ask::removing(setting)),
        What::Update => Ask::updating(setting),
        What::Connect => Ask::at_start(setting, &installed),
        What::Ask(_) => None,
    });
    // Only one question about a game. The waiting Vigil brings it to the front with this signal.
    let (mut front, mut game) = (None, None);
    let mut asking_window = None;
    if let What::Ask(pid) = what {
        let name = background::question_name(pid);
        if setting.is_none() || signals::exists(&name) {
            return Ok(());
        }
        front = Some(Signal::create(&name));
        game = games::hold(pid);
        (env.only_pid, env.asks, env.waits) = (pid, Asks::Always, true);
    } else if setting.is_some() && update::Memory::read(&env.data_dir).asks {
        // Who opens Vigil wants it in the game that is open. An update opens it too, and there the player was not asked (issue 9).
        let by_itself = installed == Installed::This && update::Memory::is_first_window_of(&env.data_dir, &env.version);
        env.asks = if by_itself { Asks::Always } else { Asks::IfItOpensLater };
        asking_window = Some(Signal::create(background::WINDOW));
    }

    let mut window = open(if front.is_some() { Place::Corner } else { Place::Middle })?;
    let logs = env.data_dir.join("logs");
    let mut work = ask.is_none().then(|| Work::start(&env, waits));
    let mut then = None;
    // A question comes by itself: it leaves the keyboard to the game, and is shown when there is something to ask.
    let mut shown = front.is_none();
    if shown {
        window.show();
    }

    let mut opened_at = flow::now_sec();
    let mut raised = false;
    let mut clicked_for = false;
    while window.pump() {
        let now = flow::now_sec();
        let snap = work.as_ref().map(|w| w.shared.snapshot()).unwrap_or_default();
        if snap.asks.is_some() && ask.is_none() && !snap.yes {
            ask = setting.as_ref().zip(snap.asks.as_ref()).map(|(s, game)| Ask::about(s, game));
            opened_at = if shown { opened_at } else { now };
        }
        if let Some(signal) = &front {
            // The game was closed: nothing to ask. Without its process, its window says so.
            let ended = match &game {
                Some(g) => g.ended(),
                None => shown && snap.asks.is_none(),
            };
            if ended && !snap.yes {
                break;
            }
            if !shown && (ask.is_some() || snap.finished) {
                shown = true;
                window.show_quietly();
            }
            if !clicked_for && signal.is_set() {
                clicked_for = true;
                window.to_front();
            }
        } else if snap.asks.is_none() && ask.as_ref().is_some_and(Ask::is_about_a_game) {
            ask = None; // That game was closed: it waits for the next.
        }
        // Success closes on its own after a short moment.
        if snap.finished && snap.success && now - snap.finished_at > 3.2 {
            break;
        }
        // The game may be in front by now, and nothing in it says these two things. "Vigil is active" it says itself.
        if snap.finished && !raised && (snap.already_running || !snap.success) {
            raised = true;
            window.raise(snap.success);
        }

        window.draw(&mut |renderer, fonts, mouse| match &ask {
            Some(a) => view::draw_page(renderer, fonts, &a.page, now, opened_at, mouse, &env.version),
            None => view::draw_frame(renderer, fonts, &snap, now, opened_at, mouse.0, mouse.1, &env.version),
        });

        let (clicked, enter) = window.taken();
        if let Some(a) = &mut ask {
            // Enter does what the page suggests, but never removes anything.
            let id = clicked.or((enter && !a.page.removes).then_some(BUTTON_DO));
            let next = match id {
                Some(id) => a.clicked(id),
                None => a.poll(),
            };
            match next {
                Next::Stay => {}
                Next::Close => break,
                Next::Open(address) => {
                    sys::shell_open(Path::new(&address));
                    break;
                }
                Next::Start(program) => {
                    then = Some((program, Vec::new()));
                    break;
                }
                Next::Connect => {
                    ask = None;
                    match &work {
                        Some(w) => w.shared.lock().yes = true,
                        None => work = Some(Work::start(&env, waits)),
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(12));
            continue;
        }
        match clicked {
            Some(BUTTON_CLOSE) => break,
            Some(BUTTON_LOGS) => sys::shell_open(&logs),
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(if snap.finished { 16 } else { 12 }));
    }
    if let Some(w) = &work {
        w.quit.store(true, Ordering::SeqCst);
        if waits && !background::is_waiting(background::NAME) {
            // Closed with the question open: the waiting Vigil does not ask the same again.
            let refused = w.shared.snapshot().asks.map(|game| ["--refused".to_string(), game.pid.to_string()]);
            then = Some((exe, [vec!["--background".to_string()], refused.map(Vec::from).unwrap_or_default()].concat()));
        }
    }
    drop(window);
    drop(asking_window);
    if let Some((program, arguments)) = then {
        background::start(&program, &arguments.iter().map(String::as_str).collect::<Vec<_>>());
    }
    if let Some(w) = work
        && w.shared.lock().finished
    {
        let _ = w.thread.join();
    }
    // Closed while the worker is still waiting on the game: nothing left to clean up in this process, so
    // the program ends without waiting for those (up to two-minute) waits.
    Ok(())
}
