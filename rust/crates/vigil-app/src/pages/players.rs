//! `src/ui/page_players.cpp`: the investigation experience — one roster, one profile per player:
//! Summary (confidence over the session, what drives it, milestones, strongest evidence), Evidence
//! (`evidence.rs`), Behavior (how the player fights, clicks and moves) and Identity (account, nick
//! status and the denickers).

use std::collections::{BTreeMap, BTreeSet};

use vigil_detection::evidence::{Evidence, Text};
use vigil_detection::marks::{added_by_name, lower_name};
use vigil_detection::msvcsort;
use vigil_detection::session::{PlayerRecord, TimelineKind};
use vigil_detection::types::mc;
use vigil_formats::marks::Mark;
use vigil_ui::anim::{ease, motion};
use vigil_ui::cpp::{clampi, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Point, Rect, pt};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::sound::Sound;
use vigil_ui::theme::Theme;
use vigil_ui::widgets::{
    ButtonKind, Id, Ui, begin_scroll, button, button_width, card, chip, chip_width, divider, empty_state, end_scroll,
    format_clock, format_number, hash_bytes, hash_bytes_seed, hash_id, hash_id_seed, icon_button, meter, mix_id,
    section_header, segmented, tabs, text_field, vk,
};

use crate::common::{
    ago_label, check_icon, confidence_trend, epoch_ago_label, page_header, page_purpose, player_avatar, presence_label,
    sorted_players, sparkline, trend_label,
};
use crate::host::{self, Lookup, SkinKind, lookup_name};
use crate::pages::records::action_banner;
use crate::pages::settings::reveal_setting;
use crate::plain;
use crate::state::{Ctx, MarkEdit, Overlay, Page, ProfileTab, lh, play, s, tw, txt, txta};
use crate::suspicion::{
    HaloStyle, Tier, concern_label, mark_chip, mark_chip_width, marks_of, player_halo, suspicion_label, tier_color,
    tier_name, tier_of,
};

fn is_nicked(ctx: &mut Ctx<'_>, key: &[u8]) -> bool {
    host::identity_find(ctx.host, key).is_some_and(|p| p.nicked)
}

fn cat(parts: &[&[u8]]) -> Text {
    parts.concat()
}

// ── Roster ────────────────────────────────────────────────────────────────────────────────────

