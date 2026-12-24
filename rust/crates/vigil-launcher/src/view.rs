//! One frame of the launcher's window (the C++ `launcher_view.cpp`, removed at the P8 completion), drawn
//! with `vigil-ui`, which is pixel-identical to the C++ toolkit (P7B). The launcher instruments compare
//! these frames with the C++ launcher's frozen ones at tolerance 0 (P8_PLAN.md §4, V3).

use crate::flow::{Progress, Step, StepState};
use vigil_ui::anim::{ease, motion};
use vigil_ui::font::{Align, Fonts, type_};
use vigil_ui::gfx::{Color, Rect, Renderer};
use vigil_ui::icons::{Icon, draw_icon, draw_logo};
use vigil_ui::theme::{Theme, theme};

/// The window's size in dp.
pub const W: i32 = 480;
pub const H: i32 = 340;

/// A clickable area of the frame: 1 closes, 2 opens the logs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonHit {
    pub rc: Rect,
    pub id: i32,
}

pub const BUTTON_CLOSE: i32 = 1;
pub const BUTTON_LOGS: i32 = 2;

/// The C++ toolkit's default icon stroke.
const ICON_STROKE: f32 = 1.6;

#[allow(clippy::too_many_arguments)]
fn draw_step(r: &mut Renderer, f: &mut Fonts, t: &Theme, x: f32, y: f32, s: &Step, now: f64) {
    let (cx, cy) = (x + 10.0, y + 10.0);
    match s.state {
        StepState::Pending => r.ring(cx, cy, 8.0, 1.5, t.text_faint.alpha(0.6)),
        StepState::Active => {
            r.ring(cx, cy, 8.0, 2.0, t.accent.with_alpha(0.18));
            // `%` on f64 is C's fmod; the C++ literal, not TAU (the spinner's phase must match it).
            #[allow(clippy::approx_constant)]
            let a = ((now * 5.0) % 6.2831853) as f32;
            r.arc(cx, cy, 8.0, 2.0, a, a + 1.9, t.accent, true);
        }
        StepState::Done => {
            let k = ease::out_back(motion::progress(now, s.changed_at, 0.3), 2.0);
            r.circle(cx, cy, 9.0 * k.min(1.0), t.sev_clear.with_alpha(0.18));
            draw_icon(r, Icon::Check, cx - 6.0, cy - 6.0, 12.0, t.sev_clear.alpha(k.min(1.0)), 2.0);
        }
        StepState::Failed => {
            r.circle(cx, cy, 9.0, t.sev_critical.with_alpha(0.18));
            draw_icon(r, Icon::Close, cx - 5.0, cy - 5.0, 10.0, t.sev_critical, 2.0);
        }
    }
    let tc = if s.state == StepState::Pending { t.text_faint } else { t.text };
    f.draw(r, &type_::BODY_STRONG, x + 30.0, y + 1.0, s.title, tc, Align::Left, 0.0);
    if !s.detail.is_empty() && s.state != StepState::Pending {
        let dx = x + 30.0 + f.width(&type_::BODY_STRONG, s.title) + 10.0;
        f.draw(r, &type_::SMALL, dx, y + 2.0, &s.detail, t.text_muted, Align::Left, W as f32 - 30.0 - dx);
    }
}

/// The width the footer message wraps at: wider on success (no buttons beside it).
pub fn message_width(success: bool) -> f32 {
    if success { W as f32 - 60.0 } else { W as f32 - 230.0 }
}

/// The background, the logo with the version, and the button that closes. The caller ends with `pop_alpha`.
fn draw_top(
    renderer: &mut Renderer,
    fonts: &mut Fonts,
    failed: bool,
    now: f64,
    opened_at: f64,
    (mx, my): (f32, f32),
    version: &str,
) -> Vec<ButtonHit> {
    let t = theme();
    let (w, h) = (W as f32, H as f32);
    let fade_in = ease::emphasized(motion::progress(now, opened_at, 0.35));
    renderer.round_rect_gradient(Rect::new(0.0, 0.0, w, h), 0.0, t.window_top, t.window_bottom);
    renderer.shadow(Rect::new(30.0, -110.0, 240.0, 150.0), 75.0, 150.0, t.accent.with_alpha(0.07), 0.0, 0.0);
    renderer.push_alpha(fade_in);
    let mut buttons = Vec::new();

    // Header.
    let (lx, ly) = (30.0, 30.0);
    let dot = if failed { t.sev_critical } else { t.accent };
    draw_logo(renderer, lx, ly, 34.0, t.text, dot);
    fonts.draw(renderer, &type_::WORDMARK, lx + 48.0, ly + 3.0, "VIGIL", t.text, Align::Left, 0.0);
    fonts.draw(
        renderer,
        &type_::CAPTION,
        lx + 48.0,
        ly + 21.0,
        &format!("Version {version}"),
        t.text_faint,
        Align::Left,
        0.0,
    );
    // Close button.
    {
        let cr = Rect::new(w - 46.0, 18.0, 28.0, 28.0);
        let hover = cr.contains(mx, my);
        if hover {
            renderer.round_rect(cr, 7.0, t.surface_hover);
        }
        draw_icon(
            renderer,
            Icon::Close,
            cr.x + 7.0,
            cr.y + 7.0,
            14.0,
            if hover { t.text } else { t.text_muted },
            ICON_STROKE,
        );
        buttons.push(ButtonHit { rc: cr, id: BUTTON_CLOSE });
    }
    buttons
}

