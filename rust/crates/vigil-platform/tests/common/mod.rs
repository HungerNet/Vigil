//! Real windows for the hook scenarios: a thread that owns them, as the game's does, and another tool that hooks
//! them. Test code; its Win32 calls are here.
#![allow(unsafe_code)]
#![allow(non_snake_case)]

use std::collections::VecDeque;
use std::ptr::null;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::Duration;
use vigil_platform::sys::Hwnd;

type Procedure = extern "system" fn(Hwnd, u32, usize, isize) -> isize;
type Job = Box<dyn FnOnce() + Send>;

const GWLP_WNDPROC: i32 = -4;
const WM_CHAR: u32 = 0x0102;
const WM_APP: u32 = 0x8000;
/// The first message of `RegisterWindowMessage`.
const REGISTERED: u32 = 0xC000;
const WS_EX_TOOLWINDOW_NOACTIVATE: u32 = 0x0800_0080;
const WS_POPUP: u32 = 0x8000_0000;
const HWND_MESSAGE: Hwnd = -3;
const PM_NOREMOVE_SENT: u32 = 0x0040 << 16;

/// The message the scenarios count.
pub const MESSAGE: u32 = WM_APP + 7;

#[repr(C)]
struct WndClassW {
    style: u32,
    procedure: Procedure,
    extra: [i32; 2],
    instance: isize,
    icon: isize,
    cursor: isize,
    background: isize,
    menu: *const u16,
    name: *const u16,
}

