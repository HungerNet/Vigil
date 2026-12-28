//! The first start: four short steps over the menu, skippable at every step and repeatable from Settings → About or
//! search.
//!
//! 1. Vigil is running: with what, how many checks, and the key that opens it.
//! 2. A sample alert, where a real one would appear, and what opens from it. The engine knows nothing of the sample.
//! 3. The user's choices: which alerts, where, how sensitive, the beta checks, which theme.
//! 4. The helpers, new versions of the mod, and what goes online.

use vigil_detection::check::Check;
use vigil_detection::session::ConfidencePoint;
use vigil_ui::anim::{ease, motion, motion_level};
use vigil_ui::cpp::{clampi, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon, draw_logo, logo_dot_center, logo_dot_radius};
use vigil_ui::theme::themes;
use vigil_ui::widgets::{
    ButtonKind, Cursor, Ui, begin_scroll, button, button_width, chip, chip_width, divider, end_scroll, hash_id,
    hash_id_seed, keybind, keycap, keycap_width, mix_id, segmented, toggle, vk,
};

use crate::common::{beta, checks_running, key_label, set_beta, sparkline};
use crate::host::{self, NullHost};
use crate::hud::{AlertCard, Places, draw_alert_card, toast_rect};
use crate::pages::checks::{apply_preset, setting_for};
use crate::pages::settings::reveal_setting;
use crate::state::{AppState, Ctx, Page, lh, tw, txt, txta};
use crate::suspicion::{HaloStyle, PlayerMarks, player_halo, suspicion_label};

/// What the tour shows (`AppState::onboarding_step`). The second step has two views.
const WELCOME: i32 = 0;
const ALERT: i32 = 1;
const OPENED: i32 = 2;
const CHOICES: i32 = 3;
const EXTRAS: i32 = 4;
/// The step each view belongs to.
const STEP_OF: [i32; 5] = [0, 1, 1, 2, 3];
const STEPS: i32 = 4;

/// Not a possible player name, so nobody can take it for someone.
const SAMPLE_NAME: &str = "Sample Player";
const SAMPLE_KEY: &[u8] = b"sample:alert";
const SAMPLE_CONFIDENCE: f32 = 94.0;
/// The alert comes in a moment after the window went away.
const ALERT_DELAY: f64 = 0.35;

/// The space left and right of a card's contents.
const PAD: f32 = 40.0;
const HEADER: f32 = 28.0;
const FOOTER: f32 = 70.0;

/// Whether the menu's window makes room for this view.
pub fn window_away(view: i32) -> bool {
    view == ALERT
}

/// The tour once more, when the user asks for it; the pages' hints come back too.
pub fn repeat(ctx: &mut Ctx<'_>) {
    ctx.settings.set_key(ctx.host, "ui.hintsSeen", 0.0);
    start(ctx.state, ctx.ui.time);
}

/// The tour from its beginning.
pub fn start(state: &mut AppState, now: f64) {
    state.onboarding_open = true;
    state.onboarding_step = WELCOME;
    state.onboarding_step_at = now;
}

fn finish(ctx: &mut Ctx<'_>) {
    ctx.state.onboarding_open = false;
    ctx.settings.set_key(ctx.host, "ui.onboarded", 1.0);
    // Its last step has the switch; whoever skips the tour is not asked again right after it.
    ctx.settings.set_key(ctx.host, "ui.discordSeen", 1.0);
}

fn go_to(ctx: &mut Ctx<'_>, view: i32) {
    let view = clampi(view, WELCOME, EXTRAS);
    if view == ctx.state.onboarding_step {
        return;
    }
    ctx.state.onboarding_step = view;
    ctx.state.onboarding_step_at = ctx.ui.time;
}

/// The sample's confidence over its last minute: three hits, and the fading between them.
fn sample_history() -> Vec<ConfidencePoint> {
    [(0.0, 0.0), (18.0, 0.0), (18.4, 46.0), (27.0, 41.0), (27.4, 71.0), (41.0, 66.0), (41.4, 94.0), (60.0, 94.0)]
        .iter()
        .map(|&(sec, value)| ConfidencePoint { time_ms: sec * 1000.0, value })
        .collect()
}

// ── Pieces ─────────────────────────────────────────────────────────────────────────────────────

/// A paragraph; returns the height it took.
fn para(ui: &mut Ui, x: f32, y: f32, w: f32, text: &str) -> f32 {
    let t = ui.th();
    ui.fonts.draw_wrapped(&mut ui.r, &ty::BODY, x, y, w, text, t.text_muted, 5.0, 0)
}

/// The step's name, title and text; returns where its contents begin.
fn heading(ui: &mut Ui, x: f32, y: f32, w: f32, over: &str, title: &str, body: &str) -> f32 {
    let t = ui.th();
    txt(ui, ty::OVERLINE, x, y, over, t.accent);
    txt(ui, ty::HEADING, x, y + 18.0, title, t.text);
    y + 58.0 + para(ui, x, y + 58.0, w, body)
}

// ── A hint on each page, the first time ────────────────────────────────────────────────────────

fn hint_of(p: Page) -> &'static str {
    match p {
        Page::Overview => {
            "Look here during a game: whoever stands out is listed with the reason. Click a player to see more and to decide."
        }
        Page::Players => {
            "Everyone Vigil has seen since the game started. Open a player for the evidence, how they play and who they might be."
        }
        Page::Records => {
            "Whom you confirmed, watch or exempted stays here, also after the game is closed. A note says why."
        }
        Page::Matches => {
            "Each match is added here when it ends. Open one to see whom Vigil flagged, and watch the evidence again."
        }
        Page::Checks => {
            "Each check looks for one kind of cheating. Too many alerts? Choose Relaxed. Too few? Choose Strict."
        }
        Page::Utilities => "Small helpers, separate from the checks. A shortcut switches one on or off while you play.",
        Page::Settings => "Looking for something? Press Ctrl K anywhere and type what it is about.",
        Page::Status => {
            "Tells you whether Vigil works. If something does not, Save report collects what is needed to fix it."
        }
    }
}