/// A button of the footer; with a colour, it is the one the window suggests.
fn draw_button(
    renderer: &mut Renderer,
    fonts: &mut Fonts,
    rc: Rect,
    label: &str,
    fill: Option<Color>,
    (mx, my): (f32, f32),
) {
    let t = theme();
    let hover = rc.contains(mx, my);
    let shade = match fill {
        Some(c) => c.lighter(if hover { 0.08 } else { 0.0 }),
        None => t.surface_raised.mix(&t.surface_hover, if hover { 1.0 } else { 0.0 }),
    };
    renderer.round_rect(rc, t.radius_control, shade);
    if fill.is_none() {
        renderer.round_rect_stroke(rc, t.radius_control, 1.0, t.border_strong);
    }
    let ty = rc.cy() - fonts.line_height(&type_::BODY_STRONG) * 0.5;
    let tc = if fill.is_some() { t.text_on_accent } else { t.text };
    fonts.draw(renderer, &type_::BODY_STRONG, rc.cx(), ty, label, tc, Align::Center, 0.0);
}

/// Draws one frame (`drawFrame`) and returns the clickable areas.
#[allow(clippy::too_many_arguments)]
pub fn draw_frame(
    renderer: &mut Renderer,
    fonts: &mut Fonts,
    snap: &Progress,
    now: f64,
    opened_at: f64,
    mx: f32,
    my: f32,
    version: &str,
) -> Vec<ButtonHit> {
    let t = theme();
    let (w, h) = (W as f32, H as f32);
    let failed = snap.finished && !snap.success;
    let mut buttons = draw_top(renderer, fonts, failed, now, opened_at, (mx, my), version);

    // Headline.
    let hc = if !snap.finished || snap.success { t.text } else { t.sev_critical };
    fonts.draw(renderer, &type_::HEADING, 30.0, 92.0, &snap.headline, hc, Align::Left, 0.0);
    // Steps.
    let mut sy = 140.0;
    for s in &snap.steps {
        draw_step(renderer, fonts, &t, 30.0, sy, s, now);
        sy += 30.0;
    }
    // Footer: message + buttons.
    if snap.finished {
        renderer.rect(Rect::new(30.0, h - 76.0, w - 60.0, 1.0), t.divider);
        fonts.draw_wrapped(
            renderer,
            &type_::SMALL,
            30.0,
            h - 62.0,
            message_width(snap.success),
            &snap.message,
            t.text_muted,
            3.0,
            3,
        );
        if snap.success {
            let f = (1.0 - (now - snap.finished_at) / 3.2).clamp(0.0, 1.0) as f32;
            renderer.round_rect(Rect::new(30.0, h - 10.0, (w - 60.0) * f, 2.0), 1.0, t.accent.alpha(0.5));
        } else {
            let logs = Rect::new(w - 190.0, h - 58.0, 88.0, 32.0);
            let close = Rect::new(w - 94.0, h - 58.0, 64.0, 32.0);
            for (rcb, label, id, fill) in
                [(logs, "Open logs", BUTTON_LOGS, None), (close, "Close", BUTTON_CLOSE, Some(t.accent))]
            {
                draw_button(renderer, fonts, rcb, label, fill, (mx, my));
                buttons.push(ButtonHit { rc: rcb, id });
            }
        }
    } else {
        let what = if snap.waits {
            "You can close this window. Vigil goes on beside the clock."
        } else {
            "Keep this window open until Vigil is active."
        };
        fonts.draw(renderer, &type_::SMALL, 30.0, h - 40.0, what, t.text_faint, Align::Left, 0.0);
    }
    renderer.pop_alpha();
    buttons
}