enum RosterItem<'e> {
    Header { title: &'static str, icon: Icon, count: i32, collapsible: bool },
    Player(&'e PlayerRecord),
    Mark(Mark),
}

fn roster_player_row(ctx: &mut Ctx<'_>, p: &PlayerRecord, row: Rect) {
    let t = ctx.ui.th();
    let rid = hash_bytes_seed(&p.key, 9001);
    let sel = ctx.state.selected_player == p.key;
    let (clicked, h, _) = ctx.ui.pressable(rid, &row);
    if clicked && !sel {
        ctx.state.selected_player = p.key.clone();
        ctx.state.selected_evidence = 0;
        ctx.state.selected_detection = 0;
        ctx.state.unseen_players.remove(&p.key);
        ctx.state.confirm_key.clear();
    }
    let hv = ctx.ui.anim(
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
        ctx.ui.r.round_rect(
            row.inset2(4.0, 2.0),
            10.0,
            (if sel { t.accent_soft() } else { t.surface_hover }).alpha(if sel { 1.0 } else { hv * 1.6 }),
        );
    }
    player_avatar(
        ctx,
        p,
        Rect::new(row.x + 10.0, row.cy() - 17.0, 34.0, 34.0),
        if sel { t.surface.mix(&t.accent, 0.12) } else { t.surface },
    );
    let nx = row.x + 54.0;
    let max_name = row.w - 54.0 - 58.0;
    let label = cat(&[&p.name, &p.display_suffix, if p.local { b" (you)" } else { b"" }]);
    let nw = txta(
        ctx.ui,
        ty::BODY_STRONG,
        nx,
        row.y + 8.0,
        &s(&label),
        if p.present { t.text } else { t.text_muted },
        Align::Left,
        max_name,
    );
    let mut ix = nx + nw + 6.0;
    if ctx.state.unseen_players.contains(&p.key) {
        ctx.ui.r.circle(ix + 3.0, row.y + 16.0, 3.2, t.sev_alert);
        ix += 12.0;
    }
    if is_nicked(ctx, &p.key) {
        draw_icon(&mut ctx.ui.r, Icon::Mask, ix, row.y + 9.0, 14.0, t.chart[4], 1.6);
        ctx.ui.tooltip(mix_id(rid, 3), &Rect::new(ix - 2.0, row.y + 6.0, 18.0, 18.0), "Nicked".into());
    }
    let mut sub = if ctx.e.marks().exempt(&p.key) { "Exempt by you".to_string() } else { concern_label(ctx.e, p) };
    if sub.is_empty() && !p.detections.is_empty() {
        sub = format!("{}{}", p.detections.len(), if p.detections.len() == 1 { " detection" } else { " detections" });
    }
    let presence = presence_label(ctx.e, ctx.now_ms, p);
    let tier = tier_of(p.suspicion);
    let ui = &mut *ctx.ui;
    let mut sx = nx;
    if tier != Tier::Clear {
        sx += txt(ui, ty::CAPTION, sx, row.y + 28.0, tier_name(tier), tier_color(&t, tier));
        sx += txt(ui, ty::CAPTION, sx, row.y + 28.0, " \u{b7} ", t.text_faint);
    }
    txta(
        ui,
        ty::CAPTION,
        sx,
        row.y + 28.0,
        &if sub.is_empty() { presence } else { format!("{sub} \u{b7} {presence}") },
        t.text_faint,
        Align::Left,
        row.r() - 16.0 - sx,
    );
    if tier != Tier::Clear {
        txta(
            ui,
            ty::NUMERIC,
            row.r() - 14.0,
            row.y + 9.0,
            &format!("{}%", format_number(f64::from(p.suspicion), 0)),
            t.text_muted,
            Align::Right,
            0.0,
        );
        trend_label(
            ui,
            row.r() - 14.0,
            row.y + 27.0,
            confidence_trend(&p.suspicion_history, p.suspicion, ctx.now_ms, 60e3),
            true,
        );
    }
}

fn roster_mark_row(ctx: &mut Ctx<'_>, m: &Mark, row: Rect) {
    let t = ctx.ui.th();
    let kh = hash_bytes(&m.key);
    let (clicked, rh, _) =
        ctx.ui.pressable(hash_id_seed("mark-row", kh), &Rect::new(row.x, row.y, row.w - 48.0, row.h));
    if clicked {
        ctx.open_record(
            &m.key,
            if m.confirmed {
                0
            } else if m.exempt {
                2
            } else {
                1
            },
        );
    }
    if rh {
        ctx.ui.r.round_rect(row.inset2(4.0, 2.0), 10.0, t.surface_hover.alpha(0.8));
    }
    let mut st = HaloStyle { present: false, ..HaloStyle::default() };
    st.marks.confirmed = m.confirmed;
    st.marks.watched = m.watch || m.confirmed;
    st.marks.exempt = m.exempt;
    player_halo(
        ctx.ui,
        ctx.host,
        hash_bytes_seed(&m.key, 9102),
        &m.key,
        &m.name,
        Rect::new(row.x + 10.0, row.cy() - 17.0, 34.0, 34.0),
        &st,
    );
    let ui = &mut *ctx.ui;
    let nx = row.x + 54.0;
    let name = if m.name.is_empty() { m.key[..m.key.len().min(8)].to_vec() } else { m.name.clone() };
    txta(ui, ty::BODY_STRONG, nx, row.y + 8.0, &s(&name), t.text_muted, Align::Left, row.w - 100.0);
    let mut sub = if m.confirmed {
        format!("Confirmed {}", epoch_ago_label(m.confirmed_at_epoch_ms))
    } else if m.exempt {
        "Exempt".to_string()
    } else {
        "Watching".to_string()
    };
    if m.confirmed {
        if let Some(r) = m.reasons.first() {
            sub += &format!(" \u{b7} {}", s(r));
        }
    }
    sub += if added_by_name(m) { " \u{b7} by name" } else { " \u{b7} not seen yet" };
    txta(ui, ty::CAPTION, nx, row.y + 28.0, &sub, t.text_faint, Align::Left, row.w - 100.0);
    let armed_id = hash_id_seed("mark-remove-armed", kh);
    let armed = *ui.value(armed_id, -100.0);
    let is_armed = ui.time - f64::from(armed) < 3.0;
    if icon_button(
        ui,
        hash_id_seed("mark-remove", kh),
        Rect::new(row.r() - 40.0, row.cy() - 14.0, 28.0, 28.0),
        if is_armed { Icon::Check } else { Icon::Close },
        if is_armed {
            "Click again to remove"
        } else if m.confirmed {
            "Remove confirmation and watch"
        } else {
            "Stop watching"
        },
        is_armed,
    ) {
        if is_armed {
            ctx.edits.push(MarkEdit::Remove { key: m.key.clone() });
            *ctx.ui.value(armed_id, -100.0) = -100.0;
        } else {
            let now = ctx.ui.time as f32;
            *ctx.ui.value(armed_id, -100.0) = now;
        }
    }
}

fn roster(ctx: &mut Ctx<'_>, rc: Rect) {
    let t = ctx.ui.th();
    let e = ctx.e;
    card(ctx.ui, rc, false, -1.0);
    text_field(
        ctx.ui,
        hash_id("roster-search"),
        Rect::new(rc.x + 14.0, rc.y + 14.0, rc.w - 28.0, 34.0),
        &mut ctx.state.player_search,
        "Find a player",
        Icon::Search,
        false,
        64,
    );
    let scopes = vec!["Game".to_string(), "Session".to_string(), "Marked".to_string(), "Nicked".to_string()];
    let scope_r = Rect::new(rc.x + 14.0, rc.y + 56.0, rc.w - 28.0, 28.0);
    segmented(ctx.ui, hash_id("roster-scope"), scope_r, &scopes, &mut ctx.state.roster_scope);
    let tips = [
        "Players in the current game, including its queue",
        "Everyone this session: this game first, then earlier games",
        "Players you watch or have confirmed, including those not seen this session",
        "Nicked players this session",
    ];
    for (i, tip) in tips.iter().enumerate() {
        ctx.ui.tooltip(
            hash_id_seed("roster-scope-tip", i as u64),
            &Rect::new(scope_r.x + scope_r.w / 4.0 * i as f32, scope_r.y, scope_r.w / 4.0, scope_r.h),
            tip.to_string(),
        );
    }

    let search = ctx.state.player_search.clone();
    let all = sorted_players(e, ctx.state.players_sort, &search, true);
    let mut items: Vec<RosterItem<'_>> = Vec::new();
    let mut earlier = 0;
    let mut players;
    match ctx.state.roster_scope {
        0 => {
            players = 0;
            for &p in &all {
                if e.in_this_game(p) {
                    items.push(RosterItem::Player(p));
                    players += 1;
                }
            }
            earlier = all.iter().filter(|p| !e.in_this_game(p) && !p.local).count() as i32;
        }
        1 => {
            let h0 = items.len();
            items.push(RosterItem::Header { title: "THIS GAME", icon: Icon::Players, count: 0, collapsible: false });
            let mut n0 = 0;
            for &p in &all {
                if e.in_this_game(p) {
                    items.push(RosterItem::Player(p));
                    n0 += 1;
                }
            }
            if let RosterItem::Header { count, .. } = &mut items[h0] {
                *count = n0;
            }
            let n = all.iter().filter(|p| !e.in_this_game(p)).count() as i32;
            items.push(RosterItem::Header {
                title: "EARLIER THIS SESSION",
                icon: Icon::History,
                count: n,
                collapsible: true,
            });
            if ctx.state.earlier_open {
                for &p in &all {
                    if !e.in_this_game(p) {
                        items.push(RosterItem::Player(p));
                    }
                }
            }
            players = n0 + n;
        }
        2 => {
            let mut listed: BTreeSet<Text> = BTreeSet::new();
            players = 0;
            for &p in &all {
                if e.marks().watched(&p.key) {
                    listed.insert(p.key.clone());
                    items.push(RosterItem::Player(p));
                    players += 1;
                }
            }
            let f = lower_name(search.as_bytes());
            let mut unseen: Vec<Mark> = Vec::new();
            for m in e.marks().all() {
                if listed.contains(&m.key) {
                    continue;
                }
                if !search.is_empty() && !crate::common::contains(&lower_name(&m.name), &f) {
                    continue;
                }
                unseen.push(m);
            }
            if !unseen.is_empty() {
                items.push(RosterItem::Header {
                    title: "NOT SEEN THIS SESSION",
                    icon: Icon::History,
                    count: unseen.len() as i32,
                    collapsible: false,
                });
                players += unseen.len() as i32;
                for m in unseen {
                    items.push(RosterItem::Mark(m));
                }
            }
        }
        _ => {
            players = 0;
            for &p in &all {
                if is_nicked(ctx, &p.key) {
                    items.push(RosterItem::Player(p));
                    players += 1;
                }
            }
        }
    }

    // Sort control and count.
    let sorts = ["Relevance", "Recent", "Name"];
    let sort_lbl = format!("Sorted by {}", sorts[ctx.state.players_sort.clamp(0, 2) as usize]);
    let sort_r = Rect::new(rc.x + 18.0, rc.y + 92.0, tw(ctx.ui, ty::CAPTION, &sort_lbl) + 18.0, 18.0);
    let (clicked, sh, _) = ctx.ui.pressable(hash_id("roster-sort"), &sort_r);
    if clicked {
        ctx.state.players_sort = (ctx.state.players_sort + 1) % 3;
    }
    let ui = &mut *ctx.ui;
    txt(ui, ty::CAPTION, sort_r.x, sort_r.y + 2.0, &sort_lbl, if sh { t.text } else { t.text_faint });
    draw_icon(
        &mut ui.r,
        Icon::ChevronDown,
        sort_r.r() - 14.0,
        sort_r.y + 3.0,
        12.0,
        if sh { t.text } else { t.text_faint },
        1.6,
    );
    txta(ui, ty::NUMERIC_CAPTION, rc.r() - 18.0, rc.y + 94.0, &players.to_string(), t.text_faint, Align::Right, 0.0);

    let npcs = e.filtered();
    if ctx.state.roster_scope == 2 {
        let fy = rc.b() - 36.0;
        divider(ui, rc.x + 14.0, rc.r() - 14.0, fy);
        let lbl = "Manage in Records";
        let w = tw(ui, ty::CAPTION, lbl) + 22.0;
        let link = Rect::new(rc.x + 16.0, fy + 8.0, w, 20.0);
        let (clicked, lhov, _) = ui.pressable(hash_id("roster-records"), &link);
        draw_icon(&mut ui.r, Icon::Records, link.x, link.y + 3.0, 14.0, if lhov { t.text } else { t.accent }, 1.5);
        txt(ui, ty::CAPTION, link.x + 19.0, link.y + 4.0, lbl, if lhov { t.text } else { t.accent });
        ui.tooltip(
            hash_id("roster-records-tip"),
            &link,
            "Search, review and edit confirmations, watches and exemptions; add anyone by name".to_string(),
        );
        if clicked {
            let (sel, tab) = (ctx.state.selected_record.clone(), ctx.state.records_tab);
            ctx.open_record(&sel, tab);
        }
    }
    let footer = ctx.state.roster_scope == 0 && (!npcs.is_empty() || earlier > 0);
    let footer_h = if footer {
        34.0
    } else if ctx.state.roster_scope == 2 {
        38.0
    } else {
        0.0
    };
    let view = Rect::new(rc.x + 6.0, rc.y + 116.0, rc.w - 12.0, rc.h - 122.0 - footer_h);
    if footer {
        let ui = &mut *ctx.ui;
        let fy = rc.b() - footer_h - 2.0;
        divider(ui, rc.x + 14.0, rc.r() - 14.0, fy);
        let mut fx = rc.x + 16.0;
        if !npcs.is_empty() {
            let lbl = format!("{}{}", npcs.len(), if npcs.len() == 1 { " NPC ignored" } else { " NPCs ignored" });
            draw_icon(&mut ui.r, Icon::Bot, fx, fy + 10.0, 14.0, t.text_faint, 1.5);
            let w = txt(ui, ty::CAPTION, fx + 19.0, fy + 10.0, &lbl, t.text_faint);
            let mut tip = "Not players, so never analyzed or listed:".to_string();
            for (shown, n) in npcs.iter().enumerate() {
                if shown == 6 {
                    tip += "\n\u{2026}";
                    break;
                }
                tip += &format!("\n{} \u{2014} {}", s(&n.name), s(&n.reason));
            }
            ui.tooltip(hash_id("roster-npcs"), &Rect::new(fx, fy + 6.0, w + 22.0, 20.0), tip);
            fx += w + 34.0;
        }
        let _ = fx;
        if earlier > 0 {
            let lbl = format!("{earlier} earlier");
            let w = tw(ui, ty::CAPTION, &lbl) + 22.0;
            let link = Rect::new(rc.r() - 16.0 - w, fy + 6.0, w, 20.0);
            let (clicked, lhov, _) = ui.pressable(hash_id("roster-earlier"), &link);
            if clicked {
                ctx.state.roster_scope = 1;
                ctx.state.earlier_open = true;
            }
            draw_icon(&mut ui.r, Icon::History, link.x, link.y + 3.0, 14.0, if lhov { t.text } else { t.accent }, 1.5);
            txt(ui, ty::CAPTION, link.x + 19.0, link.y + 4.0, &lbl, if lhov { t.text } else { t.accent });
            ui.tooltip(hash_id("roster-earlier-tip"), &link, "Players from earlier games this session".to_string());
        }
    }

    if items.is_empty() || (players == 0 && ctx.state.roster_scope != 1) {
        let none = e.session().players().is_empty();
        let scope = ctx.state.roster_scope;
        let title = if scope == 2 {
            "No marked players"
        } else if none {
            "No players yet"
        } else {
            "No matches"
        };
        let body = if scope == 2 {
            "Watch or confirm a player from their profile. Marks stay across sessions."
        } else if scope == 0 && !none {
            "Nobody from the current game yet. Earlier players are under Session."
        } else if none {
            "Players appear once Vigil observes them in a game or replay."
        } else {
            "Try another scope or search."
        };
        empty_state(ctx.ui, view, if scope == 2 { Icon::Pin } else { Icon::Players }, title, body);
        return;
    }
    let sid = hash_id_seed("roster-list", ctx.state.roster_scope as u64);
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = view.y + off + 2.0;
    let mut player_rows: Vec<(Text, f32)> = Vec::new();
    for it in &items {
        let is_header = matches!(it, RosterItem::Header { .. });
        let h = if is_header { 30.0 } else { 54.0 };
        let row = Rect::new(view.x, y, view.w, h);
        if let RosterItem::Player(p) = it {
            player_rows.push((p.key.clone(), y - (view.y + off)));
        }
        if row.b() >= view.y && row.y <= view.b() {
            match it {
                RosterItem::Header { title, icon, count, collapsible } => {
                    let mut hh = false;
                    if *collapsible {
                        let (clicked, hov, _) = ctx.ui.pressable(hash_id_seed("roster-hdr", hash_id(title)), &row);
                        hh = hov;
                        if clicked {
                            ctx.state.earlier_open = !ctx.state.earlier_open;
                        }
                    }
                    let ui = &mut *ctx.ui;
                    draw_icon(
                        &mut ui.r,
                        *icon,
                        row.x + 12.0,
                        row.y + 10.0,
                        13.0,
                        if hh { t.text } else { t.text_faint },
                        1.5,
                    );
                    let tw_ = txt(
                        ui,
                        ty::OVERLINE,
                        row.x + 31.0,
                        row.y + 11.0,
                        title,
                        if hh { t.text } else { t.text_faint },
                    );
                    txt(ui, ty::NUMERIC_CAPTION, row.x + 39.0 + tw_, row.y + 10.0, &count.to_string(), t.text_faint);
                    if *collapsible {
                        draw_icon(
                            &mut ui.r,
                            if ctx.state.earlier_open { Icon::ChevronDown } else { Icon::ChevronRight },
                            row.r() - 26.0,
                            row.y + 9.0,
                            13.0,
                            if hh { t.text } else { t.text_faint },
                            1.6,
                        );
                    }
                }
                RosterItem::Player(p) => roster_player_row(ctx, p, row),
                RosterItem::Mark(m) => roster_mark_row(ctx, m, row),
            }
        }
        y += h + if is_header { 0.0 } else { 2.0 };
    }
    end_scroll(ctx.ui, sid, view, y - (view.y + off) + 6.0);

    let ui = &mut *ctx.ui;
    let mut row_focused = ui.kb_focus == 0;
    for pr in &player_rows {
        row_focused = row_focused || ui.kb_focus == hash_bytes_seed(&pr.0, 9001);
    }
    if ui.focus == 0 && !ui.modal && row_focused && !player_rows.is_empty() {
        let dir = if ui.consume_key(vk::DOWN).is_some() {
            1
        } else if ui.consume_key(vk::UP).is_some() {
            -1
        } else {
            0
        };
        if dir != 0 {
            let mut idx = -1i32;
            for (i, pr) in player_rows.iter().enumerate() {
                if pr.0 == ctx.state.selected_player {
                    idx = i as i32;
                }
            }
            let next = clampi(if idx < 0 { 0 } else { idx + dir }, 0, player_rows.len() as i32 - 1) as usize;
            let target = player_rows[next].clone();
            ctx.state.selected_player = target.0.clone();
            ctx.state.selected_evidence = 0;
            ctx.state.selected_detection = 0;
            ctx.state.unseen_players.remove(&target.0);
            ui.set_keyboard_focus(hash_bytes_seed(&target.0, 9001));
            let st = ui.scroll_state(sid);
            if target.1 < st.target {
                st.target = maxf(0.0, target.1 - 4.0);
            } else if target.1 + 56.0 > st.target + view.h {
                st.target = target.1 + 56.0 - view.h + 4.0;
            }
        }
    }
}

// ── Profile header ────────────────────────────────────────────────────────────────────────────

/// The Confirm popover's contents (drawn with the frame's overlays).
#[derive(Clone, Debug)]
pub struct ConfirmPopover {
    pid: Id,
    pop: Rect,
    key: Text,
    name: Text,
    confirmed: bool,
    reasons: Vec<String>,
    when: String,
    why: String,
    open_t: f32,
}

/// From one row of reasons to the next.
const REASONS_ROW: f32 = 30.0;

fn confirm_popover(ctx: &mut Ctx<'_>, p: &PlayerRecord, anchor: Rect) {
    let pid = hash_id_seed("confirm-popover", hash_bytes(&p.key));
    let shown_id = mix_id(pid, 7);
    if ctx.state.confirm_key != p.key {
        *ctx.ui.value(shown_id, 0.0) = 0.0;
        return;
    }
    if *ctx.ui.value(shown_id, 0.0) > 0.5 && ctx.ui.popup != pid {
        ctx.state.confirm_key.clear();
        *ctx.ui.value(shown_id, 0.0) = 0.0;
        return;
    }
    ctx.ui.popup = pid;
    *ctx.ui.value(shown_id, 0.0) = 1.0;
    let confirmed = ctx.e.marks().confirmed(&p.key);
    let mut reasons: Vec<String> = Vec::new();
    for (i, c) in p.checks.iter().enumerate() {
        if c.evidence > 0 {
            reasons.push(ctx.e.checks()[i].base.name.to_string());
        }
    }
    reasons.push("Other".into());
    let w = 340.0f32;
    let ui = &mut *ctx.ui;
    // (Where the reasons need more than one row, there is a row more.)
    let mut row_x = 0.0;
    let mut more = 0.0;
    for r in &reasons {
        let cw = chip_width(ui, r) + 4.0;
        if row_x + cw > w - 36.0 {
            row_x = 0.0;
            more += REASONS_ROW;
        }
        row_x += cw + 6.0;
    }
    let h = if confirmed { 168.0 } else { 196.0 + more };
    let pop = Rect::new(maxf(anchor.r() - w + ui.r.offset_x(), 8.0), anchor.b() + 8.0 + ui.r.offset_y(), w, h);
    ui.popup_rect = pop;
    if ui.input.pressed[0] && !pop.contains(ui.input.mx, ui.input.my) && !ui.hover_raw(&anchor) {
        ctx.state.confirm_key.clear();
        ui.popup = 0;
        return;
    }
    let (mut when, mut why) = (String::new(), String::new());
    if let Some(m) = ctx.e.marks().find(&p.key) {
        when = epoch_ago_label(m.confirmed_at_epoch_ms);
        for (i, r) in m.reasons.iter().enumerate() {
            if i > 0 {
                why += ", ";
            }
            why += &s(r);
        }
    }
    let open_t = ctx.ui.anim(mix_id(pid, 1), 1.0, 3.0 / motion::POPOVER);
    ctx.overlays.push(Overlay::Confirm(ConfirmPopover {
        pid,
        pop,
        key: p.key.clone(),
        name: p.name.clone(),
        confirmed,
        reasons,
        when,
        why,
        open_t,
    }));
}

pub fn draw_confirm(ctx: &mut Ctx<'_>, o: ConfirmPopover) {
    let t = ctx.ui.th();
    let ui = &mut *ctx.ui;
    let (rw, rh) = (ui.r.width(), ui.r.height());
    ui.r.push_clip(Rect::new(0.0, 0.0, rw, rh));
    ui.r.push_alpha(o.open_t);
    let b = o.pop.offset(0.0, (1.0 - o.open_t) * -motion::travel(motion::POPOVER_TRAVEL));
    ui.r.shadow(b, 14.0, 28.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.16 } else { 0.5 }), 10.0, 0.0);
    ui.r.round_rect(b, 14.0, t.surface_raised);
    ui.r.round_rect_stroke(b, 14.0, 1.0, t.verdict.with_alpha(0.45));
    let (x, iw) = (b.x + 18.0, b.w - 36.0);
    let mut y = b.y + 16.0;
    draw_icon(&mut ui.r, Icon::ShieldCheck, x, y, 18.0, t.verdict, 1.7);
    if o.confirmed {
        txt(ui, ty::TITLE, x + 26.0, y, "Confirmed by you", t.text);
        y += 30.0;
        txta(
            ui,
            ty::SMALL,
            x,
            y,
            &format!(
                "Confirmed {}{}",
                o.when,
                if o.why.is_empty() { String::new() } else { format!(" \u{b7} {}", o.why) }
            ),
            t.text_muted,
            Align::Left,
            iw,
        );
        y += 24.0;
        let _ = y + ui.fonts.draw_wrapped(
            &mut ui.r,
            &ty::SMALL,
            x,
            y,
            iw,
            "Your conclusion. Vigil's confidence is shown separately and is not affected.",
            t.text_faint,
            3.0,
            0,
        );
        let bw = button_width(ui, "Remove confirmation", false);
        if button(
            ui,
            mix_id(o.pid, 10),
            Rect::new(b.r() - 18.0 - bw, b.b() - 50.0, bw, 34.0),
            "Remove confirmation",
            ButtonKind::Danger,
            None,
        ) {
            ctx.edits.push(MarkEdit::Unconfirm { key: o.key.clone() });
            ctx.state.confirm_key.clear();
            ctx.ui.popup = 0;
        }
        if button(
            ctx.ui,
            mix_id(o.pid, 11),
            Rect::new(b.r() - 26.0 - bw - 80.0, b.b() - 50.0, 80.0, 34.0),
            "Close",
            ButtonKind::Ghost,
            None,
        ) {
            ctx.state.confirm_key.clear();
            ctx.ui.popup = 0;
        }
    } else {
        txta(
            ui,
            ty::TITLE,
            x + 26.0,
            y,
            &format!("Confirm {} as a cheater?", s(&o.name)),
            t.text,
            Align::Left,
            iw - 26.0,
        );
        y += 30.0;
        y += ui.fonts.draw_wrapped(
            &mut ui.r,
            &ty::SMALL,
            x,
            y,
            iw,
            "Your conclusion, kept apart from Vigil's confidence and stored only on this computer.",
            t.text_muted,
            3.0,
            0,
        ) + 12.0;
        txt(ui, ty::OVERLINE, x, y, "WHY (OPTIONAL)", t.text_faint);
        y += 18.0;
        let mut cx = x;
        for (i, r) in o.reasons.iter().enumerate() {
            let ui = &mut *ctx.ui;
            let cw = chip_width(ui, r) + 4.0;
            if cx + cw > x + iw {
                cx = x;
                y += REASONS_ROW;
            }
            let cr = Rect::new(cx, y, cw, 24.0);
            let on = ctx.state.confirm_reasons.contains(r.as_bytes());
            let (clicked, ch, _) = ui.pressable(mix_id(o.pid, 100 + i as u64), &cr);
            if clicked {
                if on {
                    ctx.state.confirm_reasons.remove(r.as_bytes());
                } else {
                    ctx.state.confirm_reasons.insert(r.as_bytes().to_vec());
                }
            }
            ui.r.round_rect(
                cr,
                12.0,
                if on {
                    t.verdict.with_alpha(0.22)
                } else if ch {
                    t.surface_hover
                } else {
                    t.inset
                },
            );
            ui.r.round_rect_stroke(cr, 12.0, 1.0, if on { t.verdict.with_alpha(0.7) } else { t.border });
            let l = lh(ui, ty::CAPTION);
            txta(
                ui,
                ty::CAPTION,
                cr.cx(),
                cr.cy() - l * 0.5,
                r,
                if on { t.text } else { t.text_muted },
                Align::Center,
                0.0,
            );
            cx += cw + 6.0;
        }
        let ui = &mut *ctx.ui;
        let bw = button_width(ui, "Confirm", true);
        let cb = Rect::new(b.r() - 18.0 - bw, b.b() - 50.0, bw, 34.0);
        let (clicked, ch, _) = ui.pressable(mix_id(o.pid, 12), &cb);
        if clicked {
            let picked: Vec<Text> = o
                .reasons
                .iter()
                .filter(|r| ctx.state.confirm_reasons.contains(r.as_bytes()))
                .map(|r| r.as_bytes().to_vec())
                .collect();
            let conf = ctx.e.session().find(&o.key).map_or(-1.0, |i| ctx.e.session().player(i).suspicion);
            ctx.edits.push(MarkEdit::Confirm {
                key: o.key.clone(),
                name: o.name.clone(),
                reasons: picked,
                confidence: conf,
            });
            play(ctx.settings, Sound::Confirm);
            ctx.state.confirm_key.clear();
            ctx.state.confirm_reasons.clear();
            ctx.ui.popup = 0;
        }
        let ui = &mut *ctx.ui;
        ui.r.round_rect(cb, t.radius_control, t.verdict.lighter(if ch { 0.08 } else { 0.0 }));
        draw_icon(&mut ui.r, Icon::ShieldCheck, cb.x + 12.0, cb.cy() - 8.0, 16.0, t.text_on_accent, 1.7);
        let l = lh(ui, ty::BODY_STRONG);
        txt(ui, ty::BODY_STRONG, cb.x + 34.0, cb.cy() - l * 0.5, "Confirm", t.text_on_accent);
        if button(ui, mix_id(o.pid, 13), Rect::new(cb.x - 88.0, cb.y, 80.0, 34.0), "Cancel", ButtonKind::Ghost, None) {
            ctx.state.confirm_key.clear();
            ctx.state.confirm_reasons.clear();
            ctx.ui.popup = 0;
        }
    }
    ctx.ui.r.pop_alpha();
    ctx.ui.r.pop_clip();
}

