//! Vigil.exe (RUST_PLAN.md P8): the launcher's window and its flags. The work runs on a worker thread
//! (`flow::work`), the window draws its progress with `vigil-ui` until the runtime is online, then closes
//! by itself; on a failure it stays with "Open logs" and "Close". Drag anywhere, Escape closes.
//!
//!   Vigil.exe --self-check <report.json>
//!   Vigil.exe --version <out.txt>
#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use vigil_launcher::flow::{self, Env, Shared};
use vigil_launcher::view::{self, BUTTON_CLOSE, BUTTON_LOGS, ButtonHit};
use vigil_launcher::{res, selfcheck, sys};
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
            if wp == sys::VK_ESCAPE {
                sys::PostQuitMessage(0);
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
    // The window's panic boundary (P8_PLAN.md §3.5): a panic is logged and ends the process with exit
    // code 1 instead of unwinding out of main; the worker has its own (`flow::work_guarded`).
    let code = match std::panic::catch_unwind(run_window) {
        Ok(()) => 0,
        Err(e) => {
            let what = e
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| e.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown".to_string());
            vigil_launcher::logfile::launcher(&format!("internal error in the window: {what}"));
            1
        }
    };
    std::process::exit(code);
}

fn run_window() {
    sys::set_per_monitor_v2();
    flow::start_clock();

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

    let env = Env::product();
    let logs = env.data_dir.join("logs");
    let shared = Arc::new(Shared::default());
    let quit = Arc::new(AtomicBool::new(false));
    let worker = {
        let (shared, quit) = (Arc::clone(&shared), Arc::clone(&quit));
        std::thread::spawn(move || flow::work_guarded(&env, &shared, &quit))
    };
    sys::show(hwnd);
    sys::SetForegroundWindow(hwnd);

    let opened_at = flow::now_sec();
    loop {
        if !sys::pump_messages() {
            break;
        }
        let now = flow::now_sec();
        let snap = shared.snapshot();
        // Success closes on its own after a short moment.
        if snap.finished && snap.success && now - snap.finished_at > 3.2 {
            break;
        }

        renderer.begin(pw, ph, scale, true);
        fonts.set_scale(scale);
        let (mx, my) = INPUT.with_borrow(|i| (i.mx, i.my));
        let buttons =
            view::draw_frame(&mut renderer, &mut fonts, &snap, now, opened_at, mx, my, vigil_launcher::VERSION);
        renderer.end();
        sys::SwapBuffers(dc);

        let clicked = INPUT.with_borrow_mut(|i| {
            i.buttons = buttons;
            std::mem::take(&mut i.clicked).then(|| button_at(&i.buttons, i.mx, i.my)).flatten()
        });
        match clicked {
            Some(BUTTON_CLOSE) => break,
            Some(BUTTON_LOGS) => sys::shell_open(&logs),
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(if snap.finished { 16 } else { 12 }));
    }
    quit.store(true, Ordering::SeqCst);
    fonts.release_graphics();
    renderer.release_resources();
    sys::wglMakeCurrent(0, 0);
    sys::wglDeleteContext(rc);
    sys::ReleaseDC(hwnd, dc);
    sys::DestroyWindow(hwnd);
    if shared.lock().finished {
        let _ = worker.join();
        std::process::exit(0);
    }
    // Closed while the worker is still waiting on the game: nothing left to clean up in this process, so
    // leave without waiting for those (up to two-minute) waits.
    std::process::exit(0);
}