/// A page that asks something (`ask`): a headline, a text, boxes to tick, and buttons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub headline: String,
    pub text: String,
    /// A list below the text; what does not fit is left out.
    pub lines: Vec<String>,
    pub boxes: Vec<Check>,
    /// From left to right; the last one is what the page is for.
    pub buttons: Vec<(i32, &'static str)>,
    /// That last button takes something away.
    pub removes: bool,
    /// What went wrong.
    pub problem: String,
    /// What is being done; nothing can be clicked meanwhile.
    pub busy: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub label: &'static str,
    pub note: &'static str,
    pub on: bool,
}

/// The first box; the next has the next number.
pub const BOX: i32 = 100;

#[allow(clippy::too_many_arguments)]
pub fn draw_page(
    renderer: &mut Renderer,
    fonts: &mut Fonts,
    page: &Page,
    now: f64,
    opened_at: f64,
    mouse: (f32, f32),
    version: &str,
) -> Vec<ButtonHit> {
    let t = theme();
    let (w, h) = (W as f32, H as f32);
    let mut buttons = draw_top(renderer, fonts, !page.problem.is_empty(), now, opened_at, mouse, version);
    fonts.draw(renderer, &type_::HEADING, 30.0, 92.0, &page.headline, t.text, Align::Left, 0.0);
    let mut y = 124.0;
    for line in fonts.wrap(&type_::BODY, &page.text, w - 60.0) {
        fonts.draw(renderer, &type_::BODY, 30.0, y, &line, t.text_muted, Align::Left, 0.0);
        y += fonts.line_height(&type_::BODY);
    }
    y += 14.0;
    for (i, item) in page.lines.iter().enumerate() {
        let (lines, step) = (fonts.wrap(&type_::SMALL, item, w - 76.0), fonts.line_height(&type_::SMALL));
        let room = h - 84.0 - if i + 1 < page.lines.len() { step } else { 0.0 };
        if y + step * lines.len() as f32 > room {
            fonts.draw(renderer, &type_::SMALL, 44.0, y, "and more", t.text_faint, Align::Left, 0.0);
            break;
        }
        renderer.circle(33.0, y + step * 0.5, 2.0, t.text_faint);
        for line in lines {
            fonts.draw(renderer, &type_::SMALL, 44.0, y, &line, t.text, Align::Left, 0.0);
            y += step;
        }
        y += 4.0;
    }
    for (i, b) in page.boxes.iter().enumerate() {
        let row = Rect::new(24.0, y - 4.0, w - 48.0, 40.0);
        let can = page.busy.is_empty();
        if can && row.contains(mouse.0, mouse.1) {
            renderer.round_rect(row, t.radius_control, t.surface_hover.alpha(0.6));
        }
        let tick = Rect::new(30.0, y + 1.0, 16.0, 16.0);
        if b.on {
            renderer.round_rect(tick, 4.0, t.accent);
            draw_icon(renderer, Icon::Check, tick.x + 2.0, tick.y + 2.0, 12.0, t.text_on_accent, 2.0);
        } else {
            renderer.round_rect_stroke(tick, 4.0, 1.5, t.border_strong);
        }
        fonts.draw(renderer, &type_::BODY_STRONG, 56.0, y, b.label, t.text, Align::Left, 0.0);
        fonts.draw(renderer, &type_::SMALL, 56.0, y + 18.0, b.note, t.text_faint, Align::Left, 0.0);
        if can {
            buttons.push(ButtonHit { rc: row, id: BOX + i as i32 });
        }
        y += 42.0;
    }
    renderer.rect(Rect::new(30.0, h - 76.0, w - 60.0, 1.0), t.divider);
    let mut right = w - 30.0;
    if page.busy.is_empty() {
        for (i, (id, label)) in page.buttons.iter().enumerate().rev() {
            let width = (fonts.width(&type_::BODY_STRONG, label) + 28.0).max(72.0).ceil();
            let rc = Rect::new(right - width, h - 58.0, width, 32.0);
            let last = i + 1 == page.buttons.len();
            let fill = last.then_some(if page.removes { t.sev_critical } else { t.accent });
            draw_button(renderer, fonts, rc, label, fill, mouse);
            buttons.push(ButtonHit { rc, id: *id });
            right -= width + 8.0;
        }
        let mut py = h - 64.0;
        for line in fonts.wrap(&type_::SMALL, &page.problem, right - 38.0) {
            fonts.draw(renderer, &type_::SMALL, 30.0, py, &line, t.sev_critical, Align::Left, 0.0);
            py += fonts.line_height(&type_::SMALL);
        }
    } else {
        let step = Step { title: "", state: StepState::Active, detail: String::new(), changed_at: now };
        draw_step(renderer, fonts, &t, 30.0, h - 52.0, &step, now);
        fonts.draw(renderer, &type_::BODY, 60.0, h - 51.0, &page.busy, t.text_muted, Align::Left, 0.0);
    }
    renderer.pop_alpha();
    buttons
}