#[derive(Clone, Debug)]
struct MoreItem {
    icon: Icon,
    label: &'static str,
    hint: &'static str,
    action: i32,
}

/// The More menu's contents (drawn with the frame's overlays).
#[derive(Clone, Debug)]
pub struct MoreMenu {
    pid: Id,
    pop: Rect,
    items: Vec<MoreItem>,
    key: Text,
    name: Text,
    open_t: f32,
    item_h: f32,
}

fn more_menu(ctx: &mut Ctx<'_>, p: &PlayerRecord, anchor: Rect) {
    let pid = hash_id_seed("more-menu", hash_bytes(&p.key));
    let shown_id = mix_id(pid, 7);
    if ctx.state.more_key != p.key {
        *ctx.ui.value(shown_id, 0.0) = 0.0;
        return;
    }
    if *ctx.ui.value(shown_id, 0.0) > 0.5 && ctx.ui.popup != pid {
        ctx.state.more_key.clear();
        *ctx.ui.value(shown_id, 0.0) = 0.0;
        return;
    }
    ctx.ui.popup = pid;
    *ctx.ui.value(shown_id, 0.0) = 1.0;
    let exempt = ctx.e.marks().exempt(&p.key);
    let mut items = vec![
        MoreItem { icon: Icon::Save, label: "Save profile", hint: "Keep this investigation in Records", action: 1 },
        MoreItem {
            icon: Icon::Export,
            label: "Export profile",
            hint: "Save a shareable copy to the exports folder",
            action: 2,
        },
    ];
    if !p.local {
        items.push(if exempt {
            MoreItem {
                icon: Icon::Exempt,
                label: "Remove exemption",
                hint: "Vigil judges this player again",
                action: 3,
            }
        } else {
            MoreItem {
                icon: Icon::Exempt,
                label: "Exempt from checks",
                hint: "A friend or party member: listed, never judged",
                action: 3,
            }
        });
    }
    if ctx.e.marks().find(&p.key).is_some() {
        items.push(MoreItem {
            icon: Icon::Records,
            label: "Open in Records",
            hint: "Review your marks and notes",
            action: 4,
        });
    }
    let (item_h, w) = (46.0f32, 300.0f32);
    let ui = &mut *ctx.ui;
    let pop = Rect::new(
        maxf(anchor.r() - w + ui.r.offset_x(), 8.0),
        anchor.b() + 8.0 + ui.r.offset_y(),
        w,
        item_h * items.len() as f32 + 10.0,
    );
    ui.popup_rect = pop;
    if ui.input.pressed[0] && !pop.contains(ui.input.mx, ui.input.my) && !ui.hover_raw(&anchor) {
        ctx.state.more_key.clear();
        ui.popup = 0;
        return;
    }
    let open_t = ui.anim(mix_id(pid, 1), 1.0, 3.0 / motion::POPOVER);
    ctx.overlays.push(Overlay::More(MoreMenu {
        pid,
        pop,
        items,
        key: p.key.clone(),
        name: p.name.clone(),
        open_t,
        item_h,
    }));
}