/// The hint's height at the end of the page, 0 when it was seen. The page gets the rest.
pub fn hint_height(ctx: &mut Ctx<'_>, page: Page) -> f32 {
    let seen = ctx.settings.find("ui.hintsSeen").is_none_or(|s| s.i() & (1 << page as i32) != 0);
    let id = hash_id_seed("page-hint", page as u64);
    let shown = ctx.ui.anim(id, if seen || ctx.state.onboarding_open { 0.0 } else { 1.0 }, motion::REVEAL);
    if shown < 0.01 { 0.0 } else { 58.0 * shown }
}

/// Draws it into `area`; "Got it" is for this page.
pub fn hint(ctx: &mut Ctx<'_>, page: Page, area: Rect) {
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let rc = Rect::new(area.x, area.y + 14.0, area.w, 44.0);
    ui.r.push_clip(Rect::new(area.x, area.y, area.w, area.h + 2.0));
    ui.r.round_rect(rc, t.radius_control + 2.0, t.accent_soft());
    ui.r.round_rect_stroke(rc, t.radius_control + 2.0, 1.0, t.accent.with_alpha(0.35));
    draw_icon(&mut ui.r, Icon::Info, rc.x + 16.0, rc.cy() - 8.0, 16.0, t.accent, 1.6);
    let bw = button_width(ui, "Got it", false);
    let b = Rect::new(rc.r() - 6.0 - bw, rc.cy() - 16.0, bw, 32.0);
    let done = button(ui, hash_id("page-hint-done"), b, "Got it", ButtonKind::Ghost, None);
    let (x, w) = (rc.x + 44.0, b.x - rc.x - 56.0);
    let text = hint_of(page);
    let lines = ui.fonts.wrap(&ty::SMALL, text, w).len().clamp(1, 2) as f32;
    let line = lh(ui, ty::SMALL) + 1.0;
    ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, x, rc.cy() - lines * line * 0.5, w, text, t.text, 1.0, 2);
    ui.r.pop_clip();
    if done {
        see(ctx, page);
    }
}

/// The page's hint does not come again.
pub fn see(ctx: &mut Ctx<'_>, page: Page) {
    let seen = ctx.settings.find("ui.hintsSeen").map_or(0, |s| s.i());
    if seen & (1 << page as i32) == 0 {
        ctx.settings.set_key(ctx.host, "ui.hintsSeen", f64::from(seen | (1 << page as i32)));
    }
}

/// The dots, one per step.
fn dots(ui: &mut Ui, cx: f32, y: f32, view: i32) {
    let t = ui.th();
    let step = STEP_OF[clampi(view, WELCOME, EXTRAS) as usize];
    let mut x = cx - (STEPS as f32 * 7.0 + 14.0 + (STEPS - 1) as f32 * 9.0) * 0.5;
    for i in 0..STEPS {
        let active = ui.anim(hash_id_seed("onb-dot", i as u64), if i == step { 1.0 } else { 0.0 }, motion::SELECT);
        let w = 7.0 + 14.0 * active;
        ui.r.round_rect(Rect::new(x, y, w, 7.0), 3.5, t.text_faint.mix(&t.accent, active));
        x += w + 9.0;
    }
}

/// Skip on the left, the dots in the middle, Back and the way on at the right.
fn footer(ctx: &mut Ctx<'_>, card: Rect, next: &str) {
    let view = ctx.state.onboarding_step;
    let last = view == EXTRAS;
    let y = card.b() - 52.0;
    let ui = &mut *ctx.ui;
    dots(ui, card.cx(), y + 14.0, view);
    let mut leave = false;
    let mut to = view;
    if !last {
        let w = button_width(ui, "Skip the tour", false);
        let at = Rect::new(card.x + 24.0, y, w, 34.0);
        leave = button(ui, hash_id("onb-skip"), at, "Skip the tour", ButtonKind::Ghost, None);
    }
    let icon = if last { None } else { Some(Icon::ArrowRight) };
    let nw = button_width(ui, next, icon.is_some());
    let right = card.r() - 24.0;
    if view > WELCOME {
        let w = button_width(ui, "Back", false);
        let at = Rect::new(right - nw - 8.0 - w, y, w, 34.0);
        if button(ui, hash_id("onb-back"), at, "Back", ButtonKind::Ghost, None) {
            to = view - 1;
        }
    }
    if button(ui, hash_id("onb-next"), Rect::new(right - nw, y, nw, 34.0), next, ButtonKind::Primary, icon) {
        if last {
            leave = true;
        } else {
            to = view + 1;
        }
    }
    if leave {
        finish(ctx);
    } else {
        go_to(ctx, to);
    }
}

/// The arrows, and Enter where no control took it.
fn navigation_keys(ctx: &mut Ctx<'_>) {
    if !ctx.state.onboarding_open || ctx.ui.capture_key != 0 {
        return;
    }
    let view = ctx.state.onboarding_step;
    if ctx.ui.consume_key(vk::RIGHT).is_some() && view != EXTRAS {
        go_to(ctx, view + 1);
    } else if ctx.ui.consume_key(vk::RETURN).is_some() {
        if view == EXTRAS {
            finish(ctx);
        } else {
            go_to(ctx, view + 1);
        }
    } else if ctx.ui.consume_key(vk::LEFT).is_some() {
        go_to(ctx, view - 1);
    }
}

