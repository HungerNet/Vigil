//! `src/ui/onboarding.cpp` (removed in P7C-1): the first-run introduction — five short cards over the menu, skippable at
//! every step and replayable from Settings → About or search.

use vigil_ui::anim::{ease, motion, motion_level};
use vigil_ui::cpp::{clampi, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Point, Rect, pt};
use vigil_ui::icons::{Icon, draw_icon, draw_logo, logo_dot_center, logo_dot_radius};
use vigil_ui::theme::themes;
use vigil_ui::widgets::{
    ButtonKind, Ui, button, button_width, divider, hash_id, hash_id_seed, keybind, keycap, keycap_width, mix_id, vk,
};

use crate::host::NullHost;
use crate::state::{Ctx, txt, txta};
use crate::suspicion::{HaloStyle, player_halo, suspicion_label};

const STEPS: i32 = 5;

fn finish(ctx: &mut Ctx<'_>) {
    ctx.state.onboarding_open = false;
    ctx.settings.set_key(ctx.host, "ui.onboarded", 1.0);
}

fn go_to(ctx: &mut Ctx<'_>, step: i32) {
    let step = clampi(step, 0, STEPS - 1);
    if step == ctx.state.onboarding_step {
        return;
    }
    ctx.state.onboarding_step = step;
    ctx.state.onboarding_step_at = ctx.ui.time;
}

fn illo_welcome(ui: &mut Ui, rc: Rect, t0: f64) {
    let t = ui.th();
    let k = ease::out_cubic(motion::progress(ui.time, t0, 0.5));
    let s = 84.0f32;
    let (x, y) = (rc.cx() - s * 0.5, rc.cy() - s * 0.5);
    ui.r.circle(rc.cx(), rc.cy() - 6.0, 70.0 * k, t.accent.with_alpha(0.07));
    ui.r.push_alpha(k);
    draw_logo(&mut ui.r, x, y, s, t.text, Color::new(0.0, 0.0, 0.0, 0.0));
    ui.r.pop_alpha();
    let flame = ease::out_back(motion::progress(ui.time, t0 + 0.3, 0.4), 2.0);
    let d = logo_dot_center();
    let breathe = 1.0 + 0.06 * (ui.time as f32 * 2.2).sin() * if motion_level() > 0.99 { 1.0 } else { 0.0 };
    ui.r.circle(x + d.x * s, y + d.y * s, 13.0 * flame * breathe, t.accent.with_alpha(0.18));
    ui.r.circle(x + d.x * s, y + d.y * s, logo_dot_radius() * s * flame, t.accent);
}

fn illo_pipeline(ui: &mut Ui, rc: Rect, t0: f64) {
    let t = ui.th();
    let nodes =
        [(Icon::Eye, "Observe"), (Icon::Checks, "Check"), (Icon::Evidence, "Evidence"), (Icon::Bolt, "Detection")];
    let gap = (rc.w - 4.0 * 64.0) / 3.0;
    for i in 0..4 {
        let k = ease::out_cubic(motion::progress(ui.time, t0 + 0.08 * f64::from(i), 0.3));
        let x = rc.x + i as f32 * (64.0 + gap);
        let bx = Rect::new(x, rc.cy() - 40.0 + (1.0 - k) * 8.0, 64.0, 64.0);
        ui.r.push_alpha(k);
        let c = if i == 3 { t.sev_alert } else { t.accent };
        ui.r.round_rect(bx, 16.0, c.with_alpha(0.13));
        draw_icon(&mut ui.r, nodes[i as usize].0, bx.x + 20.0, bx.y + 20.0, 24.0, c, 1.6);
        txta(ui, ty::SMALL_STRONG, bx.cx(), bx.b() + 10.0, nodes[i as usize].1, t.text, Align::Center, 0.0);
        ui.r.pop_alpha();
        if i < 3 {
            let lk = ease::out_cubic(motion::progress(ui.time, t0 + 0.08 * f64::from(i) + 0.2, 0.3));
            let (x0, x1) = (bx.r() + 8.0, bx.r() + gap - 8.0);
            ui.r.line(x0, bx.cy(), x0 + (x1 - x0) * lk, bx.cy(), 1.5, t.text_faint, true);
            if motion_level() > 0.01 {
                let f = ((ui.time * 0.7 + f64::from(i) * 0.33) % 1.0) as f32;
                ui.r.circle(x0 + (x1 - x0) * f, bx.cy(), 2.5, t.accent.alpha(lk));
            }
        }
    }
}

