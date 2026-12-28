//! The Evidence tab of a profile — the investigation workspace: the
//! timeline (suspicion curve, per-check evidence lanes, detections) → observations → the inspector
//! (reasoning, how confidence formed, measured values against limits, debug output).

use vigil_detection::evidence::{Detection, Evidence, Role};
use vigil_detection::msvcsort;
use vigil_detection::session::PlayerRecord;
use vigil_ui::anim::motion;
use vigil_ui::cpp::{clampd, maxd, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    Cursor, Id, Ui, begin_scroll, card, chip, chip_width, empty_state, end_scroll, format_clock, format_number,
    hash_bytes, hash_id, hash_id_seed, meter, mix_id, section_header, segmented,
};

use crate::common::{ago_label, sparkline};
use crate::pages::replay;
use crate::plain;
use crate::state::{Ctx, s, tw, txt, txta};
use crate::suspicion::{tier_color, tier_name, tier_of};

fn find_evidence(r: &PlayerRecord, id: u64) -> Option<&Evidence> {
    r.evidence.iter().find(|e| e.id == id)
}

fn find_detection(r: &PlayerRecord, id: u64) -> Option<&Detection> {
    r.detections.iter().find(|d| d.id == id)
}

struct Hit {
    x: f32,
    y: f32,
    ev: u64,
    det: u64,
    tip: String,
}

