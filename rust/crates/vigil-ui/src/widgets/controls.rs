//! What answers to the mouse and the keyboard: buttons, switches, sliders, fields.

use super::text::{decimals_of, format_number, key_name, parse_number_input};
use super::{Cursor, Id, Ui, mix_id, vk};
use crate::anim::motion;
use crate::cpp::{clampd, clampf, clampi, maxd, maxf, minf};
use crate::font::{Align, type_};
use crate::gfx::{Color, Rect};
use crate::icons::{Icon, draw_icon};
use crate::sound::Sound;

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
    if clicked {
        ui.heard = Some(if on { Sound::Off } else { Sound::On });
    }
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
    if changed {
        ui.heard = Some(Sound::Tick);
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
        // (A list that is longer than the window is drawn closer together.)
        const EDGE: f32 = 8.0;
        let item_h = minf(32.0, (ui.r.height() - 2.0 * EDGE - 8.0) / options.len().max(1) as f32);
        let mut pop = Rect::new(
            rc.x + ui.r.offset_x(),
            rc.b() + 6.0 + ui.r.offset_y(),
            maxf(rc.w, 180.0),
            item_h * options.len() as f32 + 8.0,
        );
        let above = pop.b() > ui.r.height() - EDGE;
        if above {
            // Over the field itself where there is not enough room above it.
            pop.y = maxf(EDGE, rc.y + ui.r.offset_y() - pop.h - 6.0);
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
