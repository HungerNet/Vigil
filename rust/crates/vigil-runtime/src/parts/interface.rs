//! The interface: the menu and what is drawn over the game. It asks Vigil through [`UiHost`], only while a call into it runs.

use super::engine::Handle;
use super::{Failed, Given, Part, View, at_most, crossing_with, library, named_with, once};
use crate::secrets;
use crate::ui_host::UiHost;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Mutex, OnceLock, PoisonError};
use vigil_app::App;
use vigil_app::host::{Action, Query};
use vigil_jni::record::{self, Handles};
use vigil_jni::tape::{Value, tag};
use vigil_jni::taps::{abi as ops, callback as cb};
use vigil_ui::gfx::Color;

/// Longer texts are refused.
const TEXT: usize = 1 << 20;

/// The interface as its host asks for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiState {
    pub frames: u64,
    pub open: bool,
    pub close_finished: bool,
    pub text_input_active: bool,
    /// 0 the arrow, 1 the hand, 2 the text cursor, 3 the one for a size.
    pub cursor: i32,
}

impl Given for UiState {
    const VALUES: usize = 1;
    fn values(&self) -> Vec<Value> {
        let mut b = self.frames.to_le_bytes().to_vec();
        b.extend([self.open, self.close_finished, self.text_input_active].map(u8::from));
        b.push(self.cursor as u8);
        vec![Value::Bytes(b)]
    }
    fn given(values: &[Value]) -> Option<UiState> {
        let b = values.first()?.as_bytes();
        let (frames, &[open, close_finished, text_input_active, cursor]) = b.split_first_chunk::<8>()? else {
            return None;
        };
        Some(UiState {
            frames: u64::from_le_bytes(*frames),
            open: open != 0,
            close_finished: close_finished != 0,
            text_input_active: text_input_active != 0,
            cursor: i32::from(cursor),
        })
    }
}

/// Vigil's answers, as the interface asks for them: each on the tape. A panic in one gives nothing.
struct Answers<'a>(&'a mut dyn UiHost);

impl vigil_app::host::Host for Answers<'_> {
    fn query(&mut self, q: Query, arg: &[u8]) -> Vec<u8> {
        record::begin_with(tag::CALLBACK, cb::UI_QUERY, |_| vec![Value::U64(q as u64), Value::bytes(arg)]);
        let answer = catch_unwind(AssertUnwindSafe(|| self.0.answer(q as u32, arg))).unwrap_or_default();
        if record::active() && secrets::is_in(q) {
            let shown = self.0.values_for_a_tape();
            record::end(tag::CALLBACK, vec![Value::Bytes(shown)]);
        } else {
            record::end_with(tag::CALLBACK, |_| vec![Value::bytes(&answer)]);
        }
        answer
    }
    fn action(&mut self, a: Action, arg: &[u8], number: f64) -> i32 {
        let inputs =
            |_: &mut Handles| vec![Value::U64(a as u64), Value::Bytes(secrets::action(a, arg)), Value::f64(number)];
        record::begin_with(tag::CALLBACK, cb::UI_ACTION, inputs);
        let answer = catch_unwind(AssertUnwindSafe(|| self.0.perform(a as u32, arg, number))).unwrap_or(0);
        record::end(tag::CALLBACK, vec![Value::Int(answer)]);
        answer
    }
}

/// The same while a tape is replayed: the interface does not run, and the tape asks.
fn replayed(host: &mut dyn UiHost, op: u16, inputs: &[Value]) -> Option<Vec<Value>> {
    let kind = inputs.first().map_or(0, Value::as_u64) as u32;
    let arg = inputs.get(1).map_or(&[][..], Value::as_bytes);
    match op {
        cb::UI_QUERY => Some(vec![Value::Bytes(host.answer(kind, arg))]),
        cb::UI_ACTION => Some(vec![Value::Int(host.perform(kind, arg, inputs.get(2).map_or(0.0, Value::as_f64)))]),
        _ => None,
    }
}