fn illo_confidence(ui: &mut Ui, rc: Rect, t0: f64) {
    let t = ui.th();
    let period = 6.0f32;
    let tt = ((ui.time - t0) % f64::from(period)) as f32;
    let mut v = 0f32;
    let hits = [0.6f32, 1.4, 2.1];
    for h in hits {
        if tt >= h {
            v += (100.0 - v) * 0.42;
        }
    }
    let last_hit = 2.1f32;
    if tt > last_hit + 0.6 {
        v *= 0.5f32.powf((tt - last_hit - 0.6) / 1.2);
    }
    let (cx, cy) = (rc.x + 90.0, rc.cy() - 14.0);
    let hs = HaloStyle { confidence: v, cutout: t.window_bottom, ..HaloStyle::default() };
    player_halo(
        ui,
        &mut NullHost,
        hash_id("onb-halo"),
        b"onboarding",
        b"Kestrel",
        Rect::new(cx - 50.0, cy - 50.0, 100.0, 100.0),
        &hs,
    );
    for h in hits {
        let age = tt - h;
        if (0.0..0.6).contains(&age) {
            ui.r.ring(cx, cy, 50.0 + 18.0 * age, 2.0, t.accent.with_alpha(0.5 * (1.0 - age / 0.6)));
        }
    }
    suspicion_label(ui, cx, cy + 60.0, v, Align::Center, true);
    let x = rc.x + 180.0;
    let y0 = rc.y + 18.0;
    let line = |ui: &mut Ui, y: f32, c: Color, head: &str, body: &str| {
        ui.r.circle(x + 5.0, y + 8.0, 4.0, c);
        txt(ui, ty::SMALL_STRONG, x + 18.0, y, head, t.text);
        txta(ui, ty::CAPTION, x + 18.0, y + 18.0, body, t.text_muted, Align::Left, rc.r() - x - 20.0);
    };
    line(ui, y0, t.accent, "Evidence adds", "Each observation adds a share of the remaining headroom.");
    line(ui, y0 + 46.0, t.sev_clear, "Time fades it", "Without new evidence confidence halves on a fixed schedule.");
    line(ui, y0 + 92.0, t.sev_alert, "A gate guards alerts", "Alerts need high confidence and several observations.");
}

fn illo_profile(ui: &mut Ui, rc: Rect, t0: f64) {
    let t = ui.th();
    let panel = Rect::new(rc.x + 30.0, rc.y + 6.0, rc.w - 60.0, rc.h - 12.0);
    ui.r.round_rect(panel, 12.0, t.surface);
    ui.r.round_rect_stroke(panel, 12.0, 1.0, t.border);
    ui.r.circle(panel.x + 31.0, panel.y + 29.0, 15.0, t.chart[4].with_alpha(0.4));
    ui.r.arc(panel.x + 31.0, panel.y + 29.0, 18.0, 2.5, 0.0, 4.2, t.severity(72.0), true);
    ui.r.round_rect(Rect::new(panel.x + 56.0, panel.y + 18.0, 90.0, 8.0), 4.0, t.text);
    ui.r.round_rect(Rect::new(panel.x + 56.0, panel.y + 32.0, 140.0, 6.0), 3.0, t.text_faint);
    let tabs_l = ["Summary", "Evidence", "Behavior", "Identity"];
    let active = (((ui.time - t0) / 1.4) % 4.0) as i32;
    let mut tx = panel.x + 16.0;
    for (i, l) in tabs_l.iter().enumerate() {
        let w =
            txt(ui, ty::SMALL_STRONG, tx, panel.y + 56.0, l, if i as i32 == active { t.text } else { t.text_faint });
        if i as i32 == active {
            ui.r.round_rect(Rect::new(tx, panel.y + 76.0, w, 2.0), 1.0, t.accent);
        }
        tx += w + 20.0;
    }
    let plot = Rect::new(panel.x + 16.0, panel.y + 92.0, panel.w - 32.0, panel.h - 106.0);
    let mut pts: Vec<Point> = Vec::new();
    for i in 0..=30 {
        let f = i as f32 / 30.0;
        let v = 0.15 + 0.6 * maxf(0.0, (f * 3.4 - 0.6).sin()) * if f > 0.25 { 1.0 } else { 0.0 };
        pts.push(pt(plot.x + plot.w * f, plot.b() - plot.h * v));
    }
    ui.r.area_under(&pts, plot.b(), t.sev_alert.with_alpha(0.18), t.sev_alert.with_alpha(0.0));
    ui.r.polyline(&pts, 1.6, t.sev_alert, false);
    for f in [0.35f32, 0.5, 0.62] {
        ui.r.diamond(plot.x + plot.w * f, plot.y + 4.0, 4.0, t.sev_alert);
    }
}

struct Step {
    over: &'static str,
    title: &'static str,
    body: &'static str,
}

