//! Keys, text, the mouse and the window's size from the game itself, for 1.21.11 and later (docs/plans/LINUX_MACOS.md, X3): where Vigil has no hook of the
//! window. While its menu is open, the game tells `VigilInputScreen` everything; the keys that work without the menu are asked for with every pump.
//!
//! The game numbers keys as GLFW does, and since 26.3 as SDL does (by their place on a keyboard); Vigil's settings have Windows' numbers.

use super::ids::{Find, asked, bindings, int, object, static_yes};
use crate::game::bootstrap::define_class;
use crate::game::bytecode::VIGIL_CHAT_SCREEN;
use crate::game::hookless::{self, Lwjgl};
use crate::game::jvm::globals;
use crate::game::sampler::BindingReport;
use crate::log;
use crate::names;
use crate::ui_driver::Cursor;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use vigil_detection::rules::Game;
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Native, Obj, jni_failed};
use vigil_jni::record;

bindings! {
    c"net/minecraft/client/Minecraft" {
        method window = c"getWindow" c"()Lcom/mojang/blaze3d/platform/Window;";
        method text_manager = c"textInputManager" c"()Lcom/mojang/blaze3d/platform/TextInputManager;" [since V26_3];
    }
    c"com/mojang/blaze3d/platform/Window" {
        method width = c"getWidth" c"()I";
        method height = c"getHeight" c"()I";
        method units_across = c"getGuiScaledWidth" c"()I";
        method units_down = c"getGuiScaledHeight" c"()I";
    }
    c"com/mojang/blaze3d/platform/InputConstants" {
        class keyboard;
        static_method is_down_in = c"isKeyDown" c"(Lcom/mojang/blaze3d/platform/Window;I)Z" [before V26_3];
        static_method is_down = c"isKeyDown" c"(I)Z" [since V26_3];
    }
    c"com/mojang/blaze3d/platform/TextInputManager" {
        method start_text = c"startTextInput" c"(Ljava/lang/Object;)V" [since V26_3];
        method stop_text = c"stopTextInput" c"(Ljava/lang/Object;)V" [since V26_3];
    }
    c"net/minecraft/client/gui/GuiGraphics" {
        method point = c"requestCursor" c"(Lcom/mojang/blaze3d/platform/cursor/CursorType;)V";
    }
    c"com/mojang/blaze3d/platform/cursor/CursorTypes" {
        value hand = c"POINTING_HAND" c"Lcom/mojang/blaze3d/platform/cursor/CursorType;";
        value text_bar = c"IBEAM" c"Lcom/mojang/blaze3d/platform/cursor/CursorType;";
        value sideways = c"RESIZE_EW" c"Lcom/mojang/blaze3d/platform/cursor/CursorType;";
    }
    c"net/minecraft/client/gui/screens/ChatScreen" {
        class chat;
        field draft = c"isDraft" c"Z";
    }
}

/// `VigilInputScreen.nativeInput` and `VigilChatScreen.nativeChat` (`sys/entries.rs`).
static NATIVE_INPUT: AtomicUsize = AtomicUsize::new(0);
static NATIVE_CHAT: AtomicUsize = AtomicUsize::new(0);

pub fn set_natives(input: usize, chat: usize) {
    NATIVE_INPUT.store(input, Ordering::Release);
    NATIVE_CHAT.store(chat, Ordering::Release);
}

pub fn native() -> usize {
    NATIVE_INPUT.load(Ordering::Acquire)
}

/// Whether the game gives Vigil its input. On Windows only when a test with a real game asks for it (`tests/real-game`).
pub fn from_the_game() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    let set = |name| std::env::var_os(name).is_some();
    // (A recording has the window's messages.)
    !record::replaying()
        && *WANTED.get_or_init(|| cfg!(not(windows)) || set("VIGIL_DATA_DIR") && set("VIGIL_INPUT_FROM_GAME"))
}

