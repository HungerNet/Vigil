//! "Move the overlay": the window makes room, and a sample notification and a sample card are dragged to where the real ones should appear.
//! What is chosen is a share of the free room, so that it fits every size of the game's window.

use vigil_ui::anim::{ease, motion};
use vigil_ui::cpp::{clampf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon, draw_logo};
use vigil_ui::sound::Sound;
use vigil_ui::widgets::{ButtonKind, Cursor, Ui, button, button_width, hash_id, mix_id, vk};

use crate::common::key_label;
use crate::host::NullHost;
use crate::hud::{AlertCard, CARD_ROOM, CARD_W, Places, draw_alert_card, toast_rect};
use crate::state::{Ctx, play, txt, txta};
use crate::suspicion::PlayerMarks;

/// So near (in the interface's units) a dragged thing jumps to an edge or the middle.
const SNAP: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Thing {
    Toast,
    Card,
}

/// What the interface remembers while the overlay is moved.
#[derive(Clone, Copy, Debug, Default)]
pub struct Editor {
    pub open: bool,
    opened_at: f64,
    /// What is dragged, and where in it the mouse holds it.
    held: Option<(Thing, [f32; 2])>,
    /// Where things are while they are dragged: the settings follow when they are let go.
    shown: Option<Places>,
}

pub fn open(ctx: &mut Ctx<'_>) {
    ctx.state.overlay = Editor { open: true, opened_at: ctx.ui.time, ..Editor::default() };
    ctx.ui.kb_focus = 0;
    ctx.ui.popup = 0;
}

fn write(ctx: &mut Ctx<'_>, was: Places, p: Places) {
    let mut set = |key: &str, v: f64| ctx.settings.set_key(ctx.host, key, v);
    let p = p.named();
    if (was.position, was.toast) != (p.position, p.toast) {
        set("ui.toastPosition", f64::from(p.position));
        set("ui.toastX", f64::from(p.toast[0]));
        set("ui.toastY", f64::from(p.toast[1]));
    }
    if was.card != p.card {
        set("ui.cardX", f64::from(p.card[0]));
        set("ui.cardY", f64::from(p.card[1]));
    }
}

/// The share for a place, and whether it jumped to an edge or the middle.
fn share(at: f32, from: f32, room: f32) -> (f32, bool) {
    if room <= 1.0 {
        return (0.5, false);
    }
    let v = clampf((at - from) / room, 0.0, 1.0);
    let near = [0.0, 0.5, 1.0].into_iter().find(|s| (v - s).abs() * room < SNAP);
    near.map_or(((v * 1e4).round() / 1e4, false), |s| (s, true))
}

/// Lets a thing be dragged, or moved with the arrow keys. Its rectangle and the room it moves in come from `places`.
fn handle(ctx: &mut Ctx<'_>, thing: Thing, rc: Rect, room: Rect, places: &mut Places) -> f32 {
    let id = hash_id(if thing == Thing::Toast { "place-toast" } else { "place-card" });
    let ui = &mut *ctx.ui;
    let (_, hovered, held) = ui.pressable(id, &rc);
    if hovered || held {
        ui.cursor = Cursor::Hand;
    }
    let st = &mut ctx.state.overlay;
    let (mx, my) = (ui.input.mx - ui.r.offset_x(), ui.input.my - ui.r.offset_y());
    let share_of = |p: &mut Places| if thing == Thing::Toast { p.toast_share() } else { p.card };
    let mut to = None;
    if held && ui.input.down[0] {
        let (_, grip) = *st.held.get_or_insert((thing, [mx - rc.x, my - rc.y]));
        let (x, sx) = share(mx - grip[0], room.x, room.w - rc.w);
        let (y, sy) = share(my - grip[1], room.y, room.h - rc.h);
        to = Some([x, y]);
        let line = ui.th().accent.with_alpha(0.7);
        // The guide of what it jumped to.
        if sx {
            let gx = [room.x, room.cx(), room.r()][(x * 2.0) as usize];
            ui.r.rect(Rect::new(gx - 0.5, 0.0, 1.0, ui.r.height()), line);
        }
        if sy {
            let gy = [room.y, room.cy(), room.b()][(y * 2.0) as usize];
            ui.r.rect(Rect::new(0.0, gy - 0.5, ui.r.width(), 1.0), line);
        }
    } else if ui.focused(id) {
        let now = share_of(places);
        for (key, by) in
            [(vk::LEFT, [-1.0, 0.0]), (vk::RIGHT, [1.0, 0.0]), (vk::UP, [0.0, -1.0]), (vk::DOWN, [0.0, 1.0])]
        {
            if let Some((_, shift)) = ui.consume_key(key) {
                let step = if shift { 0.1 } else { 0.01 };
                to = Some([0, 1].map(|k| ((now[k] + by[k] * step).clamp(0.0, 1.0) * 1e4).round() / 1e4));
            }
        }
    }
    if let Some(to) = to {
        match thing {
            Thing::Toast => (places.position, places.toast) = (Places::CUSTOM, to),
            Thing::Card => places.card = to,
        }
    }
    ui.anim(mix_id(id, 1), if held { 1.0 } else { f32::from(u8::from(hovered)) * 0.6 }, motion::HOVER)
}

