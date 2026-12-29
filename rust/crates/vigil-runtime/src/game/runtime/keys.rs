//! The keyboard and the mouse: what is Vigil's, and what the game keeps.

use super::super::jvm::minecraft;
use super::super::mc::{chat_input_text, current_screen, is_chat_screen, lets_vigil_open};
use super::super::minecraft_util::{lower_ascii, trim};
use super::super::modern::input::{self, Input};
use super::super::utilities_runtime::bought;
use super::{Core, Runtime};
use crate::game::failure;
use crate::log;
use crate::ui_driver::Cursor;
use crate::utilities::{self, ActivityKind};
use vigil_jni::jni::{Jni, Obj, jni_failed};

// Window messages and keys (winuser.h).
const WM_DESTROY: u32 = 0x0002;

const WM_CLOSE: u32 = 0x0010;

const WM_SETCURSOR: u32 = 0x0020;

const WM_KEYDOWN: u32 = 0x0100;

const WM_KEYUP: u32 = 0x0101;

const WM_CHAR: u32 = 0x0102;

const WM_SYSKEYDOWN: u32 = 0x0104;

const WM_SYSKEYUP: u32 = 0x0105;

const WM_MOUSEMOVE: u32 = 0x0200;

const WM_LBUTTONDOWN: u32 = 0x0201;

const WM_LBUTTONUP: u32 = 0x0202;

const WM_LBUTTONDBLCLK: u32 = 0x0203;

const WM_RBUTTONDOWN: u32 = 0x0204;

const WM_RBUTTONUP: u32 = 0x0205;

const WM_RBUTTONDBLCLK: u32 = 0x0206;

const WM_MBUTTONDOWN: u32 = 0x0207;

const WM_MBUTTONUP: u32 = 0x0208;

const WM_MOUSEWHEEL: u32 = 0x020A;

const VK_RETURN: i32 = 0x0D;

const VK_SHIFT: i32 = 0x10;

const VK_CONTROL: i32 = 0x11;

const VK_MENU: i32 = 0x12;

const VK_ESCAPE: i32 = 0x1B;

const VK_F2: i32 = 0x71;

const VK_F4: i32 = 0x73;

const VK_F11: i32 = 0x7A;

const VK_LCONTROL: i32 = 0xA2;

const VK_RCONTROL: i32 = 0xA3;

const VK_LMENU: i32 = 0xA4;

const VK_RMENU: i32 = 0xA5;

const MAPVK_VSC_TO_VK_EX: u32 = 3;

const HTCLIENT: usize = 1;

const IDC_ARROW: usize = 32512;

const IDC_IBEAM: usize = 32513;

const IDC_SIZEWE: usize = 32644;

const IDC_HAND: usize = 32649;

fn x_of(lparam: isize) -> i32 {
    i32::from(lparam as u16 as i16)
}

fn y_of(lparam: isize) -> i32 {
    i32::from((lparam >> 16) as u16 as i16)
}

/// Whether the window hears of a key or a button that is let go while the menu is open. The modern games' windows (GLFW, SDL) remember what is
/// down: without its end, the F11 that they were left would be held for ever and the next one only a repetition, and a key held when the
/// menu opened would still be held after it. An end without a beginning they leave alone. (1.8.9 does not mind; its recordings say that
/// the menu keeps them.)
fn window_hears_the_end() -> bool {
    crate::names::is_modern()
}

/// Alt, while the menu is open. The window of 26.3 and later (SDL) makes "close" of Alt+F4 itself, and only if it saw Alt go down.
/// (1.8.9 leaves that to Windows; its recordings say that the menu keeps the key.)
fn is_for_the_window_too(vk: i32) -> bool {
    (vk == VK_LMENU || vk == VK_RMENU) && crate::names::is_modern()
}

impl Core {
    /// A key, a button, the wheel, or a mouse that really moved (Windows also sends "moved" when a window under it changes).
    fn note_use_of_the_menu(&mut self, msg: u32, lparam: isize) {
        self.menu_used |= match msg {
            WM_MOUSEMOVE => std::mem::replace(&mut self.menu_mouse, lparam) != lparam,
            WM_KEYDOWN..=WM_CHAR | WM_SYSKEYDOWN | WM_LBUTTONDOWN..=WM_MOUSEWHEEL => true,
            _ => false,
        };
    }
}

impl Runtime {
    /// Without a hook of the window: the keys that work outside the menu, asked for with every pump.
    pub(super) fn keys_of_the_game(&mut self, env: &dyn Jni, mc: Obj) {
        const KEYS: [&str; 7] = [
            "ui.menuKey",
            "utilities.autoWho.key",
            "utilities.fastBuy.key",
            "utilities.partyChat.key",
            "utilities.partyQueue.key",
            "utilities.autoGg.key",
            "utilities.autoGlhf.key",
        ];
        let c = &mut self.core;
        c.keyboard.take_text(env, mc, c.menu_on_screen);
        if c.menu_on_screen {
            // For the places of the mouse.
            c.keyboard.size(env, mc);
        }
        let keys = KEYS.map(|key| c.settings.find(key).map_or(0, |k| k.i()));
        // (Also with the menu open: a key that is still down when it closes was not pressed then.)
        for vk in c.keyboard.pressed(env, mc, &keys) {
            if !self.core.menu_on_screen {
                self.key_outside_the_menu(vk, false);
            }
        }
    }