/// Something that happened while the menu is open. Places are pixels of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// With Windows' number of the key.
    Key {
        vk: i32,
        down: bool,
        ctrl: bool,
        shift: bool,
    },
    /// A character, or what Windows makes of a key and Ctrl: 22 for Ctrl+V.
    Char(u32),
    /// 0: left, 1: right, 2: the middle one.
    Button {
        button: i32,
        down: bool,
        x: i32,
        y: i32,
    },
    Move {
        x: i32,
        y: i32,
    },
    /// Turns of the wheel, away from the user.
    Wheel(f32),
}

/// Windows' number of a key, GLFW's, SDL's; and how many follow in the same order.
const KEYS: &[(i32, i32, i32, i32)] = &[
    (0x41, 65, 4, 26),   // A to Z
    (0x31, 49, 30, 9),   // 1 to 9
    (0x30, 48, 39, 1),   // 0
    (0x70, 290, 58, 12), // F1 to F12
    (0x7C, 302, 104, 12),
    (0x61, 321, 89, 9), // 1 to 9 of the number pad
    (0x60, 320, 98, 1),
    (0x08, 259, 42, 1),  // Backspace
    (0x09, 258, 43, 1),  // Tab
    (0x0D, 257, 40, 1),  // Enter
    (0x0D, 335, 88, 1),  // Enter of the number pad
    (0x13, 284, 72, 1),  // Pause
    (0x14, 280, 57, 1),  // Caps Lock
    (0x1B, 256, 41, 1),  // Escape
    (0x20, 32, 44, 1),   // Space
    (0x21, 266, 75, 1),  // Page Up
    (0x22, 267, 78, 1),  // Page Down
    (0x23, 269, 77, 1),  // End
    (0x24, 268, 74, 1),  // Home
    (0x25, 263, 80, 1),  // Left
    (0x26, 265, 82, 1),  // Up
    (0x27, 262, 79, 1),  // Right
    (0x28, 264, 81, 1),  // Down
    (0x2C, 283, 70, 1),  // Print Screen
    (0x2D, 260, 73, 1),  // Insert
    (0x2E, 261, 76, 1),  // Delete
    (0x5B, 343, 227, 1), // Windows, Command
    (0x5C, 347, 231, 1),
    (0x6A, 332, 85, 1), // * + - . / of the number pad
    (0x6B, 334, 87, 1),
    (0x6D, 333, 86, 1),
    (0x6E, 330, 99, 1),
    (0x6F, 331, 84, 1),
    (0x90, 282, 83, 1),  // Num Lock
    (0x91, 281, 71, 1),  // Scroll Lock
    (0xA0, 340, 225, 1), // Shift
    (0xA1, 344, 229, 1),
    (0xA2, 341, 224, 1), // Ctrl
    (0xA3, 345, 228, 1),
    (0xA4, 342, 226, 1), // Alt
    (0xA5, 346, 230, 1),
    (0xBA, 59, 51, 1), // ; = , - . / ` [ \ ] '
    (0xBB, 61, 46, 1),
    (0xBC, 44, 54, 1),
    (0xBD, 45, 45, 1),
    (0xBE, 46, 55, 1),
    (0xBF, 47, 56, 1),
    (0xC0, 96, 53, 1),
    (0xDB, 91, 47, 1),
    (0xDC, 92, 49, 1),
    (0xDD, 93, 48, 1),
    (0xDE, 39, 52, 1),
];

fn has_sdl(game: Game) -> bool {
    game >= Game::V26_3
}

/// Windows' number of the game's key; 0: one that Vigil does not know.
fn windows_key(game: Game, key: i32) -> i32 {
    if game == Game::V1_8_9 {
        return hookless::windows_key(key);
    }
    let first = |k: &(i32, i32, i32, i32)| if has_sdl(game) { k.2 } else { k.1 };
    KEYS.iter().find(|k| (first(k)..first(k) + k.3).contains(&key)).map_or(0, |k| k.0 + key - first(k))
}

