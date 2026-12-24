//! `src/ui/widgets.*` (removed in P7C-1): the immediate-mode widget toolkit with retained animation state — input, hot and
//! active controls, springs and values, tooltips, overlays, keyboard focus (order, ring, activation),
//! numeric entry, drawing helpers, controls and scrolling. The registry-bound rows (`settingRow`,
//! `settingRowHeight`, `keyConflict`, `formatSettingValue`) and `copyToClipboard` stay C++ until the
//! pages move (P7B_PLAN.md D5).

#[cfg(test)]
mod tests;

use crate::anim::{Spring, approach, ease, motion, motion_level};
use crate::cpp::{clampd, clampf, clampi, format_fixed, maxd, maxf, minf};
use crate::font::{Align, Cut, Fonts, Layer, TextStyle, type_};
use crate::gfx::{Color, Rect, Renderer};
use crate::icons::{Icon, draw_icon};
use crate::theme::{Theme, theme};
use std::collections::HashMap;

pub type Id = u64;

pub fn hash_id(s: &str) -> Id {
    hash_id_seed(s, 1_469_598_103_934_665_603)
}

pub fn hash_id_seed(s: &str, seed: Id) -> Id {
    hash_bytes_seed(s.as_bytes(), seed)
}

/// `hashId` over bytes (player keys and names are bytes, as in C++).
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

