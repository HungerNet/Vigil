//! The list on the left: everyone in the session, and the people marked before.

use super::{cat, is_nicked};
use crate::common::{confidence_trend, epoch_ago_label, player_avatar, presence_label, sorted_players, trend_label};
use crate::state::{Ctx, MarkEdit, s, tw, txt, txta};
use crate::suspicion::{HaloStyle, Tier, concern_label, player_halo, tier_color, tier_name, tier_of};
use std::collections::BTreeSet;
use vigil_detection::evidence::Text;
use vigil_detection::marks::{added_by_name, lower_name};
use vigil_detection::session::PlayerRecord;
use vigil_formats::marks::Mark;
use vigil_ui::anim::motion;
use vigil_ui::cpp::{clampi, maxf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    begin_scroll, card, divider, empty_state, end_scroll, format_number, hash_bytes, hash_bytes_seed, hash_id,
    hash_id_seed, icon_button, mix_id, segmented, text_field, vk,
};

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
    let mut sub = if ctx.e.marks().exempt(&p.key) { "Exempt by you".to_string() } else { concern_label(ctx.e, p) };
    if sub.is_empty() && !p.detections.is_empty() {
        sub = format!("{}{}", p.detections.len(), if p.detections.len() == 1 { " detection" } else { " detections" });
    }
    // (Everybody in the tab Game is in this game.)
    let here = p.present && !p.local && ctx.e.in_this_game(p) && ctx.state.roster_scope == 0;
    let presence = if here { String::new() } else { presence_label(ctx.e, ctx.now_ms, p) };
    let sub = [sub, presence].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" \u{b7} ");
    // (The name alone stands in the middle.)
    let name_y = if sub.is_empty() && tier_of(p.suspicion) == Tier::Clear { row.cy() - 10.0 } else { row.y + 8.0 };
    let nx = row.x + 54.0;
    let max_name = row.w - 54.0 - 58.0;
    let label = cat(&[&p.name, &p.display_suffix, if p.local { b" (you)" } else { b"" }]);
    let nw = txta(
        ctx.ui,
        ty::BODY_STRONG,
        nx,
        name_y,
        &s(&label),
        if p.present { t.text } else { t.text_muted },
        Align::Left,
        max_name,
    );
    let mut ix = nx + nw + 6.0;
    if ctx.state.unseen_players.contains(&p.key) {
        ctx.ui.r.circle(ix + 3.0, name_y + 8.0, 3.2, t.sev_alert);
        ix += 12.0;
    }
    if is_nicked(ctx, &p.key) {
        draw_icon(&mut ctx.ui.r, Icon::Mask, ix, name_y + 1.0, 14.0, t.chart[4], 1.6);
        ctx.ui.tooltip(mix_id(rid, 3), &Rect::new(ix - 2.0, name_y - 2.0, 18.0, 18.0), "Nicked".into());
    }
    let tier = tier_of(p.suspicion);
    let ui = &mut *ctx.ui;
    let mut sx = nx;
    if tier != Tier::Clear {
        sx += txt(ui, ty::CAPTION, sx, row.y + 28.0, tier_name(tier), tier_color(&t, tier));
        if !sub.is_empty() {
            sx += txt(ui, ty::CAPTION, sx, row.y + 28.0, " \u{b7} ", t.text_faint);
        }
    }
    txta(ui, ty::CAPTION, sx, row.y + 28.0, &sub, t.text_faint, Align::Left, row.r() - 16.0 - sx);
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

pub(super) fn roster(ctx: &mut Ctx<'_>, rc: Rect) {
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
            "Search, review, and edit confirmations, watches, and exemptions; add anyone by name".to_string(),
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
