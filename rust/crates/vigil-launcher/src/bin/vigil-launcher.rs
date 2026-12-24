//! Vigil.exe (RUST_PLAN.md P8): the launcher's window and its flags. The work runs on a worker thread
//! (`flow::work`), the window draws its progress with `vigil-ui` until the runtime is online, then closes
//! by itself; on a failure it stays with "Open logs" and "Close". Drag anywhere, Escape closes.
//!
//! A Vigil.exe that is not installed asks first whether it should be (`ask`).
//!
//!   Vigil.exe --background [--refused PID]  waits beside the clock and connects by itself (`background`), but not to this game
//!   Vigil.exe --ask <PID>                   asks whether to connect to this game (docs/plans/ASK_FIRST.md)
//!   Vigil.exe --uninstall                   asks whether to remove Vigil
//!   Vigil.exe --update                      looks for a new version, and asks whether to take it
//!   Vigil.exe --self-check <report.json>
//!   Vigil.exe --version <out.txt>
#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use vigil_launcher::ask::{Ask, BUTTON_DO, Next, Setting};
use vigil_launcher::flow::{self, Asks, Env, Shared};
use vigil_launcher::install::{self, Installed, Places};
use vigil_launcher::view::{self, BUTTON_CLOSE, BUTTON_LOGS, ButtonHit};
use vigil_launcher::{background, res, selfcheck, sys, update};
use vigil_ui::font::Fonts;
use vigil_ui::gfx::Renderer;

/// What the window procedure reads and writes (the C++ launcher's globals); UI thread only.
#[derive(Default)]
struct Input {
    scale: f32,
    mx: f32,
    my: f32,
    down: bool,
    clicked: bool,
    buttons: Vec<ButtonHit>,
    enter: bool,
}

thread_local! {
    static INPUT: RefCell<Input> = RefCell::new(Input { scale: 1.0, mx: -1.0, my: -1.0, ..Input::default() });
}

fn button_at(buttons: &[ButtonHit], x: f32, y: f32) -> Option<i32> {
    buttons.iter().find(|b| b.rc.contains(x, y)).map(|b| b.id)
}

fn lo(lp: isize) -> f32 {
    f32::from((lp & 0xFFFF) as u16 as i16)
}

fn hi(lp: isize) -> f32 {
    f32::from(((lp >> 16) & 0xFFFF) as u16 as i16)
}

extern "system" fn wnd_proc(hwnd: sys::Handle, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        sys::WM_NCHITTEST => {
            let (x, y) = sys::screen_to_client(hwnd, lo(lp) as i32, hi(lp) as i32);
            let over = INPUT.with_borrow(|i| button_at(&i.buttons, x as f32 / i.scale, y as f32 / i.scale).is_some());
            // Drag anywhere else.
            return if over { sys::HTCLIENT } else { sys::HTCAPTION };
        }
        sys::WM_MOUSEMOVE => {
            INPUT.with_borrow_mut(|i| {
                i.mx = lo(lp) / i.scale;
                i.my = hi(lp) / i.scale;
            });
            return 0;
        }
        sys::WM_LBUTTONDOWN => {
            INPUT.with_borrow_mut(|i| i.down = true);
            return 0;
        }
        sys::WM_LBUTTONUP => {
            INPUT.with_borrow_mut(|i| {
                if i.down {
                    i.clicked = true;
                }
                i.down = false;
            });
            return 0;
        }
        sys::WM_SETCURSOR => {
            let over = INPUT.with_borrow(|i| button_at(&i.buttons, i.mx, i.my).is_some());
            sys::SetCursor(sys::system_cursor(if over { sys::IDC_HAND } else { sys::IDC_ARROW }));
            return 1;
        }
        sys::WM_KEYDOWN => {
            match wp {
                sys::VK_ESCAPE => sys::PostQuitMessage(0),
                sys::VK_RETURN => INPUT.with_borrow_mut(|i| i.enter = true),
                _ => {}
            }
            return 0;
        }
        sys::WM_CLOSE => {
            sys::PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    sys::DefWindowProcW(hwnd, msg, wp, lp)
}

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.len() >= 3 && args[1] == "--self-check" {
        std::process::exit(selfcheck::run(std::path::Path::new(&args[2])));
    }
    if args.len() >= 3 && args[1] == "--version" {
        std::process::exit(selfcheck::write_version(std::path::Path::new(&args[2])));
    }
    let is = |what: &str| args.get(1).is_some_and(|a| a == what);
    // The panic boundary (P8_PLAN.md §3.5): a panic is logged and ends the process with exit
    // code 1 instead of unwinding out of main; the worker has its own (`flow::work_guarded`).
    std::process::exit(flow::run_window_guarded(|| {
        sys::set_per_monitor_v2();
        let pid = |i: usize| args.get(i).and_then(|a| a.to_str()).and_then(|a| a.parse().ok()).filter(|&pid| pid != 0);
        if is("--background") {
            background::run(pid(3));
        } else if is("--ask") {
            if let Some(pid) = pid(2) {
                run_window(What::Ask(pid));
            }
        } else if is("--uninstall") {
            run_window(What::Remove);
        } else {
            run_window(if is("--update") { What::Update } else { What::Connect });
        }
    }));
}

/// What the window is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Connect,
    /// The same, but it asks first, and only about the game of this process.
    Ask(u32),
    Remove,
    Update,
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