    fn resolve_virtual_key(&self, wparam: usize, lparam: isize) -> i32 {
        let scan = ((lparam >> 16) & 0xFF) as u32;
        let extended = (lparam >> 24) & 1 != 0;
        match wparam as i32 {
            VK_SHIFT => self.core.env.map_virtual_key(scan, MAPVK_VSC_TO_VK_EX) as i32,
            VK_CONTROL => {
                if extended {
                    VK_RCONTROL
                } else {
                    VK_LCONTROL
                }
            }
            VK_MENU => {
                if extended {
                    VK_RMENU
                } else {
                    VK_LMENU
                }
            }
            other => other,
        }
    }

    /// `onWindowMessage`: whether the runtime handled the message, and its result.
    pub fn on_window_message(&mut self, msg: u32, wparam: usize, lparam: isize) -> (bool, isize) {
        if !self.initialized {
            return (false, 0);
        }
        let visible = self.core.menu_visible;
        if visible {
            self.core.note_use_of_the_menu(msg, lparam);
        }
        match msg {
            WM_CLOSE | WM_DESTROY => {
                self.save_unsaved();
                (false, 0)
            }
            _ if input::from_the_game() => (false, 0),
            // Alt+F4 is Windows' own, also while the menu is open: the game's window makes "close" of it.
            WM_SYSKEYDOWN | WM_SYSKEYUP if wparam as i32 == VK_F4 => (false, 0),
            WM_KEYDOWN | WM_SYSKEYDOWN => (self.on_key_down(visible, wparam, lparam), 0),
            WM_KEYUP | WM_SYSKEYUP => {
                if visible {
                    let vk = self.resolve_virtual_key(wparam, lparam);
                    app!(self, on_key(vk, false, false, false));
                    return (!window_hears_the_end(), 0);
                }
                (false, 0)
            }
            WM_CHAR => {
                if visible {
                    app!(self, on_char(wparam as u32));
                    return (true, 0);
                }
                (false, 0)
            }
            WM_MOUSEMOVE => {
                if visible {
                    app!(self, on_mouse_move(x_of(lparam), y_of(lparam)));
                    return (true, 0);
                }
                (false, 0)
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP
            | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK => {
                if visible {
                    let button = match msg {
                        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => 0,
                        WM_RBUTTONDOWN | WM_RBUTTONUP | WM_RBUTTONDBLCLK => 1,
                        _ => 2,
                    };
                    let down = matches!(
                        msg,
                        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK
                    );
                    app!(self, on_mouse_button(button, down, x_of(lparam), y_of(lparam)));
                    return (down || !window_hears_the_end(), 0);
                }
                let fast_buy = self.core.on("utilities.fastBuy");
                failure::plant_inside(failure::entry::WINDOW_MESSAGE);
                (self.core.utilities.input.on_mouse(fast_buy, msg), 0)
            }
            WM_MOUSEWHEEL => {
                if visible {
                    let delta = f32::from((wparam >> 16) as u16 as i16);
                    app!(self, on_mouse_wheel(delta / 120.0));
                    return (true, 0);
                }
                (false, 0)
            }
            WM_SETCURSOR => {
                if visible && (lparam as usize & 0xFFFF) == HTCLIENT {
                    let id = match app!(self, cursor()) {
                        Cursor::Hand => IDC_HAND,
                        Cursor::IBeam => IDC_IBEAM,
                        Cursor::Resize => IDC_SIZEWE,
                        Cursor::Arrow => IDC_ARROW,
                    };
                    self.core.env.set_cursor(id);
                    return (true, 1);
                }
                (false, 0)
            }
            _ => (false, 0),
        }
    }

    /// What the menu's screen in the game was told (`VigilInputScreen`), as `window_message` has it from Windows.
    pub fn on_screen_input(&mut self, what: i32, number: i32, modifiers: i32, x: f64, y: f64) {
        if !self.initialized || !self.core.menu_visible {
            return;
        }
        for happened in self.core.keyboard.told(what, number, modifiers, x, y).into_iter().flatten() {
            match happened {
                Input::Key { vk: VK_F2 | VK_F11, down: true, .. } => {}
                Input::Key { vk: VK_ESCAPE, down: true, .. } if !app!(self, text_input_active()) => {
                    app!(self, request_close());
                    return;
                }
                Input::Key { vk, down, ctrl, shift } => app!(self, on_key(vk, down, ctrl, shift)),
                Input::Char(c) => app!(self, on_char(c)),
                Input::Button { button, down, x, y } => app!(self, on_mouse_button(button, down, x, y)),
                Input::Move { x, y } => app!(self, on_mouse_move(x, y)),
                Input::Wheel(turns) => app!(self, on_mouse_wheel(turns)),
            }
        }
    }

    fn on_key_down(&mut self, visible: bool, wparam: usize, lparam: isize) -> bool {
        let vk = self.resolve_virtual_key(wparam, lparam);
        if visible {
            if vk == VK_F11 || vk == VK_F2 {
                // Fullscreen and screenshot keep working.
                return false;
            }
            if vk == VK_ESCAPE && !app!(self, text_input_active()) {
                app!(self, request_close());
                return true;
            }
            // MSVC evaluates onKey's arguments right to left: Shift is read before Ctrl.
            let shift = self.core.env.key_state(VK_SHIFT) as u16 & 0x8000 != 0;
            let ctrl = self.core.env.key_state(VK_CONTROL) as u16 & 0x8000 != 0;
            app!(self, on_key(vk, true, ctrl, shift));
            return !is_for_the_window_too(vk);
        }
        self.key_outside_the_menu(vk, lparam & (1 << 30) != 0)
    }

    /// A key that went down while the menu is closed. Whether Vigil took it.
    fn key_outside_the_menu(&mut self, vk: i32, repeat: bool) -> bool {
        let mut screen_open = self.core.screen_open;
        let mut may_open = !screen_open;
        let menu_key = self.core.settings.find("ui.menuKey").map(|k| k.i());
        if menu_key == Some(vk) {
            self.core.env.with_current_env(&mut |env: &dyn Jni| {
                let mc = minecraft(env);
                if !mc.is_null() {
                    let screen = current_screen(env, mc);
                    screen_open = !screen.is_null();
                    may_open = !screen_open || lets_vigil_open(env, screen);
                    if !screen.is_null() {
                        env.delete_local_ref(screen);
                    }
                    env.delete_local_ref(mc);
                }
                jni_failed(env);
            });
        }
        if menu_key == Some(vk) && may_open {
            self.core.open_request = 1;
            log::write(b"runtime", b"menu key received");
            return true;
        }
        if !screen_open && !repeat {
            let c = &mut self.core;
            if let Some(i) = c.utilities.on_hotkey(&mut c.settings, vk) {
                let key = c.settings.get(i).key.clone();
                let kind = match key.as_str() {
                    "utilities.autoWho" => ActivityKind::AutoWho,
                    "utilities.fastBuy" => ActivityKind::FastBuy,
                    "utilities.partyChat" => ActivityKind::PartyChat,
                    "utilities.autoGg" => ActivityKind::AutoGg,
                    "utilities.autoGlhf" => ActivityKind::AutoGlhf,
                    _ => ActivityKind::PartyQueue,
                };
                let label = c.settings.get(i).label.clone();
                let on = c.settings.get(i).b();
                let name = c.env.key_name(vk);
                let title = format!("{label}{}", if on { " on" } else { " off" });
                app!(self, notify(title.as_bytes(), &name));
                let turned = if on { " turned on" } else { " turned off" };
                utilities::add(kind, format!("{label}{turned} with its shortcut"), false);
                return true;
            }
        }
        if vk == VK_RETURN {
            let mut typed = Vec::new();
            let mut chat = self.core.chat_open;
            self.core.env.with_current_env(&mut |env: &dyn Jni| {
                let mc = minecraft(env);
                if !mc.is_null() {
                    let screen = current_screen(env, mc);
                    chat = !screen.is_null() && is_chat_screen(env, screen);
                    if chat {
                        typed = chat_input_text(env, screen);
                    }
                    if !screen.is_null() {
                        env.delete_local_ref(screen);
                    }
                    env.delete_local_ref(mc);
                }
                jni_failed(env);
            });
            if !chat {
                return false;
            }
            if typed.is_empty() {
                typed = self.core.chat_input.clone();
            }
            return self.on_chat_entered(&typed);
        }
        false
    }

    /// Something was entered in the chat. Whether it is for Vigil: then no server is to see it.
    pub fn on_chat_entered(&mut self, typed: &[u8]) -> bool {
        let lower = lower_ascii(trim(typed));
        let ours = lower == b"/vigil" || lower.starts_with(b"/vigil ");
        if ours {
            self.core.pending_command = trim(typed).to_vec();
            log::write(b"runtime", b"received /vigil command from chat");
        } else {
            self.core.note_typed_report(trim(typed));
        }
        ours
    }

    /// A click in the shop's chest, where Vigil hears it from the game (`VigilOldShopScreen`): whether Fast Buy has the page. `slot`: the place that
    /// is being bought, or below 0.
    pub fn on_shop_click(&mut self, slot: i32) -> bool {
        let taken = self.core.on("utilities.fastBuy") && self.core.utilities.input.page_is_open();
        if taken && slot >= 0 {
            bought(slot);
        }
        taken
    }
}
