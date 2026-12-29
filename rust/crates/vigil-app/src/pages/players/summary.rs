//! The tab Summary: confidence over the session, what drives it, milestones, the strongest evidence.

use crate::common::{ago_label, check_icon, confidence_trend, sparkline, trend_label};
use crate::pages::replay;
use crate::plain;
use crate::state::{Ctx, lh, s, tw, txt, txta};
use std::collections::BTreeMap;
use vigil_detection::evidence::Evidence;
use vigil_detection::msvcsort;
use vigil_detection::session::{PlayerRecord, TimelineKind};
use vigil_ui::cpp::{maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::theme::Theme;
use vigil_ui::widgets::{
    card, chip, chip_width, format_clock, format_number, hash_id, hash_id_seed, icon_button, meter, mix_id,
    section_header,
};

#[derive(Clone)]
struct Milestone {
    time_ms: f64,
    icon: Icon,
    color: Color,
    text: String,
}

fn milestones(ctx: &Ctx<'_>, t: &Theme, p: &PlayerRecord) -> Vec<Milestone> {
    let checks = ctx.e.checks();
    let mut out = vec![Milestone {
        time_ms: p.first_seen_ms,
        icon: Icon::Eye,
        color: t.text_muted,
        text: "First observed".into(),
    }];
    let first_evidence = p.suspicion_history.iter().find(|pt| pt.value > 0.5).map_or(-1.0, |pt| pt.time_ms);
    if first_evidence >= 0.0 {
        let mut text = "First evidence".to_string();
        if let Some(e) = p.evidence.front() {
            if (e.time_ms - first_evidence).abs() < 2500.0 {
                text += &format!(" \u{b7} {}: {}", checks[e.check as usize].base.name, s(&e.summary));
            }
        }
        out.push(Milestone { time_ms: first_evidence, icon: Icon::Spark, color: t.sev_notice, text });
    }
    let (mut crossed, mut peak_at) = (-1.0f64, -1.0f64);
    let mut peak = 0f32;
    for pt in p.suspicion_history.iter() {
        if crossed < 0.0 && pt.value >= 50.0 {
            crossed = pt.time_ms;
        }
        if pt.value > peak {
            peak = pt.value;
            peak_at = pt.time_ms;
        }
    }
    if crossed >= 0.0 {
        out.push(Milestone {
            time_ms: crossed,
            icon: Icon::TrendUp,
            color: t.sev_alert,
            text: "Suspicion crossed 50%".into(),
        });
    }
    let first_det = if p.detections.len() > 3 { p.detections.len() - 3 } else { 0 };
    for d in &p.detections[first_det..] {
        out.push(Milestone {
            time_ms: d.time_ms,
            icon: Icon::Bolt,
            color: t.sev_critical,
            text: format!(
                "{} detected at {}%",
                checks[d.check as usize].base.name,
                format_number(f64::from(d.confidence), 0)
            ),
        });
    }
    if peak_at >= 0.0 && peak >= 20.0 {
        out.push(Milestone {
            time_ms: peak_at,
            icon: Icon::TrendUp,
            color: t.severity(peak),
            text: format!("Peak suspicion {}%", format_number(f64::from(peak), 0)),
        });
    }
    if p.peak_suspicion >= 50.0 && p.suspicion < p.peak_suspicion * 0.4 && p.present {
        out.push(Milestone {
            time_ms: ctx.now_ms,
            icon: Icon::TrendDown,
            color: t.sev_clear,
            text: format!("Settled to {}% \u{2014} behavior has normalized", format_number(f64::from(p.suspicion), 0)),
        });
    }
    for e in &p.timeline {
        if e.kind == TimelineKind::Carried {
            out.push(Milestone {
                time_ms: e.time_ms,
                icon: Icon::History,
                color: t.text_muted,
                text: format!("Carried into a new game at {}%", format_number(f64::from(e.value), 0)),
            });
        }
    }
    msvcsort::sort_by(&mut out, |a, b| a.time_ms < b.time_ms);
    if out.len() > 8 {
        let n = out.len();
        out.drain(1..n - 7);
    }
    out
}

fn session_chart(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect) {
    let t = ctx.ui.th();
    let start = ctx.session_start();
    let ui = &mut *ctx.ui;
    card(ui, rc, false, -1.0);
    section_header(ui, rc.x + 20.0, rc.y + 18.0, "CONFIDENCE OVER THE SESSION", "");
    let plot = Rect::new(rc.x + 20.0, rc.y + 46.0, rc.w - 40.0, rc.h - 76.0);
    let t1 = ctx.now_ms;
    let mut t0 = start.min(p.first_seen_ms);
    if t1 - t0 < 60e3 {
        t0 = t1 - 60e3;
    }
    for g in [50.0f32, 70.0] {
        let gy = plot.b() - plot.h * g / 100.0;
        ui.r.rect(
            Rect::new(plot.x, gy, plot.w, 1.0),
            (if g >= 70.0 { t.sev_alert } else { t.sev_notice }).with_alpha(0.18),
        );
        txta(
            ui,
            ty::CAPTION,
            plot.r(),
            gy - 15.0,
            &format!("{}%", format_number(f64::from(g), 0)),
            t.text_faint,
            Align::Right,
            0.0,
        );
    }
    let mut ci = 0usize;
    for c in &p.checks {
        if c.peak < 10.0 {
            continue;
        }
        sparkline(ui, plot, &c.history, t0, t1, t.chart[(ci + 1) % 6].alpha(0.5), false);
        ci += 1;
    }
    sparkline(ui, plot, &p.suspicion_history, t0, t1, t.severity(maxf(p.suspicion, p.peak_suspicion * 0.7)), true);
    for d in &p.detections {
        if d.time_ms < t0 {
            continue;
        }
        let x = plot.x + ((d.time_ms - t0) / (t1 - t0)) as f32 * plot.w;
        ui.r.rect(Rect::new(x - 0.5, plot.y, 1.0, plot.h), t.sev_alert.with_alpha(0.3));
        ui.r.diamond(x, plot.y + 4.0, 4.5, t.sev_alert);
    }
    txt(ui, ty::CAPTION, plot.x, plot.b() + 8.0, &format!("-{}", format_clock((t1 - t0) / 1000.0)), t.text_faint);
    txta(ui, ty::CAPTION, plot.r(), plot.b() + 8.0, "now", t.text_faint, Align::Right, 0.0);
}

fn drivers(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect) {
    let t = ctx.ui.th();
    let checks = ctx.e.checks();
    let ui = &mut *ctx.ui;
    card(ui, rc, false, -1.0);
    let title = "WHAT DRIVES SUSPICION";
    let fits = ui.fonts.width(&ty::OVERLINE, title) <= rc.w - 40.0;
    section_header(ui, rc.x + 20.0, rc.y + 18.0, if fits { title } else { "BY CHECK" }, "");
    let mut rows: Vec<usize> = (0..p.checks.len()).filter(|&i| p.checks[i].evidence > 0).collect();
    let key = |i: usize| p.checks[i].model.value() + p.checks[i].peak * 0.1;
    msvcsort::sort_by(&mut rows, |&a, &b| key(a) > key(b));
    let mut y = rc.y + 46.0;
    if rows.is_empty() {
        ui.fonts.draw_wrapped(
            &mut ui.r,
            &ty::SMALL,
            rc.x + 20.0,
            y,
            rc.w - 40.0,
            "No check has evidence for this player. Suspicion combines every check's confidence, so it stays at 0% until behavior departs from vanilla.",
            t.text_faint,
            3.0,
            0,
        );
        return;
    }
    for ci in rows {
        if y + 40.0 > rc.b() - 8.0 {
            break;
        }
        let cr = &p.checks[ci];
        let chk = &checks[ci];
        let v = cr.model.value();
        draw_icon(&mut ui.r, check_icon(chk.base.id), rc.x + 20.0, y + 2.0, 16.0, t.text_muted, 1.6);
        let nw = txt(ui, ty::BODY_STRONG, rc.x + 44.0, y, chk.base.name, t.text);
        // A check in beta says nothing about the player: no color, no trend.
        let color = if cr.on_trial { t.text_faint } else { t.severity(v) };
        txta(
            ui,
            ty::SMALL_STRONG,
            rc.r() - 20.0,
            y,
            &format!("{}%", format_number(f64::from(v), 0)),
            color,
            Align::Right,
            0.0,
        );
        if cr.on_trial {
            let cw = chip_width(ui, "Beta");
            if nw + cw < rc.w - 120.0 {
                chip(ui, Rect::new(rc.x + 52.0 + nw, y, cw, 18.0), "Beta", t.text_muted, false);
            }
        } else if nw < rc.w - 156.0 {
            trend_label(ui, rc.r() - 60.0, y + 1.0, confidence_trend(&cr.history, v, ctx.now_ms, 60e3), true);
        }
        meter(ui, Rect::new(rc.x + 44.0, y + 21.0, rc.w - 64.0, 5.0), v / 100.0, color);
        let px = rc.x + 44.0 + (rc.w - 64.0) * cr.peak / 100.0;
        ui.r.rect(Rect::new(px - 0.75, y + 18.0, 1.5, 11.0), t.text.alpha(0.45));
        ui.tooltip(
            hash_id_seed("drv", ci as u64),
            &Rect::new(rc.x + 20.0, y - 2.0, rc.w - 40.0, 34.0),
            format!(
                "{} observations \u{b7} peak {}% (marker) \u{b7} {}",
                cr.evidence,
                format_number(f64::from(cr.peak), 0),
                if cr.on_trial {
                    "in beta: does not count".to_string()
                } else {
                    format!("{} detections", cr.detections)
                }
            ),
        );
        y += 40.0;
    }
}

fn milestone_list(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect) {
    let t = ctx.ui.th();
    card(ctx.ui, rc, false, -1.0);
    section_header(ctx.ui, rc.x + 20.0, rc.y + 18.0, "HOW CONFIDENCE EVOLVED", "");
    let mut ms = milestones(ctx, &t, p);
    let capacity = 2.max(((rc.h - 52.0) / 32.0) as i32);
    if ms.len() as i32 > capacity {
        let n = ms.len();
        ms.drain(1..n - capacity as usize + 1);
    }
    let ui = &mut *ctx.ui;
    let mut y = rc.y + 46.0;
    for (i, m) in ms.iter().enumerate() {
        if y + 30.0 > rc.b() - 6.0 {
            break;
        }
        if i + 1 < ms.len() && y + 60.0 <= rc.b() {
            ui.r.rect(Rect::new(rc.x + 29.5, y + 20.0, 1.0, 16.0), t.divider);
        }
        ui.r.circle(rc.x + 30.0, y + 9.0, 10.0, m.color.with_alpha(0.14));
        draw_icon(&mut ui.r, m.icon, rc.x + 23.0, y + 2.0, 14.0, m.color, 1.6);
        let ago = ago_label(ctx.now_ms, m.time_ms);
        let room = rc.w - 80.0 - tw(ui, ty::CAPTION, &ago);
        txta(ui, ty::SMALL, rc.x + 50.0, y + 1.0, &m.text, t.text, Align::Left, room);
        txta(ui, ty::CAPTION, rc.r() - 20.0, y + 2.0, &ago, t.text_faint, Align::Right, 0.0);
        y += 32.0;
    }
}

fn top_evidence(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect) {
    let t = ctx.ui.th();
    let checks = ctx.e.checks();
    card(ctx.ui, rc, false, -1.0);
    section_header(ctx.ui, rc.x + 20.0, rc.y + 18.0, "STRONGEST EVIDENCE", "");
    let mut best: BTreeMap<(i32, i32), &Evidence> = BTreeMap::new();
    for e in &p.evidence {
        let slot = best.entry((e.check, e.indicator)).or_insert(e);
        let (es, ss) = (e.weight * e.severity, slot.weight * slot.severity);
        if std::ptr::eq(*slot, e) {
            continue;
        }
        if es > ss || (es == ss && e.time_ms > slot.time_ms) {
            *slot = e;
        }
    }
    let mut ev: Vec<&Evidence> = best.into_values().collect();
    msvcsort::sort_by(&mut ev, |a, b| a.weight * a.severity > b.weight * b.severity);
    let mut y = rc.y + 42.0;
    if ev.is_empty() {
        txt(ctx.ui, ty::SMALL, rc.x + 20.0, y + 4.0, "Nothing recorded yet.", t.text_faint);
        return;
    }
    // What they did in plain words, then what was measured.
    for e in ev {
        let base = &checks[e.check as usize].base;
        let ind = &base.indicators[e.indicator as usize];
        let what = plain::what(base.id, ind.id).unwrap_or(ind.name);
        let summary = s(&e.summary);
        let kept = p.clip_at(e.tick).is_some();
        let w = rc.w - 52.0 - if kept { 32.0 } else { 0.0 };
        let fonts = &mut ctx.ui.fonts;
        let heads = fonts.wrap(&ty::SMALL_STRONG, what, w).len().clamp(1, 2) as f32;
        let lines = fonts.wrap(&ty::SMALL, &summary, w).len().clamp(1, 2) as f32;
        let line_h = lh(ctx.ui, ty::SMALL) + 1.0;
        let row_h = 46.0 + (heads + lines - 2.0) * line_h;
        if y + row_h > rc.b() - 6.0 {
            break;
        }
        let row = Rect::new(rc.x + 8.0, y, rc.w - 16.0, row_h);
        let rid = mix_id(hash_id("top-ev"), e.id);
        let (clicked, h, _) = ctx.ui.pressable(rid, &row);
        if clicked {
            ctx.state.show_evidence(e.id);
        }
        if h {
            ctx.ui.r.round_rect(row, 9.0, t.surface_hover);
        }
        if kept {
            let b = Rect::new(row.r() - 34.0, row.y + 5.0, 28.0, 28.0);
            if icon_button(ctx.ui, mix_id(rid, 2), b, Icon::Play, "Watch replay", false) {
                replay::watch_here(ctx, p, e.id);
            }
        }
        let ui = &mut *ctx.ui;
        ui.r.circle(row.x + 14.0, row.y + 14.0, 4.0, t.severity(e.confidence_after));
        let (r, x) = (&mut ui.r, row.x + 28.0);
        ui.fonts.draw_wrapped(r, &ty::SMALL_STRONG, x, row.y + 6.0, w, what, t.text, 1.0, 2);
        ui.fonts.draw_wrapped(r, &ty::SMALL, x, row.y + 8.0 + heads * line_h, w, &summary, t.text_muted, 1.0, 2);
        let strength = format_number(f64::from(e.weight * e.severity), 2);
        // (Not under the button, which says what it does itself.)
        let said = Rect::new(row.x, row.y, row.w - if kept { 36.0 } else { 0.0 }, row.h);
        ui.tooltip(mix_id(rid, 1), &said, format!("{} \u{b7} {} \u{b7} strength {strength}", base.name, ind.name));
        y += row_h + 2.0;
    }
}

pub fn draw_summary_tab(ctx: &mut Ctx<'_>, p: &PlayerRecord, area: Rect) {
    let gap = 12.0f32;
    let left_w = ((area.w - gap) * 0.58).floor();
    let chart_h = minf(250.0, area.h * 0.5);
    session_chart(ctx, p, Rect::new(area.x, area.y, left_w, chart_h));
    milestone_list(ctx, p, Rect::new(area.x, area.y + chart_h + gap, left_w, area.h - chart_h - gap));
    let (rx, rw) = (area.x + left_w + gap, area.w - left_w - gap);
    let with_evidence = p.checks.iter().filter(|c| c.evidence > 0).count().max(1);
    let drv_h = minf(area.h * 0.52, 70.0 + 40.0 * with_evidence as f32);
    drivers(ctx, p, Rect::new(rx, area.y, rw, drv_h));
    top_evidence(ctx, p, Rect::new(rx, area.y + drv_h + gap, rw, area.h - drv_h - gap));
}
