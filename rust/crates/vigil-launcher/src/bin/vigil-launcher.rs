//! Vigil.exe (RUST_PLAN.md P8): the launcher's window and its flags. The work runs on a worker thread
//! (`flow::work`), the window draws its progress with `vigil-ui` until the runtime is online, then closes
//! by itself; on a failure it stays with "Open logs" and "Close". Drag anywhere, Escape closes.
//!
//! A Vigil.exe that is not installed asks first whether it should be (`ask`).
//!
//!   Vigil.exe --background                  waits beside the clock and connects by itself (`background`)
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
use vigil_launcher::flow::{self, Env, Shared};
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
        if is("--background") { background::run() } else { run_window(is("--uninstall"), is("--update")) }
    }));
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

fn run_window(removes: bool, updates: bool) {
    flow::start_clock();
    let env = Env::product();
    let exe = sys::exe_path().1;
    let places = Places::product();
    let installed = places.as_ref().map_or(Installed::Same, |p| install::installed(p, &exe, &env.version, &env.build));
    // Without this window the Vigil beside the clock goes on.
    let waits = installed == Installed::This && places.as_ref().is_some_and(install::starts_with_windows);
    let mut ask = places.and_then(|places| {
        let waiting = background::NAME.to_string();
        let source = Some(update::Source::product());
        let setting = Setting { places, exe: exe.clone(), version: env.version.clone(), waiting, source };
        match (removes, updates) {
            (true, _) => Some(Ask::removing(&setting)),
            (_, true) => Ask::updating(&setting),
            _ => Ask::at_start(&setting, &installed),
        }
    });

    let scale = sys::GetDpiForSystem() as f32 / 96.0;
    INPUT.with_borrow_mut(|i| i.scale = scale);
    let pw = (view::W as f32 * scale) as i32;
    let ph = (view::H as f32 * scale) as i32;
    let (left, top, right, bottom) = sys::work_area();
    let hwnd = sys::create_launcher_window(
        wnd_proc,
        res::APP_ICON,
        &format!("Vigil {}", vigil_launcher::VERSION),
        left + (right - left - pw) / 2,
        top + (bottom - top - ph) / 2,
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
    sys::show(hwnd);
    sys::SetForegroundWindow(hwnd);

    let opened_at = flow::now_sec();
    let mut raised = false;
    loop {
        if !sys::pump_messages() {
            break;
        }
        let now = flow::now_sec();
        let snap = work.as_ref().map(|w| w.shared.snapshot()).unwrap_or_default();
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
                    then = Some((program, None));
                    break;
                }
                Next::Connect => {
                    ask = None;
                    work = Some(Work::start(&env, waits));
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
            then = Some((exe, Some("--background")));
        }
    }
    fonts.release_graphics(&mut renderer);
    renderer.release_resources();
    sys::wglMakeCurrent(0, 0);
    sys::wglDeleteContext(rc);
    sys::ReleaseDC(hwnd, dc);
    sys::DestroyWindow(hwnd);
    if let Some((program, argument)) = then {
        background::start(&program, argument);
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