type Overlay = Box<dyn FnOnce(&mut Ui)>;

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

    pub fn add_overlay(&mut self, f: impl FnOnce(&mut Ui) + 'static) {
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
        if self.modal {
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

// ── Pure helpers ─────────────────────────────────────────────────────────────────────────────

/// The longest prefix `strtod` reads from `s` (MSVC's: decimal and hexadecimal floating point,
/// infinities and NaNs, an optional sign), its value and its length; None when there is no number.
fn strtod_prefix(s: &[u8]) -> Option<(f64, usize)> {
    let mut i = 0usize;
    let neg = match s.first() {
        Some(b'+') => {
            i = 1;
            false
        }
        Some(b'-') => {
            i = 1;
            true
        }
        _ => false,
    };
    let rest = &s[i..];
    let lower: Vec<u8> = rest.iter().take(8).map(|c| c.to_ascii_lowercase()).collect();
    let sign = if neg { -1.0 } else { 1.0 };
    if lower.starts_with(b"infinity") {
        return Some((sign * f64::INFINITY, i + 8));
    }
    if lower.starts_with(b"inf") {
        return Some((sign * f64::INFINITY, i + 3));
    }
    if lower.starts_with(b"nan") {
        let mut n = i + 3;
        if s.get(n) == Some(&b'(') {
            let mut k = n + 1;
            while k < s.len() && (s[k].is_ascii_alphanumeric() || s[k] == b'_') {
                k += 1;
            }
            if s.get(k) == Some(&b')') {
                n = k + 1;
            }
        }
        return Some((f64::NAN, n));
    }
    // Hexadecimal: 0x digits [. digits] [p exponent].
    if lower.len() >= 2 && lower[0] == b'0' && lower[1] == b'x' {
        let mut k = i + 2;
        let mut mant = 0f64;
        let mut digits = 0;
        let mut exp = 0i32;
        while k < s.len() && s[k].is_ascii_hexdigit() {
            mant = mant * 16.0 + f64::from((s[k] as char).to_digit(16).expect("hex digit"));
            digits += 1;
            k += 1;
        }
        if k < s.len() && s[k] == b'.' {
            k += 1;
            while k < s.len() && s[k].is_ascii_hexdigit() {
                mant = mant * 16.0 + f64::from((s[k] as char).to_digit(16).expect("hex digit"));
                exp -= 4;
                digits += 1;
                k += 1;
            }
        }
        if digits == 0 {
            // "0x" with no digits: strtod reads the "0".
            return Some((sign * 0.0, i + 1));
        }
        if k < s.len() && (s[k] == b'p' || s[k] == b'P') {
            let mut e = k + 1;
            let eneg = s.get(e) == Some(&b'-');
            if s.get(e) == Some(&b'+') || eneg {
                e += 1;
            }
            let start = e;
            let mut ev = 0i32;
            while e < s.len() && s[e].is_ascii_digit() {
                ev = ev.saturating_mul(10).saturating_add(i32::from(s[e] - b'0'));
                e += 1;
            }
            if e > start {
                exp = exp.saturating_add(if eneg { -ev } else { ev });
                k = e;
            }
        }
        return Some((sign * mant * 2f64.powi(exp), k));
    }
    // Decimal: digits [. digits] [e exponent], at least one digit.
    let mut k = i;
    let mut digits = 0;
    while k < s.len() && s[k].is_ascii_digit() {
        k += 1;
        digits += 1;
    }
    if k < s.len() && s[k] == b'.' {
        k += 1;
        while k < s.len() && s[k].is_ascii_digit() {
            k += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if k < s.len() && (s[k] == b'e' || s[k] == b'E') {
        let mut e = k + 1;
        if e < s.len() && (s[e] == b'+' || s[e] == b'-') {
            e += 1;
        }
        let start = e;
        while e < s.len() && s[e].is_ascii_digit() {
            e += 1;
        }
        if e > start {
            k = e;
        }
    }
    let text = std::str::from_utf8(&s[..k]).ok()?;
    let v: f64 = text.parse().ok()?;
    Some((v, k))
}

/// Parses a typed number ("1.25", "1,25", "0.40 b/tick", "75%", "1.2x"), clamps it to [min, max] and
/// snaps it to `step` (0 = continuous). None when the text holds no number.
pub fn parse_number_input(text: &str, min: f64, max: f64, step: f64) -> Option<f64> {
    let mut s: Vec<u8> = text.bytes().map(|c| if c == b',' { b'.' } else { c }).collect();
    let b = s.iter().position(|&c| c != b' ' && c != b'\t').unwrap_or(s.len());
    s.drain(..b);
    if s.is_empty() {
        return None;
    }
    let (v, end) = strtod_prefix(&s)?;
    if !v.is_finite() {
        return None;
    }
    // Anything after the number may be a unit ("b/tick", "%", "x"), but not more digits.
    if s[end..].iter().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut x = v;
    if step > 0.0 {
        x = min + ((x - min) / step).round() * step;
    }
    Some(clampd(x, min, max))
}

/// Index of the control that receives focus moving `direction` from `current` through `count`
/// controls (wraps; −1 current = start from the edge). −1 when `count` is 0.
pub fn next_focus_index(current: i32, count: i32, direction: i32) -> i32 {
    if count <= 0 {
        return -1;
    }
    if current < 0 || current >= count {
        return if direction >= 0 { 0 } else { count - 1 };
    }
    ((current + if direction >= 0 { 1 } else { -1 }) % count + count) % count
}

// ── Formatting ───────────────────────────────────────────────────────────────────────────────

pub fn format_number(v: f64, decimals: i32) -> String {
    format_fixed(v, decimals)
}

pub fn format_duration(seconds: f64) -> String {
    let s = maxd(0.0, seconds) as i64;
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{}h {:02}m", s / 3600, (s / 60) % 60)
    }
}

pub fn format_clock(seconds: f64) -> String {
    let s = maxd(0.0, seconds) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn key_name(k: i32) -> String {
    let fixed = match k {
        vk::RSHIFT => "Right Shift",
        vk::LSHIFT => "Left Shift",
        vk::RCONTROL => "Right Ctrl",
        vk::LCONTROL => "Left Ctrl",
        vk::RMENU => "Right Alt",
        vk::LMENU => "Left Alt",
        vk::INSERT => "Insert",
        vk::DELETE => "Delete",
        vk::HOME => "Home",
        vk::END => "End",
        vk::PRIOR => "Page Up",
        vk::NEXT => "Page Down",
        vk::UP => "Up",
        vk::DOWN => "Down",
        vk::LEFT => "Left",
        vk::RIGHT => "Right",
        vk::XBUTTON1 => "Mouse 4",
        vk::XBUTTON2 => "Mouse 5",
        0 => "None",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_string();
    }
    if (vk::F1..=vk::F24).contains(&k) {
        return format!("F{}", k - vk::F1 + 1);
    }
    crate::sys::key_name_text(k).unwrap_or_else(|| format!("Key {k}"))
}

// ── Drawing helpers ──────────────────────────────────────────────────────────────────────────

pub fn card(ui: &mut Ui, rc: Rect, raised: bool, radius: f32) {
    let t = ui.th();
    let rad = if radius >= 0.0 { radius } else { t.radius_card };
    if t.shadow_strength > 0.0 {
        ui.r.shadow(
            rc,
            rad,
            if raised { 28.0 } else { 16.0 },
            Color::new(0.0, 0.0, 0.0, (if t.light { 0.08 } else { 0.28 }) * t.shadow_strength),
            if raised { 10.0 } else { 4.0 },
            0.0,
        );
    }
    let base = if raised { t.surface_raised } else { t.surface };
    ui.r.round_rect_gradient(rc, rad, base.lighter(if t.light { 0.0 } else { 0.015 }), base);
    ui.r.round_rect_stroke(rc, rad, 1.0, t.border);
    if t.highlight.a > 0.0 {
        ui.r.push_clip(Rect::new(rc.x, rc.y, rc.w, 2.0));
        ui.r.round_rect_stroke(rc, rad, 1.0, t.highlight);
        ui.r.pop_clip();
    }
}

pub fn divider(ui: &mut Ui, x0: f32, x1: f32, y: f32) {
    let c = ui.th().divider;
    ui.r.rect(Rect::new(x0, y, x1 - x0, 1.0), c);
}

pub fn section_header(ui: &mut Ui, x: f32, y: f32, title: &str, subtitle: &str) {
    let t = ui.th();
    ui.text(&type_::OVERLINE, x, y, title, t.text_faint, Align::Left, 0.0);
    if !subtitle.is_empty() {
        let w = ui.fonts.width(&type_::OVERLINE, title);
        ui.text(&type_::CAPTION, x + w + 10.0, y - 1.0, subtitle, t.text_faint.alpha(0.8), Align::Left, 0.0);
    }
}

pub fn chip_width(ui: &mut Ui, text: &str) -> f32 {
    ui.fonts.width(&type_::CAPTION, text) + 18.0
}

pub fn chip(ui: &mut Ui, rc: Rect, text: &str, c: Color, filled: bool) {
    let t = ui.th();
    ui.r.round_rect(rc, rc.h * 0.5, if filled { c } else { c.with_alpha(if t.light { 0.12 } else { 0.14 }) });
    let tc = if filled {
        t.text_on_accent
    } else if t.light {
        c.darker(0.15)
    } else {
        c.lighter(0.12)
    };
    let lh = ui.fonts.line_height(&type_::CAPTION);
    ui.text(&type_::CAPTION, rc.cx(), rc.cy() - lh * 0.5, text, tc, Align::Center, 0.0);
}

pub fn keycap_width(ui: &mut Ui, text: &str) -> f32 {
    maxf(22.0, ui.fonts.width(&type_::CAPTION, text) + 14.0)
}

pub fn keycap(ui: &mut Ui, rc: Rect, text: &str) {
    let t = ui.th();
    ui.r.round_rect(
        rc.offset(0.0, 1.0),
        5.0,
        if t.light { Color::new(0.0, 0.0, 0.0, 0.10) } else { Color::new(0.0, 0.0, 0.0, 0.35) },
    );
    ui.r.round_rect(rc, 5.0, if t.light { Color::rgb(0xFFFFFF) } else { t.surface_raised.lighter(0.05) });
    ui.r.round_rect_stroke(rc, 5.0, 1.0, t.border_strong);
    let lh = ui.fonts.line_height(&type_::CAPTION);
    ui.text(&type_::CAPTION, rc.cx(), rc.cy() - lh * 0.5, text, t.text, Align::Center, 0.0);
}

pub fn status_dot(ui: &mut Ui, cx: f32, cy: f32, c: Color, pulse: bool) {
    if pulse && motion_level() > 0.01 {
        let t = ((ui.time % 2.4) / 2.4) as f32;
        ui.r.circle(cx, cy, 3.5 + 6.0 * ease::out_cubic(t), c.alpha(0.35 * (1.0 - t)));
    }
    ui.r.circle(cx, cy, 3.5, c);
}

#[allow(clippy::too_many_arguments)]
pub fn confidence_ring(ui: &mut Ui, id: Id, cx: f32, cy: f32, radius: f32, value: f32, stroke: f32, label: bool) {
    let t = ui.th();
    let v = ui.anim(id, value, motion::VALUE);
    ui.r.ring(
        cx,
        cy,
        radius,
        stroke,
        if t.light { Color::new(0.0, 0.0, 0.0, 0.07) } else { Color::new(1.0, 1.0, 1.0, 0.07) },
    );
    if v > 0.3 {
        let c = t.severity(v);
        ui.r.arc(cx, cy, radius, stroke, 0.0, 6.283_185_3 * clampf(v / 100.0, 0.0, 1.0), c, true);
    }
    if label {
        let st = if radius >= 22.0 { type_::LABEL } else { type_::CAPTION };
        let txt = format_number(f64::from(v.round()), 0);
        let lh = ui.fonts.line_height(&st);
        ui.text(&st, cx, cy - lh * 0.5, &txt, t.text, Align::Center, 0.0);
    }
}

pub fn meter(ui: &mut Ui, rc: Rect, fraction: f32, c: Color) {
    let t = ui.th();
    ui.r.round_rect(
        rc,
        rc.h * 0.5,
        if t.light { Color::new(0.0, 0.0, 0.0, 0.06) } else { Color::new(1.0, 1.0, 1.0, 0.06) },
    );
    let f = clampf(fraction, 0.0, 1.0);
    if f > 0.0 {
        ui.r.round_rect(Rect::new(rc.x, rc.y, maxf(rc.h, rc.w * f), rc.h), rc.h * 0.5, c);
    }
}

pub fn empty_state(ui: &mut Ui, rc: Rect, icon: Icon, title: &str, body: &str) {
    let t = ui.th();
    let cy = rc.cy() - 34.0;
    ui.r.circle(rc.cx(), cy, 26.0, t.accent.with_alpha(0.08));
    draw_icon(&mut ui.r, icon, rc.cx() - 11.0, cy - 11.0, 22.0, t.accent.alpha(0.85), 1.6);
    ui.text(&type_::TITLE, rc.cx(), cy + 40.0, title, t.text, Align::Center, 0.0);
    let lines = ui.fonts.wrap(&type_::SMALL, body, minf(360.0, rc.w - 40.0));
    let mut y = cy + 66.0;
    for l in &lines {
        ui.text(&type_::SMALL, rc.cx(), y, l, t.text_muted, Align::Center, 0.0);
        y += ui.fonts.line_height(&type_::SMALL) + 3.0;
    }
}

// ── Controls ─────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub fn button_width(ui: &mut Ui, label: &str, with_icon: bool) -> f32 {
    ui.fonts.width(&type_::BODY_STRONG, label) + 28.0 + if with_icon { 22.0 } else { 0.0 }
}

pub fn button(ui: &mut Ui, id: Id, rc: Rect, label: &str, kind: ButtonKind, icon: Option<Icon>) -> bool {
    let t = ui.th();
    let (clicked, h, held) = ui.pressable(id, &rc);
    let hv = ui.anim(mix_id(id, 1), if h { 1.0 } else { 0.0 }, motion::HOVER);
    let pr = ui.spring_to(mix_id(id, 2), if held { 1.0 } else { 0.0 }, motion::PRESS.stiffness, motion::PRESS.damping);
    let b = rc.inset(pr * 0.9);
    let (bg, fg, mut border);
    border = Color::new(0.0, 0.0, 0.0, 0.0);
    match kind {
        ButtonKind::Primary => {
            bg = t.accent.lighter(0.08 * hv);
            fg = t.text_on_accent;
            if t.glow > 0.0 {
                ui.r.shadow(b, t.radius_control, 16.0, t.accent.with_alpha(0.22 * t.glow * (0.6 + 0.4 * hv)), 3.0, 0.0);
            }
        }
        ButtonKind::Secondary => {
            bg = t.surface_raised.mix(&t.surface_hover, hv);
            fg = t.text;
            border = t.border_strong;
        }
        ButtonKind::Ghost => {
            bg = t.surface_hover.with_alpha(0.9 * hv);
            fg = t.text_muted.mix(&t.text, hv);
        }
        ButtonKind::Danger => {
            bg = t.sev_critical.with_alpha(0.12 + 0.08 * hv);
            fg = if t.light { t.sev_critical.darker(0.1) } else { t.sev_critical.lighter(0.2) };
        }
    }
    ui.r.round_rect(b, t.radius_control, bg);
    if border.a > 0.0 {
        ui.r.round_rect_stroke(b, t.radius_control, 1.0, border);
    }
    let lw = ui.fonts.width(&type_::BODY_STRONG, label) + if icon.is_some() { 22.0 } else { 0.0 };
    let mut x = b.cx() - lw * 0.5;
    let ty = b.cy() - ui.fonts.line_height(&type_::BODY_STRONG) * 0.5;
    if let Some(ic) = icon {
        draw_icon(&mut ui.r, ic, x, b.cy() - 8.0, 16.0, fg, 1.6);
        x += 22.0;
    }
    ui.text(&type_::BODY_STRONG, x, ty, label, fg, Align::Left, 0.0);
    clicked
}

pub fn icon_button(ui: &mut Ui, id: Id, rc: Rect, icon: Icon, tip: &str, active_state: bool) -> bool {
    let t = ui.th();
    let (clicked, h, held) = ui.pressable(id, &rc);
    let hv = ui.anim(mix_id(id, 1), if h || active_state { 1.0 } else { 0.0 }, motion::HOVER);
    if hv > 0.01 {
        ui.r.round_rect(rc, t.radius_control, (if active_state { t.accent_soft() } else { t.surface_hover }).alpha(hv));
    }
    let sz = minf(rc.w, rc.h) * 0.55;
    let c = if active_state { t.accent } else { t.text_muted.mix(&t.text, hv) };
    draw_icon(&mut ui.r, icon, rc.cx() - sz * 0.5, rc.cy() - sz * 0.5 + if held { 0.5 } else { 0.0 }, sz, c, 1.6);
    if !tip.is_empty() {
        ui.tooltip(id, &rc, tip.to_string());
    }
    clicked
}

pub fn toggle(ui: &mut Ui, id: Id, rc: Rect, on: bool) -> bool {
    let t = ui.th();
    let (clicked, h, held) = ui.pressable(id, &rc.inset(-4.0));
    let k = ui.spring_to(mix_id(id, 1), if on { 1.0 } else { 0.0 }, motion::TOGGLE.stiffness, motion::TOGGLE.damping);
    let hv = ui.anim(mix_id(id, 2), if h { 1.0 } else { 0.0 }, motion::HOVER);
    let kc = clampf(k, 0.0, 1.0);
    let off = if t.light { Color::rgb(0xD5DAE3) } else { t.inset.lighter(0.06) };
    ui.r.round_rect(rc, rc.h * 0.5, off.mix(&t.accent, kc));
    if kc < 0.99 {
        ui.r.round_rect_stroke(rc, rc.h * 0.5, 1.0, t.border_strong.alpha(1.0 - kc));
    }
    if hv > 0.01 {
        ui.r.round_rect_stroke(rc.inset(-2.5), rc.h * 0.5 + 2.5, 1.5, t.accent.with_alpha(0.25 * hv));
    }
    let pad = 3.0f32;
    let d = rc.h - pad * 2.0;
    let stretch =
        ui.spring_to(mix_id(id, 3), if held { 3.0 } else { 0.0 }, motion::PRESS.stiffness, motion::PRESS.damping);
    let travel = rc.w - pad * 2.0 - d - stretch;
    let kx = rc.x + pad + travel * k;
    let knob = Rect::new(kx, rc.y + pad, d + stretch, d);
    ui.r.shadow(knob, d * 0.5, 4.0, Color::new(0.0, 0.0, 0.0, 0.25), 1.0, 0.0);
    ui.r.round_rect(knob, d * 0.5, if t.light { Color::rgb(0xFFFFFF) } else { Color::rgb(0xF4F6FA) });
    clicked
}

#[allow(clippy::too_many_arguments)]
pub fn slider(
    ui: &mut Ui,
    id: Id,
    rc: Rect,
    value: &mut f64,
    mn: f64,
    mx: f64,
    step: f64,
    def: f64,
    show_default: bool,
) -> bool {
    let t = ui.th();
    let hit = rc.inset2(-2.0, -6.0);
    let (_, h, held) = ui.pressable(id, &hit);
    if h {
        ui.cursor = Cursor::Hand;
    }
    let mut changed = false;
    let span = maxd(1e-9, mx - mn);
    let unit = if step > 0.0 { step } else { span / 100.0 };
    let mut set_value = |value: &mut f64, v: f64| {
        let mut v = v;
        if step > 0.0 {
            v = mn + ((v - mn) / step).round() * step;
        }
        v = clampd(v, mn, mx);
        if (v - *value).abs() > 1e-12 {
            *value = v;
            changed = true;
        }
    };
    if held {
        let f = f64::from(clampf((ui.input.mx - ui.r.offset_x() - rc.x) / rc.w, 0.0, 1.0));
        set_value(value, mn + f * span);
    } else if h {
        if ui.input.wheel != 0.0 && ui.hover(&hit) {
            let d = if ui.input.wheel > 0.0 { 1.0 } else { -1.0 };
            set_value(value, *value + unit * d);
            ui.input.wheel = 0.0;
        }
        let up = ui.consume_key(vk::RIGHT).or_else(|| ui.consume_key(vk::UP));
        if let Some((_, shift)) = up {
            set_value(value, *value + unit * if shift { 10.0 } else { 1.0 });
        }
        let down = ui.consume_key(vk::LEFT).or_else(|| ui.consume_key(vk::DOWN));
        if let Some((_, shift)) = down {
            set_value(value, *value - unit * if shift { 10.0 } else { 1.0 });
        }
        if ui.focused(id) {
            if ui.consume_key(vk::HOME).is_some() {
                set_value(value, mn);
            }
            if ui.consume_key(vk::END).is_some() {
                set_value(value, mx);
            }
        }
    }
    let f = ((*value - mn) / span) as f32;
    let fa = ui.anim(mix_id(id, 3), f, 30.0);
    let cy = rc.cy();
    let track = Rect::new(rc.x, cy - 2.0, rc.w, 4.0);
    ui.r.round_rect(
        track,
        2.0,
        if t.light { Color::new(0.0, 0.0, 0.0, 0.08) } else { Color::new(1.0, 1.0, 1.0, 0.08) },
    );
    ui.r.round_rect(Rect::new(track.x, track.y, maxf(4.0, track.w * fa), track.h), 2.0, t.accent);
    if show_default {
        let df = ((def - mn) / span) as f32;
        let dx = rc.x + rc.w * clampf(df, 0.0, 1.0);
        ui.r.round_rect(Rect::new(dx - 1.0, cy - 6.0, 2.0, 12.0), 1.0, t.text_faint.alpha(0.7));
    }
    let grow = ui.spring_to(
        mix_id(id, 4),
        if held {
            1.0
        } else if h {
            0.55
        } else {
            0.0
        },
        motion::GROW.stiffness,
        motion::GROW.damping,
    );
    let kr = 6.5 + 2.0 * grow;
    let kx = rc.x + rc.w * fa;
    if t.glow > 0.0 {
        ui.r.circle(kx, cy, kr + 5.0 * grow, t.accent.with_alpha(0.18 * grow));
    }
    ui.r.shadow(Rect::new(kx - kr, cy - kr, kr * 2.0, kr * 2.0), kr, 5.0, Color::new(0.0, 0.0, 0.0, 0.3), 1.5, 0.0);
    ui.r.circle(kx, cy, kr, if t.light { Color::rgb(0xFFFFFF) } else { Color::rgb(0xF4F6FA) });
    ui.r.circle(kx, cy, kr * 0.42, t.accent);
    changed
}

pub fn segmented(ui: &mut Ui, id: Id, rc: Rect, options: &[String], selected: &mut i32) -> bool {
    let t = ui.th();
    if options.is_empty() {
        return false;
    }
    ui.r.round_rect(rc, t.radius_control, t.inset);
    ui.r.round_rect_stroke(rc, t.radius_control, 1.0, t.border);
    let seg_w = rc.w / options.len() as f32;
    let sx = ui.spring_to(
        mix_id(id, 1),
        rc.x + seg_w * *selected as f32,
        motion::INDICATOR.stiffness,
        motion::INDICATOR.damping,
    );
    let pill = Rect::new(sx + 3.0, rc.y + 3.0, seg_w - 6.0, rc.h - 6.0);
    if t.shadow_strength > 0.0 {
        ui.r.shadow(pill, t.radius_control - 2.0, 8.0, Color::new(0.0, 0.0, 0.0, 0.25 * t.shadow_strength), 2.0, 0.0);
    }
    ui.r.round_rect(
        pill,
        t.radius_control - 2.0,
        if t.light { Color::rgb(0xFFFFFF) } else { t.surface_raised.lighter(0.05) },
    );
    ui.r.round_rect_stroke(pill, t.radius_control - 2.0, 1.0, t.border_strong);
    let mut changed = false;
    for i in 0..options.len() {
        if !ui.focused(mix_id(id, 100 + i as u64)) {
            continue;
        }
        let mut next = *selected;
        if ui.consume_key(vk::LEFT).is_some() {
            next = 0.max(*selected - 1);
        }
        if ui.consume_key(vk::RIGHT).is_some() {
            next = (options.len() as i32 - 1).min(*selected + 1);
        }
        if next != *selected {
            *selected = next;
            changed = true;
            ui.set_keyboard_focus(mix_id(id, 100 + next as u64));
        }
        break;
    }
    for (i, opt) in options.iter().enumerate() {
        let seg = Rect::new(rc.x + seg_w * i as f32, rc.y, seg_w, rc.h);
        let (clicked, h, _) = ui.pressable(mix_id(id, 100 + i as u64), &seg);
        if clicked && *selected != i as i32 {
            *selected = i as i32;
            changed = true;
        }
        let sel = *selected == i as i32;
        let hv = ui.anim(
            mix_id(id, 200 + i as u64),
            if sel {
                1.0
            } else if h {
                0.5
            } else {
                0.0
            },
            motion::HOVER,
        );
        let lh = ui.fonts.line_height(&type_::SMALL_STRONG);
        ui.text(
            &type_::SMALL_STRONG,
            seg.cx(),
            seg.cy() - lh * 0.5,
            opt,
            t.text_muted.mix(&t.text, hv),
            Align::Center,
            seg_w - 8.0,
        );
    }
    changed
}

pub fn tabs(ui: &mut Ui, id: Id, x: f32, y: f32, labels: &[String], selected: &mut i32) -> (bool, f32) {
    let t = ui.th();
    let mut changed = false;
    let mut cx = x;
    let mut spans: Vec<(f32, f32)> = Vec::new();
    for i in 0..labels.len() {
        if !ui.focused(mix_id(id, 300 + i as u64)) {
            continue;
        }
        let mut next = *selected;
        if ui.consume_key(vk::LEFT).is_some() {
            next = 0.max(*selected - 1);
        }
        if ui.consume_key(vk::RIGHT).is_some() {
            next = (labels.len() as i32 - 1).min(*selected + 1);
        }
        if next != *selected {
            *selected = next;
            changed = true;
            ui.set_keyboard_focus(mix_id(id, 300 + next as u64));
        }
        break;
    }
    for (i, l) in labels.iter().enumerate() {
        let w = ui.fonts.width(&type_::BODY_STRONG, l);
        let hit = Rect::new(cx - 8.0, y - 6.0, w + 16.0, 32.0);
        let (clicked, h, _) = ui.pressable(mix_id(id, 300 + i as u64), &hit);
        if clicked && *selected != i as i32 {
            *selected = i as i32;
            changed = true;
        }
        let sel = *selected == i as i32;
        let hv = ui.anim(
            mix_id(id, 400 + i as u64),
            if sel {
                1.0
            } else if h {
                0.55
            } else {
                0.0
            },
            motion::HOVER,
        );
        ui.text(&type_::BODY_STRONG, cx, y, l, t.text_muted.mix(&t.text, hv), Align::Left, 0.0);
        spans.push((cx, w));
        cx += w + 26.0;
    }
    if !spans.is_empty() {
        let s = spans[clampi(*selected, 0, spans.len() as i32 - 1) as usize];
        let ix = ui.spring_to(mix_id(id, 1), s.0, motion::INDICATOR.stiffness, motion::INDICATOR.damping);
        let iw = ui.spring_to(mix_id(id, 2), s.1, motion::INDICATOR.stiffness, motion::INDICATOR.damping);
        ui.r.round_rect(Rect::new(ix, y + 24.0, iw, 2.5), 1.25, t.accent);
    }
    (changed, cx - x)
}

pub fn dropdown(ui: &mut Ui, id: Id, rc: Rect, options: &[String], selected: &mut i32) -> bool {
    let t = ui.th();
    let open = ui.popup == id;
    let mut highlight = *ui.value(mix_id(id, 601), *selected as f32);
    if open && ui.focused(id) {
        if ui.consume_key(vk::DOWN).is_some() {
            highlight = minf(options.len() as f32 - 1.0, highlight + 1.0);
        }
        if ui.consume_key(vk::UP).is_some() {
            highlight = maxf(0.0, highlight - 1.0);
        }
        if ui.consume_key(vk::RETURN).is_some() || ui.consume_key(vk::SPACE).is_some() {
            *ui.value(mix_id(id, 600), 0.0) = highlight + 1.0;
            ui.popup = 0;
        }
    } else if !open {
        highlight = *selected as f32;
    }
    *ui.value(mix_id(id, 601), 0.0) = highlight;
    let (clicked, h, _) = ui.pressable(id, &rc);
    if clicked {
        ui.popup = if open { 0 } else { id };
    }
    let hv = ui.anim(mix_id(id, 1), if h || open { 1.0 } else { 0.0 }, motion::HOVER);
    ui.r.round_rect(rc, t.radius_control, t.inset.mix(&t.surface_hover, hv * 0.6));
    ui.r.round_rect_stroke(rc, t.radius_control, 1.0, if open { t.accent.with_alpha(0.6) } else { t.border_strong });
    let cur = if *selected >= 0 && (*selected as usize) < options.len() {
        options[*selected as usize].clone()
    } else {
        String::new()
    };
    let lh = ui.fonts.line_height(&type_::BODY);
    ui.text(&type_::BODY, rc.x + 12.0, rc.cy() - lh * 0.5, &cur, t.text, Align::Left, rc.w - 40.0);
    draw_icon(&mut ui.r, Icon::ChevronDown, rc.r() - 26.0, rc.cy() - 8.0, 16.0, t.text_muted, 1.6);

    let mut changed = false;
    let pending = *ui.value(mix_id(id, 600), 0.0);
    if pending > 0.0 {
        *selected = pending as i32 - 1;
        *ui.value(mix_id(id, 600), 0.0) = 0.0;
        changed = true;
    }
    let open_t = ui.anim(mix_id(id, 3), if ui.popup == id { 1.0 } else { 0.0 }, 3.0 / motion::POPOVER);
    if open_t > 0.01 {
        let item_h = 32.0f32;
        let mut pop = Rect::new(
            rc.x + ui.r.offset_x(),
            rc.b() + 6.0 + ui.r.offset_y(),
            maxf(rc.w, 180.0),
            item_h * options.len() as f32 + 8.0,
        );
        let above = pop.b() > ui.r.height() - 8.0;
        if above {
            pop.y = rc.y + ui.r.offset_y() - pop.h - 6.0;
        }
        if ui.popup == id {
            ui.popup_rect = pop;
        }
        let current = *selected;
        let key_highlight = if ui.focused(id) { highlight as i32 } else { -1 };
        let options = options.to_vec();
        ui.add_overlay(move |ui: &mut Ui| {
            let tt = ui.th();
            let (w, hh) = (ui.r.width(), ui.r.height());
            ui.r.push_clip(Rect::new(0.0, 0.0, w, hh));
            ui.r.push_alpha(open_t);
            let p = pop
                .offset(0.0, (1.0 - open_t) * motion::travel(motion::POPOVER_TRAVEL) * if above { 1.0 } else { -1.0 });
            ui.r.shadow(p, 12.0, 24.0, Color::new(0.0, 0.0, 0.0, if tt.light { 0.14 } else { 0.45 }), 8.0, 0.0);
            ui.r.round_rect(p, 12.0, tt.surface_raised);
            ui.r.round_rect_stroke(p, 12.0, 1.0, tt.border_strong);
            for (i, o) in options.iter().enumerate() {
                let it = Rect::new(p.x + 4.0, p.y + 4.0 + item_h * i as f32, p.w - 8.0, item_h);
                let (clicked, hh2, _) = ui.pressable(mix_id(id, 500 + i as u64), &it);
                if clicked {
                    *ui.value(mix_id(id, 600), 0.0) = (i + 1) as f32;
                    ui.popup = 0;
                }
                if hh2 || i as i32 == key_highlight {
                    ui.r.round_rect(it, 8.0, tt.surface_hover);
                }
                let sel = i as i32 == current;
                let lh = ui.fonts.line_height(&type_::BODY);
                ui.text(
                    &type_::BODY,
                    it.x + 12.0,
                    it.cy() - lh * 0.5,
                    o,
                    if sel { tt.text } else { tt.text_muted },
                    Align::Left,
                    0.0,
                );
                if sel {
                    draw_icon(&mut ui.r, Icon::Check, it.r() - 26.0, it.cy() - 8.0, 16.0, tt.accent, 1.6);
                }
            }
            ui.r.pop_alpha();
            ui.r.pop_clip();
        });
    }
    if ui.popup == id && ui.input.pressed[0] && !ui.hover_raw(&rc) && !ui.popup_rect.contains(ui.input.mx, ui.input.my)
    {
        ui.popup = 0;
    }
    changed
}

#[allow(clippy::too_many_arguments)]
pub fn text_field(
    ui: &mut Ui,
    id: Id,
    rc: Rect,
    text: &mut String,
    placeholder: &str,
    leading: Icon,
    masked: bool,
    max_length: usize,
) -> bool {
    let t = ui.th();
    let (clicked, _, _) = ui.pressable(id, &rc);
    if clicked {
        ui.focus = id;
    }
    if ui.hover(&rc) {
        ui.cursor = Cursor::IBeam;
    }
    if ui.input.pressed[0] && !ui.hover(&rc) && ui.focus == id && !ui.modal {
        ui.focus = 0;
    }
    if !ui.modal && ui.focus_visible {
        if ui.kb_focus == id && ui.focus != id {
            ui.focus = id;
        } else if ui.focus == id && ui.kb_focus != id {
            ui.focus = 0;
        }
    }
    let focused = ui.focus == id;
    let mut changed = false;
    if focused {
        let chars = ui.input.chars.clone();
        for ch in chars {
            if ch == 22 {
                if let Some(s) = crate::sys::clipboard_text() {
                    for &b in &s {
                        if text.len() >= max_length {
                            break;
                        }
                        if (32..127).contains(&b) {
                            text.push(b as char);
                        }
                    }
                    changed = true;
                }
                continue;
            }
            if (32..127).contains(&ch) && text.len() < max_length {
                text.push(ch as u8 as char);
                changed = true;
            }
        }
        while let Some((ctrl, _)) = ui.consume_key(vk::BACK) {
            if !text.is_empty() {
                if ctrl {
                    text.clear();
                } else {
                    text.pop();
                }
                changed = true;
            }
        }
        if ui.consume_key(vk::ESCAPE).is_some() || ui.consume_key(vk::RETURN).is_some() {
            ui.focus = 0;
        }
    }
    let fv = ui.anim(mix_id(id, 1), if focused { 1.0 } else { 0.0 }, motion::SELECT);
    ui.r.round_rect(rc, t.radius_control, t.inset);
    ui.r.round_rect_stroke(rc, t.radius_control, 1.0, t.border_strong.mix(&t.accent.with_alpha(0.7), fv));
    if fv > 0.01 && t.glow > 0.0 {
        ui.r.round_rect_stroke(rc.inset(-3.0), t.radius_control + 3.0, 2.0, t.accent.with_alpha(0.12 * fv));
    }
    draw_icon(&mut ui.r, leading, rc.x + 10.0, rc.cy() - 8.0, 16.0, t.text_faint.mix(&t.text_muted, fv), 1.6);
    let tx = rc.x + 34.0;
    let ty = rc.cy() - ui.fonts.line_height(&type_::BODY) * 0.5;
    let shown = if masked { "*".repeat(text.len()) } else { text.clone() };
    if text.is_empty() {
        ui.text(&type_::BODY, tx, ty, placeholder, t.text_faint, Align::Left, rc.w - 44.0);
    }
    ui.r.push_clip(Rect::new(tx, rc.y, rc.w - 44.0, rc.h));
    let full = ui.fonts.width(&type_::BODY, &shown);
    let shift = maxf(0.0, full - (rc.w - 50.0));
    let w = ui.text(&type_::BODY, tx - shift, ty, &shown, t.text, Align::Left, 0.0);
    if focused && ui.time % 1.0 < 0.6 {
        let lh = ui.fonts.line_height(&type_::BODY);
        ui.r.rect(Rect::new(tx - shift + w + 1.0, ty + 1.0, 1.5, lh - 2.0), t.accent);
    }
    ui.r.pop_clip();
    changed
}

pub fn keybind(ui: &mut Ui, id: Id, rc: Rect, vk_code: &mut i32) -> bool {
    let t = ui.th();
    let (clicked, h, _) = ui.pressable(id, &rc);
    if clicked {
        ui.capture_key = if ui.capture_key == id { 0 } else { id };
    }
    let capturing = ui.capture_key == id;
    let mut changed = false;
    if capturing {
        let keys = ui.input.keys.clone();
        for k in &keys {
            if !k.down {
                continue;
            }
            if k.vk == vk::ESCAPE {
                // cancel
            } else if k.vk == vk::BACK || k.vk == vk::DELETE {
                if *vk_code != 0 {
                    *vk_code = 0;
                    changed = true;
                }
            } else if k.vk != vk::SHIFT && k.vk != vk::CONTROL && k.vk != vk::MENU {
                *vk_code = k.vk;
                changed = true;
            }
            ui.capture_key = 0;
            break;
        }
        ui.input.keys.clear();
        if ui.input.pressed[1] || ui.input.pressed[2] {
            ui.capture_key = 0;
        }
    }
    let hv = ui.anim(mix_id(id, 1), if h || capturing { 1.0 } else { 0.0 }, motion::HOVER);
    let pulse = if capturing { 0.5 + 0.5 * ((ui.time as f32) * 5.0).sin() } else { 0.0 };
    ui.r.round_rect(
        rc,
        t.radius_control,
        if capturing { t.accent_soft() } else { t.inset.mix(&t.surface_hover, hv * 0.6) },
    );
    ui.r.round_rect_stroke(
        rc,
        t.radius_control,
        1.0,
        if capturing { t.accent.alpha(0.6 + 0.4 * pulse) } else { t.border_strong },
    );
    let label = if capturing { "Press a key\u{2026}".to_string() } else { key_name(*vk_code) };
    let lh = ui.fonts.line_height(&type_::BODY_STRONG);
    let c = if capturing {
        t.accent
    } else if *vk_code == 0 {
        t.text_faint
    } else {
        t.text
    };
    ui.text(&type_::BODY_STRONG, rc.cx(), rc.cy() - lh * 0.5, &label, c, Align::Center, rc.w - 12.0);
    changed
}

fn decimals_of(s: f64) -> i32 {
    if s <= 0.0 {
        return 2;
    }
    let mut d = 0;
    while d < 4 && (s * 10f64.powf(f64::from(d)) - (s * 10f64.powf(f64::from(d))).round()).abs() > 1e-6 {
        d += 1;
    }
    d
}

#[allow(clippy::too_many_arguments)]
pub fn number_box(
    ui: &mut Ui,
    id: Id,
    slider_id: Id,
    rc: Rect,
    value: &mut f64,
    mn: f64,
    mx: f64,
    step: f64,
    display: &str,
    modified: bool,
) -> bool {
    let t = ui.th();
    let mut changed = false;
    let finish = |ui: &mut Ui| {
        ui.editing_number = 0;
        if ui.focus == id {
            ui.focus = 0;
        }
        ui.kb_focus = slider_id;
    };
    let commit = |ui: &mut Ui, value: &mut f64, changed: &mut bool| -> bool {
        let Some(v) = parse_number_input(&ui.edit_text, mn, mx, step) else {
            ui.edit_shake_at = ui.time;
            return false;
        };
        if (v - *value).abs() > 1e-12 {
            *value = v;
            *changed = true;
        }
        finish(ui);
        true
    };
    let h;
    if ui.editing_number != id {
        let (clicked, hh, _) = ui.pressable(id, &rc);
        h = hh;
        if clicked || (slider_id != 0 && ui.key_activated == slider_id) {
            ui.editing_number = id;
            ui.edit_text = format_number(*value, decimals_of(step));
            ui.focus = id;
            ui.kb_focus = id;
        }
        let tip = format!(
            "Click or press Enter to type a value \u{00B7} range {}\u{2013}{}",
            format_number(mn, decimals_of(step)),
            format_number(mx, decimals_of(step))
        );
        ui.tooltip(mix_id(id, 1), &rc, tip);
    } else {
        let (_, hh, _) = ui.pressable(id, &rc);
        h = hh;
        ui.focus = id;
        let chars = ui.input.chars.clone();
        for ch in chars {
            let ok = (u32::from(b'0')..=u32::from(b'9')).contains(&ch)
                || ch == u32::from(b'.')
                || ch == u32::from(b',')
                || ch == u32::from(b'-');
            if ok && ui.edit_text.len() < 16 {
                ui.edit_text.push(ch as u8 as char);
            }
        }
        while let Some((ctrl, _)) = ui.consume_key(vk::BACK) {
            if ctrl {
                ui.edit_text.clear();
            } else {
                ui.edit_text.pop();
            }
        }
        if ui.consume_key(vk::ESCAPE).is_some() {
            finish(ui);
        } else if ui.consume_key(vk::RETURN).is_some() || ui.consume_key(vk::TAB).is_some() {
            commit(ui, value, &mut changed);
        } else if ui.input.pressed[0] && !ui.hover(&rc) && !commit(ui, value, &mut changed) {
            finish(ui);
        }
    }
    let editing = ui.editing_number == id;
    let age = (ui.time - ui.edit_shake_at) as f32;
    let shake = if age < 0.35 { (age * 60.0).sin() * 4.0 * (1.0 - age / 0.35) } else { 0.0 };
    let bx = rc.offset(if editing { shake } else { 0.0 }, 0.0);
    let hv = ui.anim(
        mix_id(id, 2),
        if editing {
            1.0
        } else if h {
            0.6
        } else {
            0.0
        },
        motion::HOVER,
    );
    ui.r.round_rect(bx, 7.0, t.inset.mix(&t.surface_hover, if editing { 0.0 } else { hv * 0.6 }));
    ui.r.round_rect_stroke(
        bx,
        7.0,
        if editing { 1.5 } else { 1.0 },
        if editing { t.accent.with_alpha(0.8) } else { t.border.mix(&t.border_strong, hv) },
    );
    if editing {
        let et = ui.edit_text.clone();
        let tw = ui.fonts.width(&type_::SMALL_STRONG, &et);
        let tx = bx.cx() - tw * 0.5;
        let ty = bx.cy() - ui.fonts.line_height(&type_::SMALL_STRONG) * 0.5;
        ui.text(&type_::SMALL_STRONG, tx, ty, &et, t.text, Align::Left, 0.0);
        if ui.time % 1.0 < 0.6 {
            let lh = ui.fonts.line_height(&type_::SMALL_STRONG);
            ui.r.rect(Rect::new(tx + tw + 1.0, ty + 1.0, 1.5, lh - 2.0), t.accent);
        }
    } else {
        let lh = ui.fonts.line_height(&type_::SMALL_STRONG);
        ui.text(
            &type_::SMALL_STRONG,
            bx.cx(),
            bx.cy() - lh * 0.5,
            display,
            if modified { t.accent } else { t.text },
            Align::Center,
            bx.w - 6.0,
        );
    }
    changed
}

pub fn info_icon(ui: &mut Ui, id: Id, x: f32, y: f32, text: String) {
    let rc = Rect::new(x, y, 16.0, 16.0);
    let h = ui.hover(&rc.inset(-3.0));
    let hv = ui.anim(mix_id(id, 1), if h { 1.0 } else { 0.0 }, motion::HOVER);
    let t = ui.th();
    draw_icon(&mut ui.r, Icon::Info, x + 1.0, y + 1.0, 14.0, t.text_faint.mix(&t.accent, hv), 1.4);
    ui.tooltip(id, &rc.inset(-3.0), text);
}

// ── Scrolling ────────────────────────────────────────────────────────────────────────────────

/// Begins a clipped, vertically scrolling region. Returns the y-offset to add to content.
pub fn begin_scroll(ui: &mut Ui, id: Id, view: Rect) -> f32 {
    ui.push_scroll_region(id);
    let wheel = ui.input.wheel;
    let hovered = ui.hover(&view);
    let popup = ui.popup;
    let dt = ui.dt;
    let st = ui.scroll_state(id);
    st.view = view.h;
    let mut consumed = false;
    if hovered && wheel != 0.0 && popup == 0 {
        st.target -= wheel * 80.0;
        consumed = true;
    }
    let max_scroll = maxf(0.0, st.content - st.view);
    st.target = clampf(st.target, 0.0, max_scroll);
    let target = st.target;
    let pos = st.pos.step(target, dt, motion::SCROLL.stiffness, motion::SCROLL.damping);
    if consumed {
        ui.input.wheel = 0.0;
    }
    ui.r.push_clip(view);
    -pos
}

pub fn end_scroll(ui: &mut Ui, id: Id, view: Rect, content_height: f32) {
    ui.scroll_state(id).content = content_height;
    ui.pop_scroll_region();
    ui.r.pop_clip();
    if content_height <= view.h + 1.0 {
        return;
    }
    let t = ui.th();
    let hovered = ui.hover(&view);
    let vis = ui.anim(mix_id(id, 77), if hovered { 1.0 } else { 0.35 }, motion::FADE);
    let ratio = view.h / content_height;
    let bar_h = maxf(28.0, view.h * ratio);
    let max_scroll = content_height - view.h;
    let pos_x = ui.scroll_state(id).pos.x;
    let f = if max_scroll > 0.0 { clampf(pos_x / max_scroll, 0.0, 1.0) } else { 0.0 };
    let bar = Rect::new(view.r() - 5.0, view.y + 3.0 + (view.h - bar_h - 6.0) * f, 3.0, bar_h);
    ui.r.round_rect(
        bar,
        1.5,
        (if t.light { Color::new(0.0, 0.0, 0.0, 0.25) } else { Color::new(1.0, 1.0, 1.0, 0.22) }).alpha(vis),
    );
}

pub fn scroll_to(ui: &mut Ui, id: Id, y: f32) {
    ui.scroll_state(id).target = maxf(0.0, y);
}

/// Scrolls `id` so a flashed setting row drawn this frame is visible.
pub fn scroll_to_flash(ui: &mut Ui, id: Id, view: Rect, content_top: f32) {
    if ui.flash_y < 0.0 || ui.time - ui.flash_at > 0.6 {
        return;
    }
    let content_y = ui.flash_y - content_top;
    let st = ui.scroll_state(id);
    if content_y < st.target || content_y > st.target + view.h - 90.0 {
        st.target = maxf(0.0, content_y - 90.0);
    }
}