const STEP_TEXT: [Step; 5] = [
    Step {
        over: "WELCOME",
        title: "Vigil keeps watch",
        body: "Vigil observes the players around you and measures their behavior against what vanilla Minecraft allows. It never guesses: everything it reports is backed by numbers you can inspect.",
    },
    Step {
        over: "HOW DETECTIONS WORK",
        title: "From observation to detection",
        body: "Every game tick, eleven checks study each player in view. When behavior departs from vanilla, the check records evidence: what was measured, the limit it broke, and why that matters.",
    },
    Step {
        over: "CONFIDENCE",
        title: "Confidence is earned, and it fades",
        body: "Evidence builds a confidence score for each check. One odd moment is never enough; a detection needs sustained, independent evidence, and confidence settles back when behavior returns to normal.",
    },
    Step {
        over: "INVESTIGATIONS",
        title: "Every player has a profile",
        body: "Open a player to see how their confidence evolved, the evidence behind it, how they fight and move, and who they might be when nicked. Detection notifications lead straight there.",
    },
    Step {
        over: "MAKE IT YOURS",
        title: "Two things worth knowing",
        body: "Choose the key that opens Vigil, and remember search: press Ctrl K anywhere to find any player, check or setting.",
    },
];

pub fn draw(ctx: &mut Ctx<'_>, win: Rect) {
    let t = ctx.ui.th();
    let step_at = ctx.state.onboarding_step_at;
    let inn = ease::emphasized(motion::progress(
        ctx.ui.time,
        step_at - if ctx.state.onboarding_step == 0 { 0.0 } else { 10.0 },
        motion::MODAL_IN,
    ));
    ctx.ui.r.round_rect(win, t.radius_window, Color::new(0.0, 0.0, 0.0, (if t.light { 0.22 } else { 0.45 }) * inn));

    // Keyboard.
    if ctx.ui.capture_key == 0 {
        if ctx.ui.consume_key(vk::RIGHT).is_some() || ctx.ui.consume_key(vk::RETURN).is_some() {
            if ctx.state.onboarding_step == STEPS - 1 {
                finish(ctx);
                return;
            }
            let s = ctx.state.onboarding_step + 1;
            go_to(ctx, s);
        }
        if ctx.ui.consume_key(vk::LEFT).is_some() {
            let s = ctx.state.onboarding_step - 1;
            go_to(ctx, s);
        }
    }

    let w = minf(640.0, win.w - 80.0);
    let h = 470.0f32;
    let panel =
        Rect::new(win.cx() - w * 0.5, win.cy() - h * 0.5 + (1.0 - inn) * motion::travel(motion::MODAL_TRAVEL), w, h);
    let ui = &mut *ctx.ui;
    ui.r.push_alpha(inn);
    ui.r.shadow(panel, 20.0, 50.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.22 } else { 0.6 }), 18.0, 0.0);
    ui.r.round_rect_gradient(panel, 20.0, t.window_top.lighter(if t.light { 0.0 } else { 0.02 }), t.window_bottom);
    ui.r.round_rect_stroke(panel, 20.0, 1.0, t.border_strong);

    let step = ctx.state.onboarding_step;
    let step_at = ctx.state.onboarding_step_at;
    let k = ease::emphasized(motion::progress(ui.time, step_at, 0.24));
    let illo = Rect::new(panel.x + 40.0, panel.y + 34.0, panel.w - 80.0, 170.0);
    ui.r.push_alpha(k);
    ui.r.push_offset((1.0 - k) * motion::travel(16.0), 0.0);
    match step {
        0 => illo_welcome(ui, illo, step_at),
        1 => illo_pipeline(ui, illo, step_at),
        2 => illo_confidence(ui, illo, step_at),
        3 => illo_profile(ui, illo, step_at),
        _ => {}
    }
    let s = &STEP_TEXT[clampi(step, 0, STEPS - 1) as usize];
    let mut ty_ = panel.y + if step == 4 { 40.0 } else { 226.0 };
    txt(ui, ty::OVERLINE, panel.x + 40.0, ty_, s.over, t.accent);
    txt(ui, ty::HEADING, panel.x + 40.0, ty_ + 18.0, s.title, t.text);
    ty_ += 58.0;
    ty_ +=
        ui.fonts.draw_wrapped(&mut ui.r, &ty::BODY, panel.x + 40.0, ty_, panel.w - 80.0, s.body, t.text_muted, 5.0, 0);
    if step == 4 {
        ty_ += 22.0;
        if let Some(mi) = ctx.settings.index_of("ui.menuKey") {
            let ui = &mut *ctx.ui;
            txt(ui, ty::BODY_STRONG, panel.x + 40.0, ty_ + 7.0, "Open Vigil with", t.text);
            let mut code = ctx.settings.get(mi).i();
            if keybind(ui, hash_id("onb-key"), Rect::new(panel.x + 200.0, ty_, 160.0, 32.0), &mut code) {
                ctx.settings.set(ctx.host, mi, f64::from(code));
            }
            let ui = &mut *ctx.ui;
            if ui.capture_key == hash_id("onb-key") {
                txt(ui, ty::CAPTION, panel.x + 372.0, ty_ + 9.0, "Press a key \u{b7} Esc cancels", t.accent);
            }
        }
        ty_ += 50.0;
        let ui = &mut *ctx.ui;
        txt(ui, ty::BODY_STRONG, panel.x + 40.0, ty_ + 4.0, "Search anything", t.text);
        let mut kx = panel.x + 200.0;
        for kk in ["Ctrl", "K"] {
            let kw = keycap_width(ui, kk);
            keycap(ui, Rect::new(kx, ty_ + 2.0, kw, 22.0), kk);
            kx += kw + 6.0;
        }
        txt(ui, ty::SMALL, kx + 6.0, ty_ + 4.0, "or  /", t.text_muted);
        ty_ += 46.0;
        txt(ui, ty::BODY_STRONG, panel.x + 40.0, ty_ + 4.0, "Theme", t.text);
        let th = ctx.settings.index_of("ui.theme");
        let mut sx = panel.x + 200.0;
        let all = themes();
        for (i, th_i) in all.iter().enumerate() {
            let sw = Rect::new(sx, ty_ - 2.0, 30.0, 30.0);
            let id = hash_id_seed(th_i.name, 7171);
            let (clicked, _, _) = ctx.ui.pressable(id, &sw);
            if clicked {
                if let Some(ti) = th {
                    ctx.settings.set(ctx.host, ti, i as f64);
                }
            }
            let sel = th.is_some_and(|ti| ctx.settings.get(ti).i() == i as i32);
            let ui = &mut *ctx.ui;
            ui.r.circle(sw.cx(), sw.cy(), 12.0, th_i.window_top);
            ui.r.circle(sw.cx(), sw.cy(), 6.0, th_i.accent);
            ui.r.ring(
                sw.cx(),
                sw.cy(),
                12.0,
                if sel { 2.0 } else { 1.0 },
                if sel { t.accent } else { t.border_strong },
            );
            ui.tooltip(mix_id(id, 1), &sw, th_i.name.to_string());
            sx += 36.0;
        }
    }
    let ui = &mut *ctx.ui;
    ui.r.pop_offset();
    ui.r.pop_alpha();

    // Footer: progress dots, skip, back/next.
    let fy = panel.b() - 58.0;
    divider(ui, panel.x + 24.0, panel.r() - 24.0, fy - 12.0);
    for i in 0..STEPS {
        let active = ui.anim(hash_id_seed("onb-dot", i as u64), if i == step { 1.0 } else { 0.0 }, motion::SELECT);
        let dw = 7.0 + 14.0 * active;
        let dx = panel.x + 40.0 + i as f32 * 16.0 + if i > step { 14.0 } else { 0.0 };
        ui.r.round_rect(Rect::new(dx, fy + 14.0, dw, 7.0), 3.5, t.text_faint.mix(&t.accent, active));
    }
    let last = step == STEPS - 1;
    let next_l = if last { "Start using Vigil" } else { "Next" };
    let nw = button_width(ui, next_l, !last);
    if button(
        ui,
        hash_id("onb-next"),
        Rect::new(panel.r() - 40.0 - nw, fy + 2.0, nw, 34.0),
        next_l,
        ButtonKind::Primary,
        if last { None } else { Some(Icon::ArrowRight) },
    ) {
        if last {
            finish(ctx);
        } else {
            go_to(ctx, step + 1);
        }
    }
    let ui = &mut *ctx.ui;
    if step > 0 {
        let bw = button_width(ui, "Back", false);
        if button(
            ui,
            hash_id("onb-back"),
            Rect::new(panel.r() - 48.0 - nw - bw, fy + 2.0, bw, 34.0),
            "Back",
            ButtonKind::Ghost,
            None,
        ) {
            go_to(ctx, step - 1);
        }
    } else {
        let bw = button_width(ui, "Skip", false);
        if button(
            ui,
            hash_id("onb-skip"),
            Rect::new(panel.r() - 48.0 - nw - bw, fy + 2.0, bw, 34.0),
            "Skip",
            ButtonKind::Ghost,
            None,
        ) {
            finish(ctx);
        }
    }
    ctx.ui.r.pop_alpha();
}