/// The game's number of the key that has this one on Windows.
fn games_key(game: Game, vk: i32) -> Option<i32> {
    if game == Game::V1_8_9 {
        return hookless::lwjgl_key(vk);
    }
    let known = KEYS.iter().find(|k| (k.0..k.0 + k.3).contains(&vk))?;
    Some(vk - known.0 + if has_sdl(game) { known.2 } else { known.1 })
}

/// Which keys are held with it: Ctrl (on a Mac Command too), Shift.
fn held(game: Game, modifiers: i32) -> (bool, bool) {
    let (shift, ctrl, command) = if has_sdl(game) { (0x3, 0xC0, 0xC00) } else { (0x1, 0x2, 0x8) };
    let ctrl = if cfg!(target_os = "macos") { ctrl | command } else { ctrl };
    (modifiers & ctrl != 0, modifiers & shift != 0)
}

/// The character that Windows sends together with a key: what the menu's text fields wait for.
fn character(vk: i32, ctrl: bool) -> Option<u32> {
    match vk {
        0x08 | 0x09 | 0x0D | 0x1B => Some(vk as u32),
        0x41..=0x5A if ctrl => Some(vk as u32 - 0x40),
        _ => None,
    }
}

/// The game's input with one pump.
#[derive(Debug, Default)]
pub struct Keyboard {
    ids: Ids,
    /// In 1.8.9, instead of the ids.
    old: Option<Lwjgl>,
    old_chat: Option<hookless::Chat>,
    looked_up: bool,
    /// Windows' numbers of the keys that were down.
    down: Vec<i32>,
    /// Pixels in one unit of the game's interface, across and down.
    unit: [f64; 2],
    /// The next pump: the one that finds the game's members may still have the recorder's Java.
    ready: bool,
    /// The game passes on text (since 26.3 only when asked to).
    takes_text: bool,
    /// `VigilChatScreen`, once defined; null when the game did not take it.
    own_chat: Option<Obj>,
}

impl Keyboard {
    /// On the game's thread, before the first frame.
    pub fn begin(&mut self, env: &dyn Jni, find: Find, mc: Obj) {
        if std::mem::replace(&mut self.looked_up, true) {
            self.ready = true;
            return;
        }
        let notes: Vec<String> = if names::is_modern() {
            let mut report = BindingReport::default();
            self.ids = Ids::find(env, find, &mut report);
            report.notes
        } else {
            let (old, missing) = Lwjgl::find(env, find, mc);
            self.old = Some(old);
            self.old_chat = Some(hookless::Chat::new(env, find, NATIVE_CHAT.load(Ordering::Acquire)));
            missing.into_iter().map(String::from).collect()
        };
        for note in &notes {
            log::write(b"runtime", format!("input from the game: {note}").as_bytes());
        }
        record::stop("Vigil's input comes from the game");
        log::write(b"runtime", b"input comes from the game");
    }

    /// The window's width and height in pixels.
    pub fn size(&mut self, env: &dyn Jni, mc: Obj) -> Option<(i32, i32)> {
        if let Some(old) = &self.old {
            self.unit = [1.0; 2]; // its screen tells pixels
            return old.size(env, mc);
        }
        let d = &self.ids;
        let window = object(env, mc, d.window, &[]);
        let ask = |m: Mid| int(env, window, m, &[]).filter(|v| *v > 0);
        let size = ask(d.width).zip(ask(d.height));
        if let (Some((w, h)), Some((across, down))) = (size, ask(d.units_across).zip(ask(d.units_down))) {
            self.unit = [f64::from(w) / f64::from(across), f64::from(h) / f64::from(down)];
        }
        if !window.is_null() {
            env.delete_local_ref(window);
        }
        size
    }