pub fn draw_more(ctx: &mut Ctx<'_>, o: MoreMenu) {
    let t = ctx.ui.th();
    let ui = &mut *ctx.ui;
    let (rw, rh) = (ui.r.width(), ui.r.height());
    ui.r.push_clip(Rect::new(0.0, 0.0, rw, rh));
    ui.r.push_alpha(o.open_t);
    let b = o.pop.offset(0.0, (1.0 - o.open_t) * -motion::travel(motion::POPOVER_TRAVEL));
    ui.r.shadow(b, 12.0, 24.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.14 } else { 0.45 }), 8.0, 0.0);
    ui.r.round_rect(b, 12.0, t.surface_raised);
    ui.r.round_rect_stroke(b, 12.0, 1.0, t.border_strong);
    for (i, it) in o.items.iter().enumerate() {
        let row = Rect::new(b.x + 5.0, b.y + 5.0 + o.item_h * i as f32, b.w - 10.0, o.item_h);
        let (clicked, h, _) = ctx.ui.pressable(mix_id(o.pid, 100 + i as u64), &row);
        if clicked {
            let e = ctx.e;
            let rec = e.session().find(&o.key).map(|i| e.session().player(i));
            if it.action == 1 {
                if let Some(r) = rec {
                    let res = ctx.records.save(e, ctx.host, r, ctx.version);
                    ctx.records.announce(res, ctx.ui.time);
                }
            }
            if it.action == 2 {
                if let Some(r) = rec {
                    let res = ctx.records.export_live(e, ctx.host, r, ctx.version);
                    ctx.records.announce(res, ctx.ui.time);
                }
            }
            if it.action == 3 {
                let was_exempt = e.marks().exempt(&o.key);
                ctx.edits.push(MarkEdit::Exempt { key: o.key.clone(), name: o.name.clone(), on: !was_exempt });
                if !was_exempt {
                    play(ctx.settings, Sound::Confirm);
                }
            }
            if it.action == 4 {
                let m = e.marks().find(&o.key);
                ctx.state.page = Page::Records;
                ctx.state.records_tab = if m.is_some_and(|m| m.confirmed) {
                    0
                } else if m.is_some_and(|m| m.exempt) {
                    2
                } else {
                    1
                };
                ctx.state.selected_record = o.key.clone();
            }
            ctx.state.more_key.clear();
            ctx.ui.popup = 0;
        }
        let ui = &mut *ctx.ui;
        if h {
            ui.r.round_rect(row, 9.0, t.surface_hover);
        }
        draw_icon(&mut ui.r, it.icon, row.x + 12.0, row.cy() - 9.0, 18.0, if h { t.text } else { t.text_muted }, 1.6);
        txt(ui, ty::BODY_STRONG, row.x + 42.0, row.y + 6.0, it.label, t.text);
        txta(ui, ty::CAPTION, row.x + 42.0, row.y + 25.0, it.hint, t.text_faint, Align::Left, row.w - 52.0);
    }
    ctx.ui.r.pop_alpha();
    ctx.ui.r.pop_clip();
}

