//! The window that shows the icon's menu (`menu`) in Vigil's own look: a small one that takes the keyboard and closes as soon as something else is
//! clicked. Its picture is drawn in memory; the window only copies it.

use super::{CreateWindowExW, IDC_ARROW, Point, SetWindowPos, SystemParametersInfoW, WS_POPUP, WinRect, WndClassW};
use super::{
    DefWindowProcW, DestroyWindow, DispatchMessageW, LoadCursorW, RegisterClassW, SetForegroundWindow, ShowWindow,
};
use super::{Handle, Msg, SW_SHOWNOACTIVATE, dwm_set_u32, exe_module, wide};
use crate::menu::{Item, Menu, Sheet, place};
use std::cell::RefCell;
use std::ffi::c_void;

const WM_ACTIVATE: u32 = 0x0006;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_KEYDOWN: u32 = 0x0100;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MOUSELEAVE: u32 = 0x02A3;
const VK_RETURN: usize = 0x0D;
const VK_ESCAPE: usize = 0x1B;
const VK_SPACE: usize = 0x20;
const VK_END: usize = 0x23;
const VK_HOME: usize = 0x24;
const VK_UP: usize = 0x26;
const VK_DOWN: usize = 0x28;
const WS_EX_TOPMOST: u32 = 0x08;
const WS_EX_TOOLWINDOW: u32 = 0x80;
const CS_DROPSHADOW: u32 = 0x0002_0000;
const SPI_GETHIGHCONTRAST: u32 = 0x42;
const SPI_GETSCREENREADER: u32 = 0x46;

#[repr(C)]
struct PaintStruct {
    dc: Handle,
    erase: i32,
    paint: WinRect,
    restore: i32,
    update: i32,
    reserved: [u8; 32],
}

#[repr(C)]
struct TrackMouse {
    size: u32,
    flags: u32,
    hwnd: Handle,
    hover: u32,
}

#[repr(C)]
#[derive(Default)]
struct MonitorInfo {
    size: u32,
    monitor: WinRect,
    work: WinRect,
    flags: u32,
}

#[repr(C)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    image_size: u32,
    per_meter: [i32; 2],
    colors: [u32; 2],
    color: u32,
}

#[repr(C)]
struct HighContrast {
    size: u32,
    flags: u32,
    scheme: *mut u16,
}

// SAFETY: the documented user32.dll and gdi32.dll exports with their C signatures; the `safe` ones take only values.
#[link(name = "user32")]
unsafe extern "system" {
    fn BeginPaint(hwnd: Handle, ps: *mut PaintStruct) -> Handle;
    fn EndPaint(hwnd: Handle, ps: *const PaintStruct) -> i32;
    fn TrackMouseEvent(t: *mut TrackMouse) -> i32;
    fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> i32;
    fn InvalidateRect(hwnd: Handle, rect: *const WinRect, erase: i32) -> i32;
    safe fn MonitorFromPoint(at: Point, flags: u32) -> Handle;
    safe fn GetDpiForWindow(hwnd: Handle) -> u32;
    safe fn GetForegroundWindow() -> Handle;
    safe fn UpdateWindow(hwnd: Handle) -> i32;
    safe fn GetGuiResources(process: Handle, kind: u32) -> u32;
    safe fn SetTimer(hwnd: Handle, id: usize, ms: u32, callback: usize) -> usize;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn SetDIBitsToDevice(
        dc: Handle,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        src_x: i32,
        src_y: i32,
        first: u32,
        lines: u32,
        bits: *const c_void,
        info: *const BitmapInfo,
        usage: u32,
    ) -> i32;
}

/// Does what the line stands for, and gives the lines as they are then.
pub type Choose = fn(u32) -> Vec<Item>;

struct Open {
    hwnd: Handle,
    sheet: Sheet,
    menu: Menu,
    picked: Option<usize>,
    scale: f32,
    /// Windows gives it no border of its own.
    border: bool,
    size: (i32, i32),
    pixels: Vec<u8>,
    choose: Choose,
    /// A test's: it need not be the window in front.
    stays: bool,
}