    /// Which of these keys (Windows' numbers) went down since the last time.
    pub fn pressed(&mut self, env: &dyn Jni, mc: Obj, keys: &[i32]) -> Vec<i32> {
        if !self.ready {
            return Vec::new();
        }
        let d = &self.ids;
        let window = if d.is_down.is_null() && self.old.is_none() { object(env, mc, d.window, &[]) } else { Obj::NULL };
        let is_down = |vk: &i32| {
            let Some(key) = games_key(names::game(), *vk) else { return false };
            if let Some(old) = &self.old {
                return old.is_down(env, key);
            }
            if d.is_down.is_null() {
                !window.is_null() && static_yes(env, d.keyboard, d.is_down_in, &[Arg::L(window), Arg::I(key)])
            } else {
                static_yes(env, d.keyboard, d.is_down, &[Arg::I(key)])
            }
        };
        let now: Vec<i32> = keys.iter().copied().filter(|vk| *vk != 0 && is_down(vk)).collect();
        if !window.is_null() {
            env.delete_local_ref(window);
        }
        let new = now.iter().copied().filter(|vk| !self.down.contains(vk)).collect();
        self.down = now;
        new
    }

    /// The mouse pointer's shape over the menu. The game asks anew with every frame (`graphics`: a `GuiGraphics`), and shows an arrow if nobody says.
    pub fn point(&self, env: &dyn Jni, graphics: Obj, shape: Cursor) {
        let d = &self.ids;
        let shape = match shape {
            Cursor::Arrow => return,
            Cursor::Hand => d.hand,
            Cursor::IBeam => d.text_bar,
            Cursor::Resize => d.sideways,
        };
        if !d.point.is_null() && !shape.is_null() {
            env.call_void_method(graphics, d.point, &[Arg::L(shape)]);
            jni_failed(env);
        }
    }

    /// Asks the game for text while the menu is open.
    pub fn take_text(&mut self, env: &dyn Jni, mc: Obj, open: bool) {
        let d = &self.ids;
        if std::mem::replace(&mut self.takes_text, open) == open || d.text_manager.is_null() {
            return;
        }
        let manager = object(env, mc, d.text_manager, &[]);
        let ask = if open { d.start_text } else { d.stop_text };
        if !manager.is_null() {
            if !ask.is_null() {
                // Whoever has asked is told apart by this object: one that is there for good.
                env.call_void_method(manager, ask, &[Arg::L(mc)]);
                jni_failed(env);
            }
            env.delete_local_ref(manager);
        }
    }

    /// Vigil's own chat in place of the game's, with what is `typed` in it so far (a local reference). Null: this is Vigil's already, or one of
    /// the game's or a mod's that is more than a chat.
    pub fn own_chat(&mut self, env: &dyn Jni, screen: Obj, typed: &[u8]) -> Obj {
        if let Some(chat) = &mut self.old_chat {
            return chat.own(env, screen, typed);
        }
        let (chat, draft) = (self.ids.chat, self.ids.draft);
        if chat.is_null() || draft.is_null() || self.own_chat == Some(Obj::NULL) {
            return Obj::NULL;
        }
        let class = env.get_object_class(screen);
        let the_games = env.is_same_object(class, chat);
        env.delete_local_ref(class);
        if !the_games {
            return Obj::NULL;
        }
        let own = *self.own_chat.get_or_insert_with(|| {
            let native = NATIVE_CHAT.load(Ordering::Acquire);
            let native = Native { name: c"nativeChat", sig: c"(Ljava/lang/String;)Z", fn_ptr: native };
            let loader = globals().inject_class_loader;
            let class = define_class(env, loader, c"VigilChatScreen", VIGIL_CHAT_SCREEN, &[native]);
            if class.is_none() {
                log::write(b"runtime", b"no chat of Vigil's: the server sees /vigil when it is typed");
            }
            class.unwrap_or(Obj::NULL)
        });
        if own.is_null() {
            return Obj::NULL;
        }
        let make = asked(env, own, |env| env.get_method_id(own, c"<init>", c"(Ljava/lang/String;Z)V"));
        let text = env.new_string_utf(typed);
        let is_draft = env.get_boolean_field(screen, draft);
        let new = if make.is_null() { Obj::NULL } else { env.new_object(own, make, &[Arg::L(text), Arg::Z(is_draft)]) };
        env.delete_local_ref(text);
        if jni_failed(env) || new.is_null() {
            self.own_chat = Some(Obj::NULL); // and not again with every frame
            return Obj::NULL;
        }
        new
    }