fn profile_header(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect) {
    let t = ctx.ui.th();
    let kh = hash_bytes(&p.key);
    card(ctx.ui, rc, false, -1.0);
    player_avatar(ctx, p, Rect::new(rc.x + 16.0, rc.cy() - 31.0, 62.0, 62.0), Color::new(0.0, 0.0, 0.0, 0.0));
    let marks = marks_of(ctx.e, ctx.host, &p.key);

    let mut ax = rc.r() - 16.0;
    let ay = rc.y + 16.0;
    // Where the name would not fit beside the buttons, "Report" is its symbol (until it asks to be confirmed).
    let name = s(&cat(&[&p.name, &p.display_suffix])).into_owned();
    let nx = rc.x + 94.0;
    let compact = {
        let ui = &mut *ctx.ui;
        let buttons = button_width(ui, "Report", true) + 10.0 + 34.0 + 3.0 * 40.0;
        nx + ui.fonts.width(&ty::HEADING, &name) + 12.0 > ax - buttons
    };
    if !p.local {
        let ui = &mut *ctx.ui;
        let armed_id = hash_id_seed("report-armed", kh);
        let armed_at = *ui.value(armed_id, -100.0);
        let armed = ui.time - f64::from(armed_at) < 3.0;
        let label = if armed { "Confirm /wdr" } else { "Report" };
        let symbol = compact && !armed;
        let bw = if symbol { 34.0 } else { button_width(ui, label, true) };
        ax -= bw;
        let br = Rect::new(ax, ay, bw, 34.0);
        let pressed = if symbol {
            icon_button(ui, hash_id_seed("report", kh), br, Icon::Report, "", false)
        } else {
            button(
                ui,
                hash_id_seed("report", kh),
                br,
                label,
                if armed { ButtonKind::Danger } else { ButtonKind::Secondary },
                Some(Icon::Report),
            )
        };
        if pressed {
            if armed {
                host::report_player(ctx.host, &p.name);
                *ctx.ui.value(armed_id, -100.0) = -100.0;
            } else {
                let now = ctx.ui.time as f32;
                *ctx.ui.value(armed_id, -100.0) = now;
            }
        }
        ctx.ui.tooltip(
            hash_id_seed("report-tip", kh),
            &br,
            format!("Sends /wdr {} to Hypixel. Click twice to confirm.", s(&p.name)),
        );
        ax -= if symbol { 6.0 } else { 10.0 };
    }
    ax -= 34.0;
    let more_r = Rect::new(ax, ay, 34.0, 34.0);
    if icon_button(
        ctx.ui,
        hash_id_seed("more", kh),
        more_r,
        Icon::More,
        "More: save, export, exempt",
        ctx.state.more_key == p.key,
    ) {
        ctx.state.more_key = if ctx.state.more_key == p.key { Text::new() } else { p.key.clone() };
        ctx.state.confirm_key.clear();
        if ctx.state.more_key.is_empty() {
            ctx.ui.popup = 0;
        }
    }
    ax -= 6.0;
    if !p.local {
        ax -= 34.0;
        let cr = Rect::new(ax, ay, 34.0, 34.0);
        let cid = hash_id_seed("confirm", kh);
        let (clicked, ch, _) = ctx.ui.pressable(cid, &cr);
        if clicked {
            ctx.state.confirm_key = if ctx.state.confirm_key == p.key { Text::new() } else { p.key.clone() };
            ctx.state.confirm_reasons.clear();
            if ctx.state.confirm_key.is_empty() {
                ctx.ui.popup = 0;
            }
        }
        let ui = &mut *ctx.ui;
        let chv = ui.anim(
            mix_id(cid, 1),
            if ch || marks.confirmed || ctx.state.confirm_key == p.key { 1.0 } else { 0.0 },
            motion::HOVER,
        );
        if chv > 0.01 {
            ui.r.round_rect(
                cr,
                t.radius_control,
                (if marks.confirmed { t.verdict.with_alpha(0.18) } else { t.surface_hover }).alpha(chv),
            );
        }
        draw_icon(
            &mut ui.r,
            if marks.confirmed { Icon::ShieldCheck } else { Icon::Shield },
            cr.x + 8.0,
            cr.y + 8.0,
            18.0,
            if marks.confirmed { t.verdict } else { t.text_muted.mix(&t.text, chv) },
            1.6,
        );
        ui.tooltip(
            mix_id(cid, 2),
            &cr,
            (if marks.confirmed { "Confirmed by you \u{b7} manage" } else { "Confirm as a cheater (your conclusion)" })
                .to_string(),
        );
        ax -= 6.0;
        ax -= 34.0;
        let watch_tip = if marks.confirmed {
            "Watching \u{b7} confirmed players are always watched"
        } else if marks.watched {
            "Stop watching"
        } else {
            "Watch: keep on the watchlist and announce in future games"
        };
        if icon_button(
            ui,
            hash_id_seed("watch", kh),
            Rect::new(ax, ay, 34.0, 34.0),
            Icon::Pin,
            watch_tip,
            marks.watched,
        ) && !marks.confirmed
        {
            ctx.edits.push(MarkEdit::Watch { key: p.key.clone(), name: p.name.clone(), on: !marks.watched });
        }
        ax -= 6.0;
    }
    ax -= 34.0;
    if icon_button(ctx.ui, hash_id_seed("copy", kh), Rect::new(ax, ay, 34.0, 34.0), Icon::Copy, "Copy name", false) {
        vigil_ui::sys::copy_to_clipboard(&p.name);
    }
    if !p.local {
        confirm_popover(ctx, p, Rect::new(ax + 34.0 + 6.0 + 34.0 + 6.0, ay, 34.0, 34.0));
    }
    more_menu(ctx, p, more_r);

    let name_max = maxf(40.0, ax - 12.0 - nx);
    let ip = host::identity_find(ctx.host, &p.key);
    let ui = &mut *ctx.ui;
    let nw = txta(ui, ty::HEADING, nx, rc.y + 12.0, &name, t.text, Align::Left, name_max);
    let mut cx = nx + nw + 12.0;
    let chip_y = rc.y + 12.0 + ui.fonts.ascent(&ty::HEADING) - 15.0;
    if (marks.confirmed || marks.watched || marks.exempt) && cx + mark_chip_width(ui, &marks) <= ax - 8.0 {
        cx += mark_chip(ui, cx, chip_y, &marks) + 6.0;
    }
    let mut add_chip = |ui: &mut Ui, text: &str, c: Color| {
        let cw = chip_width(ui, text);
        if cx + cw > ax - 8.0 {
            return;
        }
        chip(ui, Rect::new(cx, chip_y, cw, 20.0), text, c, false);
        cx += cw + 6.0;
    };
    if p.local {
        add_chip(ui, "You", t.accent);
    }
    if p.teammate {
        add_chip(ui, "Teammate", t.text_muted);
    }
    if let Some(ip) = ip.filter(|ip| ip.nicked) {
        let mut nick = "Nicked".to_string();
        if !ip.real_name.is_empty() {
            nick += &format!(" \u{b7} {}?", ip.real_name);
        } else if ip.candidates.len() == 1 {
            nick += &format!(" \u{b7} {}?", ip.candidates[0]);
        }
        add_chip(ui, &nick, t.chart[4]);
    }

    let mut sx = nx;
    let sy = rc.y + 50.0;
    sx += suspicion_label(ui, sx, sy, p.suspicion, Align::Left, true) + 8.0;
    let trend = confidence_trend(&p.suspicion_history, p.suspicion, ctx.now_ms, 60e3);
    if trend.abs() >= 1.0 {
        sx += trend_label(ui, sx, sy + 1.0, trend, false) + 4.0;
    }
    let presence = presence_label(ctx.e, ctx.now_ms, p);
    let mut sub = if marks.exempt { format!("Exempt \u{b7} not judged \u{b7} {presence}") } else { presence };
    if p.peak_suspicion >= 15.0 && p.peak_suspicion > p.suspicion + 5.0 {
        sub += &format!(" \u{b7} peak {}%", format_number(f64::from(p.peak_suspicion), 0));
    }
    if !p.detections.is_empty() {
        sub += &format!(
            " \u{b7} {}{}",
            p.detections.len(),
            if p.detections.len() == 1 { " detection" } else { " detections" }
        );
    }
    txta(ui, ty::SMALL, sx, sy, &format!("\u{b7} {sub}"), t.text_muted, Align::Left, rc.r() - 18.0 - sx);
    let mut tip = "Vigil's confidence that this player is cheating, combined across checks. It rises with evidence and fades while Vigil watches normal play; it holds while the player is out of view.".to_string();
    if !p.present && !p.local && p.suspicion > 0.0 {
        tip += "\nHeld while away: nothing is observed, so nothing decays.";
    }
    if p.prior_sessions > 0 {
        tip += &format!(
            "\nSeen in {} earlier session{}, detected {}{}",
            p.prior_sessions,
            if p.prior_sessions == 1 { "" } else { "s" },
            p.prior_detections,
            if p.prior_detections == 1 { " time." } else { " times." }
        );
    }
    ui.tooltip(hash_id_seed("profile-susp", kh), &Rect::new(nx, sy - 4.0, rc.r() - 18.0 - nx, 22.0), tip);
}