fn timeline(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect) {
    let t = ctx.ui.th();
    let checks = ctx.e.checks();
    let start = ctx.session_start();
    card(ctx.ui, rc, false, -1.0);
    section_header(ctx.ui, rc.x + 22.0, rc.y + 18.0, "TIMELINE", "");
    let windows = vec!["1 min".to_string(), "5 min".to_string(), "15 min".to_string(), "Session".to_string()];
    segmented(
        ctx.ui,
        hash_id("tl-window"),
        Rect::new(rc.r() - 300.0, rc.y + 10.0, 282.0, 28.0),
        &windows,
        &mut ctx.state.timeline_window,
    );

    let t1 = ctx.now_ms;
    let spans = [60e3, 300e3, 900e3];
    let tw_ = ctx.state.timeline_window;
    let mut t0 = if (0..3).contains(&tw_) { t1 - spans[tw_ as usize] } else { start.min(p.first_seen_ms) };
    if t1 - t0 < 10e3 {
        t0 = t1 - 10e3;
    }
    let label_w = 104.0f32;
    let plot = Rect::new(rc.x + 22.0 + label_w, rc.y + 50.0, rc.w - 44.0 - label_w, rc.h - 84.0);
    let x_of = |tm: f64| plot.x + ((tm - t0) / (t1 - t0)) as f32 * plot.w;

    let mut lanes: Vec<usize> = (0..p.checks.len()).filter(|&i| p.checks[i].evidence > 0).collect();
    msvcsort::sort_by(&mut lanes, |&a, &b| p.checks[a].peak > p.checks[b].peak);
    lanes.truncate(4);
    let chart_h = 62.0f32;
    let lane_h = if lanes.is_empty() { 0.0 } else { minf(26.0, (plot.h - chart_h - 8.0) / lanes.len() as f32) };
    let chart = Rect::new(plot.x, plot.y, plot.w, chart_h);

    let ui = &mut *ctx.ui;
    let ticks = 5;
    for i in 0..=ticks {
        let x = plot.x + plot.w * i as f32 / ticks as f32;
        ui.r.rect(Rect::new(x, plot.y, 1.0, plot.h), t.divider);
        let sec_ago = (t1 - t0) * (1.0 - f64::from(i) / f64::from(ticks)) / 1000.0;
        let lbl = if i == ticks { "now".to_string() } else { format!("-{}", format_clock(sec_ago)) };
        let align = if i == 0 {
            Align::Left
        } else if i == ticks {
            Align::Right
        } else {
            Align::Center
        };
        txta(ui, ty::CAPTION, x, plot.b() + 8.0, &lbl, t.text_faint, align, 0.0);
    }
    ui.r.rect(Rect::new(chart.x, chart.b() - chart.h * 0.5, chart.w, 1.0), t.sev_notice.with_alpha(0.18));
    txt(ui, ty::CAPTION, rc.x + 22.0, chart.y + 2.0, "Suspicion", t.text_muted);
    txt(
        ui,
        ty::NUMERIC_CAPTION,
        rc.x + 22.0,
        chart.y + 18.0,
        &format!("{}% now", format_number(f64::from(p.suspicion), 0)),
        t.severity(p.suspicion),
    );
    ui.r.push_clip(chart.inset2(0.0, -2.0));
    sparkline(ui, chart, &p.suspicion_history, t0, t1, t.severity(maxf(p.suspicion, p.peak_suspicion * 0.7)), true);
    ui.r.pop_clip();

    let mut hits: Vec<Hit> = Vec::new();
    for d in &p.detections {
        if d.time_ms < t0 {
            continue;
        }
        let x = x_of(d.time_ms);
        ui.r.rect(Rect::new(x - 0.5, plot.y, 1.0, plot.h), t.sev_alert.with_alpha(0.35));
        let sel = ctx.state.selected_detection == d.id;
        if sel {
            ui.r.ring(x, chart.y + 6.0, 9.0, 1.5, t.accent);
        }
        ui.r.diamond(x, chart.y + 6.0, 5.5, t.sev_alert);
        hits.push(Hit {
            x,
            y: chart.y + 6.0,
            ev: 0,
            det: d.id,
            tip: format!(
                "Detection \u{b7} {} {}%",
                checks[d.check as usize].base.name,
                format_number(f64::from(d.confidence), 0)
            ),
        });
    }
    for (li, &ci) in lanes.iter().enumerate() {
        let ly = chart.b() + 8.0 + lane_h * li as f32;
        let lane = Rect::new(plot.x, ly, plot.w, lane_h);
        ui.r.round_rect(lane.inset2(0.0, 3.0), 6.0, t.inset.alpha(0.55));
        txta(
            ui,
            ty::CAPTION,
            rc.x + 22.0,
            lane.cy() - 7.0,
            checks[ci].base.name,
            t.text_muted,
            Align::Left,
            label_w - 8.0,
        );
        for e in &p.evidence {
            if e.check != ci as i32 || e.time_ms < t0 {
                continue;
            }
            let x = x_of(e.time_ms);
            let sel = ctx.state.selected_evidence == e.id;
            let rad = 2.8 + 3.0 * e.severity;
            let c = t.severity(e.confidence_after);
            if sel {
                ui.r.ring(x, lane.cy(), rad + 4.0, 1.5, t.accent);
            }
            ui.r.circle(x, lane.cy(), rad, c);
            hits.push(Hit { x, y: lane.cy(), ev: e.id, det: 0, tip: s(&e.summary).into_owned() });
        }
    }
    if lanes.is_empty() {
        txta(
            ui,
            ty::SMALL,
            plot.cx(),
            chart.b() + 18.0,
            "No evidence for this player yet",
            t.text_faint,
            Align::Center,
            0.0,
        );
    }
    let (mx, my) = (ui.input.mx - ui.r.offset_x(), ui.input.my - ui.r.offset_y());
    if ui.hover(&plot.inset(-6.0)) {
        let mut best: Option<&Hit> = None;
        let mut bd = 9.0f32;
        for h in &hits {
            let d = (h.x - mx).hypot(h.y - my);
            if d < bd {
                bd = d;
                best = Some(h);
            }
        }
        if let Some(b) = best {
            ui.cursor = Cursor::Hand;
            ui.tooltip(
                mix_id(hash_id("tl-hit"), if b.ev != 0 { b.ev } else { b.det.wrapping_add(1u64 << 40) }),
                &Rect::new(b.x - 6.0, b.y - 6.0, 12.0, 12.0),
                b.tip.clone(),
            );
            if ui.input.pressed[0] {
                ctx.state.selected_evidence = b.ev;
                ctx.state.selected_detection = b.det;
                ctx.state.inspector_tab = 0;
            }
        } else {
            ui.r.rect(Rect::new(mx, plot.y, 1.0, plot.h), t.text_faint.alpha(0.5));
            let tm = t0 + f64::from((mx - plot.x) / plot.w) * (t1 - t0);
            let mut v = 0f32;
            for pt in p.suspicion_history.iter() {
                if pt.time_ms > tm {
                    break;
                }
                v = pt.value;
            }
            let lbl = format!("{}% \u{b7} -{}", format_number(f64::from(v), 0), format_clock((t1 - tm) / 1000.0));
            let lw = tw(ui, ty::CAPTION, &lbl) + 12.0;
            let tag = Rect::new(minf(mx + 6.0, plot.r() - lw), plot.y - 2.0, lw, 18.0);
            ui.r.round_rect(tag, 5.0, t.surface_raised);
            txt(ui, ty::CAPTION, tag.x + 6.0, tag.y + 2.0, &lbl, t.text);
        }
    }
}