    /// What `VigilInputScreen.nativeInput` was told, one after the other.
    pub fn told(&self, what: i32, number: i32, modifiers: i32, x: f64, y: f64) -> [Option<Input>; 2] {
        let game = names::game();
        let at = |v: f64, unit: f64| (v * unit) as i32;
        let (px, py) = (at(x, self.unit[0]), at(y, self.unit[1]));
        match what {
            0 | 1 => {
                let vk = windows_key(game, number);
                let (ctrl, shift) = held(game, modifiers);
                let key = (vk != 0).then_some(Input::Key { vk, down: what == 1, ctrl, shift });
                [key, character(vk, ctrl).filter(|_| what == 1).map(Input::Char)]
            }
            2 => [Some(Input::Char(number as u32)), None],
            3 | 4 => {
                // SDL: left, middle, right from 1 on. GLFW: left, right, middle from 0 on.
                let button = if has_sdl(game) { [0, 2, 1].get((number - 1) as usize).copied() } else { Some(number) };
                let button = button.filter(|b| (0..=2).contains(b));
                [button.map(|button| Input::Button { button, down: what == 4, x: px, y: py }), None]
            }
            5 => [Some(Input::Move { x: px, y: py }), None],
            6 => [(y != 0.0).then_some(Input::Wheel(y as f32)), None],
            _ => [None; 2],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::modern::fake::{Fake, V};
    use crate::names::{Named, Naming};

    fn keyboard(naming: Naming) -> (Named<Fake>, Keyboard, Obj, Obj) {
        names::set(naming);
        let java = Named(Fake::new(naming));
        let size = [("getWidth", 1920), ("getHeight", 1080), ("getGuiScaledWidth", 640), ("getGuiScaledHeight", 360)];
        let window = java.0.add("com/mojang/blaze3d/platform/Window", &size.map(|(n, v)| (n, V::I(v))));
        let mc = java.0.add("net/minecraft/client/Minecraft", &[("getWindow", V::L(window))]);
        let mut keyboard = Keyboard::default();
        for _ in 0..2 {
            keyboard.begin(&java, |env, name| env.find_class(name), mc);
        }
        assert_eq!(keyboard.size(&java, mc), Some((1920, 1080)));
        (java, keyboard, mc, window)
    }

    #[test]
    fn every_key_has_one_number_on_each_side() {
        for game in [Game::V1_21_11, Game::V26_3] {
            let mut seen = Vec::new();
            for &(vk, glfw, sdl, count) in KEYS {
                for i in 0..count {
                    let key = if has_sdl(game) { sdl } else { glfw } + i;
                    assert_eq!(windows_key(game, key), vk + i);
                    assert!(!seen.contains(&key), "{key} twice");
                    seen.push(key);
                    // (Both Enter keys are one on Windows.)
                    assert!(games_key(game, vk + i) == Some(key) || vk == 0x0D);
                }
            }
            assert_eq!((windows_key(game, 500), games_key(game, 0), games_key(game, 5)), (0, None, None));
        }
    }

    #[test]
    fn the_screen_tells_what_windows_would_tell() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let key = |vk, down, ctrl, shift| Some(Input::Key { vk, down, ctrl, shift });
        let button = |button, down| Some(Input::Button { button, down, x: 30, y: 63 });
        // V, Escape, Ctrl and Shift; left, right and middle button.
        for (naming, [v, escape, ctrl, shift], buttons) in [
            (Naming::Fabric12111, [86, 256, 2, 1], [0, 1, 2]),
            (Naming::Mojang2612, [86, 256, 2, 1], [0, 1, 2]),
            (Naming::Mojang263, [25, 41, 0x40, 2], [1, 3, 2]),
            (Naming::Mojang2641, [25, 41, 0x80, 1], [1, 3, 2]),
        ] {
            let (_java, k, ..) = keyboard(naming);
            assert_eq!(k.told(1, v, ctrl, 0.0, 0.0), [key(0x56, true, true, false), Some(Input::Char(22))]);
            assert_eq!(k.told(0, v, ctrl, 0.0, 0.0), [key(0x56, false, true, false), None]);
            assert_eq!(k.told(1, v, shift, 0.0, 0.0), [key(0x56, true, false, true), None]);
            assert_eq!(k.told(1, escape, 0, 0.0, 0.0), [key(0x1B, true, false, false), Some(Input::Char(27))]);
            assert_eq!(k.told(1, 999, 0, 0.0, 0.0), [None; 2]);
            assert_eq!(k.told(2, 0xE9, 0, 0.0, 0.0), [Some(Input::Char(0xE9)), None]);
            for (b, number) in buttons.into_iter().enumerate() {
                assert_eq!(k.told(4, number, 0, 10.0, 21.0), [button(b as i32, true), None]);
                assert_eq!(k.told(3, number, 0, 10.0, 21.0), [button(b as i32, false), None]);
            }
            assert_eq!(k.told(4, 7, 0, 10.0, 21.0), [None; 2]);
            assert_eq!(k.told(5, 0, 0, 0.5, 359.9), [Some(Input::Move { x: 1, y: 1079 }), None]);
            assert_eq!(k.told(6, 0, 0, 3.0, -1.0), [Some(Input::Wheel(-1.0)), None]);
            assert_eq!(k.told(6, 0, 0, 3.0, 0.0), [None; 2]);
        }
        names::set(Naming::Readable);
    }

    #[test]
    fn a_key_counts_once_until_it_is_let_go() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (naming, insert) in [(Naming::NeoForge12111, 260), (Naming::Mojang262, 260), (Naming::Mojang264, 73)] {
            let (java, mut k, mc, _) = keyboard(naming);
            let mut next = |held: &[i32]| {
                *java.0.held.borrow_mut() = held.to_vec();
                k.pressed(&java, mc, &[0x2D, 0, 0x70])
            };
            assert_eq!(next(&[]), []);
            assert_eq!(next(&[insert]), [0x2D]);
            assert_eq!(next(&[insert, 7]), []);
            assert_eq!(next(&[]), []);
            assert_eq!(next(&[insert]), [0x2D]);
        }
        names::set(Naming::Readable);
    }