// ── Step 1: Vigil is running ───────────────────────────────────────────────────────────────────

fn logo(ui: &mut Ui, cx: f32, cy: f32, s: f32, t0: f64) {
    let t = ui.th();
    let k = ease::out_cubic(motion::progress(ui.time, t0, 0.5));
    let (x, y) = (cx - s * 0.5, cy - s * 0.5);
    ui.r.circle(cx, cy, s * 0.72 * k, t.accent.with_alpha(0.07));
    ui.r.push_alpha(k);
    draw_logo(&mut ui.r, x, y, s, t.text, Color::new(0.0, 0.0, 0.0, 0.0));
    ui.r.pop_alpha();
    let flame = ease::out_back(motion::progress(ui.time, t0 + 0.3, 0.4), 2.0);
    let d = logo_dot_center();
    let breathe = 1.0 + 0.06 * (ui.time as f32 * 2.2).sin() * if motion_level() > 0.99 { 1.0 } else { 0.0 };
    ui.r.circle(x + d.x * s, y + d.y * s, s * 0.155 * flame * breathe, t.accent.with_alpha(0.18));
    ui.r.circle(x + d.x * s, y + d.y * s, logo_dot_radius() * s * flame, t.accent);
}

fn welcome(ctx: &mut Ctx<'_>, x: f32, y0: f32, w: f32) -> f32 {
    let step_at = ctx.state.onboarding_step_at;
    let status = host::runtime_status(ctx.host);
    let live = ctx.live();
    let (on, trial) = checks_running(ctx.e, &live);
    let ui = &mut *ctx.ui;
    let t = ui.th();
    logo(ui, x + w - 46.0, y0 + 46.0, 84.0, step_at);
    let mut y = heading(
        ui,
        x,
        y0,
        w - 130.0,
        "WELCOME",
        "Vigil is running",
        "Vigil watches how the players around you move, aim and fight, and tells you when something does not look like \
         vanilla Minecraft. It only tells you: it never reports anyone by itself.",
    );
    y += 22.0;
    let facts = [
        if status.hosted {
            format!("{} is connected to {} ({})", status.place.edition(), status.game(), status.tested().name)
        } else {
            "Connected to the game".to_string()
        },
        match trial {
            0 => format!("{on} checks are on"),
            n if n == on => {
                format!("{on} checks are in beta: they collect evidence and alert only if you switch that on")
            }
            n => format!("{on} checks are on, {n} of them in beta"),
        },
        "Watching starts by itself when you join a game".to_string(),
    ];
    for (i, fact) in facts.iter().enumerate() {
        let k = ease::out_cubic(motion::progress(ui.time, step_at + 0.25 + 0.1 * i as f64, 0.3));
        ui.r.push_alpha(k);
        ui.r.circle(x + 9.0, y + 9.0, 9.0, t.sev_clear.with_alpha(0.16));
        draw_icon(&mut ui.r, Icon::Check, x + 3.0, y + 3.0, 12.0, t.sev_clear, 1.9);
        txt(ui, ty::BODY, x + 28.0, y, fact, t.text);
        ui.r.pop_alpha();
        y += 28.0;
    }
    y += 12.0;
    divider(ui, x, x + w, y);
    y += 20.0;
    if let Some(mi) = ctx.settings.index_of("ui.menuKey") {
        let ui = &mut *ctx.ui;
        txt(ui, ty::BODY_STRONG, x, y + 1.0, "Which key opens Vigil?", t.text);
        let id = hash_id("onb-key");
        let capturing = ui.capture_key == id;
        txt(
            ui,
            ty::SMALL,
            x,
            y + 20.0,
            if capturing {
                "Press a key \u{b7} Esc keeps the old one"
            } else {
                "Click the button to choose another one."
            },
            if capturing { t.accent } else { t.text_muted },
        );
        let mut code = ctx.settings.get(mi).i();
        if keybind(ui, id, Rect::new(x + w - 170.0, y + 1.0, 170.0, 36.0), &mut code) {
            ctx.settings.set(ctx.host, mi, f64::from(code));
        }
        y += 40.0;
    }
    y
}

// ── Step 2: a sample alert, and what opens from it ─────────────────────────────────────────────