fn evidence_list(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect) {
    let t = ctx.ui.th();
    let checks = ctx.e.checks();
    let start = ctx.session_start();
    card(ctx.ui, rc, false, -1.0);
    section_header(ctx.ui, rc.x + 22.0, rc.y + 18.0, "OBSERVATIONS", "");
    let present: Vec<i32> = (0..p.checks.len()).filter(|&i| p.checks[i].evidence > 0).map(|i| i as i32).collect();
    // A chip of each check that said something: beside the title, and below it where they need more room.
    let mut cx = rc.x + 22.0 + tw(ctx.ui, ty::OVERLINE, "OBSERVATIONS") + 16.0;
    let mut below = 0.0;
    let mut filter_chip = |ctx: &mut Ctx<'_>, check: i32, label: &str| {
        let ui = &mut *ctx.ui;
        let cw = chip_width(ui, label);
        if cx + cw > rc.r() - 16.0 {
            cx = rc.x + 22.0;
            below += 26.0;
        }
        let chr = Rect::new(cx, rc.y + 14.0 + below, cw, 20.0);
        let on = ctx.state.evidence_filter_check == check;
        if ui.pressable(hash_id_seed("evf", (check + 10) as u64), &chr).0 {
            ctx.state.evidence_filter_check = check;
        }
        chip(ui, chr, label, if on { t.accent } else { t.text_muted }, false);
        if on {
            ui.r.round_rect_stroke(chr, 10.0, 1.0, t.accent.with_alpha(0.5));
        }
        cx += cw + 6.0;
    };
    filter_chip(ctx, -1, "All");
    for &ci in &present {
        filter_chip(ctx, ci, checks[ci as usize].base.name);
    }

    let view = Rect::new(rc.x + 6.0, rc.y + 44.0 + below, rc.w - 12.0, rc.h - 50.0 - below);
    let items: Vec<&Evidence> = p
        .evidence
        .iter()
        .rev()
        .filter(|e| ctx.state.evidence_filter_check < 0 || e.check == ctx.state.evidence_filter_check)
        .collect();
    if items.is_empty() {
        empty_state(
            ctx.ui,
            view,
            Icon::Layers,
            "No observations",
            "Nothing unusual has been recorded for this player.",
        );
        return;
    }
    let sid = hash_id_seed("ev-list", hash_bytes(&p.key));
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = view.y + off;
    for e in items {
        let row = Rect::new(view.x, y, view.w, 46.0);
        if row.b() >= view.y && row.y <= view.b() {
            let rid = mix_id(hash_id("evrow"), e.id);
            let sel = ctx.state.selected_evidence == e.id;
            let (clicked, h, _) = ctx.ui.pressable(rid, &row);
            if clicked {
                ctx.state.selected_evidence = e.id;
                ctx.state.selected_detection = 0;
                ctx.state.inspector_tab = 0;
            }
            let ui = &mut *ctx.ui;
            let hv = ui.anim(
                mix_id(rid, 1),
                if sel {
                    1.0
                } else if h {
                    0.5
                } else {
                    0.0
                },
                motion::HOVER,
            );
            if hv > 0.01 {
                ui.r.round_rect(
                    row.inset2(4.0, 2.0),
                    9.0,
                    (if sel { t.accent_soft() } else { t.surface_hover }).alpha(if sel { 1.0 } else { hv * 1.6 }),
                );
            }
            let c = t.severity(e.confidence_after);
            ui.r.circle(row.x + 20.0, row.cy(), 4.0, c);
            txt(ui, ty::MONO, row.x + 34.0, row.cy() - 8.0, &format_clock((e.time_ms - start) / 1000.0), t.text_faint);
            txta(
                ui,
                ty::SMALL_STRONG,
                row.x + 84.0,
                row.y + 7.0,
                checks[e.check as usize].base.name,
                t.text,
                Align::Left,
                110.0,
            );
            txta(ui, ty::SMALL, row.x + 84.0, row.y + 25.0, &s(&e.summary), t.text_muted, Align::Left, row.w - 150.0);
            txta(
                ui,
                ty::NUMERIC_CAPTION,
                row.r() - 14.0,
                row.y + 8.0,
                &format!("+{}", format_number(f64::from(e.contribution), 1)),
                t.text_faint,
                Align::Right,
                0.0,
            );
            txta(
                ui,
                ty::NUMERIC,
                row.r() - 14.0,
                row.y + 24.0,
                &format!("{}%", format_number(f64::from(e.confidence_after), 0)),
                c,
                Align::Right,
                0.0,
            );
        }
        y += 46.0;
    }
    end_scroll(ctx.ui, sid, view, y - (view.y + off) + 6.0);
}

