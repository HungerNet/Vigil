//! What is happening right now: whether Vigil is watching, and one list of who is worth a look, with the reason.

use vigil_detection::engine::Engine;
use vigil_detection::evidence::Text;
use vigil_detection::session::PlayerRecord;
use vigil_ui::anim::{approach, ease, motion, motion_level};
use vigil_ui::cpp::maxf;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    ButtonKind, Id, Ui, begin_scroll, button, button_width, card, chip_width, empty_state, end_scroll, format_number,
    hash_bytes_seed, hash_id, icon_button, mix_id, section_header, segmented,
};

use crate::common::{
    HealthLevel, ago_label, beta, beta_checks, check_icon, compute_health, health_color, page_header, page_purpose,
    player_avatar, presence_label, set_beta, sorted_players, sparkline,
};
use crate::host;
use crate::pages::replay;
use crate::state::{Ctx, Page, ProfileTab, lh, s, tw, txt, txta};
use crate::suspicion::{mark_chip, mark_chip_width, marks_of, suspicion_label};

/// Why a player is in the list: the last thing Vigil saw of their most suspicious check.
#[derive(Debug, Default)]
struct Reason {
    text: Text,
    /// How often in the last 15 minutes.
    count: i32,
    last_ms: f64,
    /// The checks that reported the player, the most suspicious first.
    reported: Vec<usize>,
}

fn reason(p: &PlayerRecord, now_ms: f64) -> Reason {
    let mut out = Reason { last_ms: p.evidence.iter().map(|ev| ev.time_ms).fold(0.0, f64::max), ..Reason::default() };
    let top = p.top_check();
    let of_top = |check: i32| top < 0 || check == top;
    if let Some(ev) = p.evidence.iter().rev().find(|ev| of_top(ev.check)).or(p.evidence.back()) {
        out.text = ev.summary.clone();
        let (check, since) = (ev.check, now_ms - 15.0 * 60e3);
        out.count = p.evidence.iter().filter(|ev| ev.check == check && ev.time_ms >= since).count() as i32;
    }
    out.reported = (0..p.checks.len()).filter(|&i| p.checks[i].detections > 0).collect();
    out.reported.sort_by(|&a, &b| p.checks[b].model.value().total_cmp(&p.checks[a].model.value()));
    out
}

/// Whether the player belongs in the list: marked by the user, or standing out in this game.
fn worth_a_look(e: &Engine, p: &PlayerRecord) -> bool {
    e.marks().watched(&p.key) || (e.in_this_game(p) && (p.suspicion >= 15.0 || p.peak_suspicion >= 40.0))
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
    let top = page_header(ctx.ui, area, "Overview", page_purpose(Page::Overview));

    // ── Hero: health + metrics ──
    let hl = compute_health(ctx);
    let hero = Rect::new(area.x, top, area.w, 116.0);
    card(ctx.ui, hero, false, -1.0);
    // Everyone but the user.
    let (mut open, mut decided, mut in_game, mut session_players) = (0, 0, 0, 0);
    for r in session.players() {
        if r.local {
            continue;
        }
        session_players += 1;
        let marked = e.marks().confirmed(&r.key) || e.marks().watched(&r.key) || e.marks().exempt(&r.key);
        decided += i32::from(marked);
        if e.in_this_game(r) {
            in_game += 1;
            open += i32::from(!marked && r.suspicion >= 40.0);
        }
    }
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
            format!("Watching {in_game} {}", if in_game == 1 { "player" } else { "players" })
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
    {
        let ui = &mut *ctx.ui;
        let mx0 = hero.x + hero.w * 0.44;
        let mw = (hero.r() - 22.0 - mx0) / 3.0;
        let my = hero.y + 24.0;
        ui.r.rect(Rect::new(mx0 - 22.0, hero.y + 20.0, 1.0, hero.h - 40.0), t.divider);
        let here = format!("{session_players} this session");
        let figures = [
            ("IN THIS GAME", in_game, here.as_str(), t.chart[0], "m-players"),
            ("TO DECIDE", open, "clearly suspicious", if open > 0 { t.sev_alert } else { t.sev_clear }, "m-open"),
            ("DECIDED", decided, "by you", t.verdict, "m-decided"),
        ];
        for (i, (name, value, sub, tint, id)) in figures.into_iter().enumerate() {
            metric(ui, mx0 + mw * i as f32, my, name, f64::from(value), sub, tint, hash_id(id));
        }
    }

    // ── Beta checks, while they keep to themselves what they find ──
    let top = hero.b() + 14.0;
    let silent = beta(ctx.e, ctx.settings) == Some(false) && beta_checks(ctx.e).1;
    let top = if !host::checks_here(ctx.host) {
        off_here_banner(ctx, area.x, top, area.w)
    } else if silent {
        beta_banner(ctx, area.x, top, area.w)
    } else {
        top
    };

    // ── Who is worth a look ──
    let list = Rect::new(area.x, top, area.w, area.b() - top);
    card(ctx.ui, list, false, -1.0);
    section_header(ctx.ui, list.x + 20.0, list.y + 20.0, "WORTH A LOOK", "who stands out, and whom you marked");
    let order = Rect::new(list.r() - 18.0 - 230.0, list.y + 12.0, 230.0, 30.0);
    let options = ["Most suspicious", "Latest"].map(String::from);
    segmented(ctx.ui, hash_id("ov-order"), order, &options, &mut ctx.state.overview_order);

    let mut players: Vec<(&PlayerRecord, Reason)> = sorted_players(e, 0, "", false)
        .into_iter()
        .filter(|p| worth_a_look(e, p))
        .map(|p| (p, reason(p, ctx.now_ms)))
        .collect();
    if ctx.state.overview_order == 1 {
        players.sort_by(|a, b| b.1.last_ms.total_cmp(&a.1.last_ms));
    }
    let view = Rect::new(list.x + 8.0, list.y + 52.0, list.w - 16.0, list.h - 60.0);
    if players.is_empty() {
        empty_state(
            ctx.ui,
            view,
            Icon::Target,
            "Nobody stands out",
            "Whoever plays suspiciously in your game appears here.",
        );
        return;
    }
    let sid = hash_id("overview-list");
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = view.y + off;
    for (p, why) in &players {
        let row = Rect::new(view.x, y, view.w, ROW_H);
        if row.b() >= view.y && row.y <= view.b() {
            player_row(ctx, p, why, row);
        }
        y += ROW_H;
    }
    end_scroll(ctx.ui, sid, view, y - (view.y + off) + 8.0);
}

