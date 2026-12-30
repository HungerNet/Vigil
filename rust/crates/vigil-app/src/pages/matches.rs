//! The match history: the matches on the left, one of them on the right; or the servers, and how often somebody is flagged on each.

use vigil_detection::evidence::Text;
use vigil_ui::anim::motion;
use vigil_ui::cpp::{maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::sound::Sound;
use vigil_ui::widgets::{
    ButtonKind, Ui, begin_scroll, button, button_width, card, chip, chip_width, empty_state, end_scroll, format_clock,
    format_number, hash_bytes, hash_id, hash_id_seed, icon_button, meter, mix_id, section_header, segmented,
    text_field, vk,
};

use crate::common::{contains, epoch_ago_label, page_header, page_purpose};
use crate::evidence_card::date_text;
use crate::matches::{PastMatch, PastPlayer, Tally, mode_name, tallies};
use crate::pages::records::{action_banner, saved_tabs};
use crate::pages::replays;
use crate::records::{OF_A_MATCH, Snapshot};
use crate::state::{Ctx, Page, ProfileTab, play, s, txt, txta};
use crate::suspicion::{HaloStyle, mark_chip, marks_of, player_halo, suspicion_label};

/// From one row of the list to the next.
pub(super) const ROW: f32 = 58.0;

/// "1 match", "12 matches".
fn count_of(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn fits(m: &PastMatch, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    let has = |t: &str| contains(t.to_lowercase().as_bytes(), q.as_bytes());
    q.is_empty() || has(&m.server) || has(&m.mode) || m.flagged.iter().any(|p| has(&s(&p.name)) || has(&p.check))
}

/// A row that can be chosen: its ground, as the other lists have it. Whether it was clicked.
pub(super) fn row_ground(ctx: &mut Ctx<'_>, id: u64, row: &Rect, selected: bool) -> bool {
    let t = ctx.ui.th();
    let (clicked, h, _) = ctx.ui.pressable(id, row);
    let to = if selected { 1.0 } else { f32::from(u8::from(h)) * 0.5 };
    let hv = ctx.ui.anim(mix_id(id, 1), to, motion::HOVER);
    if hv > 0.01 {
        let c = if selected { t.accent_soft() } else { t.surface_hover };
        ctx.ui.r.round_rect(row.inset2(4.0, 2.0), 10.0, c.alpha(if selected { 1.0 } else { hv * 1.6 }));
    }
    clicked
}

/// The arrow keys, while the keyboard is in the list or nowhere: which row they lead to. It is scrolled into sight.
pub(super) fn arrows(ui: &mut Ui, rows: &[u64], at: Option<usize>, sid: u64, height: f32) -> Option<usize> {
    if ui.focus != 0 || ui.modal || !(ui.kb_focus == 0 || rows.contains(&ui.kb_focus)) {
        return None;
    }
    let down = ui.consume_key(vk::DOWN).is_some();
    if !down && ui.consume_key(vk::UP).is_none() {
        return None;
    }
    let to = at.map_or(0, |i| if down { (i + 1).min(rows.len() - 1) } else { i.saturating_sub(1) });
    ui.set_keyboard_focus(rows[to]);
    let top = 2.0 + ROW * to as f32;
    let st = ui.scroll_state(sid);
    st.target = st.target.max(top + ROW - height + 4.0).min(top - 2.0);
    Some(to)
}

/// The share as a part of a ring, with what is counted inside.
fn share_ring(ui: &mut Ui, cx: f32, cy: f32, radius: f32, share: f32, inside: &str) {
    let t = ui.th();
    let ground = if t.light { Color::new(0.0, 0.0, 0.0, 0.08) } else { Color::new(1.0, 1.0, 1.0, 0.09) };
    ui.r.ring(cx, cy, radius, 3.0, ground);
    if share > 0.0 {
        ui.r.arc(cx, cy, radius, 3.0, 0.0, 6.283_185_3 * share.min(1.0), t.sev_alert, true);
    }
    let l = ui.fonts.line_height(&ty::NUMERIC_CAPTION);
    txta(ui, ty::NUMERIC_CAPTION, cx, cy - l * 0.5, inside, t.text, Align::Center, 0.0);
}

fn list(ctx: &mut Ctx<'_>, rc: Rect) {
    let t = ctx.ui.th();
    card(ctx.ui, rc, false, -1.0);
    text_field(
        ctx.ui,
        hash_id("matches-search"),
        Rect::new(rc.x + 14.0, rc.y + 14.0, rc.w - 28.0, 34.0),
        &mut ctx.state.matches_search,
        "Search servers, modes, names",
        Icon::Search,
        false,
        64,
    );
    let tabs = ["Matches".to_string(), "Servers".to_string()];
    let before = ctx.state.matches_tab;
    let seg = Rect::new(rc.x + 14.0, rc.y + 56.0, rc.w - 28.0, 28.0);
    segmented(ctx.ui, hash_id("matches-tabs"), seg, &tabs, &mut ctx.state.matches_tab);
    if before != ctx.state.matches_tab {
        ctx.state.match_profile.clear();
    }
    let query = ctx.state.matches_search.clone();
    let shown: Vec<PastMatch> = ctx.records.matches.list().iter().filter(|m| fits(m, &query)).cloned().collect();
    let view = Rect::new(rc.x + 6.0, rc.y + 94.0, rc.w - 12.0, rc.h - 100.0);
    if shown.is_empty() {
        let (title, body) = if query.trim().is_empty() {
            ("No matches yet", "Each match is added when it ends. (An SMP has none.)")
        } else {
            ("Nothing found", "Try another server, mode, or player.")
        };
        empty_state(ctx.ui, view, Icon::History, title, body);
        return;
    }
    let servers = ctx.state.matches_tab == 1;
    let sid = hash_id_seed("matches-list", u64::from(servers));
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = view.y + off + 2.0;
    let mut place = || {
        let row = Rect::new(view.x, y, view.w, 56.0);
        y += ROW;
        row
    };
    if servers {
        let all = tallies(shown.iter(), |m| m.server.clone());
        if !all.iter().any(|a| a.name == ctx.state.selected_server) {
            ctx.state.selected_server = all[0].name.clone();
        }
        let at = all.iter().position(|a| a.name == ctx.state.selected_server);
        let ids: Vec<u64> = all.iter().map(|a| hash_id_seed("server-row", hash_id(&a.name))).collect();
        if let Some(to) = arrows(ctx.ui, &ids, at, sid, view.h) {
            ctx.state.selected_server = all[to].name.clone();
        }
        for a in &all {
            let row = place();
            if row.b() < view.y || row.y > view.b() {
                continue;
            }
            let selected = ctx.state.selected_server == a.name;
            if row_ground(ctx, hash_id_seed("server-row", hash_id(&a.name)), &row, selected) {
                ctx.state.selected_server = a.name.clone();
            }
            let ui = &mut *ctx.ui;
            let share = format_number(f64::from(a.share() * 100.0), 0);
            share_ring(ui, row.x + 27.0, row.cy(), 16.0, a.share(), &share);
            txta(ui, ty::BODY_STRONG, row.x + 54.0, row.y + 9.0, &a.name, t.text, Align::Left, row.w - 70.0);
            let sub = format!("{} \u{b7} {}", count_of(a.matches, "match", "matches"), epoch_ago_label(a.latest));
            txta(ui, ty::CAPTION, row.x + 54.0, row.y + 29.0, &sub, t.text_faint, Align::Left, row.w - 70.0);
        }
    } else {
        if !shown.iter().any(|m| m.when == ctx.state.selected_match) {
            ctx.state.selected_match = shown[0].when;
            ctx.state.match_profile.clear();
        }
        let at = shown.iter().position(|m| m.when == ctx.state.selected_match);
        let ids: Vec<u64> = shown.iter().map(|m| hash_id_seed("match-row", m.when.to_bits())).collect();
        if let Some(to) = arrows(ctx.ui, &ids, at, sid, view.h) {
            ctx.state.selected_match = shown[to].when;
            ctx.state.match_profile.clear();
        }
        let films = crate::host::films(ctx.host);
        for m in &shown {
            let row = place();
            if row.b() < view.y || row.y > view.b() {
                continue;
            }
            let selected = ctx.state.selected_match == m.when;
            if row_ground(ctx, hash_id_seed("match-row", m.when.to_bits()), &row, selected) {
                ctx.state.selected_match = m.when;
                ctx.state.match_profile.clear();
            }
            let ui = &mut *ctx.ui;
            let (cx, cy) = (row.x + 27.0, row.cy());
            let n = m.flagged.len();
            let c = if n == 0 { t.text_faint } else { t.sev_alert };
            ui.r.circle(cx, cy, 16.0, c.with_alpha(0.14));
            if n == 0 {
                draw_icon(&mut ui.r, Icon::Check, cx - 8.0, cy - 8.0, 16.0, c, 1.7);
            } else {
                let l = ui.fonts.line_height(&ty::NUMERIC);
                txta(ui, ty::NUMERIC, cx, cy - l * 0.5, &n.to_string(), c, Align::Center, 0.0);
            }
            ui.tooltip(
                hash_id_seed("match-flagged", m.when.to_bits()),
                &Rect::new(cx - 16.0, cy - 16.0, 32.0, 32.0),
                if n == 0 {
                    "Nobody was flagged".into()
                } else {
                    count_of(n, "player was flagged", "players were flagged")
                },
            );
            txta(
                ui,
                ty::BODY_STRONG,
                row.x + 54.0,
                row.y + 9.0,
                &mode_name(&m.mode),
                t.text,
                Align::Left,
                row.w - 120.0,
            );
            let sub = format!("{} \u{b7} {}", m.server, epoch_ago_label(m.when + m.length_ms));
            txta(ui, ty::CAPTION, row.x + 54.0, row.y + 29.0, &sub, t.text_faint, Align::Left, row.w - 90.0);
            let l = format_clock(m.length_ms / 1000.0);
            txta(ui, ty::NUMERIC_CAPTION, row.r() - 14.0, row.y + 11.0, &l, t.text_faint, Align::Right, 0.0);
            if replays::film_of(&films, m.when, m.length_ms).is_some() {
                let mark = Rect::new(row.r() - 28.0, row.y + 29.0, 14.0, 14.0);
                draw_icon(&mut ui.r, Icon::Play, mark.x, mark.y, 14.0, t.accent, 1.7);
                ui.tooltip(hash_id_seed("match-film", m.when.to_bits()), &mark, "Can be watched in Minecraft".into());
            }
        }
    }
    end_scroll(ctx.ui, sid, view, y - (view.y + off) + 6.0);
}

/// Numbers beside each other, each under its name.
pub fn figures(ui: &mut Ui, rc: Rect, cells: &[(&str, String, Color)]) {
    let t = ui.th();
    let w = rc.w / cells.len() as f32;
    for (i, (label, value, c)) in cells.iter().enumerate() {
        let x = rc.x + w * i as f32;
        txta(ui, ty::CAPTION, x, rc.y, label, t.text_faint, Align::Left, w - 10.0);
        txta(ui, ty::NUMERIC_LARGE, x, rc.y + 16.0, value, *c, Align::Left, w - 10.0);
    }
}

/// A flagged player of a match. What was clicked: the player's evidence.
fn flagged_row(ctx: &mut Ctx<'_>, m: &PastMatch, p: &PastPlayer, row: Rect) {
    let t = ctx.ui.th();
    let id = hash_id_seed("past-player", mix_id(m.when.to_bits(), hash_bytes(&p.key)));
    let live = ctx.e.session().find(&p.key).is_some();
    let can = live || !p.file.is_empty();
    if can {
        if row_ground(ctx, id, &row, false) {
            if p.file.is_empty() {
                ctx.open_player(&p.key, ProfileTab::Evidence);
            } else {
                ctx.state.match_profile = p.file.clone();
                ctx.state.snapshot_tab = ProfileTab::Evidence;
                ctx.state.selected_evidence = 0;
                ctx.state.selected_detection = 0;
                ctx.state.replay.evidence = 0;
            }
        }
        ctx.ui.tooltip(id, &row, "See the evidence as it was".into());
    }
    let marks = marks_of(ctx.e, ctx.host, &p.key);
    let hs = HaloStyle { confidence: p.confidence, marks, ..HaloStyle::default() };
    let face = Rect::new(row.x + 14.0, row.cy() - 19.0, 38.0, 38.0);
    player_halo(ctx.ui, ctx.host, mix_id(id, 2), &p.key, &p.name, face, &hs);
    let ui = &mut *ctx.ui;
    let x = row.x + 64.0;
    let mut right = row.r() - 16.0;
    if can {
        draw_icon(&mut ui.r, Icon::ChevronRight, right - 14.0, row.cy() - 7.0, 14.0, t.text_faint, 1.6);
        right -= 24.0;
    }
    if p.reported {
        let w = chip_width(ui, "Reported");
        chip(ui, Rect::new(right - w, row.cy() - 10.0, w, 20.0), "Reported", t.accent, false);
        right -= w + 8.0;
    }
    let nw =
        txta(ui, ty::BODY_STRONG, x, row.y + 11.0, &s(&p.name), t.text, Align::Left, maxf(40.0, (right - x) * 0.6));
    let mut cx = x + nw + 10.0;
    cx += suspicion_label(ui, cx, row.y + 12.0, p.confidence, Align::Left, true) + 10.0;
    if marks.confirmed && cx + 130.0 < right {
        mark_chip(ui, cx, row.y + 9.0, &marks);
    }
    let mut line = p.check.clone();
    for r in &p.reasons {
        line += if line.is_empty() { "" } else { " \u{b7} " };
        line += r;
    }
    txta(ui, ty::SMALL, x, row.y + 32.0, &line, t.text_muted, Align::Left, right - x);
}

/// Left of `right`: the button that shows this match in the game again, or the one that has the next ones saved. Where it begins.
fn watch(ctx: &mut Ctx<'_>, m: &PastMatch, right: f32, y: f32) -> f32 {
    let films = crate::host::films(ctx.host);
    if !films.supported {
        return right;
    }
    if let Some(f) = replays::film_of(&films, m.when, m.length_ms) {
        let rc = Rect::new(right - replays::watch_width(ctx.ui), y, replays::watch_width(ctx.ui), 34.0);
        replays::watch_button(ctx, &films, f, rc);
        return rc.x - 10.0;
    }
    let saved = ctx.settings.get_bool("data.films", false);
    let label = if saved { "Watch in Minecraft" } else { "Save matches as replays" };
    let bw = button_width(ctx.ui, label, true);
    let rc = Rect::new(right - bw, y, bw, 34.0);
    ctx.ui.disabled = saved;
    let clicked = button(ctx.ui, hash_id("match-save"), rc, label, ButtonKind::Secondary, Some(Icon::Play));
    ctx.ui.disabled = false;
    let tip = if saved { "There is no replay of this match." } else { "Watch your next matches again, in Minecraft." };
    ctx.ui.tooltip(hash_id("match-save-tip"), &rc, tip.into());
    if clicked {
        ctx.settings.set_key(ctx.host, "data.films", 1.0);
        play(ctx.settings, Sound::Confirm);
    }
    rc.x - 10.0
}

fn match_detail(ctx: &mut Ctx<'_>, m: &PastMatch, area: Rect) {
    let t = ctx.ui.th();
    let head = Rect::new(area.x, area.y, area.w, 138.0);
    card(ctx.ui, head, false, -1.0);
    let (x, w) = (head.x + 22.0, head.w - 44.0);
    let title_w = watch(ctx, m, head.r() - 60.0, head.y + 16.0) - x;
    let ui = &mut *ctx.ui;
    txta(ui, ty::HEADING, x, head.y + 14.0, &mode_name(&m.mode), t.text, Align::Left, title_w);
    let sub = format!("{} \u{b7} {}", m.server, date_text(m.when));
    txta(ui, ty::SMALL, x, head.y + 48.0, &sub, t.text_muted, Align::Left, title_w);
    let armed_id = hash_id_seed("match-forget-armed", m.when.to_bits());
    let armed = ui.time - f64::from(*ui.value(armed_id, -100.0)) < 3.0;
    let (icon, tip) = if armed {
        (Icon::Check, "Click again to delete this match and the profiles kept with it")
    } else {
        (Icon::Trash, "Delete this match")
    };
    let bin = Rect::new(head.r() - 50.0, head.y + 16.0, 34.0, 34.0);
    if icon_button(ui, hash_id_seed("match-forget", m.when.to_bits()), bin, icon, tip, armed) {
        if armed {
            ctx.records.matches.forget(m.when);
            ctx.state.selected_match = 0.0;
            return;
        }
        let now = ctx.ui.time as f32;
        *ctx.ui.value(armed_id, -100.0) = now;
    }
    let confirmed = m.flagged.iter().filter(|p| ctx.e.marks().confirmed(&p.key)).count();
    let lit = |n: usize, c: Color| if n == 0 { t.text } else { c };
    let cells = [
        ("Length", format_clock(m.length_ms / 1000.0), t.text),
        ("Players", m.players.to_string(), t.text),
        ("Flagged", m.flagged.len().to_string(), lit(m.flagged.len(), t.sev_alert)),
        ("Confirmed", confirmed.to_string(), lit(confirmed, t.verdict)),
        ("Reported", m.reported.max(m.flagged.iter().filter(|p| p.reported).count()).to_string(), t.text),
    ];
    figures(ctx.ui, Rect::new(x, head.y + 82.0, w, 40.0), &cells);

    let body = Rect::new(area.x, head.b() + 12.0, area.w, area.b() - head.b() - 12.0);
    card(ctx.ui, body, false, -1.0);
    section_header(ctx.ui, body.x + 22.0, body.y + 18.0, "FLAGGED IN THIS MATCH", "");
    let view = Rect::new(body.x + 6.0, body.y + 42.0, body.w - 12.0, body.h - 48.0);
    if m.flagged.is_empty() {
        empty_state(
            ctx.ui,
            view,
            Icon::ShieldCheck,
            "Nobody was flagged",
            "Vigil alerted you about no one in this match.",
        );
        return;
    }
    let sid = hash_id_seed("match-flagged-list", m.when.to_bits());
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = view.y + off;
    for p in &m.flagged {
        let row = Rect::new(view.x, y, view.w, 62.0);
        if row.b() >= view.y && row.y <= view.b() {
            flagged_row(ctx, m, p, row);
        }
        y += 64.0;
    }
    end_scroll(ctx.ui, sid, view, y - (view.y + off) + 6.0);
}

fn server_detail(ctx: &mut Ctx<'_>, name: &str, area: Rect) {
    let t = ctx.ui.th();
    let here: Vec<PastMatch> = ctx.records.matches.list().iter().filter(|m| m.server == name).cloned().collect();
    let Some(all) = tallies(here.iter(), |m| m.server.clone()).into_iter().next() else { return };
    let mut confirmed: Vec<&Text> =
        here.iter().flat_map(|m| &m.flagged).map(|p| &p.key).filter(|k| ctx.e.marks().confirmed(k)).collect();
    confirmed.sort_unstable();
    confirmed.dedup();
    let confirmed = confirmed.len();

    let head = Rect::new(area.x, area.y, area.w, 138.0);
    card(ctx.ui, head, false, -1.0);
    let (x, w) = (head.x + 22.0, head.w - 44.0);
    let ui = &mut *ctx.ui;
    let label = "Show its matches";
    let bw = button_width(ui, label, true);
    let br = Rect::new(head.r() - 16.0 - bw, head.y + 16.0, bw, 34.0);
    if button(ui, hash_id("server-matches"), br, label, ButtonKind::Secondary, Some(Icon::History)) {
        ctx.state.matches_tab = 0;
        ctx.state.matches_search = name.to_string();
    }
    let ui = &mut *ctx.ui;
    txta(ui, ty::HEADING, x, head.y + 14.0, name, t.text, Align::Left, br.x - x - 12.0);
    let sub = format!("Last played {}", epoch_ago_label(all.latest));
    txta(ui, ty::SMALL, x, head.y + 48.0, &sub, t.text_muted, Align::Left, w);
    let per_match = all.flagged as f64 / all.matches.max(1) as f64;
    let cells = [
        ("Matches", all.matches.to_string(), t.text),
        ("Time", long_time(all.length_ms), t.text),
        ("With a flag", share_text(&all), if all.with_flagged > 0 { t.sev_alert } else { t.text }),
        ("Per match", format_number(per_match, 1), t.text),
        ("Confirmed", confirmed.to_string(), if confirmed > 0 { t.verdict } else { t.text }),
    ];
    figures(ui, Rect::new(x, head.y + 82.0, w, 40.0), &cells);

    let body = Rect::new(area.x, head.b() + 12.0, area.w, area.b() - head.b() - 12.0);
    card(ui, body, false, -1.0);
    section_header(ui, body.x + 22.0, body.y + 18.0, "MATCHES WITH SOMEBODY FLAGGED, BY MODE", "");
    let view = Rect::new(body.x + 6.0, body.y + 42.0, body.w - 12.0, body.h - 72.0);
    let sid = hash_id_seed("server-modes", hash_id(name));
    let off = begin_scroll(ui, sid, view);
    let mut y = view.y + off + 6.0;
    for m in tallies(here.iter(), |m| mode_name(&m.mode)) {
        let (rx, rw) = (view.x + 16.0, view.w - 32.0);
        txta(ui, ty::BODY_STRONG, rx, y, &m.name, t.text, Align::Left, rw * 0.5);
        let line =
            format!("{} of {} \u{b7} {}", m.with_flagged, count_of(m.matches, "match", "matches"), share_text(&m));
        txta(ui, ty::NUMERIC, rx + rw, y + 1.0, &line, t.text_muted, Align::Right, rw * 0.48);
        meter(ui, Rect::new(rx, y + 22.0, rw, 6.0), m.share(), t.sev_alert);
        y += 46.0;
    }
    end_scroll(ui, sid, view, y - (view.y + off) + 6.0);
    let note = "Flagged by Vigil's checks: an estimate, not a count of cheaters.";
    txta(ui, ty::CAPTION, body.x + 22.0, body.b() - 26.0, note, t.text_faint, Align::Left, body.w - 44.0);
}

fn share_text(t: &Tally) -> String {
    format!("{}%", format_number(f64::from(t.share() * 100.0), 0))
}

/// "3 h 20 min".
fn long_time(ms: f64) -> String {
    let minutes = (ms / 60_000.0).round() as i64;
    if minutes < 60 { format!("{minutes} min") } else { format!("{} h {} min", minutes / 60, minutes % 60) }
}

/// What Vigil had on a flagged player when the match ended.
fn kept_profile(ctx: &mut Ctx<'_>, file: &str, area: Rect) {
    let t = ctx.ui.th();
    let id = format!("{OF_A_MATCH}{file}");
    let head = Rect::new(area.x, area.y, area.w, 92.0);
    card(ctx.ui, head, false, -1.0);
    let back = Rect::new(head.x + 14.0, head.cy() - 17.0, 34.0, 34.0);
    if icon_button(ctx.ui, hash_id("kept-back"), back, Icon::Back, "Back to the match", false) {
        ctx.state.match_profile.clear();
        ctx.state.replay.evidence = 0;
        return;
    }
    let snap: Snapshot = match ctx.records.take_loaded(ctx.e, &id) {
        Ok(snap) => snap,
        Err(why) => {
            let rest = Rect::new(area.x, head.b() + 12.0, area.w, area.b() - head.b() - 12.0);
            empty_state(ctx.ui, rest, Icon::Warning, "This profile can't be opened", &why);
            return;
        }
    };
    let p = &snap.record;
    let marks = marks_of(ctx.e, ctx.host, &p.key);
    let hs = HaloStyle { confidence: p.suspicion, marks, ..HaloStyle::default() };
    let face = Rect::new(head.x + 58.0, head.cy() - 27.0, 54.0, 54.0);
    player_halo(ctx.ui, ctx.host, hash_id_seed("kept-halo", hash_id(file)), &p.key, &p.name, face, &hs);
    let mut ax = head.r() - 16.0;
    let ay = head.y + 16.0;
    let mut place = |w: f32| {
        ax -= w;
        let rc = Rect::new(ax, ay, w, 34.0);
        ax -= 8.0;
        rc
    };
    if ctx.e.session().find(&p.key).is_some() {
        let bw = button_width(ctx.ui, "Live profile", true);
        let rc = place(bw);
        if button(ctx.ui, hash_id("kept-live"), rc, "Live profile", ButtonKind::Secondary, Some(Icon::Players)) {
            let key = p.key.clone();
            ctx.open_player(&key, ProfileTab::Summary);
        }
    }
    let rc = place(34.0);
    if icon_button(
        ctx.ui,
        hash_id("kept-save"),
        rc,
        Icon::Save,
        "Save to Records: matches keep only the latest profiles",
        false,
    ) {
        let r = ctx.records.save_of_match(ctx.e, &snap.profile);
        ctx.records.announce(r, ctx.ui.time);
    }
    let rc = place(34.0);
    let tip = "Evidence card: a picture with the strongest evidence, to send to others";
    if icon_button(ctx.ui, hash_id("kept-card"), rc, Icon::Picture, tip, false) {
        let version = s(&snap.profile.vigil_version).into_owned();
        let r = ctx.records.save_card(ctx.e, p, &version, snap.profile.saved_at_epoch_ms);
        ctx.records.announce(r, ctx.ui.time);
    }
    let ui = &mut *ctx.ui;
    let nx = head.x + 126.0;
    txta(ui, ty::HEADING, nx, head.y + 16.0, &s(&p.name), t.text, Align::Left, maxf(40.0, ax - nx));
    let sx = nx + suspicion_label(ui, nx, head.y + 52.0, p.suspicion, Align::Left, true) + 8.0;
    let sub = format!("\u{b7} As it was when the match ended, {}", epoch_ago_label(snap.profile.saved_at_epoch_ms));
    txta(ui, ty::SMALL, sx, head.y + 52.0, &sub, t.text_muted, Align::Left, minf(head.r() - 16.0 - sx, 420.0));
    saved_tabs(ctx, &snap, Rect::new(area.x, head.b() + 10.0, area.w, area.b() - head.b() - 10.0));
    ctx.records.put_back(snap);
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let top = page_header(ctx.ui, area, "Matches", page_purpose(Page::Matches));
    let rail = Rect::new(area.x, top, 330.0, area.b() - top);
    let on = ctx.settings.get_bool("data.matches", true);
    let main = Rect::new(rail.r() + 14.0, top, area.r() - rail.r() - 14.0, area.b() - top);
    list(ctx, rail);
    let t = ctx.ui.th();
    let shown = ctx.records.matches.find(ctx.state.selected_match).cloned();
    if ctx.records.matches.list().is_empty() {
        card(ctx.ui, main, false, -1.0);
        let body = if on {
            "Matches appear here when they end. They stay on this computer."
        } else {
            "The match history is switched off."
        };
        empty_state(ctx.ui, main, Icon::History, "Your past matches", body);
    } else if ctx.state.matches_tab == 1 {
        let name = ctx.state.selected_server.clone();
        server_detail(ctx, &name, main);
    } else if !ctx.state.match_profile.is_empty() {
        let file = ctx.state.match_profile.clone();
        kept_profile(ctx, &file, main);
    } else if let Some(m) = shown {
        match_detail(ctx, &m, main);
    }
    if !on {
        let label = "Turn on match history";
        let bw = button_width(ctx.ui, label, false);
        let rc = Rect::new(main.cx() - bw * 0.5, main.b() - 56.0, bw, 34.0);
        if button(ctx.ui, hash_id("matches-on"), rc, label, ButtonKind::Primary, None) {
            ctx.settings.set_key(ctx.host, "data.matches", 1.0);
            play(ctx.settings, Sound::Confirm);
        }
        if !ctx.records.matches.list().is_empty() {
            let l = "New matches are not added: the history is off.";
            txt(ctx.ui, ty::SMALL, rc.r() + 12.0, rc.y + 9.0, l, t.text_muted);
        }
    }
    action_banner(ctx, main);
}