    #[test]
    fn the_pointer_has_the_shape_the_menu_says() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for naming in Naming::READABLE {
            let (java, k, ..) = keyboard(naming);
            let graphics = java.0.add("net/minecraft/client/gui/GuiGraphics", &[]);
            for shape in [Cursor::Arrow, Cursor::Hand, Cursor::IBeam, Cursor::Resize] {
                k.point(&java, graphics, shape);
            }
            let told: Vec<(String, Obj)> = java.0.told.take();
            assert!(told.len() == 3 && told.iter().all(|(name, _)| name == "requestCursor"), "{naming:?}: {told:?}");
            assert_eq!([told[0].1, told[1].1, told[2].1], [k.ids.hand, k.ids.text_bar, k.ids.sideways]);
            assert!(k.ids.hand != k.ids.text_bar && k.ids.text_bar != k.ids.sideways);
        }
        names::set(Naming::Readable);
    }

    #[test]
    fn text_is_asked_for_while_the_menu_is_open() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (java, mut k, mc, _) = keyboard(Naming::Mojang263);
        let manager = java.0.add("com/mojang/blaze3d/platform/TextInputManager", &[]);
        java.0.set(mc, "textInputManager", V::L(manager));
        for open in [false, true, true, false, false] {
            k.take_text(&java, mc, open);
        }
        let told: Vec<String> = java.0.told.borrow().iter().map(|(name, _)| name.clone()).collect();
        assert_eq!(told, ["startTextInput", "stopTextInput"]);
        // Where the game always gives text, nobody is asked.
        let (java, mut k, mc, _) = keyboard(Naming::Mojang262);
        k.take_text(&java, mc, true);
        assert!(java.0.told.borrow().is_empty());
        names::set(Naming::Readable);
    }
}