/// Over the game, without the window: the alert where the user's alerts appear, and what to do with it.
pub fn draw_alert(ctx: &mut Ctx<'_>, shown: f32) {
    let step_at = ctx.state.onboarding_step_at;
    let places = Places::of(ctx.settings);
    let detailed = ctx.settings.find("ui.toastSize").is_some_and(|s| s.i() == 1);
    let menu_code = ctx.settings.find("ui.menuKey").map_or(0, |s| s.i());
    let menu_key = key_label(ctx.settings, "ui.menuKey");
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let born = step_at + ALERT_DELAY;
    let mut open = false;

    // The alert.
    let slide = ui.spring_to(
        mix_id(hash_id("onb-alert"), step_at.to_bits()),
        if ui.time >= born { 1.0 } else { 0.0 },
        motion::TOAST.stiffness,
        motion::TOAST.damping,
    );
    let place = toast_rect(ui, &places, detailed, 0);
    let away = (1.0 - slide) * (place.w + 30.0) * if motion_level() > 0.99 { 1.0 } else { 0.0 };
    let at = place.offset(if places.right() { away } else { -away }, 0.0);
    let alpha =
        shown * ease::out_cubic(motion::progress(ui.time, born, 0.16)) * if ui.time >= born { 1.0 } else { 0.0 };
    if alpha > 0.0 {
        let (clicked, hovered, _) = ui.pressable(hash_id("onb-alert"), &at);
        open |= clicked;
        let history = sample_history();
        draw_alert_card(
            ui,
            &mut NullHost,
            at,
            alpha,
            &AlertCard {
                key: SAMPLE_KEY,
                name: SAMPLE_NAME,
                check: "Reach",
                others: 0,
                summary: "Hit another player from 3.91 blocks",
                count: 1,
                confidence: SAMPLE_CONFIDENCE,
                first_confidence: SAMPLE_CONFIDENCE,
                marks: PlayerMarks::default(),
                born,
                updated: born,
                history: Some((&history, 60e3)),
                menu_key: &menu_key,
                detailed,
                left: 0.0,
            },
        );
        let hv = ui.anim(hash_id("onb-alert-hover"), if hovered { 1.0 } else { 0.0 }, motion::HOVER);
        let beat = if motion_level() > 0.99 { 0.5 + 0.5 * ((ui.time - born) as f32 * 3.0).sin() } else { 1.0 };
        ui.r.round_rect_stroke(at.inset(-4.0), 20.0, 2.0, t.accent.alpha(alpha * (0.25 + 0.35 * beat).max(hv)));
        let label = "Sample \u{b7} nobody was detected";
        let w = chip_width(ui, label);
        let y = if places.bottom() { at.y - 32.0 } else { at.b() + 12.0 };
        ui.r.push_alpha(alpha);
        let pill = Rect::new(at.cx() - w * 0.5, y, w, 20.0);
        ui.r.round_rect(pill, 10.0, t.surface_raised);
        chip(ui, pill, label, t.accent, false);
        ui.r.pop_alpha();
    }

    // What to do with it, at the other end of the screen.
    let k = ease::emphasized(motion::progress(ui.time, step_at, 0.3)) * shown;
    let w = minf(600.0, ui.r.width() - 32.0);
    let h = 176.0;
    let y = if places.bottom() { 28.0 } else { ui.r.height() - 28.0 - h };
    let card = Rect::new((ui.r.width() - w) * 0.5, y + (1.0 - k) * motion::travel(14.0), w, h);
    ui.r.push_alpha(k);
    panel(ui, card);
    let x = card.x + 38.0;
    txt(ui, ty::OVERLINE, x, card.y + 22.0, "TRY AN ALERT", t.accent);
    txt(ui, ty::TITLE, x, card.y + 38.0, "This is how Vigil tells you", t.text);
    let mut px = x + txt(ui, ty::BODY, x, card.y + 66.0, "Press ", t.text_muted);
    let kw = keycap_width(ui, &menu_key);
    keycap(ui, Rect::new(px + 2.0, card.y + 65.0, kw, 20.0), &menu_key);
    px += kw + 4.0;
    txta(
        ui,
        ty::BODY,
        px,
        card.y + 66.0,
        " while an alert is on the screen, and you see why. Try it now.",
        t.text_muted,
        Align::Left,
        card.r() - 24.0 - px,
    );
    txta(
        ui,
        ty::SMALL,
        x,
        card.y + 92.0,
        "In a game, that opens the player. Without an alert, the same key opens Vigil.",
        t.text_faint,
        Align::Left,
        w - 76.0,
    );
    footer(ctx, card, "Open it");
    ctx.ui.r.pop_alpha();

    if ctx.state.onboarding_open && ctx.state.onboarding_step == ALERT {
        if menu_code != 0 && ctx.ui.consume_key(menu_code).is_some() {
            open = true;
        }
        if open {
            go_to(ctx, OPENED);
        }
    }
    navigation_keys(ctx);
}