fn unit_suffix(unit: &[u8]) -> String {
    if unit.is_empty() {
        return String::new();
    }
    if unit == b"%" || unit == "\u{b0}".as_bytes() || unit == b"x" {
        s(unit).into_owned()
    } else {
        format!(" {}", s(unit))
    }
}

fn value_text(v: f64, unit: &[u8]) -> String {
    let whole = (v - v.round()).abs() < 1e-9;
    let d = if whole || v.abs() >= 100.0 {
        0
    } else if v.abs() >= 10.0 {
        1
    } else {
        2
    };
    format_number(v, d) + &unit_suffix(unit)
}

fn envelope_block(ui: &mut Ui, e: &Evidence, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.th();
    let env = &e.envelope;
    if !env.valid() {
        return y;
    }
    let mut y = y;
    txt(ui, ty::OVERLINE, x, y, "EXPECTED VS OBSERVED", t.text_faint);
    y += 20.0;
    let mut cols: Vec<(&str, String, Color)> = Vec::new();
    if env.has_expected {
        cols.push(("Vanilla", value_text(env.expected, &env.unit), t.text));
    }
    cols.push(("Limit", value_text(env.limit, &env.unit), t.text));
    cols.push(("Observed", value_text(env.observed, &env.unit), t.severity(e.confidence_after)));
    let col_w = w / cols.len() as f32;
    for (i, (label, value, c)) in cols.iter().enumerate() {
        let cx = x + col_w * i as f32;
        txta(ui, ty::CAPTION, cx, y, label, t.text_faint, Align::Left, col_w - 6.0);
        if *label == "Limit" {
            ui.tooltip(
                hash_id_seed("env-limit", hash_bytes(&e.summary)),
                &Rect::new(cx, y - 2.0, col_w - 6.0, 36.0),
                (if env.upper {
                    "Legitimate play stays at or below this value in this player's context."
                } else {
                    "Legitimate play reaches at least this value in this player's context."
                })
                .to_string(),
            );
        }
        txta(ui, ty::NUMERIC, cx, y + 16.0, value, *c, Align::Left, col_w - 6.0);
    }
    y += 42.0;
    let mut hi = maxd(maxd(env.observed, env.limit), if env.has_expected { env.expected } else { 0.0 });
    hi = if hi <= 0.0 { 1.0 } else { hi * 1.15 };
    let bar = Rect::new(x, y, w, 8.0);
    let px = |v: f64| bar.x + bar.w * clampd(v / hi, 0.0, 1.0) as f32;
    ui.r.round_rect(bar, 4.0, t.inset);
    let lx = px(env.limit);
    let band =
        if env.upper { Rect::new(bar.x, bar.y, lx - bar.x, bar.h) } else { Rect::new(lx, bar.y, bar.r() - lx, bar.h) };
    ui.r.round_rect(band, 4.0, t.sev_clear.with_alpha(0.28));
    ui.r.rect(Rect::new(lx - 0.75, bar.y - 4.0, 1.5, bar.h + 8.0), t.text.alpha(0.7));
    if env.has_expected {
        let ex = px(env.expected);
        ui.r.rect(Rect::new(ex - 0.75, bar.y, 1.5, bar.h), t.text_muted);
    }
    let oc = t.severity(e.confidence_after);
    ui.r.circle(px(env.observed), bar.cy(), 6.0, t.surface_raised);
    ui.r.circle(px(env.observed), bar.cy(), 4.5, oc);
    y += 20.0;
    let dev = env.deviation();
    let why = if dev <= 0.0005 {
        "At the edge of what legitimate play produces.".to_string()
    } else {
        format!(
            "{}% {} what legitimate play can produce.",
            format_number(dev * 100.0, if dev >= 0.1 { 0 } else { 1 }),
            if env.upper { "beyond" } else { "short of" }
        )
    };
    y += ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, x, y, w, &why, t.text, 3.0, 0) + 4.0;
    if !env.context.is_empty() {
        let mut line = "Context: ".to_string();
        for (i, c) in env.context.iter().enumerate() {
            if i > 0 {
                line += " \u{b7} ";
            }
            line += &s(c);
        }
        y += ui.fonts.draw_wrapped(&mut ui.r, &ty::CAPTION, x, y, w, &line, t.text_faint, 3.0, 0) + 4.0;
    }
    y + 12.0
}