impl Open {
    fn redraw(&mut self) {
        self.pixels = self.sheet.draw(&self.menu, self.picked, self.border);
        // SAFETY: no rectangle: all of the window.
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn pick(&mut self, line: Option<usize>) {
        if self.picked != line {
            self.picked = line;
            self.redraw();
        }
    }

    fn line_at(&self, lp: isize) -> Option<usize> {
        let part = |v: isize| f32::from(v as u16 as i16) / self.scale;
        self.menu.at(part(lp), part(lp >> 16))
    }

    fn paint(&self) {
        // SAFETY: an all-zero PAINTSTRUCT is valid.
        let mut ps: PaintStruct = unsafe { std::mem::zeroed() };
        let (w, h) = self.size;
        let info = BitmapInfo {
            size: 40,
            width: w,
            height: h,
            planes: 1,
            bits: 32,
            compression: 0,
            image_size: 0,
            per_meter: [0; 2],
            colors: [0; 2],
            color: 0,
        };
        // SAFETY: called for WM_PAINT; `pixels` has w * h * 4 bytes, which is what `info` says (`show` and `update` keep the size).
        unsafe {
            let dc = BeginPaint(self.hwnd, &mut ps);
            let bits = self.pixels.as_ptr().cast();
            SetDIBitsToDevice(dc, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, bits, &info, 0);
            EndPaint(self.hwnd, &ps);
        }
    }
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

fn with<R>(hwnd: Handle, f: impl FnOnce(&mut Open) -> R) -> Option<R> {
    OPEN.with(|o| o.try_borrow_mut().ok().and_then(|mut o| o.as_mut().filter(|o| o.hwnd == hwnd).map(f)))
}

/// Windows' own menu serves better: a screen reader reads it, and it has the colours of a high contrast.
pub fn windows_own_is_better() -> bool {
    let mut reader = 0i32;
    let mut contrast = HighContrast { size: size_of::<HighContrast>() as u32, flags: 0, scheme: std::ptr::null_mut() };
    // SAFETY: a BOOL and a HIGHCONTRASTW with its size receive the answers; the scheme's text is Windows' own and not used.
    unsafe {
        SystemParametersInfoW(SPI_GETSCREENREADER, 0, (&raw mut reader).cast(), 0);
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.size, (&raw mut contrast).cast(), 0);
    }
    reader != 0 || contrast.flags & 1 != 0
}

pub fn is_open() -> bool {
    OPEN.with(|o| o.try_borrow().is_ok_and(|o| o.is_some()))
}

pub fn close() {
    // Given back first: the window's end sends it messages.
    let open = OPEN.with(|o| o.try_borrow_mut().ok().and_then(|mut o| o.take()));
    if let Some(open) = open {
        DestroyWindow(open.hwnd);
    }
}

/// The lines as they are now. With other lines than before it closes.
pub fn update(items: Vec<Item>) {
    let fits = OPEN.with(|o| {
        let Ok(mut o) = o.try_borrow_mut() else { return true };
        let Some(o) = o.as_mut() else { return true };
        let same = |(a, b): (&Item, &Item)| a.id == b.id && a.switch.is_some() == b.switch.is_some();
        if items.len() != o.menu.items.len() || !items.iter().zip(&o.menu.items).all(same) {
            return false;
        }
        if items != o.menu.items {
            o.menu.items = items; // The width stays: a longer text is shortened.
            o.redraw();
        }
        true
    });
    if !fits {
        close();
    }
}

fn choose(hwnd: Handle, line: Option<usize>) {
    let what = with(hwnd, |o| line.map(|i| (o.menu.items[i].id, o.menu.items[i].switch.is_some(), o.choose)));
    let Some(Some((id, switches, choose))) = what else { return };
    // Before it closes: only the program in front may bring another to the front.
    let items = choose(id);
    if switches { update(items) } else { close() }
}

fn handle(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> bool {
    match msg {
        WM_PAINT => return with(hwnd, |o| o.paint()).is_some(),
        WM_ERASEBKGND => {}
        WM_MOUSEMOVE => {
            with(hwnd, |o| o.pick(o.line_at(lp)));
            let mut t = TrackMouse { size: size_of::<TrackMouse>() as u32, flags: 2, hwnd, hover: 0 };
            // SAFETY: a TRACKMOUSEEVENT with its size (TME_LEAVE).
            unsafe { TrackMouseEvent(&mut t) };
        }
        WM_MOUSELEAVE => drop(with(hwnd, |o| o.pick(None))),
        WM_LBUTTONUP | WM_RBUTTONUP => choose(hwnd, with(hwnd, |o| o.line_at(lp)).flatten()),
        WM_KEYDOWN => match wp {
            VK_ESCAPE => close(),
            VK_RETURN | VK_SPACE => choose(hwnd, with(hwnd, |o| o.picked).flatten()),
            VK_UP | VK_DOWN => drop(with(hwnd, |o| o.pick(o.menu.next(o.picked, wp == VK_DOWN)))),
            VK_HOME | VK_END => drop(with(hwnd, |o| o.pick(o.menu.next(None, wp == VK_HOME)))),
            _ => {}
        },
        WM_CLOSE => close(),
        // Something else was clicked. (The timer: also when Windows never let this window come to the front.)
        WM_ACTIVATE if wp & 0xFFFF == 0 => {
            if with(hwnd, |o| !o.stays) == Some(true) {
                close();
            }
        }
        WM_TIMER => {
            if GetForegroundWindow() != hwnd && with(hwnd, |o| !o.stays) == Some(true) {
                close();
            }
        }
        _ => return false,
    }
    true
}

extern "system" fn menu_proc(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    // A panic must not unwind into user32.
    let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(hwnd, msg, wp, lp)));
    match handled {
        Ok(false) => DefWindowProcW(hwnd, msg, wp, lp),
        Ok(true) if msg == WM_ERASEBKGND => 1,
        _ => 0,
    }
}

