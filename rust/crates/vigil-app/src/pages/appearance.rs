//! Settings → Appearance: the themes, and the editor for a theme of the user's own.

use vigil_ui::anim::motion;
use vigil_ui::cpp::{clampf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Point, Rect, pt};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::sound::Sound;
use vigil_ui::theme::{CustomTheme, Theme, accent_choices, contrast_ratio, derive_custom_theme, hsv, hsv_of, themes};
use vigil_ui::widgets::{
    ButtonKind, Id, Ui, button, button_width, card, divider, hash_id, hash_id_seed, info_icon, mix_id, section_header,
    text_field, vk,
};

use crate::pages::settings::group_card;
use crate::settings::{Setting, Settings};
use crate::state::{Ctx, tw, txt, txta};

/// The user's own theme, as its settings say.
pub fn custom_theme(settings: &Settings) -> CustomTheme {
    let base = settings.find("ui.custom.base").map_or(0, Setting::i);
    CustomTheme::read(base, |name| settings.find(&format!("ui.custom.{name}")).map(Setting::f))
}

fn set(ctx: &mut Ctx<'_>, name: &str, v: f32) {
    ctx.settings.set_key(ctx.host, &format!("ui.custom.{name}"), f64::from(v));
}

/// Makes this colour the accent, as near as the settings reach.
fn set_accent(ctx: &mut Ctx<'_>, [hue, s, v]: [f32; 3]) {
    let (usual_s, usual_v) = CustomTheme::usual_accent(ctx.ui.th().light);
    if s > 0.0 {
        set(ctx, "hue", hue); // a gray has none: the last one stays
    }
    set(ctx, "saturation", s / usual_s);
    set(ctx, "brightness", v / usual_v);
}

