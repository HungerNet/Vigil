//! The menu of the icon beside the clock: its lines, where they are, and its picture. On Windows Vigil shows it in a window of its own
//! (`sys/tray_menu.rs`); on Linux and macOS the desktop draws the same lines in its own way.

use vigil_ui::font::{Align, Fonts, type_};
use vigil_ui::gfx::{Color, Rect, Renderer};
use vigil_ui::icons::draw_logo;
use vigil_ui::soft::Soft;
use vigil_ui::theme::{CustomTheme, set_theme, theme};

/// A line of the menu; `id` 0 cannot be chosen, an empty text is a separator.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub id: u32,
    pub text: String,
    /// The line switches something, and whether that is on.
    pub switch: Option<bool>,
}

impl Item {
    pub fn is_on(&self) -> bool {
        self.switch == Some(true)
    }
}

const EDGE: f32 = 6.0;
const MARGIN: f32 = 16.0;
const TOP: f32 = 54.0;
const LINE: f32 = 30.0;
const SEPARATOR: f32 = 9.0;
const LOGO: f32 = 26.0;
const SWITCH: (f32, f32) = (30.0, 16.0);
/// The widest text decides between these two.
const WIDTHS: (f32, f32) = (236.0, 380.0);

/// The lines with their places, in dp.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub items: Vec<Item>,
    places: Vec<Rect>,
    pub size: (f32, f32),
}

impl Menu {
    /// The first line says how things are and stands beside the logo.
    pub fn new(items: Vec<Item>, fonts: &mut Fonts) -> Menu {
        let mut width = WIDTHS.0;
        for (i, item) in items.iter().enumerate() {
            let around = MARGIN * 2.0
                + if i == 0 { LOGO + 12.0 } else { 0.0 }
                + if item.switch.is_some() { SWITCH.0 + 22.0 } else { 0.0 };
            let style = if i == 0 { &type_::SMALL } else { &type_::BODY };
            width = width.max((fonts.width(style, &item.text) + around).ceil());
        }
        let width = width.min(WIDTHS.1);
        let mut y = 0.0;
        let mut places = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let h = match i {
                0 => TOP,
                _ if item.text.is_empty() => SEPARATOR,
                _ => LINE,
            };
            places.push(Rect::new(EDGE, y, width - EDGE * 2.0, h));
            y += h;
        }
        Menu { items, places, size: (width, y + EDGE) }
    }

    fn can(&self, i: usize) -> bool {
        self.items[i].id != 0
    }

    /// The line at this place that can be chosen.
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        self.places.iter().position(|p| p.contains(x, y)).filter(|&i| self.can(i))
    }

    /// The next line that can be chosen, or the one before; from the end it goes on at the beginning.
    pub fn next(&self, from: Option<usize>, down: bool) -> Option<usize> {
        let n = self.items.len();
        let first = match (from, down) {
            (Some(i), true) => i + 1,
            (Some(i), false) => i + n - 1,
            (None, true) => 0,
            (None, false) => n.saturating_sub(1),
        };
        (0..n).map(|k| if down { first + k } else { first + n - k } % n).find(|&i| self.can(i))
    }

    pub fn draw(&self, r: &mut Renderer, f: &mut Fonts, picked: Option<usize>, border: bool) {
        let t = theme();
        let all = Rect::new(0.0, 0.0, self.size.0, self.size.1);
        r.round_rect_gradient(all, 0.0, t.window_top, t.window_bottom);
        r.shadow(Rect::new(MARGIN, -46.0, 120.0, 60.0), 30.0, 70.0, t.accent.with_alpha(0.08), 0.0, 0.0);
        for (i, (item, place)) in self.items.iter().zip(&self.places).enumerate() {
            if i == 0 {
                draw_logo(r, MARGIN, 14.0, LOGO, t.text, t.accent);
                let x = MARGIN + LOGO + 12.0;
                f.draw(r, &type_::BODY_STRONG, x, 11.0, "Vigil", t.text, Align::Left, 0.0);
                let room = self.size.0 - x - MARGIN;
                f.draw(r, &type_::SMALL, x, 28.0, &item.text, t.text_muted, Align::Left, room);
                continue;
            }
            if item.text.is_empty() {
                let line = Rect::new(MARGIN, place.cy().floor(), self.size.0 - MARGIN * 2.0, 1.0);
                r.rect(line, t.divider);
                continue;
            }
            if picked == Some(i) {
                r.round_rect(*place, t.radius_control, t.surface_hover);
            }
            let mut room = self.size.0 - MARGIN * 2.0;
            if let Some(on) = item.switch {
                room -= SWITCH.0 + 12.0;
                let x = self.size.0 - MARGIN - SWITCH.0;
                draw_switch(r, Rect::new(x, place.cy() - SWITCH.1 * 0.5, SWITCH.0, SWITCH.1), on);
            }
            let y = place.cy() - f.line_height(&type_::BODY) * 0.5;
            let color = if item.id == 0 { t.text_faint } else { t.text };
            f.draw(r, &type_::BODY, MARGIN, y, &item.text, color, Align::Left, room);
        }
        if border {
            r.round_rect_stroke(all, 0.0, 1.0, t.border_strong);
        }
    }
}

/// As the switches in Vigil's menu.
fn draw_switch(r: &mut Renderer, rc: Rect, on: bool) {
    let t = theme();
    r.round_rect(rc, rc.h * 0.5, if on { t.accent } else { t.inset.lighter(0.06) });
    if !on {
        r.round_rect_stroke(rc, rc.h * 0.5, 1.0, t.border_strong);
    }
    let d = rc.h - 6.0;
    let x = if on { rc.x + rc.w - 3.0 - d } else { rc.x + 3.0 };
    r.circle(x + d * 0.5, rc.cy(), d * 0.5, if on { Color::rgb(0xF4F6FA) } else { t.text_muted });
}