// SAFETY: the documented user32.dll and kernel32.dll exports with their C signatures. `Msg` is a buffer larger than MSG.
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: isize,
        instance: isize,
        param: *const u8,
    ) -> Hwnd;
    safe fn ShowWindow(w: Hwnd, how: i32) -> i32;
    safe fn DestroyWindow(w: Hwnd) -> i32;
    safe fn IsWindowUnicode(w: Hwnd) -> i32;
    fn SendMessageW(w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn PostMessageW(w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn GetMessageW(m: *mut Msg, w: Hwnd, from: u32, to: u32) -> i32;
    fn PeekMessageW(m: *mut Msg, w: Hwnd, from: u32, to: u32, how: u32) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
    fn DefWindowProcW(w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn CallWindowProcW(p: isize, w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    safe fn GetWindowLongPtrW(w: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(w: Hwnd, index: i32, value: isize) -> isize;
}
// SAFETY: as above.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

type Msg = [u64; 8];

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

// ── The game ─────────────────────────────────────────────────────────────────────────────────

/// What the game's own procedure saw of `MESSAGE`, and the last character.
pub static GAME_SAW: AtomicU32 = AtomicU32::new(0);
pub static GAME_CHARACTER: AtomicU32 = AtomicU32::new(0);

static CONTROL: AtomicIsize = AtomicIsize::new(0);
static SENT: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
static POSTED: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
static ENDED: AtomicBool = AtomicBool::new(false);

extern "system" fn game_procedure(w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        MESSAGE => {
            GAME_SAW.fetch_add(1, Ordering::SeqCst);
            0
        }
        WM_CHAR => {
            GAME_CHARACTER.store(wparam as u32, Ordering::SeqCst);
            0
        }
        // SAFETY: the message Windows gave, unchanged.
        _ => unsafe { DefWindowProcW(w, msg, wparam, lparam) },
    }
}

extern "system" fn control_procedure(w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    let queue = match msg {
        WM_APP => &SENT,
        m if m == WM_APP + 1 => &POSTED,
        // SAFETY: the message Windows gave, unchanged.
        _ => return unsafe { DefWindowProcW(w, msg, wparam, lparam) },
    };
    let job = queue.lock().unwrap().pop_front();
    job.expect("one job per message")();
    0
}

/// The thread that owns the windows. One per process.
#[derive(Debug)]
pub struct Game(Option<std::thread::JoinHandle<()>>);

impl Game {
    pub fn start() -> Game {
        let thread = std::thread::spawn(|| {
            // SAFETY: classes and a window of this thread, from strings that live long enough; the messages go to
            // the two procedures above.
            unsafe {
                let instance = GetModuleHandleW(null());
                let (game, control) = (wide("LWJGL"), wide("VigilTestControl"));
                for (name, procedure) in [(&game, game_procedure as Procedure), (&control, control_procedure)] {
                    let class = WndClassW {
                        style: 0,
                        procedure,
                        extra: [0; 2],
                        instance,
                        icon: 0,
                        cursor: 0,
                        background: 0,
                        menu: null(),
                        name: name.as_ptr(),
                    };
                    assert_ne!(RegisterClassW(&class), 0);
                }
                let w = CreateWindowExW(0, control.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, 0, instance, null());
                CONTROL.store(w, Ordering::SeqCst);
                let mut m: Msg = [0; 8];
                while !ENDED.load(Ordering::SeqCst) && GetMessageW(&mut m, 0, 0, 0) > 0 {
                    DispatchMessageW(&m);
                }
            }
        });
        while CONTROL.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        Game(Some(thread))
    }

    /// Runs `f` on the window thread and returns when it is done.
    pub fn on(&self, f: impl FnOnce() + Send + 'static) {
        SENT.lock().unwrap().push_back(Box::new(f));
        // SAFETY: a message without pointers.
        unsafe { SendMessageW(CONTROL.load(Ordering::SeqCst), WM_APP, 0, 0) };
    }

    fn post(&self, f: impl FnOnce() + Send + 'static) {
        POSTED.lock().unwrap().push_back(Box::new(f));
        // SAFETY: a message without pointers.
        assert_ne!(unsafe { PostMessageW(CONTROL.load(Ordering::SeqCst), WM_APP + 1, 0, 0) }, 0);
    }

    /// Every message posted so far has been handled.
    pub fn settle(&self) {
        for _ in 0..3 {
            let (done, wait) = mpsc::channel();
            self.post(move || done.send(()).unwrap());
            wait.recv().unwrap();
        }
    }

    /// The window thread takes no posted message during `meanwhile`; then it does `first`, before it takes any. With
    /// `answers_sent` it still handles what other threads send it, as a busy game does inside a system call.
    pub fn busy(&self, meanwhile: impl FnOnce(), answers_sent: bool, first: impl FnOnce() + Send + 'static) {
        let ((inside, is_inside), (out, is_out)) = (mpsc::channel(), mpsc::channel::<()>());
        self.post(move || {
            inside.send(()).unwrap();
            while answers_sent && is_out.recv_timeout(Duration::from_millis(1)).is_err() {
                let mut m: Msg = [0; 8];
                // SAFETY: `m` is larger than a MSG; nothing is removed.
                unsafe { PeekMessageW(&mut m, 0, 0, 0, PM_NOREMOVE_SENT) };
            }
            if !answers_sent {
                is_out.recv().unwrap();
            }
            first();
        });
        is_inside.recv().unwrap();
        meanwhile();
        out.send(()).unwrap();
        self.settle();
    }

    /// A visible window of the game's class, off the screen.
    pub fn window(&self, title: &str) -> Hwnd {
        let (made, new) = mpsc::channel();
        let title = wide(title);
        self.on(move || {
            // SAFETY: a registered class and a title that outlive the call.
            let w = unsafe {
                let (class, instance) = (wide("LWJGL"), GetModuleHandleW(null()));
                let ex = WS_EX_TOOLWINDOW_NOACTIVATE;
                CreateWindowExW(
                    ex,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP,
                    -4000,
                    -4000,
                    320,
                    200,
                    0,
                    0,
                    instance,
                    null(),
                )
            };
            ShowWindow(w, 4);
            made.send(w).unwrap();
        });
        new.recv().unwrap()
    }

    pub fn show(&self, w: Hwnd, shown: bool) {
        self.on(move || {
            ShowWindow(w, if shown { 4 } else { 0 });
        });
    }

    pub fn destroy(&self, w: Hwnd) {
        self.on(move || {
            DestroyWindow(w);
        });
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        self.post(|| ENDED.store(true, Ordering::SeqCst));
        self.0.take().map(std::thread::JoinHandle::join);
    }
}

pub fn destroy_here(w: Hwnd) {
    DestroyWindow(w);
}

pub fn send(w: Hwnd, msg: u32, wparam: usize) {
    // SAFETY: a message without pointers.
    unsafe { SendMessageW(w, msg, wparam, 0) };
}

pub fn send_character(w: Hwnd, c: u32) {
    send(w, WM_CHAR, c as usize);
}

pub fn is_unicode(w: Hwnd) -> bool {
    IsWindowUnicode(w) != 0
}

// ── Another tool that hooks the window ───────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// Calls the procedure that was there before.
    Forwards,
    /// The same, but not for messages it does not know.
    SwallowsUnknown,
    /// Keeps every message, as a tool whose menu is open does.
    Swallows,
    /// Calls the game's own procedure.
    Replaces,
}

static TOOL_BEFORE: AtomicIsize = AtomicIsize::new(0);
static TOOL_KIND: Mutex<Tool> = Mutex::new(Tool::Forwards);

extern "system" fn tool_procedure(w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    let kind = *TOOL_KIND.lock().unwrap();
    match kind {
        Tool::SwallowsUnknown if msg >= REGISTERED => 0,
        Tool::Swallows => 0,
        Tool::Replaces => game_procedure(w, msg, wparam, lparam),
        // SAFETY: the procedure Windows gave for this window, with the message Windows gave.
        _ => unsafe { CallWindowProcW(TOOL_BEFORE.load(Ordering::SeqCst), w, msg, wparam, lparam) },
    }
}

/// The tool behaves like this from now on; its place in the chain stays.
pub fn tool_is(kind: Tool) {
    *TOOL_KIND.lock().unwrap() = kind;
}

/// The tool puts its procedure in front.
pub fn tool_hooks(w: Hwnd, kind: Tool) {
    tool_is(kind);
    TOOL_BEFORE.store(GetWindowLongPtrW(w, GWLP_WNDPROC), Ordering::SeqCst);
    // SAFETY: a window procedure of this program.
    unsafe { SetWindowLongPtrW(w, GWLP_WNDPROC, tool_procedure as *const () as isize) };
}

/// The tool puts back what it found, whoever came after it.
pub fn tool_leaves(w: Hwnd) {
    // SAFETY: the procedure that was there before the tool.
    unsafe { SetWindowLongPtrW(w, GWLP_WNDPROC, TOOL_BEFORE.load(Ordering::SeqCst)) };
}

const _: () = assert!(size_of::<Msg>() >= 48 && size_of::<*mut u8>() == 8);