fn hex(c: &Color) -> String {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (clampf(v, 0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn of_hex(text: &str) -> Option<Color> {
    let digits = text.trim().trim_start_matches('#');
    (digits.len() == 6).then(|| u32::from_str_radix(digits, 16).ok()).flatten().map(Color::rgb)
}

/// Saturation from left to right, brightness from the bottom up. The new pair, if the hand is on it.
fn color_field(ui: &mut Ui, id: Id, rc: Rect, [hue, s, v]: [f32; 3]) -> Option<(f32, f32)> {
    let t = ui.th();
    let (_, _, held) = ui.pressable(id, &rc);
    ui.r.round_rect_hgradient(rc, 8.0, Color::rgb(0xFF_FFFF), hsv(hue, 1.0, 1.0));
    ui.r.round_rect_gradient(rc, 8.0, Color::new(0.0, 0.0, 0.0, 0.0), Color::black());
    ui.r.round_rect_stroke(rc, 8.0, 1.0, t.border_strong);
    let mut new = None;
    if held {
        let (mx, my) = (ui.input.mx - ui.r.offset_x(), ui.input.my - ui.r.offset_y());
        new = Some((clampf((mx - rc.x) / rc.w, 0.0, 1.0), clampf(1.0 - (my - rc.y) / rc.h, 0.0, 1.0)));
    } else if ui.focused(id) {
        for (key, ds, dv) in [(vk::LEFT, -1.0, 0.0), (vk::RIGHT, 1.0, 0.0), (vk::UP, 0.0, 1.0), (vk::DOWN, 0.0, -1.0)] {
            if let Some((_, shift)) = ui.consume_key(key) {
                let step = if shift { 0.1 } else { 0.02 };
                new = Some((clampf(s + ds * step, 0.0, 1.0), clampf(v + dv * step, 0.0, 1.0)));
            }
        }
    }
    let (s, v) = new.unwrap_or((s, v));
    knob(ui, rc.x + rc.w * s, rc.y + rc.h * (1.0 - v), &hsv(hue, s, v));
    new
}

fn hue_bar(ui: &mut Ui, id: Id, rc: Rect, hue: f32) -> Option<f32> {
    let (_, _, held) = ui.pressable(id, &rc.inset2(0.0, -4.0));
    // Between two of these six the colour changes evenly, so six parts are the whole rainbow without a step.
    const PARTS: usize = 6;
    ui.r.push_clip(rc);
    for i in 0..PARTS {
        let at = |i: usize| rc.x + rc.w * i as f32 / PARTS as f32;
        let colour = |i: usize| hsv((i % PARTS) as f32 * 60.0, 0.75, 1.0);
        ui.r.rect(Rect::new(at(i), rc.y, at(i + 1) - at(i) + 1.0, rc.h), colour(i + 1));
        ui.r.round_rect_hgradient(
            Rect::new(at(i), rc.y - 1.0, at(i + 1) - at(i), rc.h + 2.0),
            0.0,
            colour(i),
            colour(i + 1),
        );
    }
    ui.r.pop_clip();
    let mut new = None;
    if held {
        new = Some((clampf((ui.input.mx - ui.r.offset_x() - rc.x) / rc.w, 0.0, 1.0) * 359.0).round());
    } else if ui.focused(id) {
        for (key, d) in [(vk::LEFT, -1.0), (vk::RIGHT, 1.0)] {
            if let Some((_, shift)) = ui.consume_key(key) {
                new = Some(clampf(hue + d * if shift { 10.0 } else { 1.0 }, 0.0, 360.0));
            }
        }
    }
    let hue = new.unwrap_or(hue);
    knob(ui, rc.x + rc.w * clampf(hue / 360.0, 0.0, 1.0), rc.cy(), &hsv(hue, 0.75, 1.0));
    new
}

fn knob(ui: &mut Ui, x: f32, y: f32, c: &Color) {
    ui.r.circle(x, y, 9.0, Color::new(0.0, 0.0, 0.0, 0.35));
    ui.r.circle(x, y, 8.0, Color::rgb(0xFF_FFFF));
    ui.r.circle(x, y, 5.5, c.with_alpha(1.0));
}

/// The accent as a colour to pick, whether it can be seen, and the theme as a code to give away.
fn editor(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    const FIELD: f32 = 150.0;
    let t = ctx.ui.th();
    let custom = custom_theme(ctx.settings);
    let light = themes()[custom.base.clamp(0, 8) as usize].light;
    let now = custom.accent_hsv(light);
    let made = derive_custom_theme(&custom);
    let c = Rect::new(x, y, w, 336.0);
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "YOUR THEME", "you see each change at once");
    let (left, top) = (c.x + 22.0, c.y + 46.0);
    let field_w = minf(270.0, w * 0.46);
    let field = Rect::new(left, top, field_w, FIELD);
    if let Some((s, v)) = color_field(ctx.ui, hash_id("theme-color"), field, now) {
        if (s, v) != (now[1], now[2]) {
            set_accent(ctx, [now[0], s, v]);
        }
    }
    let bar = Rect::new(left, field.b() + 16.0, field_w, 12.0);
    if let Some(hue) = hue_bar(ctx.ui, hash_id("theme-hue"), bar, now[0]).filter(|h| *h != now[0]) {
        set(ctx, "hue", hue);
    }

    // Beside it: the colour as people write it, some to begin with, and whether it can be seen.
    let (rx, rw) = (field.r() + 26.0, c.r() - 22.0 - field.r() - 26.0);
    let swatch = Rect::new(rx, top, 40.0, 40.0);
    ctx.ui.r.round_rect(swatch, 10.0, made.accent);
    ctx.ui.r.round_rect_stroke(swatch, 10.0, 1.0, t.border_strong);
    let id = hash_id("theme-hex");
    if ctx.ui.focus != id {
        ctx.state.theme_hex = hex(&made.accent);
    }
    let mut typed = std::mem::take(&mut ctx.state.theme_hex);
    let at = Rect::new(rx + 52.0, top + 5.0, minf(150.0, rw - 52.0), 30.0);
    if text_field(ctx.ui, id, at, &mut typed, "#8FA8FF", Icon::Palette, false, 7)
        && let Some(c) = of_hex(&typed)
    {
        set_accent(ctx, hsv_of(&c));
    }
    ctx.state.theme_hex = typed;
    let choices = accent_choices();
    const SWATCH: f32 = 32.0;
    let per_line = (((rw + 8.0) / SWATCH) as usize).max(1);
    let below = top + 96.0 + SWATCH * ((choices.len() - 2) / per_line) as f32;
    for (i, (name, color)) in choices.iter().skip(1).enumerate() {
        let (col, line) = ((i % per_line) as f32, (i / per_line) as f32);
        let rc = Rect::new(rx + col * SWATCH, top + 54.0 + line * SWATCH, 24.0, 24.0);
        let id = hash_id_seed(name, 4646);
        let (clicked, h, _) = ctx.ui.pressable(id, &rc);
        ctx.ui.r.circle(rc.cx(), rc.cy(), if h { 11.5 } else { 10.0 }, *color);
        ctx.ui.tooltip(mix_id(id, 1), &rc, (*name).to_string());
        if clicked {
            set_accent(ctx, hsv_of(color));
        }
    }
    let ratio = contrast_ratio(&made.accent, &made.surface);
    let (icon, tone, words) = if ratio >= 3.0 {
        (Icon::Check, t.sev_clear, "This accent stands out well on your cards.")
    } else {
        (
            Icon::Warning,
            t.sev_notice,
            "This accent is hard to see on your cards. Make it brighter, or the surfaces darker.",
        )
    };
    let words = if ratio < 3.0 && light { "This accent is hard to see on your cards. Make it darker." } else { words };
    let ui = &mut *ctx.ui;
    draw_icon(&mut ui.r, icon, rx, below + 1.0, 15.0, tone, 1.7);
    ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, rx + 22.0, below, rw - 22.0, words, t.text_muted, 2.0, 4);

    // The code.
    let yy = field.b() + 50.0;
    divider(ctx.ui, left, c.r() - 22.0, yy);
    txt(ctx.ui, ty::BODY_STRONG, left, yy + 14.0, "Theme code", t.text);
    let about = if ctx.ui.time < ctx.state.theme_note_until {
        ctx.state.theme_note
    } else {
        "Copy it to keep this theme or give it to a friend; paste one here to use it."
    };
    txta(ctx.ui, ty::SMALL, left + 100.0, yy + 15.5, about, t.text_muted, Align::Left, c.r() - 122.0 - left);
    let (copy, usual) = ("Copy", "Start over");
    let copy_w = button_width(ctx.ui, copy, true);
    let usual_w = button_width(ctx.ui, usual, true);
    let mut code = std::mem::take(&mut ctx.state.theme_code);
    let code_w = c.r() - 22.0 - left - copy_w - usual_w - 20.0;
    let at = Rect::new(left, yy + 42.0, code_w, 32.0);
    let pasted =
        text_field(ctx.ui, hash_id("theme-code"), at, &mut code, "Paste a theme code", Icon::Import, false, 300);
    let mut note = None;
    if pasted && let Some(other) = CustomTheme::of_code(&code) {
        use_theme(ctx, &other);
        code.clear();
        note = Some("That theme is yours now.");
    } else if pasted && code.len() > 12 && !code.to_ascii_lowercase().starts_with("vigil-theme") {
        note = Some("That is no theme code: one begins with vigil-theme.");
    }
    ctx.state.theme_code = code;
    let at = Rect::new(at.r() + 10.0, at.y, copy_w, 32.0);
    if button(ctx.ui, hash_id("theme-copy"), at, copy, ButtonKind::Secondary, Some(Icon::Copy)) {
        vigil_ui::sys::copy_to_clipboard(custom.code().as_bytes());
        note = Some("Copied.");
    }
    let at = Rect::new(at.r() + 10.0, at.y, usual_w, 32.0);
    if button(ctx.ui, hash_id("theme-usual"), at, usual, ButtonKind::Ghost, Some(Icon::Reset)) {
        let accent = hsv_of(&themes()[custom.base.clamp(0, 8) as usize].accent);
        use_theme(ctx, &CustomTheme { base: custom.base, hue: accent[0].round(), ..CustomTheme::default() });
        note = Some("Back to the theme you started from.");
    }
    if let Some(note) = note {
        ctx.state.theme_note = note;
        ctx.state.theme_note_until = ctx.ui.time + 4.0;
        ctx.ui.heard = Some(Sound::On);
    }
    c.h + 14.0
}

fn use_theme(ctx: &mut Ctx<'_>, theme: &CustomTheme) {
    ctx.settings.set_key(ctx.host, "ui.custom.base", f64::from(theme.base));
    for (name, v) in theme.values() {
        set(ctx, name, v);
    }
}

fn theme_tile(ctx: &mut Ctx<'_>, th: &Theme, rc: Rect, sel: bool, id: Id) -> bool {
    let ui = &mut *ctx.ui;
    let cur = ui.th();
    let (clicked, h, _) = ui.pressable(id, &rc);
    let hv = ui.anim(
        mix_id(id, 1),
        if sel {
            1.0
        } else if h {
            0.5
        } else {
            0.0
        },
        motion::HOVER,
    );
    ui.r.shadow(rc, 12.0, 14.0, Color::new(0.0, 0.0, 0.0, 0.25 * hv), 4.0, 0.0);
    ui.r.round_rect_gradient(rc, 12.0, th.window_top, th.window_bottom);
    let mut mini = rc.inset(10.0);
    mini.h = 62.0;
    let rail_r = Rect::new(mini.x, mini.y, 20.0, mini.h);
    ui.r.round_rect(rail_r, 6.0, if th.rail.a > 0.0 { th.rail.with_alpha(1.0) } else { th.surface });
    for k in 0..3 {
        ui.r.round_rect(
            Rect::new(rail_r.x + 5.0, rail_r.y + 8.0 + k as f32 * 11.0, 10.0, 4.0),
            2.0,
            if k == 0 { th.accent } else { th.text_faint },
        );
    }
    let card1 = Rect::new(rail_r.r() + 6.0, mini.y, mini.w - 26.0, 26.0);
    ui.r.round_rect(card1, 6.0, th.surface);
    ui.r.round_rect_stroke(card1, 6.0, 1.0, th.border);
    let room_for_ring = card1.w >= 64.0;
    let text_room = card1.w - 16.0 - if room_for_ring { 22.0 } else { 0.0 };
    ui.r.round_rect(Rect::new(card1.x + 8.0, card1.y + 7.0, minf(30.0, text_room * 0.6), 4.0), 2.0, th.text);
    ui.r.round_rect(Rect::new(card1.x + 8.0, card1.y + 15.0, minf(46.0, text_room), 4.0), 2.0, th.text_faint);
    if room_for_ring {
        ui.r.arc(card1.r() - 12.0, card1.cy(), 6.0, 2.0, 0.0, 4.0, th.severity(80.0), true);
    }
    let card2 = Rect::new(rail_r.r() + 6.0, card1.b() + 6.0, mini.w - 26.0, 30.0);
    ui.r.round_rect(card2, 6.0, th.surface);
    ui.r.round_rect_stroke(card2, 6.0, 1.0, th.border);
    let spark: Vec<Point> = (0..8)
        .map(|k| {
            pt(
                card2.x + 8.0 + k as f32 * (card2.w - 16.0) / 7.0,
                card2.b() - 8.0 - (k % 3) as f32 * 4.0 - k as f32 * 1.1,
            )
        })
        .collect();
    ui.r.polyline(&spark, 1.4, th.accent, false);
    txt(ui, ty::BODY_STRONG, rc.x + 12.0, rc.b() - 54.0, th.name, th.text);
    ui.fonts.draw_wrapped(
        &mut ui.r,
        &ty::CAPTION,
        rc.x + 12.0,
        rc.b() - 36.0,
        rc.w - 20.0,
        th.description,
        th.text_muted,
        0.0,
        2,
    );
    ui.r.round_rect_stroke(
        rc,
        12.0,
        if sel { 2.0 } else { 1.0 },
        if sel { cur.accent } else { th.border_strong.mix(&cur.accent.with_alpha(0.5), hv * 0.5) },
    );
    if sel {
        ui.r.circle(rc.r() - 16.0, rc.y + 16.0, 9.0, cur.accent);
        draw_icon(&mut ui.r, Icon::Check, rc.r() - 23.0, rc.y + 9.0, 14.0, cur.text_on_accent, 2.0);
    }
    clicked
}

/// Settings → Appearance above its rows. Returns the height it took.
pub fn draw(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let cur = ctx.ui.th();
    let theme_i = ctx.settings.index_of("ui.theme");
    let accent_i = ctx.settings.index_of("ui.accent");
    let all = themes();
    let custom_index = all.len() as i32;
    let theme_v = theme_i.map_or(0, |i| ctx.settings.get(i).i());
    let is_custom = theme_v == custom_index;
    let gap = 12.0f32;
    // Where five are too narrow for what they say, four.
    let cols = if (w - 36.0 - gap * 4.0) / 5.0 < 100.0 { 4 } else { 5 };
    let cw = (w - 36.0 - gap * (cols - 1) as f32) / cols as f32;
    let ch = 136.0f32;
    let tiles = custom_index + 1;
    let rows = (tiles + cols - 1) / cols;
    // The accents, in as many lines as they need.
    const SWATCH: f32 = 38.0;
    let per_line = (((w - 160.0 - 18.0) / SWATCH) as usize).max(1);
    let accent_h = if is_custom { 0.0 } else { 52.0 + SWATCH * ((accent_choices().len() - 1) / per_line) as f32 };
    let card_h = 46.0 + rows as f32 * ch + (rows - 1) as f32 * gap + 22.0 + accent_h;
    card(ctx.ui, Rect::new(x, y, w, card_h), false, -1.0);
    section_header(ctx.ui, x + 22.0, y + 16.0, "THEME", "");
    for i in 0..tiles {
        let rc =
            Rect::new(x + 18.0 + (cw + gap) * (i % cols) as f32, y + 42.0 + (ch + gap) * (i / cols) as f32, cw, ch);
        if i < custom_index {
            let th = all[i as usize];
            if theme_tile(ctx, &th, rc, theme_v == i, hash_id_seed(th.name, 31337)) {
                if let Some(ti) = theme_i {
                    ctx.settings.set(ctx.host, ti, f64::from(i));
                }
            }
        } else {
            let th = derive_custom_theme(&custom_theme(ctx.settings));
            if theme_tile(ctx, &th, rc, is_custom, hash_id("custom-theme-tile")) && !is_custom {
                ctx.settings.set_key(ctx.host, "ui.custom.base", f64::from(theme_v.min(custom_index - 1)));
                ctx.settings.set_key(ctx.host, "ui.custom.hue", f64::from(hsv_of(&cur.accent)[0].round()));
                if let Some(ti) = theme_i {
                    ctx.settings.set(ctx.host, ti, f64::from(custom_index));
                }
            }
        }
    }
    let yy = y + 42.0 + rows as f32 * ch + (rows - 1) as f32 * gap + 22.0;
    if !is_custom {
        let ui = &mut *ctx.ui;
        txt(ui, ty::BODY_STRONG, x + 28.0, yy, "Accent", cur.text);
        let tip = accent_i.map(|i| ctx.settings.get(i).tooltip.clone()).unwrap_or_default();
        let aw = tw(ui, ty::BODY_STRONG, "Accent");
        info_icon(ui, hash_id("accent-info"), x + 28.0 + aw + 7.0, yy + 0.5, tip);
        let acc = accent_choices();
        let theme_now = theme_i.map_or(0, |i| ctx.settings.get(i).i());
        for (i, (aname, acolor)) in acc.iter().enumerate() {
            let (col, line) = ((i % per_line) as f32, (i / per_line) as f32);
            let sw = Rect::new(x + 160.0 + SWATCH * col, yy - 6.0 + SWATCH * line, 30.0, 30.0);
            let id = hash_id_seed(aname, 4545);
            let (clicked, h, _) = ctx.ui.pressable(id, &sw);
            if clicked {
                if let Some(ai) = accent_i {
                    ctx.settings.set(ctx.host, ai, i as f64);
                }
            }
            let sel = accent_i.is_some_and(|ai| ctx.settings.get(ai).i() == i as i32);
            let ui = &mut *ctx.ui;
            let c = if i == 0 { all[theme_now.min(custom_index - 1) as usize].accent } else { *acolor };
            let grow = ui.spring_to(
                mix_id(id, 1),
                if sel {
                    1.0
                } else if h {
                    0.5
                } else {
                    0.0
                },
                motion::GROW.stiffness,
                motion::GROW.damping,
            );
            if sel {
                ui.r.ring(sw.cx(), sw.cy(), 14.0 + 2.0 * grow, 2.0, c);
            }
            ui.r.circle(sw.cx(), sw.cy(), 9.0 + 1.5 * grow, c);
            if i == 0 {
                ui.r.ring(sw.cx(), sw.cy(), 9.0, 1.5, cur.text.alpha(0.5));
            }
            ui.tooltip(mix_id(id, 2), &sw, aname.to_string());
        }
    }
    let mut total = card_h + 14.0;
    if is_custom {
        let ed_y = y + total;
        let h = editor(ctx, x, ed_y, w);
        total += h;
        let ed_y = ed_y + h;
        let h = group_card(ctx, "Theme editor", x, ed_y, w);
        total += h;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_as_people_write_it() {
        for (typed, written) in [("#8fa8ff", "#8FA8FF"), (" 000000 ", "#000000"), ("#FFFFFF", "#FFFFFF")] {
            assert_eq!(of_hex(typed).map(|c| hex(&c)).as_deref(), Some(written));
        }
        for none in ["", "#", "#12345", "#1234567", "#12345G", "red"] {
            assert!(of_hex(none).is_none(), "{none:?}");
        }
    }
}