fn frame(ui: &mut Ui, rc: Rect, radius: f32, lit: f32, alpha: f32) {
    let t = ui.th();
    ui.r.round_rect_stroke(rc.inset(-4.0), radius + 4.0, 2.0, t.accent.alpha(alpha * (0.35 + 0.65 * lit)));
    let b = Rect::new(rc.cx() - 13.0, rc.y - 13.0, 26.0, 26.0);
    ui.r.push_alpha(alpha);
    ui.r.circle(b.cx(), b.cy(), 13.0, t.accent);
    draw_icon(&mut ui.r, Icon::Move, b.cx() - 8.0, b.cy() - 8.0, 16.0, t.text_on_accent, 1.6);
    ui.r.pop_alpha();
}

/// A card like the briefing's and the summary's.
fn sample_card(ui: &mut Ui, rc: Rect, alpha: f32) {
    let t = ui.th();
    ui.r.push_alpha(alpha);
    ui.r.shadow(rc, 18.0, 36.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.18 } else { 0.55 }), 12.0, 0.0);
    ui.r.round_rect_gradient(rc, 18.0, t.window_top, t.window_bottom);
    ui.r.round_rect_stroke(rc, 18.0, 1.0, t.border_strong);
    draw_logo(&mut ui.r, rc.x + 18.0, rc.y + 15.0, 20.0, t.text, t.accent);
    txt(ui, ty::OVERLINE, rc.x + 46.0, rc.y + 13.0, "MATCH CARDS AND MESSAGES", t.accent);
    txta(
        ui,
        ty::BODY_STRONG,
        rc.x + 46.0,
        rc.y + 27.0,
        "Briefing, summary, short notes",
        t.text,
        Align::Left,
        rc.w - 64.0,
    );
    for i in 0..2 {
        let y = rc.y + 62.0 + 38.0 * i as f32;
        ui.r.circle(rc.x + 31.0, y + 13.0, 13.0, t.surface_hover);
        ui.r.round_rect(Rect::new(rc.x + 56.0, y + 3.0, 110.0 - 20.0 * i as f32, 8.0), 4.0, t.surface_hover);
        ui.r.round_rect(
            Rect::new(rc.x + 56.0, y + 17.0, 180.0 + 30.0 * i as f32, 6.0),
            3.0,
            t.surface_hover.alpha(0.7),
        );
    }
    ui.r.pop_alpha();
}

/// Draws the editor over the game, `shown` as far as the window has made room.
pub fn draw(ctx: &mut Ctx<'_>, shown: f32) {
    let t = ctx.ui.th();
    let was = Places::of(ctx.settings);
    let mut places = ctx.state.overlay.shown.unwrap_or(was);
    let detailed = ctx.settings.find("ui.toastSize").is_some_and(|s| s.i() == 1);
    let menu_key = key_label(ctx.settings, "ui.menuKey");
    let k = shown * ease::emphasized(motion::progress(ctx.ui.time, ctx.state.overlay.opened_at, 0.3));

    // The card lies beneath the notification, as in a game.
    let card = places.card_rect(ctx.ui, 0.0, CARD_W, CARD_ROOM);
    let room = places.card_room(ctx.ui);
    let lit = handle(ctx, Thing::Card, card, room, &mut places);
    let card = places.card_rect(ctx.ui, 0.0, CARD_W, CARD_ROOM);
    sample_card(ctx.ui, card, k);
    frame(ctx.ui, card, 18.0, lit, k);

    let toast = toast_rect(ctx.ui, &places, detailed, 0);
    let room = places.toast_room(ctx.ui);
    let lit = handle(ctx, Thing::Toast, toast, room, &mut places);
    let ui = &mut *ctx.ui;
    // Where the second and the third would stand.
    for slot in [2, 1] {
        let rc = toast_rect(ui, &places, detailed, slot);
        ui.r.round_rect(rc, 14.0, t.surface_raised.alpha(k * 0.30 / slot as f32));
        ui.r.round_rect_stroke(rc, 14.0, 1.0, t.border_strong.alpha(k * 0.6 / slot as f32));
    }
    let toast = toast_rect(ui, &places, detailed, 0);
    let sample = AlertCard {
        key: b"place-sample",
        name: "Notification",
        check: "Reach",
        others: 0,
        summary: "Hit another player from 3.91 blocks",
        count: 1,
        confidence: 92.0,
        first_confidence: 92.0,
        marks: PlayerMarks::default(),
        born: 0.0,
        updated: 0.0,
        history: None,
        menu_key: &menu_key,
        detailed,
        left: 0.0,
    };
    draw_alert_card(ui, &mut NullHost, toast, k, &sample);
    frame(ui, toast, 14.0, lit, k);

    if !ui.input.down[0] && ctx.state.overlay.held.take().is_some() {
        play(ctx.settings, Sound::Tick);
        write(ctx, was, places);
        ctx.state.overlay.shown = None;
    } else if ctx.state.overlay.held.is_some() {
        ctx.state.overlay.shown = Some(places);
    } else if places != was {
        write(ctx, was, places);
    }
    controls(ctx, [card, toast], k);
}

