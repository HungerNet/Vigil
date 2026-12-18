//! `src/ui/page_overview.cpp`: what is happening right now — health and context, session metrics,
//! live activity grouped by player and check, and the watchlist.

use std::collections::BTreeMap;

use vigil_detection::evidence::Text;
use vigil_detection::msvcsort;
use vigil_detection::session::PlayerRecord;
use vigil_ui::anim::{approach, ease, motion, motion_level};
use vigil_ui::cpp::maxf;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    Id, Ui, begin_scroll, card, chip_width, divider, empty_state, end_scroll, format_number, hash_bytes_seed, hash_id,
    mix_id, section_header,
};

use crate::common::{
    HealthLevel, ago_label, check_icon, compute_health, confidence_trend, health_color, page_header, page_purpose,
    player_avatar, presence_label, sorted_players, sparkline, tick_cost_micros, trend_label,
};
use crate::state::{Ctx, Page, ProfileTab, lh, s, tw, txt, txta};
use crate::suspicion::{suspicion_label, tier_name, tier_of};

#[derive(Clone)]
struct Group<'e> {
    player: Option<&'e PlayerRecord>,
    check: i32,
    count: i32,
    detection: bool,
    last_ms: f64,
    confidence: f32,
    summary: Text,
    evidence_id: u64,
    detection_id: u64,
}

impl Default for Group<'_> {
    fn default() -> Self {
        Group {
            player: None,
            check: -1,
            count: 0,
            detection: false,
            last_ms: 0.0,
            confidence: 0.0,
            summary: Text::new(),
            evidence_id: 0,
            detection_id: 0,
        }
    }
}

/// Entrance progress for list items: 0 on first sight, eases to 1.
pub fn entrance(ui: &mut Ui, id: Id) -> f32 {
    let dt = ui.dt;
    let v = ui.value(id, -1.0);
    if *v < 0.0 {
        *v = 0.0;
    }
    *v = approach(*v, 1.0, 3.0 / motion::LIST_ITEM, dt);
    ease::out_cubic(*v)
}