fn run_window(what: What) {
    flow::start_clock();
    let mut env = Env::product();
    let exe = sys::exe_path().1;
    let places = Places::product();
    let installed = places.as_ref().map_or(Installed::Same, |p| install::installed(p, &exe, &env.version, &env.build));
    // Without this window the Vigil beside the clock goes on.
    let waits = installed == Installed::This && places.as_ref().is_some_and(install::starts_with_windows);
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
    // Only one question about a game. The Vigil beside the clock brings it to the front with this event.
    let (mut front, mut game) = (None, None);
    let mut asking_window = None;
    if let What::Ask(pid) = what {
        let name = background::question_name(pid);
        if setting.is_none() || vigil_handshake::sys::open_event(&name).is_valid() {
            return;
        }
        front = Some(vigil_handshake::sys::create_event(&name));
        game = Some(sys::OwnedHandle(sys::OpenProcess(sys::SYNCHRONIZE, 0, pid)));
        (env.only_pid, env.asks, env.waits) = (pid, Asks::Always, true);
    } else if setting.is_some() && update::Memory::read(&env.data_dir).asks {
        env.asks = Asks::IfItOpensLater;
        asking_window = Some(vigil_handshake::sys::create_event(background::WINDOW));
    }

    let scale = sys::GetDpiForSystem() as f32 / 96.0;
    INPUT.with_borrow_mut(|i| i.scale = scale);
    let pw = (view::W as f32 * scale) as i32;
    let ph = (view::H as f32 * scale) as i32;
    let (left, top, right, bottom) = sys::work_area();
    let gap = (16.0 * scale) as i32;
    let hwnd = sys::create_launcher_window(
        wnd_proc,
        res::APP_ICON,
        &format!("Vigil {}", vigil_launcher::VERSION),
        if front.is_some() { right - pw - gap } else { left + (right - left - pw) / 2 },
        if front.is_some() { bottom - ph - gap } else { top + (bottom - top - ph) / 2 },
        pw,
        ph,
    );
    sys::dwm_set_u32(hwnd, 33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND
    sys::dwm_set_u32(hwnd, 20, 1); // DWMWA_USE_IMMERSIVE_DARK_MODE

    let dc = sys::GetDC(hwnd);
    let rc = sys::gl_context(dc);
    vigil_ui::sys::ext_load();
    vigil_ui::theme::set_theme(0, 0, &vigil_ui::theme::CustomTheme::default(), false);
    // The four faces from this executable's resources (RCDATA 201–204), as Vigil.dll reads its own.
    vigil_ui::font::set_font_data(vigil_launcher::fonts_of(sys::exe_module()));
    let mut renderer = Renderer::new();
    let mut fonts = Fonts::new();

    let logs = env.data_dir.join("logs");
    let mut work = ask.is_none().then(|| Work::start(&env, waits));
    let mut then = None;
    // A question comes by itself: it leaves the keyboard to the game, and is shown when there is something to ask.
    let mut shown = front.is_none();
    if shown {
        sys::show(hwnd);
        sys::SetForegroundWindow(hwnd);
    }

    let mut opened_at = flow::now_sec();
    let mut raised = false;
    let mut clicked_for = false;
    loop {
        if !sys::pump_messages() {
            break;
        }
        let now = flow::now_sec();
        let snap = work.as_ref().map(|w| w.shared.snapshot()).unwrap_or_default();
        if snap.asks.is_some() && ask.is_none() && !snap.yes {
            ask = setting.as_ref().zip(snap.asks.as_ref()).map(|(s, game)| Ask::about(s, game));
            opened_at = if shown { opened_at } else { now };
        }
        if let Some(event) = &front {
            // The game was closed: nothing to ask. Without its process, its window says so.
            let ended = match game.as_ref().filter(|g| g.is_valid()) {
                Some(g) => sys::WaitForSingleObject(g.get(), 0) == sys::WAIT_OBJECT_0,
                None => shown && snap.asks.is_none(),
            };
            if ended && !snap.yes {
                break;
            }
            if !shown && (ask.is_some() || snap.finished) {
                shown = true;
                sys::show_quietly(hwnd);
                sys::raise(hwnd, true);
            }
            if !clicked_for && vigil_handshake::sys::is_set(event) {
                clicked_for = true;
                sys::SetForegroundWindow(hwnd);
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
            sys::raise(hwnd, snap.success);
        }

        renderer.begin(pw, ph, scale, true);
        fonts.set_scale(scale);
        let (mx, my) = INPUT.with_borrow(|i| (i.mx, i.my));
        let buttons = match &ask {
            Some(a) => view::draw_page(&mut renderer, &mut fonts, &a.page, now, opened_at, (mx, my), &env.version),
            None => view::draw_frame(&mut renderer, &mut fonts, &snap, now, opened_at, mx, my, &env.version),
        };
        renderer.end();
        sys::SwapBuffers(dc);

        let (clicked, enter) = INPUT.with_borrow_mut(|i| {
            i.buttons = buttons;
            let clicked = std::mem::take(&mut i.clicked).then(|| button_at(&i.buttons, i.mx, i.my)).flatten();
            (clicked, std::mem::take(&mut i.enter))
        });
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
    fonts.release_graphics(&mut renderer);
    renderer.release_resources();
    sys::wglMakeCurrent(0, 0);
    sys::wglDeleteContext(rc);
    sys::ReleaseDC(hwnd, dc);
    sys::DestroyWindow(hwnd);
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
    // leave without waiting for those (up to two-minute) waits.
    std::process::exit(0);
}