/// Without them nobody is ever alerted in a newer version of Minecraft, and a player has to know that.
fn off_here_banner(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let body = "Until you turn it on, Vigil checks on Hypixel and on the servers in your settings.";
    let title = "Vigil is not checking on this server";
    if banner(ctx, Rect::new(x, y, w, 64.0), Icon::Warning, title, body, ("ov-here", "Check other servers")) {
        ctx.settings.set_key(ctx.host, "general.anyServer", 1.0);
    }
    y + 78.0
}

fn beta_banner(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let version = ctx.e.rules().game.version();
    let title = format!("The checks for Minecraft {version} are in beta and do not alert yet");
    let body = "Switch them on to be alerted. Their limits are not confirmed yet: expect some false alarms.";
    if banner(ctx, Rect::new(x, y, w, 64.0), Icon::Spark, &title, body, ("ov-beta", "Turn on beta checks")) {
        set_beta(ctx, true);
    }
    y + 78.0
}

/// A line of news with a button (its name and its label). Whether that was clicked.
fn banner(ctx: &mut Ctx<'_>, rc: Rect, icon: Icon, title: &str, body: &str, (id, label): (&str, &str)) -> bool {
    let t = ctx.ui.th();
    card(ctx.ui, rc, false, -1.0);
    let ui = &mut *ctx.ui;
    ui.r.round_rect(rc, 14.0, t.accent.with_alpha(0.06));
    draw_icon(&mut ui.r, icon, rc.x + 22.0, rc.cy() - 11.0, 22.0, t.accent, 1.6);
    let (bw, tx) = (160.0, rc.x + 60.0);
    let text_w = rc.r() - 22.0 - bw - 16.0 - tx;
    txta(ui, ty::BODY_STRONG, tx, rc.y + 13.0, title, t.text, Align::Left, text_w);
    txta(ui, ty::SMALL, tx, rc.y + 34.0, body, t.text_muted, Align::Left, text_w);
    let at = Rect::new(rc.r() - 22.0 - bw, rc.cy() - 16.0, bw, 32.0);
    button(ui, hash_id(id), at, label, ButtonKind::Primary, None)
}

const ROW_H: f32 = 66.0;