fn opened(ctx: &mut Ctx<'_>, x: f32, y0: f32, w: f32) -> f32 {
    let step_at = ctx.state.onboarding_step_at;
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let sev = t.severity(SAMPLE_CONFIDENCE);

    // Who.
    let style = HaloStyle { confidence: SAMPLE_CONFIDENCE, cutout: t.window_bottom, ..HaloStyle::default() };
    let face = Rect::new(x, y0, 60.0, 60.0);
    player_halo(ui, &mut NullHost, hash_id("onb-halo"), SAMPLE_KEY, SAMPLE_NAME.as_bytes(), face, &style);
    let nw = txt(ui, ty::HEADING, x + 76.0, y0 + 4.0, SAMPLE_NAME, t.text);
    let cw = chip_width(ui, "Sample");
    chip(ui, Rect::new(x + 76.0 + nw + 12.0, y0 + 11.0, cw, 20.0), "Sample", t.accent, false);
    suspicion_label(ui, x + 76.0, y0 + 38.0, SAMPLE_CONFIDENCE, Align::Left, true);
    let chart = Rect::new(x + w - 170.0, y0 + 6.0, 170.0, 44.0);
    sparkline(ui, chart, &sample_history(), 0.0, 60e3, sev, true);
    let mut y = y0 + 82.0;

    // Why.
    txt(ui, ty::OVERLINE, x, y, "WHAT VIGIL SAW", t.accent);
    y += 22.0;
    for (i, (what, ago)) in [
        ("Hit another player from 3.91 blocks", "19 s ago"),
        ("Hit another player from 3.74 blocks", "33 s ago"),
        ("Hit another player from 3.82 blocks", "42 s ago"),
    ]
    .iter()
    .enumerate()
    {
        let k = ease::out_cubic(motion::progress(ui.time, step_at + 0.1 + 0.07 * i as f64, 0.25));
        ui.r.push_alpha(k);
        ui.r.diamond(x + 6.0, y + 9.0, 4.5, sev);
        let tw = txt(ui, ty::BODY, x + 22.0, y, what, t.text);
        txt(ui, ty::SMALL, x + 22.0 + tw + 10.0, y + 1.0, "vanilla: up to 3.00", t.text_muted);
        txta(ui, ty::NUMERIC, x + w, y + 1.0, ago, t.text_faint, Align::Right, 0.0);
        ui.r.pop_alpha();
        y += 25.0;
    }
    y += 5.0;
    y += para(
        ui,
        x,
        y,
        w,
        "One odd hit proves nothing. Vigil alerts you when several add up, and the number falls again when they stop.",
    );
    y += 20.0;

    // What now.
    txt(ui, ty::OVERLINE, x, y, "YOU DECIDE", t.accent);
    y += 22.0;
    let gap = 12.0;
    let cw = (w - 2.0 * gap) / 3.0;
    let ch = 92.0;
    let choices = [
        (Icon::Eye, "Watch", "Vigil tells you when you meet them again.", t.accent),
        (Icon::ShieldCheck, "Confirm", "You are sure. They stay on your list of cheaters.", t.verdict),
        (Icon::Exempt, "Exempt", "A friend: listed, but never judged.", t.text_muted),
    ];
    for (i, (icon, name, text, c)) in choices.iter().enumerate() {
        let b = Rect::new(x + i as f32 * (cw + gap), y, cw, ch);
        ui.r.round_rect(b, t.radius_card, t.surface);
        ui.r.round_rect_stroke(b, t.radius_card, 1.0, t.border);
        draw_icon(&mut ui.r, *icon, b.x + 14.0, b.y + 13.0, 18.0, *c, 1.7);
        txt(ui, ty::BODY_STRONG, b.x + 40.0, b.y + 13.0, name, t.text);
        ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, b.x + 14.0, b.y + 41.0, cw - 26.0, text, t.text_muted, 3.0, 2);
    }
    y + ch
}

// ── Step 3: the user's choices ─────────────────────────────────────────────────────────────────

/// A switch with its name behind it; returns the width of both.
/// A switch that a click on its text (`label`) turns as well.
fn switch(ui: &mut Ui, key: &str, rc: Rect, label: Rect, on: bool) -> bool {
    let id = hash_id_seed(key, 7272);
    let mut named = false;
    if ui.hover(&label) {
        (ui.hot, ui.cursor) = (id, Cursor::Hand);
        if ui.input.pressed[0] {
            (ui.active, ui.kb_focus) = (id, id);
        }
        named = ui.active == id && ui.input.released[0];
    }
    toggle(ui, id, rc, on) || named
}

fn named_toggle(ctx: &mut Ctx<'_>, key: &str, x: f32, y: f32, name: &str) -> f32 {
    let Some(i) = ctx.settings.index_of(key) else { return 0.0 };
    let on = ctx.settings.get(i).b();
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let label = Rect::new(x + 42.0, y - 4.0, 4.0 + tw(ui, ty::BODY, name), 30.0);
    if switch(ui, key, Rect::new(x, y, 38.0, 22.0), label, on) {
        ctx.settings.set(ctx.host, i, if on { 0.0 } else { 1.0 });
    }
    let ui = &mut *ctx.ui;
    46.0 + txt(ui, ty::BODY, x + 46.0, y + 2.0, name, if on { t.text } else { t.text_muted })
}

/// The preset all checks have in common, or -1.
fn common_preset(ctx: &Ctx<'_>) -> i32 {
    let of = |c: &Check| setting_for(ctx, c.base.preset_param()).map(|i| ctx.settings.get(i).i());
    let mut all = ctx.e.checks().iter().filter_map(of);
    let Some(first) = all.next() else { return -1 };
    if (0..=2).contains(&first) && all.all(|p| p == first) { first } else { -1 }
}

/// The switch for the beta checks; returns the height it took. `all`: every check is one, so that without it nobody is ever reported.
fn beta_choice(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32, on: bool, all: bool) -> f32 {
    let ui = &mut *ctx.ui;
    let t = ui.th();
    txt(ui, ty::BODY_STRONG, x, y + 2.0, "Beta checks", t.text);
    let (cx, cw) = (x + 150.0, w - 150.0);
    let name = if on { "They alert, too" } else { "They only collect evidence" };
    let label = Rect::new(cx + 42.0, y - 4.0, 4.0 + tw(ui, ty::BODY, name), 30.0);
    let turned = switch(ui, "onb-beta", Rect::new(cx, y, 38.0, 22.0), label, on);
    txt(ui, ty::BODY, cx + 46.0, y + 2.0, name, if on { t.text } else { t.text_muted });
    let words = match (all, on) {
        (true, false) => {
            "In this version of Minecraft all checks are in beta: as long as this is off, you get no alerts."
        }
        (true, true) => "All checks are in beta in this version of Minecraft. Expect some false alarms.",
        (false, false) => {
            "Checks whose limits are not confirmed yet. Switched on, they alert as well, with more false alarms."
        }
        (false, true) => "Their limits are not confirmed yet: expect some false alarms.",
    };
    // (Always as high as two lines: nothing below it moves when it is switched.)
    ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, cx, y + 30.0, cw, words, t.text_muted, 3.0, 2);
    let height = 30.0 + 2.0 * (lh(ui, ty::SMALL) + 3.0) + 14.0;
    if turned {
        set_beta(ctx, !on);
    }
    height
}

