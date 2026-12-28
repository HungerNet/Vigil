//! What only shows something: cards, headings, chips, meters, rings.

use super::text::format_number;
use super::{Id, Ui};
use crate::anim::{ease, motion, motion_level};
use crate::cpp::{clampf, maxf, minf};
use crate::font::{Align, type_};
use crate::gfx::{Color, Rect};
use crate::icons::{Icon, draw_icon};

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
    // (One colour: a change this small over a whole card would be three stripes.)
    ui.r.round_rect(rc, rad, base.lighter(if t.light { 0.0 } else { 0.0075 }));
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