fn metric(ui: &mut Ui, x: f32, y: f32, label: &str, value: f64, sub: &str, tint: Color, id: Id) {
    let t = ui.th();
    ui.r.circle(x + 4.0, y + 6.0, 3.5, tint);
    txt(ui, ty::OVERLINE, x + 14.0, y, label, t.text_faint);
    let shown = ui.anim(id, value as f32, 6.0);
    txt(ui, ty::METRIC, x, y + 16.0, &format_number(f64::from(shown.round()), 0), t.text);
    txt(ui, ty::CAPTION, x, y + 54.0, sub, t.text_muted);
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let t = ctx.ui.th();
    let e = ctx.e;
    let session = e.session();
    let checks = e.checks();
    let top = page_header(ctx.ui, area, "Overview", page_purpose(Page::Overview));

    // ── Hero: health + metrics ──
    let hl = compute_health(ctx);
    let hero = Rect::new(area.x, top, area.w, 116.0);
    card(ctx.ui, hero, false, -1.0);
    {
        let ui = &mut *ctx.ui;
        let hc = health_color(&t, hl.level);
        let badge = Rect::new(hero.x + 22.0, hero.y + 24.0, 44.0, 44.0);
        ui.r.round_rect(badge, 12.0, hc.with_alpha(0.13));
        if hl.level == HealthLevel::Active && motion_level() > 0.01 {
            let k = ((ui.time % 2.4) / 2.4) as f32;
            ui.r.round_rect_stroke(
                badge.inset(-6.0 * ease::out_cubic(k)),
                12.0 + 6.0 * k,
                1.5,
                hc.with_alpha(0.35 * (1.0 - k)),
            );
        }
        let icon = match hl.level {
            HealthLevel::Active => Icon::Eye,
            HealthLevel::Degraded => Icon::Warning,
            _ => Icon::Pulse,
        };
        draw_icon(&mut ui.r, icon, badge.x + 11.0, badge.y + 11.0, 22.0, hc, 1.6);
        let title = if hl.level == HealthLevel::Active {
            format!("Watching {} players", e.stats().tracked_players)
        } else {
            hl.title.clone()
        };
        let mut detail = hl.detail.clone();
        let npcs = e.stats().filtered_entities;
        if hl.level == HealthLevel::Active && npcs > 0 {
            detail += &format!(" \u{b7} {npcs}{}", if npcs == 1 { " NPC ignored" } else { " NPCs ignored" });
        }
        let text_w = hero.w * 0.44 - (badge.r() + 16.0 - hero.x) - 30.0;
        txta(ui, ty::TITLE, badge.r() + 16.0, hero.y + 26.0, &title, t.text, Align::Left, text_w);
        txta(ui, ty::SMALL, badge.r() + 16.0, hero.y + 50.0, &detail, t.text_muted, Align::Left, text_w);
        let link = Rect::new(badge.r() + 12.0, hero.y + 72.0, 120.0, 24.0);
        let (clicked, h, _) = ui.pressable(hash_id("ov-status"), &link);
        let ui_t = if h { t.text } else { t.accent };
        txt(ui, ty::SMALL_STRONG, link.x + 4.0, link.y + 4.0, "View status", ui_t);
        let w = tw(ui, ty::SMALL_STRONG, "View status");
        draw_icon(&mut ui.r, Icon::ArrowRight, link.x + 8.0 + w, link.y + 5.0, 13.0, ui_t, 1.6);
        if clicked {
            ctx.navigate(Page::Status);
        }
    }
    let (mut flagged, mut in_game, mut session_players) = (0, 0, 0);
    for r in session.players() {
        if r.local {
            continue;
        }
        session_players += 1;
        if !e.in_this_game(r) {
            continue;
        }
        in_game += 1;
        if r.suspicion >= 40.0 {
            flagged += 1;
        }
    }
    {
        let ui = &mut *ctx.ui;
        let mx0 = hero.x + hero.w * 0.44;
        let mw = (hero.r() - 22.0 - mx0) / 4.0;
        let my = hero.y + 24.0;
        ui.r.rect(Rect::new(mx0 - 22.0, hero.y + 20.0, 1.0, hero.h - 40.0), t.divider);
        metric(
            ui,
            mx0,
            my,
            "THIS GAME",
            f64::from(in_game),
            &format!("{session_players} this session"),
            t.chart[0],
            hash_id("m-players"),
        );
        metric(
            ui,
            mx0 + mw,
            my,
            "EVIDENCE",
            f64::from(session.total_evidence()),
            &format!("{} checks", checks.len()),
            t.chart[1],
            hash_id("m-evidence"),
        );
        metric(
            ui,
            mx0 + mw * 2.0,
            my,
            "DETECTIONS",
            f64::from(session.total_detections()),
            if session.total_detections() != 0 { "evidence-gated" } else { "none this session" },
            t.sev_alert,
            hash_id("m-det"),
        );
        metric(
            ui,
            mx0 + mw * 3.0,
            my,
            "FLAGGED",
            f64::from(flagged),
            "elevated or higher",
            t.sev_notice,
            hash_id("m-watch"),
        );
    }

    let gap = 14.0f32;
    let by = hero.b() + gap;
    let bh = area.b() - by;
    let left_w = ((area.w - gap) * 0.6).floor();
    let feed = Rect::new(area.x, by, left_w, bh);
    let watch_card = Rect::new(area.x + left_w + gap, by, area.w - left_w - gap, bh);

    // ── Live activity, grouped by player and check ──
    card(ctx.ui, feed, false, -1.0);
    section_header(ctx.ui, feed.x + 20.0, feed.y + 18.0, "LIVE ACTIVITY", "grouped by player and check");
    let mut groups: BTreeMap<(Text, i32), Group<'_>> = BTreeMap::new();
    let horizon = ctx.now_ms - 15.0 * 60e3;
    for r in session.players() {
        for ev in &r.evidence {
            if ev.time_ms < horizon {
                continue;
            }
            let g = groups.entry((r.key.clone(), ev.check)).or_default();
            g.player = Some(r);
            g.check = ev.check;
            g.count += 1;
            if ev.time_ms >= g.last_ms {
                g.last_ms = ev.time_ms;
                g.summary = ev.summary.clone();
                g.evidence_id = ev.id;
                g.confidence = maxf(g.confidence, ev.confidence_after);
            }
        }
        for d in &r.detections {
            if d.time_ms < horizon {
                continue;
            }
            let g = groups.entry((r.key.clone(), d.check)).or_default();
            g.player = Some(r);
            g.check = d.check;
            g.detection = true;
            g.detection_id = d.id;
            g.confidence = maxf(g.confidence, d.confidence);
            if d.time_ms >= g.last_ms {
                g.last_ms = d.time_ms;
            }
        }
    }
    let mut items: Vec<Group<'_>> = groups.into_values().collect();
    msvcsort::sort_by(&mut items, |a, b| a.last_ms > b.last_ms);

    let feed_view = Rect::new(feed.x + 8.0, feed.y + 44.0, feed.w - 16.0, feed.h - 52.0);
    if items.is_empty() {
        empty_state(
            ctx.ui,
            feed_view,
            Icon::Pulse,
            "Watching quietly",
            "Every player in view is analyzed during games. Observations appear here the moment behavior departs from what vanilla Minecraft allows.",
        );
    } else {
        let sid = hash_id("overview-feed");
        let off = begin_scroll(ctx.ui, sid, feed_view);
        let mut y = feed_view.y + off;
        for g in &items {
            let p = g.player.expect("group player");
            let iid = mix_id(hash_bytes_seed(&p.key, 31), (g.check + 1) as u64);
            let en = entrance(ctx.ui, iid);
            let row_h = 60.0f32;
            let row = Rect::new(feed_view.x, y, feed_view.w, row_h);
            if row.b() >= feed_view.y && row.y <= feed_view.b() {
                ctx.ui.r.push_alpha(en);
                ctx.ui.r.push_offset((1.0 - en) * -motion::travel(motion::LIST_TRAVEL), 0.0);
                let (clicked, h, _) = ctx.ui.pressable(iid, &row);
                if clicked {
                    ctx.open_player(&p.key, ProfileTab::Evidence);
                    ctx.state.selected_detection = if g.detection { g.detection_id } else { 0 };
                    ctx.state.selected_evidence = if g.detection { 0 } else { g.evidence_id };
                }
                let ui = &mut *ctx.ui;
                let hv = ui.anim(mix_id(iid, 1), if h { 1.0 } else { 0.0 }, motion::HOVER);
                if g.detection {
                    ui.r.round_rect(row.inset2(4.0, 3.0), 10.0, t.sev_alert.with_alpha(0.06 + 0.05 * hv));
                } else if hv > 0.01 {
                    ui.r.round_rect(row.inset2(4.0, 3.0), 10.0, t.surface_hover.alpha(hv));
                }
                let chk = &checks[g.check as usize];
                let sev = t.severity(g.confidence);
                player_avatar(
                    ctx,
                    p,
                    Rect::new(row.x + 12.0, row.cy() - 18.0, 36.0, 36.0),
                    Color::new(0.0, 0.0, 0.0, 0.0),
                );
                let ui = &mut *ctx.ui;
                let nx = row.x + 62.0;
                let nw = txta(ui, ty::BODY_STRONG, nx, row.y + 12.0, &s(&p.name), t.text, Align::Left, row.w * 0.4);
                let tag = chk.base.name;
                let cw = chip_width(ui, tag) + 16.0;
                let chr = Rect::new(nx + nw + 8.0, row.y + 11.0, cw, 19.0);
                ui.r.round_rect(
                    chr,
                    9.5,
                    (if g.detection { sev } else { t.text_muted }).with_alpha(if t.light { 0.12 } else { 0.14 }),
                );
                draw_icon(
                    &mut ui.r,
                    if g.detection { Icon::Bolt } else { check_icon(chk.base.id) },
                    chr.x + 6.0,
                    chr.y + 3.0,
                    13.0,
                    if g.detection { sev } else { t.text_muted },
                    1.6,
                );
                let l = lh(ui, ty::CAPTION);
                txt(
                    ui,
                    ty::CAPTION,
                    chr.x + 22.0,
                    chr.cy() - l * 0.5,
                    tag,
                    if g.detection { if t.light { sev.darker(0.15) } else { sev.lighter(0.1) } } else { t.text_muted },
                );
                if g.count > 1 {
                    txt(
                        ui,
                        ty::NUMERIC_CAPTION,
                        chr.r() + 6.0,
                        row.y + 14.0,
                        &format!("\u{d7}{}", g.count),
                        t.text_faint,
                    );
                }
                txta(ui, ty::SMALL, nx, row.y + 34.0, &s(&g.summary), t.text_muted, Align::Left, row.w - 180.0);
                txta(
                    ui,
                    ty::CAPTION,
                    row.r() - 14.0,
                    row.y + 13.0,
                    &ago_label(ctx.now_ms, g.last_ms),
                    t.text_faint,
                    Align::Right,
                    0.0,
                );
                suspicion_label(ui, row.r() - 14.0, row.y + 33.0, g.confidence, Align::Right, true);
                ui.r.pop_offset();
                ui.r.pop_alpha();
            }
            y += row_h;
        }
        end_scroll(ctx.ui, sid, feed_view, y - (feed_view.y + off) + 8.0);
    }

    // ── Watchlist: your marks first (from any game), then who stands out in this game ──
    card(ctx.ui, watch_card, false, -1.0);
    section_header(ctx.ui, watch_card.x + 20.0, watch_card.y + 18.0, "WATCHLIST", "marked and flagged");
    let mut players = sorted_players(e, 0, "", false);
    players.retain(|p| {
        if e.marks().watched(&p.key) {
            return true;
        }
        !(!e.in_this_game(p) || (p.suspicion < 15.0 && p.peak_suspicion < 40.0))
    });
    let wl = Rect::new(watch_card.x + 8.0, watch_card.y + 44.0, watch_card.w - 16.0, watch_card.h - 84.0);
    if players.is_empty() {
        empty_state(
            ctx.ui,
            wl,
            Icon::Target,
            "No one stands out",
            "Players in this game with rising suspicion appear here, with anyone you watch or have confirmed.",
        );
    } else {
        let mut y = wl.y;
        let t1 = ctx.now_ms;
        let t0 = t1 - 5.0 * 60.0 * 1000.0;
        for p in players {
            if y + 60.0 > wl.b() {
                break;
            }
            let row = Rect::new(wl.x, y, wl.w, 60.0);
            let rid = hash_bytes_seed(&p.key, 991);
            let (clicked, h, _) = ctx.ui.pressable(rid, &row);
            if clicked {
                ctx.open_player(&p.key, ProfileTab::Summary);
            }
            let hv = ctx.ui.anim(mix_id(rid, 1), if h { 1.0 } else { 0.0 }, motion::HOVER);
            if hv > 0.01 {
                ctx.ui.r.round_rect(row.inset2(4.0, 3.0), 10.0, t.surface_hover.alpha(hv));
            }
            player_avatar(ctx, p, Rect::new(row.x + 12.0, row.cy() - 18.0, 36.0, 36.0), Color::new(0.0, 0.0, 0.0, 0.0));
            let ui = &mut *ctx.ui;
            let nx = row.x + 62.0;
            txta(
                ui,
                ty::BODY_STRONG,
                nx,
                row.y + 12.0,
                &s(&p.name),
                if p.present { t.text } else { t.text_muted },
                Align::Left,
                row.w - 200.0,
            );
            let topc = p.top_check();
            let mut detail = if e.marks().confirmed(&p.key) {
                "Confirmed by you".to_string()
            } else if topc >= 0 {
                checks[topc as usize].base.name.to_string()
            } else {
                tier_name(tier_of(p.suspicion)).to_string()
            };
            detail += &format!(" \u{b7} {}", presence_label(e, ctx.now_ms, p));
            txta(ui, ty::SMALL, nx, row.y + 33.0, &detail, t.text_faint, Align::Left, row.w - 220.0);
            suspicion_label(ui, row.r() - 112.0, row.y + 12.0, p.suspicion, Align::Right, false);
            trend_label(
                ui,
                row.r() - 112.0,
                row.y + 33.0,
                confidence_trend(&p.suspicion_history, p.suspicion, ctx.now_ms, 60e3),
                true,
            );
            sparkline(
                ui,
                Rect::new(row.r() - 100.0, row.y + 14.0, 84.0, 32.0),
                &p.suspicion_history,
                t0,
                t1,
                t.severity(p.suspicion),
                true,
            );
            y += 60.0;
        }
    }
    let ui = &mut *ctx.ui;
    let st = e.stats();
    let diag = format!(
        "{} ms per tick \u{b7} {} hits attributed",
        format_number(tick_cost_micros(st.avg_tick_micros, st.peak_tick_micros).0 / 1000.0, 2),
        st.combat_events
    );
    divider(ui, watch_card.x + 18.0, watch_card.r() - 18.0, watch_card.b() - 36.0);
    draw_icon(&mut ui.r, Icon::Pulse, watch_card.x + 18.0, watch_card.b() - 26.0, 14.0, t.text_faint, 1.4);
    txta(
        ui,
        ty::CAPTION,
        watch_card.x + 38.0,
        watch_card.b() - 25.0,
        &diag,
        t.text_faint,
        Align::Left,
        watch_card.w - 56.0,
    );
}