/// The interface's fonts when they are not in the program that this code is in.
static FONTS: OnceLock<[&'static [u8]; 4]> = OnceLock::new();

/// Sets the fonts that [`RustUi::create`] takes instead of the program's own (once per process).
pub fn set_fonts(fonts: [&'static [u8]; 4]) {
    let _ = FONTS.set(fonts);
}

fn fonts() -> [&'static [u8]; 4] {
    FONTS.get().copied().unwrap_or_else(|| [201, 202, 203, 204].map(crate::sys::font_resource))
}

/// What the part holds. Nobody but its caller looks at it: the [`Mutex`] around it is never locked, it only says so to the compiler.
struct Interface {
    app: App,
    frames: u64,
    /// Tests: 2 the next input panics, 3 the next command, 4 the next change of the marks.
    panic_next: u32,
}

fn the_only(ui: &mut Mutex<Interface>) -> &mut Interface {
    ui.get_mut().unwrap_or_else(PoisonError::into_inner)
}

impl std::fmt::Debug for Interface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Interface").field("frames", &self.frames).finish_non_exhaustive()
    }
}

impl Interface {
    /// Runs `f`. After a panic the game's OpenGL state is what it was before the frame.
    fn careful<R>(&mut self, f: impl FnOnce(&mut Interface) -> R) -> R {
        catch_unwind(AssertUnwindSafe(|| f(self))).unwrap_or_else(|panic| {
            let _ = catch_unwind(AssertUnwindSafe(|| self.app.abort_frame()));
            resume_unwind(panic)
        })
    }

    /// Tests: whether the fault planted at `place` is due now.
    fn planted(&mut self, place: u32) -> bool {
        let due = self.panic_next == place;
        if due {
            self.panic_next = 0;
        }
        due
    }

    fn input(&mut self, kind: u32, [a, b, c, d]: [i32; 4], f: f64) -> Result<(), String> {
        if self.planted(2) {
            panic!("vigil_rs UI self-test panic in input (expected)");
        }
        match kind {
            1 => self.app.on_mouse_move(a, b),
            2 => self.app.on_mouse_button(a, b != 0, c, d),
            3 => self.app.on_mouse_wheel(f as f32),
            4 => self.app.on_char(a as u32),
            5 => self.app.on_key(a, b != 0, c != 0, d != 0),
            _ => return Err(format!("unknown input kind {kind}")),
        }
        Ok(())
    }

    fn command(&mut self, host: &mut Answers<'_>, kind: u32, args: [&[u8]; 4]) -> Result<(), String> {
        if self.planted(3) {
            panic!("vigil_rs UI self-test panic in a command (expected)");
        }
        for a in args {
            at_most(a, TEXT, "argument")?;
        }
        let text = |i: usize| String::from_utf8_lossy(args[i]);
        let app = &mut self.app;
        match kind {
            1 => app.open(),
            2 => app.request_close(),
            3 => app.force_close(),
            4 => app.acknowledge_closed(),
            5 => app.focus_player(args[0]),
            6 => app.open_to(&text(0), args[1], &text(2), &text(3)),
            7 => app.open_search_with(&text(0)),
            8 => app.preview_option(&text(0)),
            9 => app.show_activation(),
            10 => app.notify(&text(0), &text(1)),
            11 => app.release_graphics(),
            12 => app.set_preview_mode(text(0) == "1"),
            13 => app.records.configure(&text(0)),
            14 => app.initialize(host),
            15 => vigil_app::common::set_epoch_override(text(0).parse::<f64>().map_err(|e| e.to_string())?),
            16 => vigil_app::common::set_fixed_tick_cost(text(0) == "1"),
            17 => app.resume(),
            18 => app.marked = vigil_app::marked::decode(args[0]).map_err(|_| "a bad record of the suspects")?,
            _ => return Err(format!("unknown command {kind}")),
        }
        Ok(())
    }

    fn state(&self) -> UiState {
        use vigil_ui::widgets::Cursor;
        UiState {
            frames: self.frames,
            open: self.app.is_open(),
            close_finished: self.app.close_finished(),
            text_input_active: self.app.text_input_active(),
            cursor: match self.app.cursor() {
                Cursor::Arrow => 0,
                Cursor::Hand => 1,
                Cursor::IBeam => 2,
                Cursor::Resize => 3,
            },
        }
    }
}