/// Where a menu of this size opens for a click at `at`: beside it, and whole within the work area (left, top, right, bottom).
pub fn place(at: (i32, i32), (w, h): (i32, i32), work: (i32, i32, i32, i32), gap: i32) -> (i32, i32) {
    let beside = |at: i32, size: i32, from: i32, to: i32| {
        let start = if at + size > to { at - size } else { at };
        start.min(to - size - gap).max(from + gap)
    };
    (beside(at.0, w, work.0, work.2), beside(at.1, h, work.1, work.3))
}

/// Draws the menu in memory, without a graphics card.
#[derive(Debug)]
pub struct Sheet {
    soft: Soft,
    renderer: Renderer,
    pub fonts: Fonts,
    scale: f32,
}

impl Sheet {
    pub fn new(scale: f32) -> Sheet {
        set_theme(0, 0, &CustomTheme::default(), false);
        let soft = Soft::new(1, 1);
        let renderer = Renderer::with_backend(Box::new(soft.clone()));
        let mut fonts = Fonts::new();
        fonts.set_scale(scale);
        Sheet { soft, renderer, fonts, scale }
    }

    pub fn pixels(&self, menu: &Menu) -> (i32, i32) {
        ((menu.size.0 * self.scale).ceil() as i32, (menu.size.1 * self.scale).ceil() as i32)
    }

    /// Rows from the bottom, 4 bytes a pixel, blue first: as Windows takes them.
    pub fn draw(&mut self, menu: &Menu, picked: Option<usize>, border: bool) -> Vec<u8> {
        let (w, h) = self.pixels(menu);
        self.soft.canvas().resize(w, h);
        self.soft.canvas().clear([0, 0, 0, 255]);
        self.renderer.begin(w, h, self.scale, true);
        menu.draw(&mut self.renderer, &mut self.fonts, picked, border);
        self.renderer.end();
        let mut pixels = self.soft.canvas().read();
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        pixels
    }
}

/// A menu with everything in it, for tests and pictures.
pub fn sample() -> Vec<Item> {
    let item = |id, text: &str, switch| Item { id, text: text.to_string(), switch };
    vec![
        item(0, "Waiting for Minecraft 1.8.9", None),
        Item::default(),
        item(1, "Open Vigil", None),
        item(2, "Connect by itself", Some(true)),
        item(3, "Ask before connecting", Some(false)),
        item(4, "Start with Windows", Some(true)),
        item(5, "Look for a new version every few hours", Some(false)),
        item(6, "Look for a new version now", None),
        item(7, "Remove Vigil\u{2026}", None),
        Item::default(),
        item(8, "Quit", None),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Menu {
        Menu::new(sample(), &mut Fonts::new())
    }

    #[test]
    fn the_mouse_finds_only_what_can_be_chosen() {
        let m = menu();
        assert_eq!(m.at(40.0, 20.0), None, "the status");
        assert_eq!(m.at(40.0, TOP + 4.0), None, "a separator");
        assert_eq!(m.at(40.0, TOP + SEPARATOR + 5.0), Some(2));
        assert_eq!(m.at(40.0, TOP + SEPARATOR + LINE + 5.0), Some(3));
        assert_eq!(m.at(2.0, TOP + SEPARATOR + 5.0), None, "beside the lines");
        assert_eq!(m.at(40.0, m.size.1 - 2.0), None);
    }

    #[test]
    fn the_keys_go_around_and_leave_out_what_cannot_be_chosen() {
        let m = menu();
        assert_eq!((m.next(None, true), m.next(None, false)), (Some(2), Some(10)));
        assert_eq!((m.next(Some(8), true), m.next(Some(10), false)), (Some(10), Some(8)));
        assert_eq!((m.next(Some(10), true), m.next(Some(2), false)), (Some(2), Some(10)));
        let nothing = Menu::new(vec![Item::default()], &mut Fonts::new());
        assert_eq!((nothing.next(None, true), nothing.next(Some(0), false)), (None, None));
        let empty = Menu::new(Vec::new(), &mut Fonts::new());
        assert_eq!((empty.next(None, true), empty.next(None, false)), (None, None));
    }

    #[test]
    fn it_opens_whole_within_the_work_area() {
        let work = (0, 0, 1920, 1032);
        // From the clock at the bottom right, from a taskbar at the top, and from one at the left.
        assert_eq!(place((1700, 1060), (300, 340), work, 8), (1700 - 300, 1032 - 340 - 8));
        assert_eq!(place((1900, 1060), (300, 340), work, 8), (1600, 684));
        assert_eq!(place((1000, 10), (300, 340), (0, 48, 1920, 1080), 8), (1000, 56));
        assert_eq!(place((20, 900), (300, 340), (60, 0, 1920, 1080), 8), (68, 560));
        // A screen to the left of the first one.
        assert_eq!(place((-10, 1060), (300, 340), (-1920, 0, 0, 1032), 8), (-310, 684));
    }

    #[test]
    fn a_line_under_the_mouse_and_a_switch_are_seen() {
        let mut sheet = Sheet::new(1.0);
        let m = Menu::new(sample(), &mut sheet.fonts);
        let (w, h) = sheet.pixels(&m);
        let plain = sheet.draw(&m, None, false);
        assert_eq!(plain.len(), (w * h * 4) as usize);
        assert_ne!(plain, sheet.draw(&m, Some(2), false));
        let mut other = m.clone();
        other.items[3].switch = Some(false);
        assert_ne!(plain, sheet.draw(&other, None, false));
        assert_eq!(plain, sheet.draw(&m, None, false), "the same again");
    }
}