// ── Summary ───────────────────────────────────────────────────────────────────────────────────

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
        // A check on trial says nothing about the player: no color, no trend.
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
            let cw = chip_width(ui, "Trial");
            if nw + cw < rc.w - 120.0 {
                chip(ui, Rect::new(rc.x + 52.0 + nw, y, cw, 18.0), "Trial", t.text_muted, false);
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
                    "on trial: does not count".to_string()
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
        let w = rc.w - 52.0;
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
            ctx.state.profile_tab = ProfileTab::Evidence;
            ctx.state.selected_evidence = e.id;
            ctx.state.selected_detection = 0;
        }
        let ui = &mut *ctx.ui;
        if h {
            ui.r.round_rect(row, 9.0, t.surface_hover);
        }
        ui.r.circle(row.x + 14.0, row.y + 14.0, 4.0, t.severity(e.confidence_after));
        let (r, x) = (&mut ui.r, row.x + 28.0);
        ui.fonts.draw_wrapped(r, &ty::SMALL_STRONG, x, row.y + 6.0, w, what, t.text, 1.0, 2);
        ui.fonts.draw_wrapped(r, &ty::SMALL, x, row.y + 8.0 + heads * line_h, w, &summary, t.text_muted, 1.0, 2);
        let strength = format_number(f64::from(e.weight * e.severity), 2);
        ui.tooltip(mix_id(rid, 1), &row, format!("{} \u{b7} {} \u{b7} strength {strength}", base.name, ind.name));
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