fn value_table(ui: &mut Ui, e: &Evidence, x: f32, y: f32, w: f32) -> f32 {
    let t = ui.th();
    let mut y = y;
    for v in &e.values {
        if e.envelope.valid() && (v.role == Role::Expected || (v.has_limit && v.name == e.envelope.quantity)) {
            continue;
        }
        txta(ui, ty::SMALL, x, y, &s(&v.name), t.text_muted, Align::Left, w * 0.55);
        let d = if v.value.abs() >= 100.0 {
            0
        } else if v.value.abs() >= 10.0 {
            1
        } else {
            2
        };
        let val = format_number(v.value, d) + &unit_suffix(&v.unit);
        txta(ui, ty::SMALL_STRONG, x + w, y, &val, t.text, Align::Right, 0.0);
        y += 18.0;
        if v.has_limit && v.limit != 0.0 {
            let frac = clampd(v.value / (v.limit * 1.5), 0.0, 1.0) as f32;
            let over = v.value > v.limit;
            let bar = Rect::new(x, y + 1.0, w, 5.0);
            meter(ui, bar, frac, (if over { t.sev_alert } else { t.sev_clear }).alpha(0.9));
            let lx = x + w * (1.0 / 1.5);
            ui.r.rect(Rect::new(lx - 0.75, y - 2.0, 1.5, 11.0), t.text.alpha(0.6));
            txt(
                ui,
                ty::CAPTION,
                lx + 5.0,
                y + 6.0,
                &format!("limit {}", format_number(v.limit, if v.limit.abs() >= 10.0 { 1 } else { 2 })),
                t.text_faint,
            );
            y += 24.0;
        }
        y += 6.0;
    }
    y
}