/// The interface that Vigil runs. The game's thread that draws calls it.
#[derive(Debug, Default)]
pub struct RustUi {
    part: Part<Mutex<Interface>>,
    failure: String,
    panicked: bool,
}

impl Drop for RustUi {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl RustUi {
    pub fn failure(&self) -> &str {
        &self.failure
    }
    pub fn panicked(&self) -> bool {
        self.panicked
    }
    pub fn exists(&self) -> bool {
        self.part.exists()
    }

    fn check<R>(&mut self, answer: Result<R, Failed>, what: &str) -> Option<R> {
        let failed = match answer {
            Ok(r) => return Some(r),
            Err(f) => f,
        };
        self.panicked = failed.panicked();
        // Asked twice: how long it is, then all of it.
        let why = match self.part.message(ops::UI_MESSAGE, 0).0 {
            0 => String::new(),
            n => format!(" ({})", self.part.message(ops::UI_MESSAGE, n).text()),
        };
        let kind = match failed {
            Failed::Panicked => " panicked",
            Failed::Poisoned => ": the interface is poisoned",
            Failed::Refused => " was refused",
        };
        self.failure = format!("{what}{kind}{why}");
        None
    }

    /// A call into the interface while `host` answers it.
    fn ask<R: Given>(
        &mut self,
        host: &mut dyn UiHost,
        op: u16,
        what: &str,
        inputs: impl Fn(&mut Handles) -> Vec<Value>,
        f: impl FnOnce(&mut Interface, &mut Answers<'_>) -> Result<R, String>,
    ) -> Option<R> {
        if !self.exists() {
            return None;
        }
        let (part, inputs) = (&self.part, named_with(self.part.name, inputs));
        let answer = crossing_with(op, inputs, host, replayed, |host| {
            part.enter(|ui| the_only(ui).careful(|ui| f(ui, &mut Answers(host))))
        });
        self.check(answer, what)
    }

    /// A new interface. Its first command, 14, loads what `host` declares.
    pub fn create(&mut self, host: &mut dyn UiHost) -> bool {
        self.destroy();
        library();
        let fonts = fonts();
        let inputs = || {
            let mut b = vec![1, 1];
            b.extend(fonts.iter().flat_map(|f| (f.len() as u64).to_le_bytes()));
            vec![Value::Bytes(b)]
        };
        let made = self.part.make(ops::UI_NEW, inputs, || {
            if fonts.iter().all(|f| !f.is_empty()) {
                vigil_ui::font::set_font_data(fonts);
            }
            Mutex::new(Interface { app: App::new(), frames: 0, panic_next: 0 })
        });
        let ready = self.check(made, "creating the interface").is_some() && self.command(host, 14, &[]);
        if !ready {
            self.destroy();
        }
        ready
    }

    pub fn destroy(&mut self) {
        self.part.end(ops::UI_FREE);
    }

    /// One frame, with the game's OpenGL context: the menu when it is open, else what is over the game. It reads `engine`; what the user
    /// changed of the marks is done to the engine after it. A panic there is the engine's, not the interface's.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        host: &mut dyn UiHost,
        engine: &View<Handle>,
        generation: u64,
        width: i32,
        height: i32,
        now_ms: f64,
        in_game_hud: bool,
    ) -> bool {
        let inputs = |h: &mut Handles| {
            vec![
                h.obj_arg(engine.name),
                Value::U64(generation),
                Value::Int(width),
                Value::Int(height),
                Value::f64(now_ms),
                Value::U64(u64::from(in_game_hud)),
            ]
        };
        self.ask(host, ops::UI_RENDER, "a frame of the interface", inputs, |ui, host| {
            let edits = engine
                .read(|e| ui.app.render(host, e.map(Handle::engine), generation, width, height, now_ms, in_game_hud));
            record::hide_typing(ui.app.text_input_active());
            ui.frames += 1;
            if !edits.is_empty() {
                let planted = ui.planted(4);
                engine.change(|e| {
                    if planted {
                        panic!("vigil_rs UI self-test panic while applying marks edits (expected)");
                    }
                    vigil_app::state::apply_edits(e.engine_mut(), edits);
                });
            }
            Ok(())
        })
        .is_some()
    }