fn choices(ctx: &mut Ctx<'_>, x: f32, y0: f32, w: f32) -> f32 {
    let live = ctx.live();
    let (checks, trial) = checks_running(ctx.e, &live);
    let beta = beta(ctx.e, ctx.settings).filter(|_| trial > 0);
    let all_beta = trial == checks;
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let mut y = heading(
        ui,
        x,
        y0,
        w,
        "YOUR CHOICES",
        "How should Vigil tell you?",
        "Everything here can be changed later in Settings and on the Checks page.",
    );
    y += 24.0;
    let cx = x + 150.0;

    if let (Some(on), true) = (beta, all_beta) {
        y += beta_choice(ctx, x, y, w, on, true);
    }
    let ui = &mut *ctx.ui;
    txt(ui, ty::BODY_STRONG, x, y + 2.0, "Alerts", t.text);
    let mut ax = cx;
    ax += named_toggle(ctx, "alerts.toast", ax, y, "On the screen") + 26.0;
    ax += named_toggle(ctx, "alerts.chat", ax, y, "In chat") + 26.0;
    named_toggle(ctx, "alerts.sound", ax, y, "With a sound");
    y += 46.0;

    // Where they appear: four small screens.
    let ui = &mut *ctx.ui;
    txt(ui, ty::BODY_STRONG, x, y + 12.0, "Place", t.text);
    if let Some(pi) = ctx.settings.index_of("ui.toastPosition") {
        let chosen = ctx.settings.get(pi).i();
        let names = ["Top right", "Top left", "Bottom right", "Bottom left"];
        // Left before right, as on the screen.
        for (n, position) in [1, 0, 3, 2].into_iter().enumerate() {
            let ui = &mut *ctx.ui;
            let b = Rect::new(cx + n as f32 * 82.0, y, 70.0, 42.0);
            let id = hash_id_seed("onb-place", position as u64);
            let (clicked, hovered, _) = ui.pressable(id, &b);
            let on = ui.anim(mix_id(id, 1), if chosen == position { 1.0 } else { 0.0 }, motion::SELECT);
            let hv = ui.anim(mix_id(id, 2), if hovered { 1.0 } else { 0.0 }, motion::HOVER);
            ui.r.round_rect(b, 7.0, t.inset.mix(&t.surface_hover, hv * 0.6));
            ui.r.round_rect_stroke(b, 7.0, 1.0 + on, t.border_strong.mix(&t.accent, on));
            let (right, bottom) = (position == 0 || position == 2, position >= 2);
            let mark = Rect::new(
                if right { b.r() - 32.0 } else { b.x + 6.0 },
                if bottom { b.b() - 15.0 } else { b.y + 6.0 },
                26.0,
                9.0,
            );
            ui.r.round_rect(mark, 2.5, t.text_faint.mix(&t.accent, on));
            ui.tooltip(mix_id(id, 3), &b, names[position as usize].to_string());
            if clicked {
                ctx.settings.set(ctx.host, pi, f64::from(position));
            }
        }
    }
    y += 64.0;

    let ui = &mut *ctx.ui;
    txt(ui, ty::BODY_STRONG, x, y + 8.0, "Sensitivity", t.text);
    let before = common_preset(ctx);
    let mut preset = before;
    let options = ["Relaxed", "Balanced", "Strict"].map(String::from);
    let bar = Rect::new(cx, y, w - 150.0, 34.0);
    // Without a common preset nothing is chosen: the mark waits at the left, out of sight.
    ctx.ui.r.push_clip(bar.inset(-1.0));
    let changed = segmented(ctx.ui, hash_id("onb-preset"), bar, &options, &mut preset);
    ctx.ui.r.pop_clip();
    if changed {
        let e = ctx.e;
        for c in e.checks() {
            apply_preset(ctx, c, preset);
        }
    }
    let ui = &mut *ctx.ui;
    let words = match preset {
        0 => "Only the clearest cases: the fewest false alarms.",
        1 => "Recommended: tells you what is clear, with few false alarms.",
        2 => "Tells you sooner, with more false alarms.",
        _ => "Your checks differ. A choice here applies to all.",
    };
    txta(ui, ty::SMALL, cx, y + 42.0, words, t.text_muted, Align::Left, w - 150.0);
    y += 78.0;

    if let (Some(on), false) = (beta, all_beta) {
        y += beta_choice(ctx, x, y, w, on, false);
    }
    let ui = &mut *ctx.ui;
    txt(ui, ty::BODY_STRONG, x, y + 6.0, "Look", t.text);
    if let Some(ti) = ctx.settings.index_of("ui.theme") {
        let chosen = ctx.settings.get(ti).i();
        let all = themes();
        for (i, theme) in all.iter().enumerate() {
            let ui = &mut *ctx.ui;
            let b = Rect::new(cx + i as f32 * 37.0, y, 32.0, 32.0);
            let id = hash_id_seed(theme.name, 7171);
            let (clicked, hovered, _) = ui.pressable(id, &b);
            let on = ui.anim(mix_id(id, 2), if chosen == i as i32 { 1.0 } else { 0.0 }, motion::SELECT);
            let hv = ui.anim(mix_id(id, 3), if hovered { 1.0 } else { 0.0 }, motion::HOVER);
            ui.r.circle(b.cx(), b.cy(), 12.0, theme.window_top);
            ui.r.circle(b.cx(), b.cy(), 6.0, theme.accent);
            ui.r.ring(b.cx(), b.cy(), 12.0 + 2.0 * on, 1.0 + on, t.border_strong.mix(&t.accent, maxf(on, hv * 0.6)));
            ui.tooltip(mix_id(id, 1), &b, theme.name.to_string());
            if clicked {
                ctx.settings.set(ctx.host, ti, i as f64);
            }
        }
        let name = usize::try_from(chosen).ok().and_then(|n| all.get(n)).map_or("Custom", |th| th.name);
        let ui = &mut *ctx.ui;
        let x = cx + all.len() as f32 * 37.0 + 10.0;
        txt(ui, ty::SMALL, x, y + 8.0, name, t.text_muted);
    }
    y + 34.0
}

