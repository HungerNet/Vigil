//! The offer to show Vigil on Discord, over every page, for whoever finished the introduction before it had the switch for that. Once: with any
//! answer, or when the switch is turned on elsewhere, it is gone for good (`ui.discordSeen`).

use vigil_ui::anim::motion;
use vigil_ui::cpp::maxf;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{ButtonKind, button, button_width, hash_id};

use crate::pages::settings::reveal_setting;
use crate::state::{Ctx, lh, txta};

const ON: &str = "discord.presence";
const SEEN: &str = "ui.discordSeen";
const WORDS: &str =
    "Your profile there can say which server and game you play, never a player's name. It is off until you turn it on.";
const NO: &str = "No thanks";
const CHOOSE: &str = "Choose what";
const YES: &str = "Turn on";
/// Below the box, before the page begins.
const GAP: f32 = 14.0;

/// So much of the width the buttons need.
fn buttons(ctx: &mut Ctx<'_>) -> f32 {
    [NO, CHOOSE, YES].iter().map(|b| button_width(ctx.ui, b, false) + 6.0).sum()
}

/// The box without the gap, and the width of its text. Where there is little room the text gets more lines.
fn size(ctx: &mut Ctx<'_>, w: f32) -> (f32, f32) {
    let text = maxf(120.0, w - 44.0 - 16.0 - buttons(ctx));
    let lines = ctx.ui.fonts.wrap(&ty::SMALL, WORDS, text).len() as f32;
    (12.0 + 20.0 + lines * (lh(ctx.ui, ty::SMALL) + 2.0) + 12.0, text)
}

/// Its height at the top of the page, 0 when there is nothing to offer. The page gets the rest.
pub fn height(ctx: &mut Ctx<'_>, w: f32) -> f32 {
    if ctx.settings.get_bool(ON, false) && !ctx.settings.get_bool(SEEN, true) {
        ctx.settings.set_key(ctx.host, SEEN, 1.0);
    }
    let is = |key: &str, without: bool| ctx.settings.get_bool(key, without);
    let offered = is("ui.onboarded", false) && !is(SEEN, true) && !is(ON, true) && !ctx.state.onboarding_open;
    let shown = ctx.ui.anim(hash_id("discord-offer"), if offered { 1.0 } else { 0.0 }, motion::REVEAL);
    if shown < 0.01 { 0.0 } else { (size(ctx, w).0 + GAP) * shown }
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let (h, text) = size(ctx, area.w);
    let ui = &mut *ctx.ui;
    let t = ui.th();
    // (It folds upwards.)
    let rc = Rect::new(area.x, area.b() - GAP - h, area.w, h);
    ui.r.push_clip(Rect::new(area.x - 1.0, area.y - 1.0, area.w + 2.0, area.h + 1.0));
    ui.r.round_rect(rc, t.radius_control + 2.0, t.accent_soft());
    ui.r.round_rect_stroke(rc, t.radius_control + 2.0, 1.0, t.accent.with_alpha(0.35));
    draw_icon(&mut ui.r, Icon::Players, rc.x + 16.0, rc.y + 14.0, 16.0, t.accent, 1.6);
    let x = rc.x + 44.0;
    txta(ui, ty::BODY_STRONG, x, rc.y + 12.0, "New: show Vigil on Discord", t.text, Align::Left, text);
    ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, x, rc.y + 32.0, text, WORDS, t.text_muted, 2.0, 0);
    let mut answer = "";
    let mut right = rc.r() - 10.0;
    for (label, kind) in [(YES, ButtonKind::Primary), (CHOOSE, ButtonKind::Ghost), (NO, ButtonKind::Ghost)] {
        let w = button_width(ui, label, false);
        let at = Rect::new(right - w, rc.cy() - 16.0, w, 32.0);
        if button(ui, hash_id(label), at, label, kind, None) {
            answer = label;
        }
        right -= w + 6.0;
    }
    ui.r.pop_clip();
    if answer.is_empty() {
        return;
    }
    if answer == YES {
        ctx.settings.set_key(ctx.host, ON, 1.0);
    } else if answer == CHOOSE {
        reveal_setting(ctx, ON);
    }
    ctx.settings.set_key(ctx.host, SEEN, 1.0);
}
