//! Vigil.exe: the launcher's window and its flags. The work runs on a worker thread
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

use std::cell::RefCell;
use vigil_launcher::view::{self, ButtonHit};
use vigil_launcher::window::{self, Draw, Place, What, Window, button_at};
use vigil_launcher::{background, flow, res, selfcheck, sys};
use vigil_ui::font::Fonts;
use vigil_ui::gfx::Renderer;

/// What the window procedure reads and writes; UI thread only.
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

pub fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.len() >= 3 && args[1] == "--self-check" {
        std::process::exit(selfcheck::run(std::path::Path::new(&args[2])));
    }
    if args.len() >= 3 && args[1] == "--version" {
        std::process::exit(selfcheck::write_version(std::path::Path::new(&args[2])));
    }
    let is = |what: &str| args.get(1).is_some_and(|a| a == what);
    // The panic boundary: a panic is logged and ends the process with exit
    // code 1 instead of unwinding out of main; the worker has its own (`flow::work_guarded`).
    std::process::exit(flow::run_window_guarded(|| {
        sys::set_per_monitor_v2();
        let pid = |i: usize| args.get(i).and_then(|a| a.to_str()).and_then(|a| a.parse().ok()).filter(|&pid| pid != 0);
        if is("--background") {
            // The menu's fonts, from this executable's resources.
            vigil_ui::font::set_font_data(vigil_launcher::fonts_of(sys::exe_module()));
            background::run(pid(3));
        } else if is("--ask") {
            if let Some(pid) = pid(2) {
                window(What::Ask(pid));
            }
        } else if is("--uninstall") {
            window(What::Remove);
        } else {
            window(if is("--update") { What::Update } else { What::Connect });
        }
    }));
}

/// The window from its beginning to its end; the program ends with it.
fn window(what: What) {
    let _ = window::run(what, Own::open);
    std::process::exit(0);
}

/// The window on Windows, drawn with OpenGL.
struct Own {
    hwnd: sys::Handle,
    dc: sys::Handle,
    rc: sys::Handle,
    size: (i32, i32),
    scale: f32,
    renderer: Renderer,
    fonts: Fonts,
}

impl Own {
    fn open(place: Place) -> Result<Own, String> {
        let scale = sys::GetDpiForSystem() as f32 / 96.0;
        INPUT.with_borrow_mut(|i| i.scale = scale);
        let pw = (view::W as f32 * scale) as i32;
        let ph = (view::H as f32 * scale) as i32;
        let (left, top, right, bottom) = sys::work_area();
        let gap = (16.0 * scale) as i32;
        let (x, y) = match place {
            Place::Corner => (right - pw - gap, bottom - ph - gap),
            Place::Middle => (left + (right - left - pw) / 2, top + (bottom - top - ph) / 2),
        };
        let title = format!("Vigil {}", vigil_launcher::VERSION);
        let hwnd = sys::create_launcher_window(wnd_proc, res::APP_ICON, &title, x, y, pw, ph);
        sys::dwm_set_u32(hwnd, 33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND
        sys::dwm_set_u32(hwnd, 20, 1); // DWMWA_USE_IMMERSIVE_DARK_MODE

        let dc = sys::GetDC(hwnd);
        let rc = sys::gl_context(dc);
        vigil_ui::sys::ext_load();
        vigil_ui::theme::set_theme(0, 0, &vigil_ui::theme::CustomTheme::default(), false);
        // The four faces from this executable's resources (RCDATA 201–204), as Vigil.dll reads its own.
        vigil_ui::font::set_font_data(vigil_launcher::fonts_of(sys::exe_module()));
        Ok(Own { hwnd, dc, rc, size: (pw, ph), scale, renderer: Renderer::new(), fonts: Fonts::new() })
    }
}

impl Window for Own {
    fn pump(&mut self) -> bool {
        sys::pump_messages()
    }
    fn show(&mut self) {
        sys::show(self.hwnd);
        sys::SetForegroundWindow(self.hwnd);
    }
    fn show_quietly(&mut self) {
        sys::show_quietly(self.hwnd);
        sys::raise(self.hwnd, true);
    }
    fn to_front(&mut self) {
        sys::SetForegroundWindow(self.hwnd);
    }
    fn raise(&mut self, stays: bool) {
        sys::raise(self.hwnd, stays);
    }
    fn draw(&mut self, frame: Draw<'_>) {
        self.renderer.begin(self.size.0, self.size.1, self.scale, true);
        self.fonts.set_scale(self.scale);
        let mouse = INPUT.with_borrow(|i| (i.mx, i.my));
        let buttons = frame(&mut self.renderer, &mut self.fonts, mouse);
        self.renderer.end();
        sys::SwapBuffers(self.dc);
        INPUT.with_borrow_mut(|i| i.buttons = buttons);
    }
    fn taken(&mut self) -> (Option<i32>, bool) {
        INPUT.with_borrow_mut(|i| {
            let clicked = std::mem::take(&mut i.clicked).then(|| button_at(&i.buttons, i.mx, i.my)).flatten();
            (clicked, std::mem::take(&mut i.enter))
        })
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        self.fonts.release_graphics(&mut self.renderer);
        self.renderer.release_resources();
        sys::wglMakeCurrent(0, 0);
        sys::wglDeleteContext(self.rc);
        sys::ReleaseDC(self.hwnd, self.dc);
        sys::DestroyWindow(self.hwnd);
    }
}