// ── Step 4: the helpers ────────────────────────────────────────────────────────────────────────

struct Extra {
    icon: Icon,
    keys: &'static [&'static str],
    name: &'static str,
    text: &'static str,
}

const EXTRA: [Extra; 5] = [
    Extra {
        icon: Icon::Chat,
        keys: &["utilities.autoWho"],
        name: "Auto Who",
        text: "Types /who when a game starts, so you see every name.",
    },
    Extra {
        icon: Icon::Shop,
        keys: &["utilities.fastBuy"],
        name: "Fast Buy",
        text: "One click buys in the Bed Wars quick shop.",
    },
    Extra {
        icon: Icon::Party,
        keys: &["utilities.partyChat", "utilities.partyQueue"],
        name: "Party detectors",
        text: "Show who joined a Bed Wars lobby together.",
    },
    Extra {
        icon: Icon::Players,
        keys: &["discord.presence"],
        name: "Show Vigil on Discord",
        text: "Your friends see which server and game you play. No player names.",
    },
    Extra {
        icon: Icon::Database,
        keys: &["general.compatibility"],
        name: "What Vigil works with",
        text: "Gets the newest list from GitHub, once a day. It sends nothing about you.",
    },
];

/// How the mod gets new versions, from two of its settings; returns the height it took. Vigil Inject has none of this: its window offers a new
/// version before it connects.
fn new_versions(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let (Some(tells), Some(by_itself)) =
        (ctx.settings.index_of("mod.looksForUpdates"), ctx.settings.index_of("mod.updatesItself"))
    else {
        return 0.0;
    };
    let mut way = match (ctx.settings.get(tells).b(), ctx.settings.get(by_itself).b()) {
        (false, _) => 0,
        (true, false) => 1,
        (true, true) => 2,
    };
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let tile = Rect::new(x, y + 6.0, 36.0, 36.0);
    let k = ui.anim(hash_id("onb-updates-tile"), if way > 0 { 1.0 } else { 0.0 }, motion::SELECT);
    ui.r.round_rect(tile, 10.0, t.inset.mix(&t.accent_soft(), k));
    draw_icon(&mut ui.r, Icon::Bell, tile.x + 9.0, tile.y + 9.0, 18.0, t.text_muted.mix(&t.accent, k), 1.6);
    txt(ui, ty::BODY_STRONG, x + 50.0, y + 6.0, "New versions", t.text);
    let words = match way {
        0 => "Vigil does not ask for them.",
        1 => "Asks GitHub every few hours.",
        _ => "Gets them, for your next game.",
    };
    let ways = ["Off", "Tell me", "By itself"].map(String::from);
    let bar = Rect::new(x + w - 270.0, y + 8.0, 270.0, 32.0);
    txta(ui, ty::SMALL, x + 50.0, y + 25.0, words, t.text_muted, Align::Left, bar.x - x - 60.0);
    if segmented(ui, hash_id("onb-updates"), bar, &ways, &mut way) {
        ctx.settings.set(ctx.host, tells, if way > 0 { 1.0 } else { 0.0 });
        ctx.settings.set(ctx.host, by_itself, if way > 1 { 1.0 } else { 0.0 });
    }
    52.0
}

/// Where the user's own servers are entered. Only in versions that are played on them. Returns the height it took.
fn own_servers(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    if ctx.settings.index_of("servers.own").is_none() || ctx.settings.index_of("combat.rules").is_none() {
        return 0.0;
    }
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let tile = Rect::new(x, y + 6.0, 36.0, 36.0);
    ui.r.round_rect(tile, 10.0, t.inset);
    draw_icon(&mut ui.r, Icon::Globe, tile.x + 9.0, tile.y + 9.0, 18.0, t.text_muted, 1.6);
    let label = "Add your servers";
    let bw = button_width(ui, label, false);
    let at = Rect::new(x + w - bw, y + 8.0, bw, 32.0);
    let words = at.x - x - 60.0;
    txt(ui, ty::BODY_STRONG, x + 50.0, y + 6.0, "Do you play on an SMP or a PvP server?", t.text);
    txta(
        ui,
        ty::SMALL,
        x + 50.0,
        y + 25.0,
        "Say which: they are judged differently.",
        t.text_muted,
        Align::Left,
        words,
    );
    if button(ui, hash_id("onb-servers"), at, label, ButtonKind::Secondary, None) {
        finish(ctx);
        reveal_setting(ctx, "servers.smp");
    }
    52.0
}