fn formation(ctx: &mut Ctx<'_>, ev: &Evidence, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let chk = &ctx.e.checks()[ev.check as usize];
    let cfg = ctx.live();
    let params = chk.base.confidence_params(&cfg);
    let before = maxf(0.0, ev.confidence_after - ev.contribution);
    let strength = ev.weight * ev.severity;
    let headroom = 100.0 - before;
    let fraction = if headroom > 0.01 { ev.contribution / headroom } else { 0.0 };
    let ui = &mut *ctx.ui;
    let mut y = y;
    txt(ui, ty::OVERLINE, x, y, "CONFIDENCE", t.text_faint);
    y += 20.0;
    let bar = Rect::new(x, y, w, 8.0);
    ui.r.round_rect(bar, 4.0, t.inset);
    ui.r.push_clip(bar);
    ui.r.rect(Rect::new(bar.x, bar.y, bar.w * before / 100.0, bar.h), t.severity(before).alpha(0.55));
    ui.r.rect(
        Rect::new(bar.x + bar.w * before / 100.0, bar.y, bar.w * ev.contribution / 100.0, bar.h),
        t.severity(ev.confidence_after),
    );
    ui.r.pop_clip();
    y += 16.0;
    let mut lx = x + txt(ui, ty::NUMERIC, x, y, &format!("+{}", format_number(f64::from(ev.contribution), 1)), t.text);
    lx += txt(ui, ty::SMALL, lx, y, " \u{2192} ", t.text_faint);
    lx += txt(ui, ty::NUMERIC, lx, y, &format!("{}%", format_number(f64::from(ev.confidence_after), 0)), t.text);
    let tier = tier_of(ev.confidence_after);
    txt(ui, ty::SMALL, lx + 8.0, y, tier_name(tier), tier_color(&t, tier));
    y += 26.0;
    let lbl = if ctx.state.inspector_details { "Hide details" } else { "How this was calculated" };
    let dr = Rect::new(x - 4.0, y - 4.0, tw(ui, ty::SMALL_STRONG, lbl) + 30.0, 24.0);
    let (clicked, dh, _) = ui.pressable(hash_id("insp-details"), &dr);
    if clicked {
        ctx.state.inspector_details = !ctx.state.inspector_details;
    }
    draw_icon(
        &mut ui.r,
        if ctx.state.inspector_details { Icon::ChevronDown } else { Icon::ChevronRight },
        x,
        y,
        14.0,
        if dh { t.text } else { t.accent },
        1.6,
    );
    txt(ui, ty::SMALL_STRONG, x + 18.0, y - 1.0, lbl, if dh { t.text } else { t.accent });
    y += 26.0;
    if !ctx.state.inspector_details {
        return y + 4.0;
    }
    let lines = [
        (
            "Strength = weight \u{d7} severity".to_string(),
            format!(
                "{} \u{d7} {} = {}",
                format_number(f64::from(ev.weight), 2),
                format_number(f64::from(ev.severity), 2),
                format_number(f64::from(strength), 2)
            ),
        ),
        ("Headroom = 100 \u{2212} before".to_string(), format_number(f64::from(headroom), 1)),
        (
            format!("Share of headroom (gain {})", format_number(f64::from(params.gain), 2)),
            format!("{}%", format_number(f64::from(fraction * 100.0), 1)),
        ),
        ("Added".to_string(), format!("+{} points", format_number(f64::from(ev.contribution), 1))),
    ];
    for (label, value) in &lines {
        txta(ui, ty::SMALL, x, y, label, t.text_muted, Align::Left, w * 0.62);
        txta(ui, ty::SMALL_STRONG, x + w, y, value, t.text, Align::Right, 0.0);
        y += 19.0;
    }
    y += 4.0;
    let text = format!(
        "Confidence halves every {} s of normal play. A detection needs {}% and {} observations within {} s.",
        format_number(f64::from(params.half_life_sec), 0),
        format_number(f64::from(params.alert_threshold), 0),
        params.min_evidence,
        format_number(f64::from(params.window_sec), 0)
    );
    y += ui.fonts.draw_wrapped(&mut ui.r, &ty::CAPTION, x, y, w, &text, t.text_faint, 3.0, 0) + 12.0;
    y
}