fn player_row(ctx: &mut Ctx<'_>, p: &PlayerRecord, why: &Reason, row: Rect) {
    let t = ctx.ui.th();
    let e = ctx.e;
    let id = hash_bytes_seed(&p.key, 991);
    let en = entrance(ctx.ui, id);
    ctx.ui.r.push_alpha(en);
    ctx.ui.r.push_offset((1.0 - en) * -motion::travel(motion::LIST_TRAVEL), 0.0);
    let (clicked, h, _) = ctx.ui.pressable(id, &row);
    if clicked {
        ctx.open_player(&p.key, ProfileTab::Summary);
    }
    let marks = marks_of(e, ctx.host, &p.key);
    let marked = marks.confirmed || marks.watched || marks.exempt;
    let undecided = !marked && !why.reported.is_empty();
    let sev = t.severity(p.suspicion);
    let hv = ctx.ui.anim(mix_id(id, 1), if h { 1.0 } else { 0.0 }, motion::HOVER);
    if undecided {
        ctx.ui.r.round_rect(row.inset2(4.0, 3.0), 10.0, sev.with_alpha(0.05 + 0.05 * hv));
    } else if hv > 0.01 {
        ctx.ui.r.round_rect(row.inset2(4.0, 3.0), 10.0, t.surface_hover.alpha(hv));
    }
    player_avatar(ctx, p, Rect::new(row.x + 14.0, row.cy() - 20.0, 40.0, 40.0), Color::new(0.0, 0.0, 0.0, 0.0));
    let ui = &mut *ctx.ui;

    // From the right: what the user decided or can do, how suspicious, the last minutes.
    let mut rx = row.r() - 16.0;
    if undecided {
        let w = tw(ui, ty::SMALL_STRONG, "Decide") + 34.0;
        let b = Rect::new(rx - w, row.cy() - 14.0, w, 28.0);
        ui.r.round_rect(b, t.radius_control, t.accent.with_alpha(0.12 + 0.10 * hv));
        let l = lh(ui, ty::SMALL_STRONG);
        txt(ui, ty::SMALL_STRONG, b.x + 12.0, b.cy() - l * 0.5, "Decide", t.accent);
        draw_icon(&mut ui.r, Icon::ChevronRight, b.r() - 19.0, b.cy() - 6.0, 12.0, t.accent, 1.8);
    } else if marked {
        let w = mark_chip_width(ui, &marks);
        mark_chip(ui, rx - w, row.cy() - 10.0, &marks);
    }
    rx -= 138.0;
    let label_w = suspicion_label(ui, rx, row.y + 15.0, p.suspicion, Align::Right, true);
    let last = if e.in_this_game(p) && p.present && why.last_ms > 0.0 {
        ago_label(ctx.now_ms, why.last_ms)
    } else {
        presence_label(e, ctx.now_ms, p)
    };
    let last_w = txta(ui, ty::CAPTION, rx, row.y + 36.0, &last, t.text_faint, Align::Right, 0.0);
    rx -= maxf(96.0, maxf(label_w, last_w) + 16.0);
    if row.w >= 760.0 {
        let (chart, t1) = (Rect::new(rx - 120.0, row.y + 17.0, 120.0, 32.0), ctx.now_ms);
        sparkline(ui, chart, &p.suspicion_history, t1 - 5.0 * 60e3, t1, sev, true);
        rx -= 140.0;
    }
    // The seconds around the latest evidence, one click away.
    if let Some(ev) = replay::latest(p) {
        let wide = row.w >= 760.0;
        let w = if wide { button_width(ctx.ui, "Replay", true) } else { 30.0 };
        let b = Rect::new(rx - w, row.cy() - 15.0, w, 30.0);
        let wid = mix_id(id, 2);
        let pressed = if wide {
            button(ctx.ui, wid, b, "Replay", ButtonKind::Secondary, Some(Icon::Play))
        } else {
            icon_button(ctx.ui, wid, b, Icon::Play, "", false)
        };
        ctx.ui.tooltip(mix_id(id, 3), &b, format!("Watch replay: {}", s(&ev.summary)));
        if pressed {
            replay::watch(ctx, p, ev.id);
        }
        rx -= w + 14.0;
    }
    let ui = &mut *ctx.ui;

    // Who, which checks, and why.
    let x = row.x + 68.0;
    let name_c = if p.present { t.text } else { t.text_muted };
    let mut cx = x + txta(ui, ty::BODY_STRONG, x, row.y + 13.0, &s(&p.name), name_c, Align::Left, rx - x) + 10.0;
    let checks = e.checks();
    for (n, &i) in why.reported.iter().enumerate() {
        let name = checks[i].base.name;
        let w = chip_width(ui, name) + 16.0;
        if n == 3 || cx + w > rx {
            let more = format!("+{}", why.reported.len() - n);
            if cx + tw(ui, ty::CAPTION, &more) <= rx {
                txt(ui, ty::CAPTION, cx, row.y + 15.0, &more, t.text_faint);
            }
            break;
        }
        let c = t.severity(p.checks[i].model.value());
        let chip = Rect::new(cx, row.y + 12.0, w, 19.0);
        ui.r.round_rect(chip, 9.5, c.with_alpha(if t.light { 0.12 } else { 0.14 }));
        draw_icon(&mut ui.r, check_icon(checks[i].base.id), chip.x + 6.0, chip.y + 3.0, 13.0, c, 1.6);
        let l = lh(ui, ty::CAPTION);
        let text_c = if t.light { c.darker(0.15) } else { c.lighter(0.1) };
        txt(ui, ty::CAPTION, chip.x + 22.0, chip.cy() - l * 0.5, name, text_c);
        cx += w + 6.0;
    }
    let times = if why.count > 1 { format!("\u{d7}{}", why.count) } else { String::new() };
    let times_w = if times.is_empty() { 0.0 } else { tw(ui, ty::NUMERIC, &times) + 8.0 };
    let text = if why.text.is_empty() { "Nothing seen in this game".into() } else { s(&why.text) };
    let w = txta(ui, ty::SMALL, x, row.y + 36.0, &text, t.text_muted, Align::Left, rx - times_w - x);
    txt(ui, ty::NUMERIC, x + w + 8.0, row.y + 36.0, &times, t.text_faint);
    ui.r.pop_offset();
    ui.r.pop_alpha();
}