fn extras(ctx: &mut Ctx<'_>, x: f32, y0: f32, w: f32) -> f32 {
    let ui = &mut *ctx.ui;
    let t = ui.th();
    let mut y = heading(
        ui,
        x,
        y0,
        w,
        "EXTRAS",
        "Turn on what you like",
        "These helpers have nothing to do with the checks. You find them again under Utilities and Settings.",
    );
    y += 18.0;
    for x_ in &EXTRA {
        let list: Vec<usize> = x_.keys.iter().filter_map(|k| ctx.settings.index_of(k)).collect();
        if list.is_empty() {
            continue;
        }
        let on = list.iter().all(|&i| ctx.settings.get(i).b());
        let ui = &mut *ctx.ui;
        let tile = Rect::new(x, y + 6.0, 36.0, 36.0);
        let k = ui.anim(hash_id_seed(x_.name, 7373), if on { 1.0 } else { 0.0 }, motion::SELECT);
        ui.r.round_rect(tile, 10.0, t.inset.mix(&t.accent_soft(), k));
        draw_icon(&mut ui.r, x_.icon, tile.x + 9.0, tile.y + 9.0, 18.0, t.text_muted.mix(&t.accent, k), 1.6);
        txt(ui, ty::BODY_STRONG, x + 50.0, y + 6.0, x_.name, t.text);
        txta(ui, ty::SMALL, x + 50.0, y + 25.0, x_.text, t.text_muted, Align::Left, w - 110.0);
        let label = Rect::new(x, y, w - 42.0, 48.0);
        if switch(ui, x_.name, Rect::new(x + w - 38.0, y + 13.0, 38.0, 22.0), label, on) {
            for &i in &list {
                ctx.settings.set(ctx.host, i, if on { 0.0 } else { 1.0 });
            }
        }
        y += 52.0;
    }
    y += new_versions(ctx, x, y, w);
    y += own_servers(ctx, x, y, w);
    y += 10.0;
    let ui = &mut *ctx.ui;
    divider(ui, x, x + w, y);
    y += 14.0;
    draw_icon(&mut ui.r, Icon::Info, x, y, 16.0, t.text_muted, 1.5);
    y += maxf(
        18.0,
        ui.fonts.draw_wrapped(
            &mut ui.r,
            &ty::SMALL,
            x + 26.0,
            y,
            w - 26.0,
            "Nothing else goes online unless you enter a Bordic key for the number denicker. What Vigil saw and what you \
             decided stays on this computer.",
            t.text_muted,
            4.0,
            0,
        ),
    );
    y += 12.0;
    draw_icon(&mut ui.r, Icon::Search, x, y + 2.0, 16.0, t.text_muted, 1.5);
    let mut kx = x + 26.0;
    for key in ["Ctrl", "K"] {
        let kw = keycap_width(ui, key);
        keycap(ui, Rect::new(kx, y, kw, 20.0), key);
        kx += kw + 5.0;
    }
    txt(ui, ty::SMALL, kx + 5.0, y + 2.0, "finds any player, check or setting.", t.text_muted);
    y + 22.0
}

// ── The card ───────────────────────────────────────────────────────────────────────────────────

fn panel(ui: &mut Ui, rc: Rect) {
    let t = ui.th();
    ui.r.shadow(rc, 20.0, 50.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.22 } else { 0.6 }), 18.0, 0.0);
    ui.r.round_rect_gradient(rc, 20.0, t.window_top.lighter(if t.light { 0.0 } else { 0.02 }), t.window_bottom);
    ui.r.round_rect_stroke(rc, 20.0, 1.0, t.border_strong);
}

/// The views over the window (all but the alert).
pub fn draw(ctx: &mut Ctx<'_>, win: Rect) {
    let view = ctx.state.onboarding_step;
    let step_at = ctx.state.onboarding_step_at;
    let ui = &mut *ctx.ui;
    let t = ui.th();
    // The card comes in with the tour and after the alert; from one step to the next only its contents change.
    let enters = view == WELCOME || view == OPENED;
    let inn = if enters { ease::emphasized(motion::progress(ui.time, step_at, motion::MODAL_IN)) } else { 1.0 };
    ui.r.round_rect(win, t.radius_window, Color::new(0.0, 0.0, 0.0, (if t.light { 0.22 } else { 0.45 }) * inn));

    let id = hash_id("onb-body");
    let w = minf(640.0, win.w - 24.0);
    let content = ui.scroll_state(id).content;
    let h = ui.spring_to(
        hash_id("onb-height"),
        minf(maxf(content, 300.0) + HEADER + FOOTER, win.h - 24.0),
        motion::REFLOW.stiffness,
        motion::REFLOW.damping,
    );
    let card =
        Rect::new(win.cx() - w * 0.5, win.cy() - h * 0.5 + (1.0 - inn) * motion::travel(motion::MODAL_TRAVEL), w, h);
    ui.r.push_alpha(inn);
    panel(ui, card);

    let k = ease::emphasized(motion::progress(ui.time, step_at, 0.24));
    let body = Rect::new(card.x, card.y + 1.0, card.w, card.h - FOOTER);
    let dy = begin_scroll(ui, id, body);
    ui.r.push_alpha(k);
    ui.r.push_offset((1.0 - k) * motion::travel(16.0), 0.0);
    let (x, y, cw) = (card.x + PAD, body.y + HEADER + dy, card.w - 2.0 * PAD);
    let end = match view {
        WELCOME => welcome(ctx, x, y, cw),
        OPENED => opened(ctx, x, y, cw),
        CHOICES => choices(ctx, x, y, cw),
        _ => extras(ctx, x, y, cw),
    };
    let ui = &mut *ctx.ui;
    ui.r.pop_offset();
    ui.r.pop_alpha();
    end_scroll(ui, id, body, end - y + HEADER);
    divider(ui, card.x + 24.0, card.r() - 24.0, card.b() - FOOTER + 4.0);
    footer(ctx, card, if view == EXTRAS { "Start using Vigil" } else { "Next" });
    ctx.ui.r.pop_alpha();
    if !ctx.ui.focus_visible {
        ctx.ui.kb_focus = 0; // After a click, Enter goes on; it does not turn the switch that was clicked back.
    }
    navigation_keys(ctx);
}