// ── Behavior ──────────────────────────────────────────────────────────────────────────────────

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

// ── Identity ──────────────────────────────────────────────────────────────────────────────────

fn info_row(ui: &mut Ui, x: f32, y: f32, w: f32, label: &str, value: &str, vc: Color, copy_id: Id) -> f32 {
    let t = ui.th();
    txt(ui, ty::SMALL, x, y, label, t.text_muted);
    let label_w = tw(ui, ty::SMALL, label);
    let mut vx = x + w;
    if copy_id != 0 {
        if icon_button(ui, copy_id, Rect::new(x + w - 24.0, y - 5.0, 24.0, 24.0), Icon::Copy, "Copy", false) {
            vigil_ui::sys::copy_to_clipboard(value.as_bytes());
        }
        vx -= 30.0;
    }
    txta(ui, ty::SMALL_STRONG, vx, y, value, vc, Align::Right, maxf(1.0, vx - x - label_w - 10.0));
    y + 26.0
}

fn identity_tab(ctx: &mut Ctx<'_>, p: &PlayerRecord, area: Rect) {
    let t = ctx.ui.th();
    let found = host::identity_find(ctx.host, &p.key);
    let known = found.is_some();
    let ip = found.unwrap_or_default();
    let kh = hash_bytes(&p.key);
    let gap = 12.0f32;
    let col_w = (area.w - gap) * 0.5;
    let b = |ctx: &Ctx<'_>, k: &str| ctx.settings.find(k).is_some_and(|s| s.b());

    {
        let ui = &mut *ctx.ui;
        let c = Rect::new(area.x, area.y, col_w, 214.0);
        card(ui, c, false, -1.0);
        section_header(ui, c.x + 20.0, c.y + 18.0, "ACCOUNT", "");
        let mut y = c.y + 48.0;
        let (x, w) = (c.x + 20.0, c.w - 40.0);
        y = info_row(ui, x, y, w, "Name in game", &s(&p.name), t.text, hash_id_seed("copy-name", kh));
        y = info_row(
            ui,
            x,
            y,
            w,
            "UUID",
            &if p.uuid.is_empty() { "unknown".into() } else { s(&p.uuid).into_owned() },
            t.text_muted,
            if p.uuid.is_empty() { 0 } else { hash_id_seed("copy-uuid", kh) },
        );
        let v = if known { ip.uuid_version } else { vigil_services::identity::uuid_version(&p.uuid) };
        let kind = match v {
            4 => "Real account",
            1 => "Hypixel nick",
            2 => "Server NPC",
            _ => "Unknown",
        };
        y = info_row(
            ui,
            x,
            y,
            w,
            "Account type",
            &format!("{kind}{}", if v != 0 { format!(" (UUID v{v})") } else { String::new() }),
            if v == 1 { t.chart[4] } else { t.text },
            0,
        );
        y = info_row(
            ui,
            x,
            y,
            w,
            "Earlier sessions",
            &if p.prior_sessions != 0 {
                format!("{} \u{b7} {} detections", p.prior_sessions, p.prior_detections)
            } else {
                "none".into()
            },
            t.text,
            0,
        );
        ui.fonts.draw_wrapped(
            &mut ui.r,
            &ty::CAPTION,
            x,
            y + 2.0,
            w,
            if v == 1 {
                "Hypixel gives nicked players a temporary identity. The denickers on the right try to identify the account behind it."
            } else {
                "This is the player's real account; there is nothing to denick."
            },
            t.text_faint,
            3.0,
            0,
        );
    }
    {
        let c = Rect::new(area.x + col_w + gap, area.y, col_w, 214.0);
        card(ctx.ui, c, false, -1.0);
        section_header(ctx.ui, c.x + 20.0, c.y + 18.0, "SKIN DENICKER", "");
        let (x, w) = (c.x + 20.0, c.w - 40.0);
        let mut y = c.y + 48.0;
        if !ip.nicked {
            let ui = &mut *ctx.ui;
            ui.fonts.draw_wrapped(
                &mut ui.r,
                &ty::SMALL,
                x,
                y,
                w,
                "Only nicked players are looked up.",
                t.text_faint,
                3.0,
                0,
            );
        } else if !b(ctx, "identity.skinDenick") {
            let ui = &mut *ctx.ui;
            y += ui.fonts.draw_wrapped(
                &mut ui.r,
                &ty::SMALL,
                x,
                y,
                w,
                "The skin denicker is turned off.",
                t.text_muted,
                3.0,
                0,
            ) + 10.0;
            let bw = button_width(ui, "Open settings", false);
            if button(
                ui,
                hash_id("idn-enable"),
                Rect::new(x, y, bw, 32.0),
                "Open settings",
                ButtonKind::Secondary,
                None,
            ) {
                reveal_setting(ctx, "identity.skinDenick");
            }
        } else {
            let ui = &mut *ctx.ui;
            let skin_kind = match ip.skin {
                SkinKind::NickPool => "Hypixel nick skin",
                SkinKind::Foreign => "Another account's skin",
                SkinKind::Own => "Own skin",
                SkinKind::Unknown => "Unknown",
            };
            y = info_row(ui, x, y, w, "Skin", skin_kind, t.text, 0);
            if !ip.textures.profile_name.is_empty() && ip.skin == SkinKind::Foreign {
                y = info_row(ui, x, y, w, "Signed for", &ip.textures.profile_name, t.text_muted, 0);
            }
            let state_c = match ip.skin_lookup {
                Lookup::Done => t.sev_clear,
                Lookup::Failed => t.sev_alert,
                _ => t.text_muted,
            };
            if !ip.real_name.is_empty() {
                y = info_row(ui, x, y, w, "Skin owner today", &ip.real_name, t.accent, hash_id_seed("copy-real", kh));
            } else {
                y = info_row(ui, x, y, w, "Lookup", lookup_name(ip.skin_lookup), state_c, 0);
            }
            let _ =
                y + ui.fonts.draw_wrapped(&mut ui.r, &ty::CAPTION, x, y, w, &ip.skin_note, t.text_faint, 3.0, 4) + 8.0;
            let can_lookup =
                ip.skin == SkinKind::Foreign && (ip.skin_lookup == Lookup::Idle || ip.skin_lookup == Lookup::Failed);
            if can_lookup {
                let lbl = if ip.skin_lookup == Lookup::Failed { "Try again" } else { "Look up skin owner" };
                let bw = button_width(ui, lbl, true);
                if button(
                    ui,
                    hash_id_seed("idn-lookup", kh),
                    Rect::new(x, c.b() - 48.0, bw, 32.0),
                    lbl,
                    ButtonKind::Secondary,
                    Some(Icon::Globe),
                ) {
                    host::identity_request(ctx.host, &p.key);
                }
            }
        }
    }
    let y2 = area.y + 214.0 + gap;
    {
        let c = Rect::new(area.x, y2, col_w, area.b() - y2);
        card(ctx.ui, c, false, -1.0);
        section_header(ctx.ui, c.x + 20.0, c.y + 18.0, "NUMBER DENICKER", "");
        let (x, w) = (c.x + 20.0, c.w - 40.0);
        let mut y = c.y + 48.0;
        let on = b(ctx, "identity.numberDenick");
        let has_key = ctx.settings.find("identity.bordicKey").is_some_and(|s| !s.text.is_empty());
        if !ip.nicked {
            let ui = &mut *ctx.ui;
            ui.fonts.draw_wrapped(
                &mut ui.r,
                &ty::SMALL,
                x,
                y,
                w,
                "Only nicked players are looked up.",
                t.text_faint,
                3.0,
                0,
            );
        } else if !on || !has_key {
            let ui = &mut *ctx.ui;
            y += ui.fonts.draw_wrapped(
                &mut ui.r,
                &ty::SMALL,
                x,
                y,
                w,
                "Bed Wars announces lifetime counters with every final kill and bed. With your own Bordic API key, Vigil matches those counters to accounts.",
                t.text_muted,
                3.0,
                0,
            ) + 12.0;
            let bw = button_width(ui, "Set up number denicker", false);
            if button(
                ui,
                hash_id("nd-setup"),
                Rect::new(x, y, bw, 32.0),
                "Set up number denicker",
                ButtonKind::Secondary,
                None,
            ) {
                reveal_setting(ctx, if on { "identity.bordicKey" } else { "identity.numberDenick" });
            }
        } else {
            let ui = &mut *ctx.ui;
            y = info_row(
                ui,
                x,
                y,
                w,
                "Final-kill counter",
                &if ip.finals_number.is_empty() { "not seen yet".into() } else { format!("#{}", ip.finals_number) },
                t.text,
                0,
            );
            y = info_row(
                ui,
                x,
                y,
                w,
                "Bed counter",
                &if ip.beds_number.is_empty() { "not seen yet".into() } else { format!("#{}", ip.beds_number) },
                t.text,
                0,
            );
            y += ui.fonts.draw_wrapped(
                &mut ui.r,
                &ty::CAPTION,
                x,
                y,
                w,
                if ip.number_note.is_empty() {
                    "Waiting for a final kill or bed by this player."
                } else {
                    &ip.number_note
                },
                t.text_faint,
                3.0,
                0,
            ) + 10.0;
            for cand in &ip.candidates {
                if y + 26.0 > c.b() - 8.0 {
                    break;
                }
                let row = Rect::new(x - 6.0, y, w + 12.0, 26.0);
                ui.r.round_rect(row, 7.0, if ip.candidates.len() == 1 { t.accent_soft() } else { t.inset });
                txt(
                    ui,
                    ty::SMALL_STRONG,
                    row.x + 10.0,
                    row.y + 5.0,
                    cand,
                    if ip.candidates.len() == 1 { t.accent } else { t.text },
                );
                if icon_button(
                    ui,
                    hash_id_seed("copy-cand", hash_id(cand)),
                    Rect::new(row.r() - 26.0, row.y + 1.0, 24.0, 24.0),
                    Icon::Copy,
                    "Copy",
                    false,
                ) {
                    vigil_ui::sys::copy_to_clipboard(cand.as_bytes());
                }
                y += 30.0;
            }
        }
    }
    {
        let st = host::identity_stats(ctx.host);
        let ui = &mut *ctx.ui;
        let c = Rect::new(area.x + col_w + gap, y2, col_w, area.b() - y2);
        card(ui, c, false, -1.0);
        section_header(ui, c.x + 20.0, c.y + 18.0, "PRIVACY", "");
        let (x, w) = (c.x + 20.0, c.w - 40.0);
        let mut y = c.y + 48.0;
        for l in [
            "Only nicked players are looked up, and only by the denickers you enable.",
            "Skin owners come from Mojang's public profile service.",
            "Counters go to Bordic, one at a time, with your key.",
            "Nothing about you is sent. No analytics, no telemetry, no automatic reports.",
        ] {
            if y > c.b() - 44.0 {
                break;
            }
            draw_icon(&mut ui.r, Icon::Check, x, y + 1.0, 13.0, t.sev_clear, 1.8);
            y += ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, x + 20.0, y, w - 20.0, l, t.text_muted, 3.0, 2) + 7.0;
        }
        txt(
            ui,
            ty::CAPTION,
            x,
            c.b() - 26.0,
            &format!(
                "{}{} this session{}",
                st.requests,
                if st.requests == 1 { " lookup" } else { " lookups" },
                if st.failures != 0 { format!(" \u{b7} {} failed", st.failures) } else { String::new() }
            ),
            t.text_faint,
        );
    }
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let top = page_header(ctx.ui, area, "Players", page_purpose(Page::Players));
    let list = Rect::new(area.x, top, 286.0, area.b() - top);
    roster(ctx, list);
    let main = Rect::new(list.r() + 14.0, top, area.r() - list.r() - 14.0, area.b() - top);
    let e = ctx.e;
    let mut p = if ctx.state.selected_player.is_empty() {
        None
    } else {
        e.session().find(&ctx.state.selected_player).map(|i| e.session().player(i))
    };
    if p.is_none() {
        let players = sorted_players(e, 0, "", false);
        p = players.iter().find(|c| e.in_this_game(c)).copied();
        if p.is_none() {
            p = players.first().copied();
        }
        if let Some(pp) = p {
            ctx.state.selected_player = pp.key.clone();
        }
    }
    let Some(p) = p else {
        card(ctx.ui, main, false, -1.0);
        empty_state(
            ctx.ui,
            main,
            Icon::Players,
            "Nobody to investigate yet",
            "When Vigil observes players in a game or replay, they appear on the left. Select one to see their confidence, evidence, behavior and identity.",
        );
        return;
    };
    let head = Rect::new(main.x, main.y, main.w, 88.0);
    profile_header(ctx, p, head);

    let tab_labels =
        vec!["Summary".to_string(), "Evidence".to_string(), "Behavior".to_string(), "Identity".to_string()];
    let mut tab = ctx.state.profile_tab as i32;
    tabs(ctx.ui, hash_id("profile-tabs"), main.x + 6.0, head.b() + 16.0, &tab_labels, &mut tab);
    ctx.state.profile_tab = ProfileTab::from_index(tab);
    divider(ctx.ui, main.x, main.r(), head.b() + 44.0);

    if ctx.state.profile_tab_shown != ctx.state.profile_tab {
        ctx.state.profile_tab_shown = ctx.state.profile_tab;
        ctx.state.profile_tab_changed_at = ctx.ui.time;
    }
    let k = ease::out_cubic(motion::progress(ctx.ui.time, ctx.state.profile_tab_changed_at, motion::TAB));
    let content = Rect::new(main.x, head.b() + 56.0, main.w, main.b() - head.b() - 56.0);
    ctx.ui.r.push_alpha(k);
    ctx.ui.r.push_offset(0.0, (1.0 - k) * motion::travel(motion::TAB_TRAVEL));
    match ctx.state.profile_tab {
        ProfileTab::Summary => draw_summary_tab(ctx, p, content),
        ProfileTab::Evidence => crate::pages::evidence::draw_evidence_tab(ctx, p, content),
        ProfileTab::Behavior => draw_behavior_tab(ctx, p, content),
        ProfileTab::Identity => identity_tab(ctx, p, content),
    }
    ctx.ui.r.pop_offset();
    ctx.ui.r.pop_alpha();
    action_banner(ctx, main);
}
