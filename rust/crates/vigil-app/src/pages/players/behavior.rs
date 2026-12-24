//! The tab Behavior: how the player fights, clicks and moves.

use crate::common::{check_icon, sparkline};
use crate::state::{Ctx, txt, txta};
use std::collections::BTreeMap;
use vigil_detection::session::PlayerRecord;
use vigil_detection::types::mc;
use vigil_ui::cpp::{clampi, maxf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Point, Rect, pt};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{Ui, begin_scroll, card, end_scroll, format_number, hash_id, meter, section_header};

fn stat_line(ui: &mut Ui, x: f32, y: f32, w: f32, label: &str, value: &str, vc: Color) {
    let t = ui.th();
    txt(ui, ty::SMALL, x, y, label, t.text_muted);
    txta(ui, ty::BODY_STRONG, x + w, y - 1.0, value, vc, Align::Right, 0.0);
}

fn reach_histogram(ui: &mut Ui, p: &PlayerRecord, rc: Rect) {
    let t = ui.th();
    const BINS: i32 = 20;
    let mut bins = [0i32; BINS as usize];
    let mut max_bin = 1;
    for &r in p.stats.reach_recent.iter() {
        let b = clampi(((r - 2.0) / 0.1) as i32, 0, BINS - 1) as usize;
        bins[b] += 1;
        max_bin = max_bin.max(bins[b]);
    }
    let bw = rc.w / BINS as f32;
    for i in 0..BINS as usize {
        let h = rc.h * bins[i] as f32 / max_bin as f32;
        let lo = 2.0 + i as f32 * 0.1;
        let c = if lo >= 3.0 { t.sev_alert } else { t.chart[0] };
        if bins[i] > 0 {
            ui.r.round_rect(Rect::new(rc.x + i as f32 * bw + 1.0, rc.b() - h, bw - 2.0, h), 2.0, c.alpha(0.85));
        }
    }
    let vx = rc.x + rc.w * 0.5;
    ui.r.rect(Rect::new(vx - 0.5, rc.y - 4.0, 1.0, rc.h + 4.0), t.text.alpha(0.5));
    txt(ui, ty::CAPTION, vx + 4.0, rc.y - 6.0, "vanilla 3.0", t.text_faint);
    txt(ui, ty::CAPTION, rc.x, rc.b() + 4.0, "2.0", t.text_faint);
    txta(ui, ty::CAPTION, rc.r(), rc.b() + 4.0, "4.0 blocks", t.text_faint, Align::Right, 0.0);
}

fn patterns(ctx: &Ctx<'_>, p: &PlayerRecord) -> Vec<String> {
    let checks = ctx.e.checks();
    let mut out = Vec::new();
    if p.evidence.is_empty() {
        out.push("No unusual behavior has been observed for this player.".to_string());
        return out;
    }
    let mut by_cat: BTreeMap<i32, (vigil_detection::check::CheckCategory, i32)> = BTreeMap::new();
    let mut by_check: BTreeMap<i32, i32> = BTreeMap::new();
    let mut in_combat = 0;
    for e in &p.evidence {
        let cat = checks[e.check as usize].base.category;
        by_cat.entry(cat as i32).or_insert((cat, 0)).1 += 1;
        *by_check.entry(e.check).or_insert(0) += 1;
        if !e.target.is_empty() {
            in_combat += 1;
        }
    }
    // std::max_element with `a.second < b.second`: the first of the largest, in key order.
    let mut top = None::<(vigil_detection::check::CheckCategory, i32)>;
    for v in by_cat.values() {
        if top.is_none_or(|t| t.1 < v.1) {
            top = Some(*v);
        }
    }
    let top = top.expect("a category");
    out.push(format!(
        "Most evidence comes from {} checks ({} of {}).",
        vigil_detection::check::category_name(top.0),
        top.1,
        p.evidence.len()
    ));
    if by_check.len() >= 2 {
        out.push(format!(
            "{} different checks agree. Independent checks pointing the same way are stronger evidence than one check repeating.",
            by_check.len()
        ));
    }
    if in_combat > 0 {
        out.push(format!("{in_combat} observations involved another player, so they occurred during fights."));
    }
    if p.stats.reach_samples >= 5 {
        let avg = p.stats.reach_sum / f64::from(p.stats.reach_samples);
        out.push(format!(
            "Average attributed hit distance is {} blocks over {} hits{}",
            format_number(avg, 2),
            p.stats.reach_samples,
            if avg > 3.0 { ", beyond vanilla reach." } else { "." }
        ));
    }
    if p.prior_sessions > 0 && p.prior_detections > 0 {
        out.push(format!("Vigil detected this player {} time(s) in earlier sessions.", p.prior_detections));
    }
    out
}