    /// What came to the window, in its pixels: `kind` 1 the mouse moved (`a`, `b`), 2 a button (`a` which, `b` down, `c`, `d` where),
    /// 3 the wheel (`f`), 4 a character (`a`), 5 a key (`a` which, `b` down, `c` with Ctrl, `d` with Shift).
    #[allow(clippy::too_many_arguments)]
    pub fn input(&mut self, host: &mut dyn UiHost, kind: u32, a: i32, b: i32, c: i32, d: i32, f: f64) -> bool {
        let inputs = |_: &mut Handles| {
            let mut v = vec![Value::U64(u64::from(kind))];
            v.extend([a, b, c, d].map(Value::Int));
            v.push(Value::f64(f));
            v
        };
        self.ask(host, ops::UI_INPUT, "input to the interface", inputs, |ui, _| ui.input(kind, [a, b, c, d], f))
            .is_some()
    }

    /// A command: 1 open, 2 close, 3 close at once, 4 it is closed, 5 to a player (key), 6 open at (page, player's key, tab, section),
    /// 7 open the search (with a text), 8 an option of the preview, 9 say that Vigil runs, 10 a notice (title, text), 11 let go of the graphics,
    /// 12 the preview's kind of picture, 13 the folder for records, 14 start, 15 and 16 the preview's clock and cost, 17 go on after a new start,
    /// 18 the suspects. Texts that are missing are empty.
    pub fn command(&mut self, host: &mut dyn UiHost, kind: u32, args: &[&[u8]]) -> bool {
        let args = [0, 1, 2, 3].map(|i| args.get(i).copied().unwrap_or_default());
        let inputs = |_: &mut Handles| {
            let mut v = vec![Value::U64(u64::from(kind))];
            v.extend(args.map(Value::bytes));
            v
        };
        self.ask(host, ops::UI_COMMAND, "a command to the interface", inputs, |ui, host| ui.command(host, kind, args))
            .is_some()
    }

    pub fn state(&mut self, host: &mut dyn UiHost) -> Option<UiState> {
        self.ask(host, ops::UI_STATE, "the interface's state", |_| vec![], |ui, _| Ok(ui.state()))
    }

    /// Tests: what the interface shows, as text.
    pub fn trace(&mut self, host: &mut dyn UiHost, engine: &View<Handle>, kind: u32, arg: &[u8]) -> Vec<u8> {
        let inputs = |h: &mut Handles| vec![h.obj_arg(engine.name), Value::U64(u64::from(kind)), Value::bytes(arg)];
        self.ask(host, ops::UI_TRACE, "a trace of the interface", inputs, |ui, host| {
            let arg = String::from_utf8_lossy(at_most(arg, TEXT, "argument")?);
            Ok(engine.read(|e| ui.app.trace(host, e.map(Handle::engine), kind, &arg)).into_bytes())
        })
        .unwrap_or_default()
    }

    /// Tests: the next frame (1), input (2), command (3) or change of the marks (4) panics.
    pub fn selftest_panic(&mut self, place: u32) -> bool {
        let inputs = || vec![Value::U64(u64::from(place))];
        let answer = self.part.call(ops::UI_SELFTEST_PANIC, inputs, |ui| {
            let ui = the_only(ui);
            match place {
                1 => ui.app.test_panic_in_frame = true,
                2..=4 => ui.panic_next = place,
                _ => return Err(format!("no place {place}")),
            }
            Ok(())
        });
        answer.is_ok()
    }
}

/// The severity's and the verdict's colour for a confidence, each 0xRRGGBB, as the theme has them now.
pub fn theme_highlight(confidence: f32) -> Option<(u32, u32)> {
    let colors = || {
        if !confidence.is_finite() {
            return Err("no confidence".into());
        }
        let t = vigil_ui::theme::theme();
        Ok((rgb(&t.severity(confidence)), rgb(&t.verdict)))
    };
    once(ops::THEME_HIGHLIGHT, || vec![Value::f32(confidence)], colors).ok()
}

fn rgb(c: &Color) -> u32 {
    let part = |v: f32| ((v * 255.0 + 0.5) as i32) as u32 & 0xFF;
    part(c.r) << 16 | part(c.g) << 8 | part(c.b)
}