fn inspector(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect) {
    let t = ctx.ui.th();
    let checks = ctx.e.checks();
    card(ctx.ui, rc, true, -1.0);
    let tabs_l = vec!["Reasoning".to_string(), "Debug".to_string()];
    segmented(
        ctx.ui,
        hash_id("insp-tabs"),
        Rect::new(rc.x + 16.0, rc.y + 14.0, minf(180.0, rc.w - 32.0), 28.0),
        &tabs_l,
        &mut ctx.state.inspector_tab,
    );
    let view = Rect::new(rc.x + 4.0, rc.y + 52.0, rc.w - 8.0, rc.h - 56.0);
    let sid = hash_id("insp-scroll");
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = view.y + off + 6.0;
    let (x, w) = (rc.x + 20.0, rc.w - 40.0);

    if ctx.state.inspector_tab == 1 {
        let ui = &mut *ctx.ui;
        let mut n = 0;
        for dl in ctx.e.debug_log().iter().rev() {
            if n >= 60 {
                break;
            }
            if dl.player != p.name {
                continue;
            }
            txt(ui, ty::CAPTION, x, y, checks[dl.check as usize].base.name, t.accent);
            y += 16.0;
            y += ui.fonts.draw_wrapped(&mut ui.r, &ty::MONO, x, y, w, &s(&dl.text), t.text_muted, 2.0, 0) + 8.0;
            n += 1;
        }
        if n == 0 {
            y += ui.fonts.draw_wrapped(
                &mut ui.r,
                &ty::SMALL,
                x,
                y,
                w,
                "No debug output for this player. Enable Debug output on a check to record the raw inputs of every evaluation here.",
                t.text_faint,
                3.0,
                0,
            );
        }
        end_scroll(ui, sid, view, y - (view.y + off) + 10.0);
        return;
    }

    let det = if ctx.state.selected_detection != 0 { find_detection(p, ctx.state.selected_detection) } else { None };
    let mut ev = if det.is_none() && ctx.state.selected_evidence != 0 {
        find_evidence(p, ctx.state.selected_evidence)
    } else {
        None
    };
    if det.is_none() && ev.is_none() {
        ev = p.evidence.back();
    }

    if let Some(det) = det {
        let chk = &checks[det.check as usize];
        let ui = &mut *ctx.ui;
        txt(ui, ty::OVERLINE, x, y, "DETECTION", t.sev_alert);
        y += 18.0;
        txt(
            ui,
            ty::TITLE,
            x,
            y,
            &format!("{} \u{b7} {}%", chk.base.name, format_number(f64::from(det.confidence), 0)),
            t.text,
        );
        y += 26.0;
        let text = format!(
            "Confidence crossed the alert threshold with {} observations from {} indicator(s) inside the evidence window.",
            det.evidence_count, det.distinct_indicators
        );
        y += ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, x, y, w, &text, t.text_muted, 3.0, 0) + 12.0;
        // The strongest that can be watched.
        let kept = det.evidence.iter().filter_map(|&id| find_evidence(p, id)).filter(|e| p.clip_at(e.tick).is_some());
        if let Some(best) = kept.max_by(|a, b| a.contribution.total_cmp(&b.contribution)) {
            y = replay::watch_button(ctx, p, best.id, x, y).map_or(y, |below| below + 16.0);
        }
        let ui = &mut *ctx.ui;
        txt(ui, ty::OVERLINE, x, y, "SUPPORTING EVIDENCE", t.text_faint);
        y += 20.0;
        for &id in &det.evidence {
            let Some(e) = find_evidence(p, id) else { continue };
            let row = Rect::new(x - 8.0, y - 4.0, w + 16.0, 40.0);
            let (clicked, h, _) = ctx.ui.pressable(mix_id(hash_id("det-ev"), id), &row);
            if clicked {
                ctx.state.selected_evidence = id;
                ctx.state.selected_detection = 0;
            }
            let ui = &mut *ctx.ui;
            if h {
                ui.r.round_rect(row, 8.0, t.surface_hover);
            }
            ui.r.circle(x + 4.0, y + 9.0, 3.5, t.severity(e.confidence_after));
            let ind = &chk.base.indicators[e.indicator as usize];
            let what = plain::what(chk.base.id, ind.id).unwrap_or(ind.name);
            txta(ui, ty::SMALL_STRONG, x + 16.0, y + 1.0, what, t.text, Align::Left, w - 16.0);
            txta(ui, ty::SMALL, x + 16.0, y + 18.0, &s(&e.summary), t.text_muted, Align::Left, w - 16.0);
            y += 44.0;
        }
    } else if let Some(ev) = ev {
        let chk = &checks[ev.check as usize];
        let ind = &chk.base.indicators[ev.indicator as usize];
        let sev = t.severity(ev.confidence_after);
        let start = ctx.session_start();
        let ui = &mut *ctx.ui;
        txt(ui, ty::OVERLINE, x, y, &format!("{}  \u{b7}  {}", chk.base.name, ind.name), sev);
        y += 20.0;
        y += ui.fonts.draw_wrapped(&mut ui.r, &ty::TITLE, x, y, w, &s(&ev.summary), t.text, 4.0, 0) + 6.0;
        txt(
            ui,
            ty::CAPTION,
            x,
            y,
            &format!(
                "Session {}  \u{b7}  {}{}",
                format_clock((ev.time_ms - start) / 1000.0),
                ago_label(ctx.now_ms, ev.time_ms),
                if ev.target.is_empty() { String::new() } else { format!("  \u{b7}  vs {}", s(&ev.target)) }
            ),
            t.text_faint,
        );
        y += 26.0;
        y = replay::watch_button(ctx, p, ev.id, x, y).map_or(y, |below| below + 16.0);
        let ui = &mut *ctx.ui;
        y = envelope_block(ui, ev, x, y, w);
        txt(ui, ty::OVERLINE, x, y, "WHY IT MATTERS", t.text_faint);
        y += 18.0;
        y += ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, x, y, w, &s(&ev.detail), t.text_muted, 4.0, 0) + 16.0;
        let other = ev.values.iter().any(|v| {
            !ev.envelope.valid() || (v.role != Role::Expected && !(v.has_limit && v.name == ev.envelope.quantity))
        });
        if other {
            txt(ui, ty::OVERLINE, x, y, if ev.envelope.valid() { "ALSO MEASURED" } else { "MEASURED" }, t.text_faint);
            y += 20.0;
            y = value_table(ui, ev, x, y, w);
        }
        y += 8.0;
        y = formation(ctx, ev, x, y, w);
    } else {
        empty_state(
            ctx.ui,
            view,
            Icon::Layers,
            "Select an observation",
            "Choose a marker on the timeline or a row in the list.",
        );
    }
    end_scroll(ctx.ui, sid, view, y - (view.y + off) + 10.0);
}

pub fn draw_evidence_tab(ctx: &mut Ctx<'_>, p: &PlayerRecord, area: Rect) {
    if replay::draw(ctx, p, area) {
        return;
    }
    let tl_h = minf(250.0, maxf(190.0, area.h * 0.40));
    let tl = Rect::new(area.x, area.y, area.w, tl_h);
    timeline(ctx, p, tl);
    let bottom_y = tl.b() + 12.0;
    let insp_w = minf(380.0, area.w * 0.46);
    let list_r = Rect::new(area.x, bottom_y, area.w - insp_w - 12.0, area.b() - bottom_y);
    let insp = Rect::new(list_r.r() + 12.0, bottom_y, insp_w, area.b() - bottom_y);
    evidence_list(ctx, p, list_r);
    inspector(ctx, p, insp);
}

#[allow(dead_code)]
fn id_of(_: Id) {}
