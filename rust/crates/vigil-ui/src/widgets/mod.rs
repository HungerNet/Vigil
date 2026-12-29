//! The immediate-mode widget toolkit with retained animation state: input, hot and active controls, springs and values,
//! tooltips, overlays, keyboard focus (order, ring, activation) and numeric entry. What is drawn with it is in the parts:
//! `shapes`, `controls`, `scroll`, and `text` for what they say.

mod controls;
mod scroll;
mod shapes;
#[cfg(test)]
mod tests;
mod text;

use crate::anim::{Spring, approach, motion};
use crate::cpp::{clampd, clampf, maxf, minf};
use crate::font::{Align, Cut, Fonts, Layer, TextStyle, type_};
use crate::gfx::{Color, Rect, Renderer};
use crate::sound::Sound;
use crate::theme::{Theme, theme};
pub use controls::{
    ButtonKind, button, button_width, dropdown, icon_button, info_icon, keybind, number_box, segmented, slider, tabs,
    text_field, toggle,
};
pub use scroll::{begin_scroll, end_scroll, scroll_to, scroll_to_flash};
pub use shapes::{
    card, chip, chip_width, confidence_ring, divider, empty_state, keycap, keycap_width, meter, section_header,
    status_dot,
};
use std::collections::HashMap;
pub use text::{format_clock, format_duration, format_number, key_name, next_focus_index, parse_number_input};

pub type Id = u64;

pub fn hash_id(s: &str) -> Id {
    hash_id_seed(s, 1_469_598_103_934_665_603)
}

pub fn hash_id_seed(s: &str, seed: Id) -> Id {
    hash_bytes_seed(s.as_bytes(), seed)
}

/// `hash_id` over bytes (player keys and names are bytes).
pub fn hash_bytes(s: &[u8]) -> Id {
    hash_bytes_seed(s, 1_469_598_103_934_665_603)
}

pub fn hash_bytes_seed(s: &[u8], seed: Id) -> Id {
    let mut h = seed;
    for &c in s {
        h ^= u64::from(c);
        h = h.wrapping_mul(1_099_511_628_211);
    }
    h
}

pub fn mix_id(a: Id, b: Id) -> Id {
    a ^ (b.wrapping_add(0x9E37_79B9_7F4A_7C15).wrapping_add(a << 6).wrapping_add(a >> 2))
}

// Virtual-key codes the toolkit reads.
pub mod vk {
    pub const BACK: i32 = 0x08;
    pub const TAB: i32 = 0x09;
    pub const RETURN: i32 = 0x0D;
    pub const SHIFT: i32 = 0x10;
    pub const CONTROL: i32 = 0x11;
    pub const MENU: i32 = 0x12;
    pub const ESCAPE: i32 = 0x1B;
    pub const SPACE: i32 = 0x20;
    pub const PRIOR: i32 = 0x21;
    pub const NEXT: i32 = 0x22;
    pub const END: i32 = 0x23;
    pub const HOME: i32 = 0x24;
    pub const LEFT: i32 = 0x25;
    pub const UP: i32 = 0x26;
    pub const RIGHT: i32 = 0x27;
    pub const DOWN: i32 = 0x28;
    pub const INSERT: i32 = 0x2D;
    pub const DELETE: i32 = 0x2E;
    pub const XBUTTON1: i32 = 0x05;
    pub const XBUTTON2: i32 = 0x06;
    pub const F1: i32 = 0x70;
    pub const F24: i32 = 0x87;
    pub const LSHIFT: i32 = 0xA0;
    pub const RSHIFT: i32 = 0xA1;
    pub const LCONTROL: i32 = 0xA2;
    pub const RCONTROL: i32 = 0xA3;
    pub const LMENU: i32 = 0xA4;
    pub const RMENU: i32 = 0xA5;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Arrow,
    Hand,
    IBeam,
    Resize,
}

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub vk: i32,
    pub down: bool,
    pub ctrl: bool,
    pub shift: bool,
}

#[derive(Clone, Debug)]
pub struct InputState {
    pub mx: f32,
    pub my: f32,
    pub down: [bool; 3],
    pub pressed: [bool; 3],
    pub released: [bool; 3],
    pub wheel: f32,
    pub chars: Vec<u32>,
    pub keys: Vec<Key>,
}