/// Opens it for a click at this place of the screen. `test_area`: a test's, which opens there and stays. False: it could not be shown.
pub fn show(items: Vec<Item>, at: (i32, i32), choose: Choose, test_area: Option<(i32, i32, i32, i32)>) -> bool {
    close();
    let inst = exe_module();
    let class = wide("VigilTrayMenu");
    let title = wide("Vigil");
    let wc = WndClassW {
        style: CS_DROPSHADOW,
        wnd_proc: menu_proc,
        cls_extra: 0,
        wnd_extra: 0,
        instance: inst,
        icon: 0,
        // SAFETY: Windows' own arrow, which is shared and not given back.
        cursor: unsafe { LoadCursorW(0, IDC_ARROW as *const u16) },
        background: 0,
        menu_name: std::ptr::null(),
        class_name: class.as_ptr(),
    };
    let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    // SAFETY: `wc` and the texts outlive the calls. A class that is there already stays as it is.
    let hwnd = unsafe {
        RegisterClassW(&wc);
        let null = std::ptr::null_mut();
        CreateWindowExW(ex, class.as_ptr(), title.as_ptr(), WS_POPUP, at.0, at.1, 1, 1, 0, 0, inst, null)
    };
    if hwnd == 0 {
        return false;
    }
    let mut info = MonitorInfo { size: size_of::<MonitorInfo>() as u32, ..MonitorInfo::default() };
    // SAFETY: a MONITORINFO with its size; the nearest screen (2) always is one.
    unsafe { GetMonitorInfoW(MonitorFromPoint(Point { x: at.0, y: at.1 }, 2), &mut info) };
    let work = test_area.unwrap_or((info.work.left, info.work.top, info.work.right, info.work.bottom));
    let scale = (GetDpiForWindow(hwnd) as f32 / 96.0).max(1.0);
    let round = dwm_set_u32(hwnd, 33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND, since Windows 11
    dwm_set_u32(hwnd, 20, 1); // DWMWA_USE_IMMERSIVE_DARK_MODE
    let mut sheet = Sheet::new(scale);
    let menu = Menu::new(items, &mut sheet.fonts);
    let size = sheet.pixels(&menu);
    let (x, y) = place(at, size, work, (8.0 * scale) as i32);
    let pixels = sheet.draw(&menu, None, !round);
    let stays = test_area.is_some();
    let open = Open { hwnd, sheet, menu, picked: None, scale, border: !round, size, pixels, choose, stays };
    OPEN.with(|o| *o.borrow_mut() = Some(open));
    const SWP_NOACTIVATE: u32 = 0x10;
    SetWindowPos(hwnd, -1, x, y, size.0, size.1, SWP_NOACTIVATE);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    if !stays {
        SetForegroundWindow(hwnd);
        SetTimer(hwnd, 1, 100, 0);
    }
    true
}

/// A test's: the drawing objects and the windows and cursors that this program holds.
pub fn objects() -> (u32, u32) {
    const THIS_PROGRAM: Handle = -1;
    (GetGuiResources(THIS_PROGRAM, 0), GetGuiResources(THIS_PROGRAM, 1))
}

/// A test's: gives the open menu one message, as Windows would.
pub fn tell(msg: u32, wp: usize, lp: isize) {
    if let Some(hwnd) = OPEN.with(|o| o.borrow().as_ref().map(|o| o.hwnd)) {
        // SAFETY: an all-zero MSG is valid.
        let mut m: Msg = unsafe { std::mem::zeroed() };
        (m.hwnd, m.message, m.wparam, m.lparam) = (hwnd, msg, wp, lp);
        // SAFETY: a complete message for a window of this thread.
        unsafe { DispatchMessageW(&m) };
        UpdateWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_structures_have_the_sizes_that_windows_expects() {
        assert_eq!(size_of::<PaintStruct>(), 72);
        assert_eq!(size_of::<TrackMouse>(), 24);
        assert_eq!(size_of::<MonitorInfo>(), 40);
        assert_eq!(size_of::<HighContrast>(), 16);
        assert_eq!(std::mem::offset_of!(BitmapInfo, color), 40);
    }
}