/// What to do, and the buttons: wherever nothing lies over them.
fn controls(ctx: &mut Ctx<'_>, taken: [Rect; 2], k: f32) {
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let (sw, sh) = (ui.r.width(), ui.r.height());
    let (w, h) = (minf(460.0, sw - 32.0), 132.0);
    let free = |rc: &Rect| {
        taken.iter().all(|o| {
            let i = o.inset(-20.0).intersect(rc);
            i.w <= 0.0 || i.h <= 0.0
        })
    };
    let ys = [(sh - h) * 0.5, sh * 0.72 - h * 0.5, sh * 0.28 - h * 0.5, sh - h - 24.0, 24.0];
    let xs = [(sw - w) * 0.5, 24.0, sw - w - 24.0];
    let places = ys.iter().flat_map(|y| xs.iter().map(move |x| Rect::new(*x, *y, w, h)));
    let dragging = ctx.state.overlay.held.is_some();
    let at = places.clone().find(free).or_else(|| places.clone().next()).unwrap_or_default();
    let x = ui.spring_to(hash_id("place-panel-x"), at.x, motion::REFLOW.stiffness, motion::REFLOW.damping);
    let y = ui.spring_to(hash_id("place-panel-y"), at.y, motion::REFLOW.stiffness, motion::REFLOW.damping);
    let rc = Rect::new(x, y, w, h);
    let quiet = ui.anim(hash_id("place-panel"), if dragging { 0.35 } else { 1.0 }, motion::HOVER);
    ui.r.push_alpha(k * quiet);
    ui.r.shadow(rc, 18.0, 40.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.2 } else { 0.55 }), 14.0, 0.0);
    ui.r.round_rect_gradient(rc, 18.0, t.window_top, t.window_bottom);
    ui.r.round_rect_stroke(rc, 18.0, 1.0, t.border_strong);
    txt(ui, ty::TITLE, rc.x + 24.0, rc.y + 18.0, "Move the overlay", t.text);
    let text = "Drag the two samples to where they should appear while you play.";
    txta(ui, ty::SMALL, rc.x + 24.0, rc.y + 44.0, text, t.text_muted, Align::Left, rc.w - 48.0);
    let bw = button_width(ui, "Done", false);
    let by = rc.b() - 50.0;
    let done = button(
        ui,
        hash_id("place-done"),
        Rect::new(rc.r() - 20.0 - bw, by, bw, 34.0),
        "Done",
        ButtonKind::Primary,
        None,
    );
    let rw = button_width(ui, "Reset", true);
    let back = Rect::new(rc.r() - 30.0 - bw - rw, by, rw, 34.0);
    let reset = button(ui, hash_id("place-reset"), back, "Reset", ButtonKind::Ghost, Some(Icon::Reset));
    ui.r.pop_alpha();
    if reset {
        for key in ["ui.toastPosition", "ui.toastX", "ui.toastY", "ui.cardX", "ui.cardY"] {
            if let Some(i) = ctx.settings.index_of(key) {
                ctx.settings.reset(ctx.host, i);
            }
        }
    }
    if done {
        ctx.state.overlay = Editor::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_jumps_to_edges_and_the_middle() {
        assert_eq!(share(20.0, 18.0, 1000.0), (0.0, true));
        assert_eq!(share(510.0, 18.0, 1000.0), (0.5, true));
        assert_eq!(share(5000.0, 18.0, 1000.0), (1.0, true));
        let (v, jumped) = share(318.0, 18.0, 1000.0);
        assert!((v - 0.3).abs() < 1e-4 && !jumped);
        assert_eq!(share(3.0, 0.0, 0.0), (0.5, false), "a window without room");
    }
}