impl Default for InputState {
    fn default() -> InputState {
        InputState {
            mx: -1e5,
            my: -1e5,
            down: [false; 3],
            pressed: [false; 3],
            released: [false; 3],
            wheel: 0.0,
            chars: Vec::new(),
            keys: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Tip {
    id: Id,
    text: String,
    anchor: Rect,
    since: f64,
    alpha: f32,
    requested: bool,
}

#[derive(Clone, Copy, Debug)]
struct Focusable {
    id: Id,
    rc: Rect,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollState {
    pub pos: Spring,
    pub target: f32,
    pub content: f32,
    pub view: f32,
}

type Overlay = Box<dyn FnOnce(&mut Ui) + Send>;

/// The toolkit's context (`Ui`).
pub struct Ui {
    pub r: Renderer,
    pub fonts: Fonts,
    pub input: InputState,
    pub time: f64,
    pub dt: f32,
    pub cursor: Cursor,
    pub hot: Id,
    pub active: Id,
    pub focus: Id,
    pub capture_key: Id,
    pub popup: Id,
    pub popup_rect: Rect,
    pub drawing_overlay: bool,
    /// Whether tooltips show shortened texts: only where there is a mouse.
    pub cut_text: bool,
    overlays: Vec<Overlay>,
    pub modal: bool,
    /// What is drawn now can be seen, but not used: neither the mouse nor the keyboard reaches it.
    pub disabled: bool,
    pub flash_key: String,
    pub flash_at: f64,
    pub flash_y: f32,
    pub kb_focus: Id,
    pub focus_visible: bool,
    pub focus_ring_always: bool,
    pub key_activated: Id,
    pub editing_number: Id,
    pub edit_text: String,
    pub edit_shake_at: f64,
    tip: Tip,
    springs: HashMap<Id, Spring>,
    values: HashMap<Id, f32>,
    focusables: Vec<Focusable>,
    scroll_stack: Vec<Id>,
    focus_rect: Rect,
    focus_drawn: bool,
    focus_missing_frames: i32,
    scroll_focus_into_view: bool,
    ring_alpha: f32,
    scroll_states: HashMap<Id, ScrollState>,
    /// What the user's hand did in this frame, to be heard. Whoever draws the frame takes it.
    pub heard: Option<Sound>,
}

impl std::fmt::Debug for Ui {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ui").field("time", &self.time).field("kb_focus", &self.kb_focus).finish_non_exhaustive()
    }
}

impl Default for Ui {
    fn default() -> Ui {
        Ui::new()
    }
}

impl Ui {
    pub fn new() -> Ui {
        Ui {
            r: Renderer::new(),
            fonts: Fonts::new(),
            input: InputState::default(),
            time: 0.0,
            dt: 1.0 / 60.0,
            cursor: Cursor::Arrow,
            hot: 0,
            active: 0,
            focus: 0,
            capture_key: 0,
            popup: 0,
            popup_rect: Rect::default(),
            drawing_overlay: false,
            cut_text: true,
            overlays: Vec::new(),
            modal: false,
            disabled: false,
            flash_key: String::new(),
            flash_at: -10.0,
            flash_y: -1.0,
            kb_focus: 0,
            focus_visible: false,
            focus_ring_always: false,
            key_activated: 0,
            editing_number: 0,
            edit_text: String::new(),
            edit_shake_at: -10.0,
            tip: Tip::default(),
            springs: HashMap::new(),
            values: HashMap::new(),
            focusables: Vec::new(),
            scroll_stack: Vec::new(),
            focus_rect: Rect::default(),
            focus_drawn: false,
            focus_missing_frames: 0,
            scroll_focus_into_view: false,
            ring_alpha: 0.0,
            scroll_states: HashMap::new(),
            heard: None,
        }
    }

    pub fn th(&self) -> Theme {
        theme()
    }

    pub fn begin_frame(&mut self, now_seconds: f64) {
        self.dt = clampd(now_seconds - self.time, 0.0, 0.1) as f32;
        if self.time == 0.0 {
            self.dt = 1.0 / 60.0;
        }
        self.time = now_seconds;
        self.cursor = Cursor::Arrow;
        self.hot = 0;
        self.overlays.clear();
        self.tip.requested = false;
        self.flash_y = -1.0;
        self.focusables.clear();
        self.scroll_stack.clear();
        self.focus_drawn = false;
        self.key_activated = 0;
        self.fonts.note_cuts();
        if self.input.pressed[0] || self.input.pressed[1] {
            self.focus_visible = false;
        }
    }

    pub fn end_frame(&mut self) {
        self.draw_over(true);
        let overlays = std::mem::take(&mut self.overlays);
        for f in overlays {
            f(self);
        }
        self.draw_over(false);
        if self.kb_focus != 0 && !self.focus_drawn {
            self.focus_missing_frames += 1;
            if self.focus_missing_frames > 6 {
                self.kb_focus = 0;
            }
        } else {
            self.focus_missing_frames = 0;
        }
        self.draw_focus_ring();
        self.show_cut_text();
        self.draw_tooltip();
        if !self.input.down[0] {
            self.active = 0;
        }
        for i in 0..3 {
            self.input.pressed[i] = false;
            self.input.released[i] = false;
        }
        self.input.wheel = 0.0;
        self.input.chars.clear();
        self.input.keys.clear();
    }

    /// What is drawn from now on lies over the page (an open list, a window), or no longer.
    pub fn draw_over(&mut self, over: bool) {
        self.drawing_overlay = over;
        self.fonts.layer = if over { Layer::Over } else { Layer::Page };
    }

    /// What is drawn from now on lies behind the search or the introduction, out of the mouse's reach, or no longer.
    pub fn draw_behind(&mut self, behind: bool) {
        self.modal = behind;
        self.fonts.layer = if behind { Layer::Behind } else { Layer::Page };
    }

    /// A tooltip shows a shortened text in full, whichever page drew it: under the mouse, or in the focused control. A tooltip that the
    /// page itself asked for comes after it.
    fn show_cut_text(&mut self) {
        if !self.cut_text {
            return;
        }
        let (mx, my) = (self.input.mx, self.input.my);
        let popup = self.popup != 0 && self.popup_rect.contains(mx, my);
        let reached = |c: &&Cut| c.layer == Layer::Over || (c.layer == Layer::Page && !popup);
        let cuts = self.fonts.cuts();
        let mut found: Vec<&Cut> =
            cuts.iter().rev().filter(reached).filter(|c| c.rc.inset(-3.0).contains(mx, my)).take(1).collect();
        if found.is_empty() && self.focus_visible && self.focus_drawn && !self.modal {
            let focus = self.focus_rect;
            found = cuts.iter().filter(|c| c.layer != Layer::Behind && focus.contains(c.rc.cx(), c.rc.cy())).collect();
        }
        let Some(first) = found.first() else { return };
        let mut all: Vec<&str> = Vec::new();
        for c in &found {
            if !all.contains(&c.text.as_str()) {
                all.push(&c.text);
            }
        }
        let (text, anchor) = (all.join("\n"), first.rc);
        if self.tip.requested {
            if !self.tip.text.contains(&text) {
                self.tip.text = format!("{text}\n{}", self.tip.text);
            }
            return;
        }
        let id = hash_id_seed(&text, hash_id("cut"));
        if self.tip.id != id {
            self.tip = Tip { id, since: self.time, ..Tip::default() };
        }
        self.tip.text = text;
        self.tip.anchor = anchor;
        self.tip.requested = true;
    }

    pub fn add_overlay(&mut self, f: impl FnOnce(&mut Ui) + Send + 'static) {
        self.overlays.push(Box::new(f));
    }

    pub fn move_focus(&mut self, direction: i32) -> bool {
        if self.focusables.is_empty() {
            return false;
        }
        let current = self.focusables.iter().position(|f| f.id == self.kb_focus).map_or(-1, |i| i as i32);
        let next = next_focus_index(current, self.focusables.len() as i32, direction);
        if next < 0 {
            return false;
        }
        let f = self.focusables[next as usize];
        self.kb_focus = f.id;
        self.focus_rect = f.rc;
        self.focus_drawn = true;
        self.focus_missing_frames = 0;
        self.focus_visible = true;
        self.scroll_focus_into_view = true;
        if self.focus != 0 && self.focus != self.kb_focus {
            self.focus = 0;
        }
        true
    }

    /// The controls of the last frame in focus order, with their screen rectangles (keyboard traces).
    pub fn focus_order(&self) -> Vec<(Id, Rect)> {
        self.focusables.iter().map(|f| (f.id, f.rc)).collect()
    }

    /// The focused control's screen rectangle in the last frame.
    pub fn focus_rect(&self) -> Rect {
        self.focus_rect
    }

    pub fn focusable_count(&self) -> usize {
        self.focusables.len()
    }

    fn draw_focus_ring(&mut self) {
        let show = self.focus_drawn && (self.focus_visible || self.focus_ring_always);
        self.ring_alpha =
            approach(self.ring_alpha, if show { 1.0 } else { 0.0 }, if show { 22.0 } else { 30.0 }, self.dt);
        if !show || self.ring_alpha < 0.02 {
            return;
        }
        let t = self.th();
        let rc = self.focus_rect.inset(-3.0);
        let rad = minf(12.0, minf(rc.w, rc.h) * 0.5);
        let (w, h) = (self.r.width(), self.r.height());
        self.r.push_clip(Rect::new(0.0, 0.0, w, h));
        let (ox, oy) = (self.r.offset_x(), self.r.offset_y());
        self.r.push_offset(-ox, -oy);
        self.r.round_rect_stroke(rc.inset(-2.0), rad + 2.0, 3.0, t.accent.with_alpha(0.18 * self.ring_alpha));
        self.r.round_rect_stroke(rc, rad, 2.0, t.accent.with_alpha(0.95 * self.ring_alpha));
        self.r.pop_offset();
        self.r.pop_clip();
    }

    pub fn focused(&self, id: Id) -> bool {
        self.kb_focus == id
    }
    pub fn keyboard_focused(&self, id: Id) -> bool {
        self.kb_focus == id && (self.focus_visible || self.focus_ring_always)
    }
    pub fn set_keyboard_focus(&mut self, id: Id) {
        self.kb_focus = id;
        self.focus_visible = true;
        self.scroll_focus_into_view = true;
    }
    pub fn push_scroll_region(&mut self, id: Id) {
        self.scroll_stack.push(id);
    }
    pub fn pop_scroll_region(&mut self) {
        self.scroll_stack.pop();
    }

    pub fn hover(&self, rc: &Rect) -> bool {
        if self.modal || self.disabled {
            return false;
        }
        let (mx, my) = (self.input.mx - self.r.offset_x(), self.input.my - self.r.offset_y());
        if !rc.contains(mx, my) {
            return false;
        }
        let clip = self.r.clip();
        if !clip.contains(self.input.mx, self.input.my) {
            return false;
        }
        if self.popup != 0 && !self.drawing_overlay && self.popup_rect.contains(self.input.mx, self.input.my) {
            return false;
        }
        true
    }

    pub fn hover_raw(&self, rc: &Rect) -> bool {
        rc.contains(self.input.mx - self.r.offset_x(), self.input.my - self.r.offset_y())
    }

    /// Standard press/release behavior: (clicked, hovered, held). Clicked on release over the control,
    /// or on Enter/Space while focused.
    pub fn pressable(&mut self, id: Id, rc: &Rect) -> (bool, bool, bool) {
        if self.disabled {
            return (false, false, false);
        }
        let h = self.hover(rc);
        if h {
            self.hot = id;
            self.cursor = Cursor::Hand;
        }
        if h && self.input.pressed[0] {
            self.active = id;
            self.kb_focus = id;
        }
        let mut clicked = self.active == id && self.input.released[0] && h;
        if !self.modal {
            let screen = rc.offset(self.r.offset_x(), self.r.offset_y());
            self.focusables.push(Focusable { id, rc: screen });
            if self.kb_focus == id {
                self.focus_rect = screen;
                self.focus_drawn = true;
                if self.scroll_focus_into_view && !self.scroll_stack.is_empty() {
                    self.scroll_focus_into_view = false;
                    let top = *self.scroll_stack.last().expect("scroll region");
                    let clip = self.r.clip();
                    let st = self.scroll_states.entry(top).or_default();
                    if screen.y < clip.y + 8.0 {
                        st.target -= clip.y + 8.0 - screen.y;
                    } else if screen.b() > clip.b() - 8.0 {
                        st.target += screen.b() - clip.b() + 8.0;
                    }
                } else if self.scroll_focus_into_view {
                    self.scroll_focus_into_view = false;
                }
                if self.capture_key == 0
                    && self.focus != id
                    && (self.consume_key(vk::RETURN).is_some() || self.consume_key(vk::SPACE).is_some())
                {
                    clicked = true;
                    self.key_activated = id;
                    self.focus_visible = true;
                }
            }
        }
        if clicked {
            self.heard = Some(Sound::Click);
        }
        let hovered = h || (self.kb_focus == id && self.focus_visible && !self.modal);
        let held = self.active == id && self.input.down[0];
        (clicked, hovered, held)
    }

    /// Takes the first press of `vk` this frame: Some((ctrl, shift)).
    pub fn consume_key(&mut self, vk: i32) -> Option<(bool, bool)> {
        let at = self.input.keys.iter().position(|k| k.down && k.vk == vk)?;
        let k = self.input.keys.remove(at);
        Some((k.ctrl, k.shift))
    }

    pub fn spring(&mut self, id: Id) -> &mut Spring {
        self.springs.entry(id).or_default()
    }

    pub fn snap_springs(&mut self) {
        for s in self.springs.values_mut() {
            s.initialized = false;
        }
    }

    pub fn value(&mut self, id: Id, init: f32) -> &mut f32 {
        self.values.entry(id).or_insert(init)
    }

    pub fn anim(&mut self, id: Id, target: f32, rate: f32) -> f32 {
        let dt = self.dt;
        let v = self.values.entry(id).or_insert(target);
        *v = approach(*v, target, rate, dt);
        *v
    }

    pub fn spring_to(&mut self, id: Id, target: f32, stiffness: f32, damping: f32) -> f32 {
        let dt = self.dt;
        self.springs.entry(id).or_default().step(target, dt, stiffness, damping)
    }

    pub fn tooltip(&mut self, id: Id, anchor: &Rect, text: String) {
        if text.is_empty() {
            return;
        }
        let mut show = self.hover(anchor);
        if !show && self.focus_visible && self.focus_drawn && !self.modal {
            let a = anchor.offset(self.r.offset_x(), self.r.offset_y());
            show = a.contains(self.focus_rect.cx(), self.focus_rect.cy());
        }
        if !show {
            return;
        }
        if self.tip.id != id {
            self.tip.id = id;
            self.tip.since = self.time;
            self.tip.alpha = 0.0;
        }
        self.tip.text = text;
        self.tip.anchor = anchor.offset(self.r.offset_x(), self.r.offset_y());
        self.tip.requested = true;
    }

    fn draw_tooltip(&mut self) {
        let show = self.tip.requested && self.time - self.tip.since > f64::from(motion::TOOLTIP_DELAY);
        let rate = if show { 3.0 / motion::TOOLTIP_IN } else { 3.0 / motion::TOOLTIP_OUT };
        self.tip.alpha = approach(self.tip.alpha, if show { 1.0 } else { 0.0 }, rate, self.dt);
        if !self.tip.requested && self.tip.alpha < 0.02 {
            self.tip.id = 0;
            return;
        }
        if self.tip.alpha < 0.01 {
            return;
        }
        let t = self.th();
        let max_w = 300.0f32;
        let text = self.tip.text.clone();
        let lines = self.fonts.wrap(&type_::SMALL, &text, max_w - 24.0);
        let mut w = 0f32;
        for l in &lines {
            w = maxf(w, self.fonts.width(&type_::SMALL, l));
        }
        w += 24.0;
        let lh = self.fonts.line_height(&type_::SMALL) + 3.0;
        let h = lines.len() as f32 * lh + 17.0;
        let anchor = self.tip.anchor;
        let mut x = anchor.cx() - w * 0.5;
        let mut y = anchor.b() + 8.0;
        let mut above = false;
        if y + h > self.r.height() - 8.0 {
            y = anchor.y - h - 8.0;
            above = true;
        }
        x = clampf(x, 8.0, maxf(8.0, self.r.width() - w - 8.0));
        let rise = (1.0 - self.tip.alpha) * motion::travel(4.0) * if above { -1.0 } else { 1.0 };
        let (rw, rh) = (self.r.width(), self.r.height());
        self.r.push_clip(Rect::new(0.0, 0.0, rw, rh));
        self.r.push_alpha(self.tip.alpha);
        let bx = Rect::new(x, y + rise, w, h);
        self.r.shadow(bx, 10.0, 18.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.16 } else { 0.45 }), 6.0, 0.0);
        self.r.round_rect(bx, 10.0, if t.light { Color::rgb(0x1A1F2B) } else { t.surface_raised.lighter(0.04) });
        self.r.round_rect_stroke(
            bx,
            10.0,
            1.0,
            if t.light { Color::new(1.0, 1.0, 1.0, 0.06) } else { t.border_strong },
        );
        let mut ty = bx.y + 9.0;
        let tc = if t.light { Color::rgb(0xEEF1F6) } else { t.text };
        for l in &lines {
            self.fonts.draw(&mut self.r, &type_::SMALL, bx.x + 12.0, ty, l, tc, Align::Left, 0.0);
            ty += lh;
        }
        self.r.pop_alpha();
        self.r.pop_clip();
    }

    /// Draws text (a shorthand for `ui.fonts.draw(ui.r, …)`).
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, s: &TextStyle, x: f32, y: f32, text: &str, c: Color, align: Align, max_width: f32) -> f32 {
        self.fonts.draw(&mut self.r, s, x, y, text, c, align, max_width)
    }

    pub fn scroll_state(&mut self, id: Id) -> &mut ScrollState {
        self.scroll_states.entry(id).or_default()
    }
}