pub fn draw_behavior_tab(ctx: &mut Ctx<'_>, p: &PlayerRecord, area: Rect) {
    let t = ctx.ui.th();
    let checks = ctx.e.checks();
    let sid = hash_id("behavior-scroll");
    let lines = patterns(ctx, p);
    let ui = &mut *ctx.ui;
    let off = begin_scroll(ui, sid, area);
    let mut y = area.y + off;
    let (w, gap) = (area.w - 8.0, 12.0f32);
    let col_w = (w - gap) * 0.5;
    let st = &p.stats;
    {
        let c = Rect::new(area.x, y, col_w, 214.0);
        card(ui, c, false, -1.0);
        section_header(ui, c.x + 20.0, c.y + 18.0, "COMBAT", "");
        let (sx, sw) = (c.x + 20.0, c.w - 40.0);
        stat_line(
            ui,
            sx,
            c.y + 46.0,
            sw,
            "Hits landed / taken",
            &format!("{} / {}", st.hits_landed, st.hits_taken),
            t.text,
        );
        stat_line(
            ui,
            sx,
            c.y + 70.0,
            sw,
            "Average reach",
            &if st.reach_samples != 0 {
                format!("{} blocks", format_number(st.reach_sum / f64::from(st.reach_samples), 2))
            } else {
                "\u{2014}".to_string()
            },
            t.text,
        );
        stat_line(
            ui,
            sx,
            c.y + 94.0,
            sw,
            "Longest hit",
            &if st.reach_samples != 0 {
                format!("{} blocks", format_number(st.reach_max, 2))
            } else {
                "\u{2014}".to_string()
            },
            if st.reach_max > 3.0 { t.sev_alert } else { t.text },
        );
        if !st.reach_recent.is_empty() {
            reach_histogram(ui, p, Rect::new(sx, c.y + 136.0, sw, 48.0));
        } else {
            txt(ui, ty::SMALL, sx, c.y + 140.0, "Reach distribution appears after attributed hits.", t.text_faint);
        }
    }
    {
        let c = Rect::new(area.x + col_w + gap, y, col_w, 214.0);
        card(ui, c, false, -1.0);
        section_header(ui, c.x + 20.0, c.y + 18.0, "CLICKING & MOVEMENT", "");
        let (sx, sw) = (c.x + 20.0, c.w - 40.0);
        stat_line(ui, sx, c.y + 46.0, sw, "Peak swings per second", &format_number(st.cps_peak, 0), t.text);
        let avg_speed = if st.speed_samples != 0 { st.speed_sum / f64::from(st.speed_samples) } else { 0.0 };
        stat_line(
            ui,
            sx,
            c.y + 70.0,
            sw,
            "Average speed",
            &format!("{} m/s", format_number(avg_speed * 20.0, 1)),
            t.text,
        );
        stat_line(
            ui,
            sx,
            c.y + 94.0,
            sw,
            "Peak speed (0.5 s)",
            &format!("{} m/s", format_number(st.speed_peak * 20.0, 1)),
            if st.speed_peak > 0.42 { t.sev_notice } else { t.text },
        );
        stat_line(
            ui,
            sx,
            c.y + 118.0,
            sw,
            "Jumps \u{b7} average air time",
            &format!(
                "{} \u{b7} {}",
                st.jumps,
                if st.jumps != 0 {
                    format!("{} ticks", format_number(st.air_ticks_sum / f64::from(st.jumps), 1))
                } else {
                    "\u{2014}".into()
                }
            ),
            t.text,
        );
        if st.speed_recent.len() > 2 {
            let sp = Rect::new(sx, c.y + 150.0, sw, 40.0);
            let mut mx = 0.45f32;
            for &v in st.speed_recent.iter() {
                mx = maxf(mx, v);
            }
            let n = st.speed_recent.len();
            let pts: Vec<Point> = st
                .speed_recent
                .iter()
                .enumerate()
                .map(|(i, &v)| pt(sp.x + sp.w * i as f32 / (n - 1) as f32, sp.b() - sp.h * v / mx))
                .collect();
            let vy = sp.b() - sp.h * mc::SPRINT_JUMP_AVERAGE as f32 / mx;
            ui.r.rect(Rect::new(sp.x, vy, sp.w, 1.0), t.sev_notice.with_alpha(0.35));
            ui.r.area_under(&pts, sp.b(), t.chart[1].with_alpha(0.2), t.chart[1].with_alpha(0.0));
            ui.r.polyline(&pts, 1.5, t.chart[1], false);
            txta(ui, ty::CAPTION, sp.r(), vy - 15.0, "sprint-jump", t.text_faint, Align::Right, 0.0);
        }
    }
    y += 214.0 + gap;
    {
        let rows: Vec<usize> =
            (0..p.checks.len()).filter(|&i| p.checks[i].evidence > 0 || p.checks[i].peak > 0.0).collect();
        let h = 52.0 + rows.len().max(1) as f32 * 44.0;
        let c = Rect::new(area.x, y, w, h);
        card(ui, c, false, -1.0);
        section_header(ui, c.x + 20.0, c.y + 18.0, "CONFIDENCE BY CHECK", "last 15 minutes");
        let mut ry = c.y + 46.0;
        let t1 = ctx.now_ms;
        let t0 = t1 - 15.0 * 60e3;
        if rows.is_empty() {
            txt(ui, ty::SMALL, c.x + 20.0, ry + 6.0, "No check has evidence for this player.", t.text_faint);
        }
        for ci in rows {
            let cr = &p.checks[ci];
            let chk = &checks[ci];
            draw_icon(&mut ui.r, check_icon(chk.base.id), c.x + 20.0, ry + 6.0, 18.0, t.text_muted, 1.6);
            txt(ui, ty::BODY_STRONG, c.x + 48.0, ry + 3.0, chk.base.name, t.text);
            txt(
                ui,
                ty::CAPTION,
                c.x + 48.0,
                ry + 21.0,
                &format!(
                    "{} evidence \u{b7} peak {}%{}",
                    cr.evidence,
                    format_number(f64::from(cr.peak), 0),
                    if cr.on_trial { " \u{b7} on trial" } else { "" }
                ),
                t.text_faint,
            );
            let bx = c.x + 230.0;
            let bw = c.w - 230.0 - 240.0;
            let v = cr.model.value();
            meter(ui, Rect::new(bx, ry + 13.0, bw, 6.0), v / 100.0, t.severity(v));
            txt(
                ui,
                ty::SMALL_STRONG,
                bx + bw + 12.0,
                ry + 8.0,
                &format!("{}%", format_number(f64::from(v), 0)),
                t.severity(v),
            );
            sparkline(
                ui,
                Rect::new(c.r() - 180.0, ry + 2.0, 160.0, 30.0),
                &cr.history,
                t0,
                t1,
                t.severity(cr.peak),
                true,
            );
            ry += 44.0;
        }
        y += h + gap;
    }
    {
        let mut h = 56.0f32;
        for l in &lines {
            h += ui.fonts.wrap(&ty::BODY, l, w - 70.0).len() as f32 * 20.0 + 10.0;
        }
        let c = Rect::new(area.x, y, w, h);
        card(ui, c, false, -1.0);
        section_header(ui, c.x + 20.0, c.y + 18.0, "PATTERNS", "");
        let mut ly = c.y + 46.0;
        for l in &lines {
            draw_icon(&mut ui.r, Icon::Spark, c.x + 20.0, ly + 1.0, 14.0, t.accent, 1.4);
            ly += ui.fonts.draw_wrapped(&mut ui.r, &ty::BODY, c.x + 44.0, ly, w - 70.0, l, t.text_muted, 4.0, 0) + 10.0;
        }
        y += h + gap;
    }
    end_scroll(ui, sid, area, y - (area.y + off));
}
