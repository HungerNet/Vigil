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
        f.draw(r, &type_::SMALL, dx, y + 2.0, &s.detail, t.text_muted, Align::Left, 220.0);
    }
}

/// The width the footer message wraps at: wider on success (no buttons beside it).
pub fn message_width(success: bool) -> f32 {
    if success { W as f32 - 60.0 } else { W as f32 - 230.0 }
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
    let fade_in = ease::emphasized(motion::progress(now, opened_at, 0.35));
    renderer.round_rect_gradient(Rect::new(0.0, 0.0, w, h), 0.0, t.window_top, t.window_bottom);
    renderer.shadow(Rect::new(30.0, -110.0, 240.0, 150.0), 75.0, 150.0, t.accent.with_alpha(0.07), 0.0, 0.0);
    renderer.push_alpha(fade_in);
    let mut buttons = Vec::new();

    // Header.
    let (lx, ly) = (30.0, 30.0);
    let dot = if snap.finished && !snap.success { t.sev_critical } else { t.accent };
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
            for (rcb, label, id, primary) in
                [(logs, "Open logs", BUTTON_LOGS, false), (close, "Close", BUTTON_CLOSE, true)]
            {
                let hover = rcb.contains(mx, my);
                let fill: Color = if primary {
                    t.accent.lighter(if hover { 0.08 } else { 0.0 })
                } else {
                    t.surface_raised.mix(&t.surface_hover, if hover { 1.0 } else { 0.0 })
                };
                renderer.round_rect(rcb, t.radius_control, fill);
                if !primary {
                    renderer.round_rect_stroke(rcb, t.radius_control, 1.0, t.border_strong);
                }
                let ty = rcb.cy() - fonts.line_height(&type_::BODY_STRONG) * 0.5;
                let tc = if primary { t.text_on_accent } else { t.text };
                fonts.draw(renderer, &type_::BODY_STRONG, rcb.cx(), ty, label, tc, Align::Center, 0.0);
                buttons.push(ButtonHit { rc: rcb, id });
            }
        }
    } else {
        fonts.draw(
            renderer,
            &type_::SMALL,
            30.0,
            h - 40.0,
            "Keep this window open until Vigil is active.",
            t.text_faint,
            Align::Left,
            0.0,
        );
    }
    renderer.pop_alpha();
    buttons
}
