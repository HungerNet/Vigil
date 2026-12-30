//! The user's durable records about players — Confirmed, Watching, Exempt
//! and Saved (investigations frozen when saved; export and import). Anyone can be added: a player in
//! this session, or any username (bound to the real account the first time Vigil sees it).

use vigil_detection::evidence::Text;
use vigil_detection::marks::{MarkKind, added_by_name, lower_name};
use vigil_detection::roster::is_valid_player_name;
use vigil_formats::marks::Mark;
use vigil_ui::anim::motion;
use vigil_ui::cpp::{clampi, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::sound::Sound;
use vigil_ui::widgets::{
    ButtonKind, Id, begin_scroll, button, button_width, card, chip_width, divider, empty_state, end_scroll,
    format_number, hash_bytes, hash_bytes_seed, hash_id, hash_id_seed, icon_button, mix_id, section_header, segmented,
    tabs, text_field, vk,
};

use crate::common::{contains, epoch_ago_label, page_header, page_purpose, presence_label, sorted_players};
use crate::host;
use crate::pages::players::popovers::{Why, why_row};
use crate::records::{ActionResult, Snapshot};
use crate::state::{Ctx, MarkEdit, Overlay, Page, ProfileTab, lh, play, s, tw, txt, txta};
use crate::suspicion::{
    HaloStyle, PlayerMarks, concern_label, mark_chip, mark_chip_width, player_halo, suspicion_label, tier_name, tier_of,
};

const TABS: [&str; 4] = ["Confirmed", "Watching", "Exempt", "Saved"];

fn kind_of_tab(tab: i32) -> MarkKind {
    match tab {
        0 => MarkKind::Confirm,
        1 => MarkKind::Watch,
        _ => MarkKind::Exempt,
    }
}

/// The key `Marks::addByName` uses for `name` (without adding): the known key, a record-keyed mark of
/// that name, else `user:<lower name>`; empty for a name that is not a valid Minecraft name.
fn name_key(ctx: &Ctx<'_>, name: &[u8], known_key: &[u8]) -> Text {
    if !is_valid_player_name(name) {
        return Text::new();
    }
    if !known_key.is_empty() {
        return known_key.to_vec();
    }
    let lower = lower_name(name);
    if let Some((k, _)) =
        ctx.e.marks().entries().iter().find(|(_, m)| !added_by_name(m) && lower_name(&m.name) == lower)
    {
        return k.clone();
    }
    let mut k = b"user:".to_vec();
    k.extend_from_slice(&lower);
    k
}

/// Last result banner of a Records action (save, export, import, add, remove).
pub fn action_banner(ctx: &mut Ctx<'_>, rc: Rect) {
    let t = ctx.ui.th();
    let age = ctx.ui.time - ctx.records.last_result_at();
    let r = ctx.records.last_result().clone();
    if !(0.0..=6.0).contains(&age) || r.message.is_empty() {
        return;
    }
    let a = (age / 0.15).min((6.0 - age) / 0.4).min(1.0) as f32;
    let ui = &mut *ctx.ui;
    let w = minf(rc.w, tw(ui, ty::SMALL, &r.message) + 64.0);
    let b = Rect::new(rc.x + (rc.w - w) * 0.5, rc.b() - 48.0, w, 38.0);
    ui.r.push_alpha(a);
    ui.r.shadow(b, 12.0, 18.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.12 } else { 0.4 }), 4.0, 0.0);
    ui.r.round_rect(b, 12.0, t.surface_raised);
    ui.r.round_rect_stroke(b, 12.0, 1.0, (if r.ok { t.sev_clear } else { t.sev_notice }).with_alpha(0.5));
    draw_icon(
        &mut ui.r,
        if r.ok { Icon::Check } else { Icon::Warning },
        b.x + 14.0,
        b.cy() - 8.0,
        16.0,
        if r.ok { t.sev_clear } else { t.sev_notice },
        1.8,
    );
    let l = lh(ui, ty::SMALL);
    txta(ui, ty::SMALL, b.x + 40.0, b.cy() - l * 0.5, &r.message, t.text, Align::Left, b.w - 52.0);
    ui.r.pop_alpha();
}

/// Note field that saves when you leave it (not on every keystroke). Returns the note to save.
fn note_field(ctx: &mut Ctx<'_>, rc: Rect, owner: &str, stored: &[u8]) -> Option<Text> {
    if ctx.state.note_owner != owner {
        ctx.state.note_owner = owner.to_string();
        ctx.state.note_buffer = s(stored).into_owned();
    }
    let id = hash_id_seed("note-field", hash_id(owner));
    text_field(ctx.ui, id, rc, &mut ctx.state.note_buffer, "Add a note, only for you", Icon::Edit, false, 300);
    if ctx.ui.focus != id && ctx.state.note_buffer.as_bytes() != stored {
        return Some(ctx.state.note_buffer.as_bytes().to_vec());
    }
    None
}

#[derive(Clone, Debug, Default)]
struct Row {
    key: Text,
    face: Text,
    name: Text,
    sub: String,
    marks: PlayerMarks,
    confidence: f32,
    present: bool,
}

fn rows_for(ctx: &Ctx<'_>, tab: i32, query: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    let e = ctx.e;
    if tab < 3 {
        for m in e.marks().search(query.as_bytes(), kind_of_tab(tab) as i32) {
            let mut r = Row {
                key: m.key.clone(),
                face: m.key.clone(),
                name: if m.name.is_empty() { m.key[..m.key.len().min(8)].to_vec() } else { m.name.clone() },
                ..Row::default()
            };
            r.marks.confirmed = m.confirmed;
            r.marks.watched = m.watch || m.confirmed;
            r.marks.exempt = m.exempt;
            let rec = e.session().find(&m.key).map(|i| e.session().player(i));
            if let Some(rec) = rec {
                r.confidence = rec.suspicion;
                r.present = rec.present;
            }
            if m.confirmed {
                r.sub = format!("Confirmed {}", epoch_ago_label(m.confirmed_at_epoch_ms));
                if let Some(first) = m.reasons.first() {
                    r.sub += &format!(" \u{b7} {}", s(first));
                }
            } else if m.exempt {
                r.sub = format!(
                    "Exempt since {}",
                    epoch_ago_label(if m.exempt_at_epoch_ms > 0.0 { m.exempt_at_epoch_ms } else { m.updated_epoch_ms })
                );
            } else {
                r.sub = format!(
                    "Watching since {}",
                    epoch_ago_label(if m.added_epoch_ms > 0.0 { m.added_epoch_ms } else { m.updated_epoch_ms })
                );
            }
            if added_by_name(&m) {
                r.sub += " \u{b7} not seen yet";
            } else if rec.is_some_and(|rec| e.in_this_game(rec)) {
                r.sub += " \u{b7} in this game";
            }
            rows.push(r);
        }
    } else {
        let q = vigil_detection::cpp::lower(query.as_bytes());
        for sm in ctx.records.store().list() {
            if !q.is_empty() && !contains(&lower_name(&sm.name), &q) && !contains(&lower_name(&sm.note), &q) {
                continue;
            }
            let mut r = Row {
                key: sm.id.as_bytes().to_vec(),
                face: if sm.uuid.is_empty() { sm.id.as_bytes().to_vec() } else { sm.uuid.clone() },
                name: sm.name.clone(),
                confidence: sm.suspicion,
                ..Row::default()
            };
            r.marks.confirmed = sm.confirmed;
            r.sub = format!(
                "{}{}",
                if sm.origin == b"imported" { "Imported " } else { "Saved " },
                epoch_ago_label(sm.saved_at_epoch_ms)
            );
            if sm.detections > 0 {
                r.sub += &format!(
                    " \u{b7} {}{}",
                    sm.detections,
                    if sm.detections == 1 { " detection" } else { " detections" }
                );
            } else if sm.peak_suspicion >= 15.0 {
                r.sub += &format!(" \u{b7} peak {}%", format_number(f64::from(sm.peak_suspicion), 0));
            }
            rows.push(r);
        }
    }
    rows
}

fn record_list(ctx: &mut Ctx<'_>, rc: Rect) {
    let t = ctx.ui.th();
    let marks = ctx.e.marks();
    card(ctx.ui, rc, false, -1.0);
    text_field(
        ctx.ui,
        hash_id("records-search"),
        Rect::new(rc.x + 14.0, rc.y + 14.0, rc.w - 28.0, 34.0),
        &mut ctx.state.records_search,
        "Search names, notes, reasons",
        Icon::Search,
        false,
        64,
    );
    let seg_r = Rect::new(rc.x + 14.0, rc.y + 56.0, rc.w - 28.0, 28.0);
    let before = ctx.state.records_tab;
    let labels: Vec<String> = TABS.iter().map(|s| s.to_string()).collect();
    segmented(ctx.ui, hash_id("records-tabs"), seg_r, &labels, &mut ctx.state.records_tab);
    if before != ctx.state.records_tab {
        ctx.state.selected_record.clear();
        ctx.state.add_open = false;
    }
    let counts = [
        marks.confirmed_count(),
        marks.watched_count() - marks.confirmed_count(),
        marks.exempt_count(),
        ctx.records.store().list().len() as i32,
    ];
    let tips = [
        "Players you confirmed as cheaters. Your conclusion; Vigil's confidence is separate.",
        "Players announced by the match briefing when they are in your game.",
        "Players Vigil lists but never judges: friends, party members.",
        "Investigations saved from a profile, or imported from a file.",
    ];
    for i in 0..4 {
        ctx.ui.tooltip(
            hash_id_seed("records-tab-tip", i as u64),
            &Rect::new(seg_r.x + seg_r.w / 4.0 * i as f32, seg_r.y, seg_r.w / 4.0, seg_r.h),
            format!("{} ({})", tips[i], counts[i]),
        );
    }

    let ay = rc.y + 94.0;
    let mut add_anchor = Rect::new(rc.x + 14.0, ay, 0.0, 30.0);
    if ctx.state.records_tab < 3 {
        let lbl = match ctx.state.records_tab {
            0 => "Confirm a player",
            1 => "Watch a player",
            _ => "Exempt a player",
        };
        add_anchor.w = button_width(ctx.ui, lbl, true);
        if button(ctx.ui, hash_id("records-add"), add_anchor, lbl, ButtonKind::Secondary, Some(Icon::UserPlus)) {
            ctx.state.add_open = !ctx.state.add_open;
            ctx.state.add_query.clear();
            if ctx.state.add_open {
                ctx.ui.focus = hash_id("picker-field");
                ctx.ui.kb_focus = ctx.ui.focus;
            }
        }
    } else {
        let bw = button_width(ctx.ui, "Import", true);
        if button(
            ctx.ui,
            hash_id("records-import"),
            Rect::new(rc.x + 14.0, ay, bw, 30.0),
            "Import",
            ButtonKind::Secondary,
            Some(Icon::Import),
        ) {
            let r = ctx.records.import(ctx.e, ctx.host);
            let (ok, id) = (r.ok, r.id.clone());
            ctx.records.announce(r, ctx.ui.time);
            if ok && !id.is_empty() {
                ctx.state.selected_record = id.into_bytes();
            }
        }
        ctx.ui.tooltip(
            hash_id("records-import-tip"),
            &Rect::new(rc.x + 14.0, ay, bw, 30.0),
            if cfg!(windows) {
                "Imports a profile file copied in Explorer (Ctrl+C), a copied path, or files in the imports folder."
            } else {
                "Imports the profile file whose path you copied, or files in the imports folder."
            }
            .to_string(),
        );
        if icon_button(
            ctx.ui,
            hash_id("records-exports"),
            Rect::new(rc.x + 22.0 + bw, ay, 30.0, 30.0),
            Icon::Folder,
            "Open the exports folder",
            false,
        ) {
            let d = ctx.records.store().exports_dir().to_string_lossy().into_owned();
            host::open_folder(ctx.host, &d);
        }
    }
    txta(
        ctx.ui,
        ty::NUMERIC_CAPTION,
        rc.r() - 18.0,
        ay + 8.0,
        &counts[ctx.state.records_tab as usize].to_string(),
        t.text_faint,
        Align::Right,
        0.0,
    );

    // Picker for "add": suggestions from this session, or any username.
    if ctx.state.records_tab < 3 && ctx.state.add_open {
        if let Some((name, key)) = player_picker(ctx, add_anchor) {
            let kind = kind_of_tab(ctx.state.records_tab);
            let rec = if key.is_empty() { None } else { ctx.e.session().find(&key).map(|i| ctx.e.session().player(i)) };
            let used: Text;
            if kind == MarkKind::Confirm && rec.is_some() {
                ctx.edits.push(MarkEdit::Confirm {
                    key: key.clone(),
                    name: name.clone(),
                    reasons: Vec::new(),
                    confidence: rec.map_or(-1.0, |r| r.suspicion),
                });
                used = key.clone();
            } else {
                used = name_key(ctx, &name, &key);
                ctx.edits.push(MarkEdit::AddByName { name: name.clone(), kind, known_key: key.clone() });
            }
            ctx.state.add_open = false;
            if !used.is_empty() {
                ctx.state.selected_record = used;
                play(ctx.settings, if kind == MarkKind::Watch { Sound::Saved } else { Sound::Confirm });
                let msg = format!(
                    "{}{}.",
                    match kind {
                        MarkKind::Confirm => "Confirmed ",
                        MarkKind::Exempt => "Exempted ",
                        MarkKind::Watch => "Watching ",
                    },
                    s(&name)
                );
                ctx.records.announce(ActionResult { ok: true, message: msg, ..ActionResult::default() }, ctx.ui.time);
            }
        }
    }

    let tab = ctx.state.records_tab;
    let query = ctx.state.records_search.clone();
    let rows = rows_for(ctx, tab, &query);
    let view = Rect::new(rc.x + 6.0, rc.y + 134.0, rc.w - 12.0, rc.h - 140.0);
    if rows.is_empty() {
        let titles = ["No confirmations", "Nobody watched", "No exemptions", "No saved profiles"];
        let bodies = [
            "Confirm a player from their profile, or with the button above, by name. Vigil never confirms anyone on its own.",
            "Watch players to have the match briefing announce them when they are in your game.",
            "Exempt friends and party members: they stay listed but are never judged.",
            "Save a profile from its More menu to keep the investigation, or import one someone sent you.",
        ];
        let searching = !ctx.state.records_search.is_empty();
        empty_state(
            ctx.ui,
            view,
            match tab {
                3 => Icon::Save,
                2 => Icon::Exempt,
                _ => Icon::Records,
            },
            if searching { "No matches" } else { titles[tab as usize] },
            if searching { "Try another name, note, or reason." } else { bodies[tab as usize] },
        );
        return;
    }
    // Marks edits reach the engine after the frame (state.rs, MarkEdit): a record added in this frame
    // is not listed yet, and its selection must survive until it is.
    let pending = !ctx.edits.is_empty();
    if ctx.state.selected_record.is_empty() || (!pending && !rows.iter().any(|r| r.key == ctx.state.selected_record)) {
        ctx.state.selected_record = rows[0].key.clone();
    }
    let sid = hash_id_seed("records-list", tab as u64);
    let off = begin_scroll(ctx.ui, sid, view);
    let mut y = view.y + off + 2.0;
    let mut row_tops: Vec<(Text, f32)> = Vec::new();
    for r in &rows {
        let row = Rect::new(view.x, y, view.w, 56.0);
        row_tops.push((r.key.clone(), y - (view.y + off)));
        if row.b() >= view.y && row.y <= view.b() {
            let rid = hash_bytes_seed(&r.key, 7301);
            let sel = ctx.state.selected_record == r.key;
            let (clicked, h, _) = ctx.ui.pressable(rid, &row);
            if clicked {
                ctx.state.selected_record = r.key.clone();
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
            let hs = HaloStyle {
                confidence: r.confidence,
                marks: r.marks,
                present: tab == 3 || r.present || r.confidence > 0.0,
                cutout: if sel { t.surface.mix(&t.accent, 0.12) } else { t.surface },
                ..HaloStyle::default()
            };
            player_halo(
                ctx.ui,
                ctx.host,
                mix_id(rid, 2),
                &r.face,
                &r.name,
                Rect::new(row.x + 10.0, row.cy() - 17.0, 34.0, 34.0),
                &hs,
            );
            txta(ctx.ui, ty::BODY_STRONG, row.x + 54.0, row.y + 9.0, &s(&r.name), t.text, Align::Left, row.w - 70.0);
            txta(ctx.ui, ty::CAPTION, row.x + 54.0, row.y + 29.0, &r.sub, t.text_faint, Align::Left, row.w - 70.0);
        }
        y += 58.0;
    }
    end_scroll(ctx.ui, sid, view, y - (view.y + off) + 6.0);
    // ↑/↓ through the list.
    let ui = &mut *ctx.ui;
    let mut row_focused = ui.kb_focus == 0;
    for rt in &row_tops {
        row_focused = row_focused || ui.kb_focus == hash_bytes_seed(&rt.0, 7301);
    }
    if ui.focus == 0 && !ui.modal && row_focused {
        let dir = if ui.consume_key(vk::DOWN).is_some() {
            1
        } else if ui.consume_key(vk::UP).is_some() {
            -1
        } else {
            0
        };
        if dir != 0 {
            let mut idx = 0i32;
            for (i, rt) in row_tops.iter().enumerate() {
                if rt.0 == ctx.state.selected_record {
                    idx = i as i32;
                }
            }
            let next = clampi(idx + dir, 0, row_tops.len() as i32 - 1) as usize;
            ctx.state.selected_record = row_tops[next].0.clone();
            ui.set_keyboard_focus(hash_bytes_seed(&ctx.state.selected_record, 7301));
            let top = row_tops[next].1;
            let ss = ui.scroll_state(sid);
            if top < ss.target {
                ss.target = maxf(0.0, top - 4.0);
            } else if top + 58.0 > ss.target + view.h {
                ss.target = top + 58.0 - view.h + 4.0;
            }
        }
    }
}

/// Whether a player's card is too narrow for the name beside the buttons: they get a row of their own then.
fn buttons_below(w: f32) -> bool {
    w < 480.0
}

fn mark_detail(ctx: &mut Ctx<'_>, m: &Mark, area: Rect) {
    let t = ctx.ui.th();
    let e = ctx.e;
    let rec = e.session().find(&m.key).map(|i| e.session().player(i));
    let kh = hash_bytes(&m.key);
    let sid = hash_id_seed("record-detail", kh);
    let off = begin_scroll(ctx.ui, sid, area);
    let mut y = area.y + off;
    let w = area.w - 8.0;

    {
        let below = buttons_below(w);
        let c = Rect::new(area.x, y, w, if below { 142.0 } else { 100.0 });
        card(ctx.ui, c, false, -1.0);
        let mut hs = HaloStyle {
            confidence: rec.map_or(0.0, |r| r.suspicion),
            present: rec.is_some_and(|r| r.present),
            ..HaloStyle::default()
        };
        hs.marks.confirmed = m.confirmed;
        hs.marks.watched = m.watch || m.confirmed;
        hs.marks.exempt = m.exempt;
        player_halo(
            ctx.ui,
            ctx.host,
            hash_id_seed("rec-halo", kh),
            &m.key,
            &m.name,
            Rect::new(c.x + 18.0, c.y + 20.0, 60.0, 60.0),
            &hs,
        );
        let ui = &mut *ctx.ui;
        let nx = c.x + 94.0;
        let name_room = c.r() - 16.0 - if below { 0.0 } else { 4.0 * 40.0 + 12.0 } - nx;
        let chip_w = mark_chip_width(ui, &hs.marks);
        let nw = txta(
            ui,
            ty::HEADING,
            nx,
            c.y + 18.0,
            &s(&m.name),
            t.text,
            Align::Left,
            maxf(80.0, name_room - chip_w - 12.0),
        );
        if nx + nw + 12.0 + chip_w <= nx + name_room {
            let asc = ui.fonts.ascent(&ty::HEADING);
            mark_chip(ui, nx + nw + 12.0, c.y + 18.0 + asc - 15.0, &hs.marks);
        }
        let mut sub = if added_by_name(m) {
            "Added by name \u{b7} not seen yet".to_string()
        } else if let Some(r) = rec.filter(|r| e.in_this_game(r)) {
            format!(
                "{} \u{b7} {}",
                if r.present { "In this game" } else { "Left this game" },
                tier_name(tier_of(r.suspicion))
            )
        } else if rec.is_some() {
            "Earlier this session".to_string()
        } else {
            "Not seen this session".to_string()
        };
        if !m.uuid.is_empty() {
            sub += &format!(" \u{b7} {}", s(&m.uuid[..m.uuid.len().min(8)]));
        }
        txta(
            ui,
            ty::SMALL,
            nx,
            c.y + 58.0,
            &sub,
            t.text_muted,
            Align::Left,
            c.r() - if below { 16.0 } else { 200.0 } - nx,
        );

        // Actions (right): Open profile · Watch · Confirm · Exempt · Remove.
        let mut ax = c.r() - 16.0;
        let ay = c.y + if below { 94.0 } else { 16.0 };
        let armed_id = hash_id_seed("rec-remove-armed", kh);
        let armed = *ui.value(armed_id, -100.0);
        let is_armed = ui.time - f64::from(armed) < 3.0;
        ax -= 34.0;
        if icon_button(
            ui,
            hash_id_seed("rec-remove", kh),
            Rect::new(ax, ay, 34.0, 34.0),
            if is_armed { Icon::Check } else { Icon::Trash },
            if is_armed { "Click again to remove every mark on this player" } else { "Remove from Records" },
            is_armed,
        ) {
            if is_armed {
                ctx.edits.push(MarkEdit::Remove { key: m.key.clone() });
                *ctx.ui.value(armed_id, -100.0) = -100.0;
                ctx.state.selected_record.clear();
            } else {
                let now = ctx.ui.time as f32;
                *ctx.ui.value(armed_id, -100.0) = now;
            }
        }
        ax -= 40.0;
        if icon_button(
            ctx.ui,
            hash_id_seed("rec-exempt", kh),
            Rect::new(ax, ay, 34.0, 34.0),
            Icon::Exempt,
            if m.exempt {
                "Remove exemption: Vigil judges this player again"
            } else {
                "Exempt: listed, never judged (clears a confirmation)"
            },
            m.exempt,
        ) {
            ctx.edits.push(MarkEdit::Exempt { key: m.key.clone(), name: m.name.clone(), on: !m.exempt });
            if !m.exempt {
                play(ctx.settings, Sound::Confirm);
            }
        }
        ax -= 40.0;
        if icon_button(
            ctx.ui,
            hash_id_seed("rec-confirm", kh),
            Rect::new(ax, ay, 34.0, 34.0),
            if m.confirmed { Icon::ShieldCheck } else { Icon::Shield },
            if m.confirmed { "Remove confirmation (keeps watching)" } else { "Confirm as a cheater (your conclusion)" },
            m.confirmed,
        ) {
            if m.confirmed {
                ctx.edits.push(MarkEdit::Unconfirm { key: m.key.clone() });
            } else {
                ctx.edits.push(MarkEdit::Confirm {
                    key: m.key.clone(),
                    name: m.name.clone(),
                    reasons: Vec::new(),
                    confidence: rec.map_or(-1.0, |r| r.suspicion),
                });
                play(ctx.settings, Sound::Confirm);
            }
        }
        ax -= 40.0;
        if icon_button(
            ctx.ui,
            hash_id_seed("rec-watch", kh),
            Rect::new(ax, ay, 34.0, 34.0),
            Icon::Pin,
            if m.confirmed {
                "Confirmed players are always watched"
            } else if m.watch {
                "Stop watching"
            } else {
                "Watch"
            },
            m.watch || m.confirmed,
        ) && !m.confirmed
        {
            ctx.edits.push(MarkEdit::Watch { key: m.key.clone(), name: m.name.clone(), on: !m.watch });
        }
        if rec.is_some() {
            let bw = button_width(ctx.ui, "Open profile", true);
            if button(
                ctx.ui,
                hash_id_seed("rec-open", kh),
                if below {
                    Rect::new(ax - 10.0 - bw, ay + 1.0, bw, 32.0)
                } else {
                    Rect::new(c.r() - 16.0 - bw, c.y + 54.0, bw, 32.0)
                },
                "Open profile",
                ButtonKind::Secondary,
                Some(Icon::Players),
            ) {
                ctx.open_player(&m.key, ProfileTab::Summary);
            }
        }
        y += c.h + 12.0;
    }
    // The mark may have been removed by an action (the edit applies after the frame).
    let Some(cur) = e.marks().find(&m.key).cloned() else {
        end_scroll(ctx.ui, sid, area, y - (area.y + off));
        return;
    };

    // Your decision.
    {
        let (x, iw) = (area.x + 22.0, w - 44.0);
        // The reasons that were given, each a chip that takes itself away, and one that shows all there are.
        let choosing = cur.confirmed && ctx.state.reasons_key == m.key;
        let more = if choosing { "Done" } else { "Add a reason" };
        let mut chips: Vec<(String, f32, f32, i32)> = Vec::new();
        let mut rows = 1;
        if cur.confirmed {
            let mut rx = 0.0;
            for name in cur.reasons.iter().map(|r| s(r).into_owned()).chain([more.to_string()]) {
                let cw = chip_width(ctx.ui, &name) + 22.0;
                if rx + cw > iw && rx > 0.0 {
                    rx = 0.0;
                    rows += 1;
                }
                chips.push((name, rx, cw, rows - 1));
                rx += cw + 6.0;
            }
        }
        let mut options: Vec<String> = Vec::new();
        if choosing {
            options.extend(e.checks().iter().map(|c| c.base.name.to_string()));
            options.push("Other".to_string());
        }
        let columns = ((iw / 150.0) as usize).max(1);
        let list_h = if choosing { 8.0 + options.len().div_ceil(columns) as f32 * 30.0 } else { 0.0 };
        let hh = if cur.confirmed { 196.0 + 30.0 * (rows - 1) as f32 + list_h } else { 150.0 };
        let c = Rect::new(area.x, y, w, hh);
        card(ctx.ui, c, false, -1.0);
        let mut cy = c.y + 18.0;
        if cur.confirmed {
            let title = "YOUR CONCLUSION";
            let room = iw - tw(ctx.ui, ty::OVERLINE, title) - 10.0;
            let aside = "never set by Vigil, never read by a check";
            let aside = if tw(ctx.ui, ty::CAPTION, aside) > room { "never set by Vigil" } else { aside };
            section_header(ctx.ui, x, cy, title, aside);
            cy += 28.0;
            let mut when = format!("Confirmed {}", epoch_ago_label(cur.confirmed_at_epoch_ms));
            if cur.origin == b"name" {
                when += " by name";
            }
            let ui = &mut *ctx.ui;
            let ww = txt(ui, ty::BODY, x, cy, &when, t.text);
            if cur.confidence_at_confirm >= 0.0 {
                txt(ui, ty::SMALL, x + ww + 12.0, cy + 1.0, "\u{b7} Vigil's confidence then:", t.text_muted);
                let sw = tw(ui, ty::SMALL, "\u{b7} Vigil's confidence then:");
                suspicion_label(ui, x + ww + 20.0 + sw, cy + 1.0, cur.confidence_at_confirm, Align::Left, true);
            } else {
                txt(ui, ty::SMALL, x + ww + 12.0, cy + 1.0, "\u{b7} not observed by Vigil at the time", t.text_faint);
            }
            cy += 30.0;
            txt(ui, ty::OVERLINE, x, cy, "REASONS", t.text_faint);
            cy += 18.0;
            let last = chips.len().saturating_sub(1);
            for (i, (word, at, cw, row)) in chips.iter().enumerate() {
                let ui = &mut *ctx.ui;
                let cr = Rect::new(x + at, cy + 30.0 * *row as f32, *cw, 24.0);
                let given = i < last;
                let part = if given { word.as_str() } else { "add" };
                let id = hash_id_seed(part, hash_bytes_seed(&m.key, 911));
                let (clicked, ch, _) = ui.pressable(id, &cr);
                let (fill, edge) = if given {
                    (t.verdict.with_alpha(if ch { 0.32 } else { 0.22 }), t.verdict.with_alpha(0.7))
                } else {
                    (if ch { t.surface_hover } else { t.inset }, t.border_strong)
                };
                ui.r.round_rect(cr, 12.0, fill);
                ui.r.round_rect_stroke(cr, 12.0, 1.0, edge);
                let l = lh(ui, ty::CAPTION);
                let tone = if given || ch { t.text } else { t.text_muted };
                let (icon, icon_x, word_x) = match (given, choosing) {
                    (true, _) => (Icon::Close, cr.r() - 21.0, cr.x + 11.0),
                    (false, true) => (Icon::Check, cr.x + 8.0, cr.x + 24.0),
                    (false, false) => (Icon::Plus, cr.x + 8.0, cr.x + 24.0),
                };
                txt(ui, ty::CAPTION, word_x, cr.cy() - l * 0.5, word, tone);
                draw_icon(&mut ui.r, icon, icon_x, cr.cy() - 6.0, 12.0, tone, 1.8);
                if given {
                    ui.tooltip(mix_id(id, 1), &cr, "Take this reason away".to_string());
                }
                if clicked && given {
                    let reasons = cur.reasons.iter().filter(|r| s(r) != *word).cloned().collect();
                    ctx.edits.push(MarkEdit::Reasons { key: m.key.clone(), reasons });
                } else if clicked {
                    ctx.state.reasons_key = if choosing { Text::new() } else { m.key.clone() };
                }
            }
            let (top, cell) = (cy + 30.0 * rows as f32 + 4.0, iw / columns as f32);
            for (i, word) in options.iter().enumerate() {
                let at =
                    Rect::new(x - 10.0 + (i % columns) as f32 * cell, top + (i / columns) as f32 * 30.0, cell, 30.0);
                let label = if word == "Other" { "Something else" } else { word };
                let w = Why { word: word.clone(), label: label.to_string(), value: None };
                let on = cur.reasons.iter().any(|r| r == word.as_bytes());
                let id = hash_id_seed(word, hash_bytes_seed(&m.key, 912));
                if why_row(ctx.ui, id, at, &w, on, false, t.verdict) {
                    let mut reasons = cur.reasons.clone();
                    if on {
                        reasons.retain(|r| r != word.as_bytes());
                    } else {
                        reasons.push(word.as_bytes().to_vec());
                    }
                    ctx.edits.push(MarkEdit::Reasons { key: m.key.clone(), reasons });
                }
            }
            cy += list_h;
            cy += 30.0 * (rows - 1) as f32 + 36.0;
        } else if cur.exempt {
            section_header(ctx.ui, x, cy, "EXEMPTION", "your decision");
            cy += 28.0;
            let text = format!(
                "Exempt {}. Listed, but never judged: no evidence, detections, alerts, briefing, or highlight.",
                epoch_ago_label(if cur.exempt_at_epoch_ms > 0.0 {
                    cur.exempt_at_epoch_ms
                } else {
                    cur.updated_epoch_ms
                })
            );
            let ui = &mut *ctx.ui;
            cy += ui.fonts.draw_wrapped(&mut ui.r, &ty::BODY, x, cy, iw, &text, t.text, 3.0, 0) + 12.0;
        } else {
            section_header(ctx.ui, x, cy, "WATCHING", "your decision");
            cy += 28.0;
            let text = format!(
                "Watching since {}. The match briefing names this player whenever they are in your game.",
                epoch_ago_label(if cur.added_epoch_ms > 0.0 { cur.added_epoch_ms } else { cur.updated_epoch_ms })
            );
            let ui = &mut *ctx.ui;
            cy += ui.fonts.draw_wrapped(&mut ui.r, &ty::BODY, x, cy, iw, &text, t.text, 3.0, 0) + 12.0;
        }
        let owner = s(&m.key).into_owned();
        if let Some(note) = note_field(ctx, Rect::new(x, cy, iw, 34.0), &owner, &cur.note) {
            ctx.edits.push(MarkEdit::Note { key: m.key.clone(), note });
        }
        y += hh + 12.0;
    }

    // Vigil's view: this session, earlier sessions, saved profiles of this player.
    {
        let saved: Vec<_> = ctx
            .records
            .store()
            .list()
            .iter()
            .filter(|sm| (!m.uuid.is_empty() && sm.uuid == m.uuid) || lower_name(&sm.name) == lower_name(&m.name))
            .cloned()
            .collect();
        let hh = 112.0 + saved.len().min(4) as f32 * 40.0;
        let c = Rect::new(area.x, y, w, hh);
        card(ctx.ui, c, false, -1.0);
        let (x, iw) = (c.x + 22.0, c.w - 44.0);
        let mut cy = c.y + 18.0;
        section_header(ctx.ui, x, cy, "VIGIL'S VIEW", "separate from your marks");
        cy += 28.0;
        if let Some(r) = rec {
            let ui = &mut *ctx.ui;
            let lx = x + suspicion_label(ui, x, cy, r.suspicion, Align::Left, true) + 10.0;
            let mut what = concern_label(e, r);
            if !r.detections.is_empty() {
                what += &format!(
                    "{}{} detections this session",
                    if what.is_empty() { "" } else { " \u{b7} " },
                    r.detections.len()
                );
            }
            if r.prior_sessions > 0 {
                what +=
                    &format!("{}{} earlier sessions", if what.is_empty() { "" } else { " \u{b7} " }, r.prior_sessions);
            }
            txta(
                ui,
                ty::SMALL,
                lx,
                cy,
                if what.is_empty() { "Nothing unusual observed" } else { &what },
                t.text_muted,
                Align::Left,
                iw - (lx - x),
            );
        } else {
            txt(
                ctx.ui,
                ty::SMALL,
                x,
                cy,
                if added_by_name(m) { "Vigil has not observed this player." } else { "Not observed this session." },
                t.text_faint,
            );
        }
        cy += 30.0;
        if saved.is_empty() {
            let ui = &mut *ctx.ui;
            ui.fonts.draw_wrapped(
                &mut ui.r,
                &ty::CAPTION,
                x,
                cy,
                iw,
                "No saved profiles of this player. Save one from their profile's More menu.",
                t.text_faint,
                2.0,
                2,
            );
        } else {
            txt(ctx.ui, ty::OVERLINE, x, cy, "SAVED PROFILES", t.text_faint);
            cy += 18.0;
            for sm in saved.iter().take(4) {
                let row = Rect::new(x - 8.0, cy, iw + 16.0, 36.0);
                let (clicked, h, _) = ctx.ui.pressable(hash_id_seed("rec-saved", hash_id(&sm.id)), &row);
                if clicked {
                    ctx.open_record(sm.id.as_bytes(), 3);
                }
                let ui = &mut *ctx.ui;
                if h {
                    ui.r.round_rect(row, 8.0, t.surface_hover);
                }
                draw_icon(&mut ui.r, Icon::Save, row.x + 10.0, row.cy() - 8.0, 16.0, t.text_muted, 1.6);
                txt(
                    ui,
                    ty::SMALL_STRONG,
                    row.x + 34.0,
                    row.y + 9.0,
                    &format!("Saved {}", epoch_ago_label(sm.saved_at_epoch_ms)),
                    t.text,
                );
                suspicion_label(ui, row.r() - 10.0, row.y + 9.0, sm.peak_suspicion, Align::Right, true);
                cy += 40.0;
            }
        }
        y += hh + 12.0;
    }
    end_scroll(ctx.ui, sid, area, y - (area.y + off));
}

fn snapshot_detail(ctx: &mut Ctx<'_>, id: &str, area: Rect) {
    let t = ctx.ui.th();
    let snap: Snapshot = match ctx.records.take_loaded(ctx.e, id) {
        Ok(s) => s,
        Err(error) => {
            card(ctx.ui, area, false, -1.0);
            empty_state(
                ctx.ui,
                area,
                Icon::Warning,
                "This profile can't be opened",
                if error.is_empty() { "The file may have been moved or deleted." } else { &error },
            );
            return;
        }
    };
    let mut snap = snap;
    let (deleted, note) = snapshot_view(ctx, id, &snap, area, &t);
    if let Some(n) = note {
        snap.profile.note = n;
    }
    // A profile deleted in this frame does not go back to the cache.
    if !deleted {
        ctx.records.put_back(snap);
    }
}

/// Draws a saved profile; returns (deleted, the note saved in this frame).
fn snapshot_view(
    ctx: &mut Ctx<'_>,
    id: &str,
    snap: &Snapshot,
    area: Rect,
    t: &vigil_ui::theme::Theme,
) -> (bool, Option<Text>) {
    let s_ = &snap.profile;
    let p = &snap.record;
    let ih = hash_id(id);
    let below = buttons_below(area.w);
    let c = Rect::new(area.x, area.y, area.w, if below { 150.0 } else { 100.0 });
    card(ctx.ui, c, false, -1.0);
    let mut hs = HaloStyle { confidence: p.suspicion, ..HaloStyle::default() };
    hs.marks.confirmed = s_.confirmed;
    hs.marks.watched = s_.watched;
    hs.marks.exempt = s_.exempt;
    player_halo(
        ctx.ui,
        ctx.host,
        hash_id_seed("snap-halo", ih),
        &p.key,
        &p.name,
        Rect::new(c.x + 18.0, c.y + 20.0, 60.0, 60.0),
        &hs,
    );
    let ui = &mut *ctx.ui;
    let nx = c.x + 94.0;
    txta(
        ui,
        ty::HEADING,
        nx,
        c.y + 14.0,
        &s(&p.name),
        t.text,
        Align::Left,
        if below { c.r() - 16.0 - nx } else { c.w * 0.35 },
    );
    let mut sub = format!(
        "{}{}",
        if s_.origin == b"imported" { "Imported \u{b7} saved " } else { "Saved " },
        epoch_ago_label(s_.saved_at_epoch_ms)
    );
    if s_.nicked {
        sub += &format!(
            " \u{b7} nicked{}",
            if s_.likely_account.is_empty() { String::new() } else { format!(", likely {}", s(&s_.likely_account)) }
        );
    }
    let beside = if below { 16.0 } else { 220.0 };
    let sx = nx + suspicion_label(ui, nx, c.y + 50.0, p.suspicion, Align::Left, true) + 8.0;
    txta(ui, ty::SMALL, sx, c.y + 50.0, &format!("\u{b7} {sub}"), t.text_muted, Align::Left, c.r() - beside - sx);
    ui.tooltip(
        hash_id_seed("snap-sub", ih),
        &Rect::new(nx, c.y + 46.0, c.r() - beside - nx, 22.0),
        format!(
            "A saved profile is frozen at the moment it was saved: confidence, evidence, and detections as Vigil saw them then. It never changes. Saved by Vigil {}.",
            if s_.vigil_version.is_empty() { "?".into() } else { s(&s_.vigil_version) }
        ),
    );
    let mut ax = c.r() - 16.0;
    let ay = c.y + if below { 102.0 } else { 16.0 };
    let armed_id = hash_id_seed("snap-del-armed", ih);
    let armed = *ui.value(armed_id, -100.0);
    let is_armed = ui.time - f64::from(armed) < 3.0;
    ax -= 34.0;
    if icon_button(
        ui,
        hash_id_seed("snap-del", ih),
        Rect::new(ax, ay, 34.0, 34.0),
        if is_armed { Icon::Check } else { Icon::Trash },
        if is_armed { "Click again to delete this saved profile" } else { "Delete" },
        is_armed,
    ) {
        if is_armed {
            let r = ctx.records.remove(id);
            ctx.records.announce(r, ctx.ui.time);
            ctx.state.selected_record.clear();
            return (true, None);
        }
        let now = ctx.ui.time as f32;
        *ctx.ui.value(armed_id, -100.0) = now;
    }
    ax -= 40.0;
    if icon_button(
        ctx.ui,
        hash_id_seed("snap-export", ih),
        Rect::new(ax, ay, 34.0, 34.0),
        Icon::Export,
        "Export a shareable copy to the exports folder",
        false,
    ) {
        let r = ctx.records.export_saved(id);
        ctx.records.announce(r, ctx.ui.time);
    }
    ax -= 40.0;
    if icon_button(
        ctx.ui,
        hash_id_seed("snap-card", ih),
        Rect::new(ax, ay, 34.0, 34.0),
        Icon::Picture,
        "Evidence card: a picture with the strongest evidence, to send to others",
        false,
    ) {
        let version = s(&s_.vigil_version).into_owned();
        let r = ctx.records.save_card(ctx.e, p, &version, s_.saved_at_epoch_ms);
        ctx.records.announce(r, ctx.ui.time);
    }
    if let Some(li) = ctx.e.session().find(&p.key) {
        let live_key = ctx.e.session().player(li).key.clone();
        let bw = button_width(ctx.ui, "Live profile", true);
        ax -= bw + 10.0;
        if button(
            ctx.ui,
            hash_id_seed("snap-live", ih),
            Rect::new(ax, ay, bw, 34.0),
            "Live profile",
            ButtonKind::Secondary,
            Some(Icon::Players),
        ) {
            ctx.open_player(&live_key, ProfileTab::Summary);
        }
    }
    let mut saved_note = None;
    if let Some(note) = note_field(
        ctx,
        Rect::new(nx, c.y + 72.0 - 4.0, if below { c.r() - 16.0 - nx } else { maxf(160.0, ax - nx - 16.0) }, 26.0),
        &format!("snap:{id}"),
        &s_.note,
    ) {
        if ctx.records.set_note(ctx.e, id, &note) {
            saved_note = Some(note);
        }
    }

    let mut y = c.b() + 10.0;
    if !s_.dropped_checks.is_empty() {
        let mut d = "Saved with checks this version doesn't have; their observations are not shown:".to_string();
        for x in &s_.dropped_checks {
            d += &format!(" {}", s(x));
        }
        txta(ctx.ui, ty::CAPTION, area.x + 6.0, y, &d, t.sev_notice, Align::Left, area.w - 12.0);
        y += 20.0;
    }
    saved_tabs(ctx, snap, Rect::new(area.x, y, area.w, area.b() - y));
    (false, saved_note)
}

/// What a saved profile holds, as a live one shows it: also for the profiles kept with a match.
pub fn saved_tabs(ctx: &mut Ctx<'_>, snap: &Snapshot, area: Rect) {
    let (s_, p) = (&snap.profile, &snap.record);
    let tab_labels = vec!["Summary".to_string(), "Evidence".to_string(), "Behavior".to_string()];
    let mut tab = match ctx.state.snapshot_tab {
        ProfileTab::Evidence => 1,
        ProfileTab::Behavior => 2,
        _ => 0,
    };
    tabs(ctx.ui, hash_id("snap-tabs"), area.x + 6.0, area.y + 6.0, &tab_labels, &mut tab);
    ctx.state.snapshot_tab = match tab {
        1 => ProfileTab::Evidence,
        2 => ProfileTab::Behavior,
        _ => ProfileTab::Summary,
    };
    divider(ctx.ui, area.x, area.r(), area.y + 34.0);
    let content = Rect::new(area.x, area.y + 46.0, area.w, area.h - 46.0);
    let (now, start, snapshot) = (ctx.now_ms, ctx.session_start_override, ctx.snapshot);
    ctx.now_ms = if s_.captured_at_ms > 0.0 { s_.captured_at_ms } else { p.last_seen_ms };
    ctx.session_start_override = s_.session_start_ms;
    ctx.snapshot = true;
    match ctx.state.snapshot_tab {
        ProfileTab::Evidence => crate::pages::evidence::draw_evidence_tab(ctx, p, content),
        ProfileTab::Behavior => crate::pages::players::draw_behavior_tab(ctx, p, content),
        _ => crate::pages::players::draw_summary_tab(ctx, p, content),
    }
    ctx.now_ms = now;
    ctx.session_start_override = start;
    ctx.snapshot = snapshot;
}

// ── Player picker (shared) ────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Suggestion {
    name: Text,
    key: Text,
    sub: String,
    confidence: f32,
    present: bool,
}

/// The picker's popover, drawn with the frame's overlays.
#[derive(Clone, Debug)]
pub struct PickerList {
    pid: Id,
    pop: Rect,
    list: Vec<Suggestion>,
    can_add_name: bool,
    open_t: f32,
    item_h: f32,
}

/// `playerPicker`: suggestions from this session, or any valid username. Returns (name, key) when a
/// player was chosen; `key` is empty when added by name.
pub fn player_picker(ctx: &mut Ctx<'_>, anchor: Rect) -> Option<(Text, Text)> {
    let pid = hash_id("player-picker");
    if let Some((name, key)) = ctx.state.pick.take() {
        ctx.ui.popup = 0;
        ctx.ui.focus = 0;
        return Some((name, key));
    }
    let shown = *ctx.ui.value(mix_id(pid, 9), 0.0);
    if shown > 0.5 && ctx.ui.popup != pid {
        *ctx.ui.value(mix_id(pid, 9), 0.0) = 0.0;
        ctx.state.add_open = false;
        return None;
    }
    ctx.ui.popup = pid;
    *ctx.ui.value(mix_id(pid, 9), 0.0) = 1.0;
    let query = ctx.state.add_query.clone();
    let q = vigil_detection::cpp::lower(query.as_bytes());
    let mut list: Vec<Suggestion> = Vec::new();
    for r in sorted_players(ctx.e, 1, &query, false) {
        if list.len() >= 6 {
            break;
        }
        list.push(Suggestion {
            name: r.name.clone(),
            key: r.key.clone(),
            sub: presence_label(ctx.e, ctx.now_ms, r),
            confidence: r.suspicion,
            present: r.present,
        });
    }
    let exact = list.iter().any(|sg| lower_name(&sg.name) == q);
    let can_add_name = is_valid_player_name(query.as_bytes()) && !exact;
    let (item_h, w) = (44.0f32, 320.0f32);
    let count = list.len() as i32 + i32::from(can_add_name);
    let h = 56.0 + count.max(1) as f32 * item_h + 8.0;
    let ui = &mut *ctx.ui;
    let pop = Rect::new(anchor.x + ui.r.offset_x(), anchor.b() + 6.0 + ui.r.offset_y(), w, h);
    ui.popup_rect = pop;
    if ui.input.pressed[0] && !pop.contains(ui.input.mx, ui.input.my) && !ui.hover_raw(&anchor) {
        ctx.state.add_open = false;
        ui.popup = 0;
        return None;
    }
    let open_t = ui.anim(mix_id(pid, 1), 1.0, 3.0 / motion::POPOVER);
    ctx.overlays.push(Overlay::Picker(PickerList { pid, pop, list, can_add_name, open_t, item_h }));
    None
}

pub fn draw_picker(ctx: &mut Ctx<'_>, p: PickerList) {
    let t = ctx.ui.th();
    let ui = &mut *ctx.ui;
    let (rw, rh) = (ui.r.width(), ui.r.height());
    ui.r.push_clip(Rect::new(0.0, 0.0, rw, rh));
    ui.r.push_alpha(p.open_t);
    let b = p.pop.offset(0.0, (1.0 - p.open_t) * -motion::travel(motion::POPOVER_TRAVEL));
    ui.r.shadow(b, 12.0, 24.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.14 } else { 0.45 }), 8.0, 0.0);
    ui.r.round_rect(b, 12.0, t.surface_raised);
    ui.r.round_rect_stroke(b, 12.0, 1.0, t.border_strong);
    let fid = hash_id("picker-field");
    if ui.focus == fid && ui.consume_key(vk::RETURN).is_some() {
        if let Some(first) = p.list.first() {
            ctx.state.pick = Some((first.name.clone(), first.key.clone()));
        } else if p.can_add_name {
            ctx.state.pick = Some((ctx.state.add_query.as_bytes().to_vec(), Text::new()));
        }
    }
    text_field(
        ctx.ui,
        fid,
        Rect::new(b.x + 10.0, b.y + 10.0, b.w - 20.0, 34.0),
        &mut ctx.state.add_query,
        "Name of any player",
        Icon::Search,
        false,
        64,
    );
    let mut y = b.y + 52.0;
    if p.list.is_empty() && !p.can_add_name {
        txt(
            ctx.ui,
            ty::SMALL,
            b.x + 18.0,
            y + 12.0,
            if ctx.state.add_query.is_empty() {
                "Type a name, or pick someone from this session."
            } else {
                "Not a valid Minecraft name."
            },
            t.text_faint,
        );
    }
    for (i, sg) in p.list.iter().enumerate() {
        let row = Rect::new(b.x + 5.0, y, b.w - 10.0, p.item_h);
        let (clicked, h, _) = ctx.ui.pressable(mix_id(p.pid, 100 + i as u64), &row);
        if clicked {
            ctx.state.pick = Some((sg.name.clone(), sg.key.clone()));
        }
        if h {
            ctx.ui.r.round_rect(row, 9.0, t.surface_hover);
        }
        let hs = HaloStyle { confidence: sg.confidence, present: sg.present, badge: false, ..HaloStyle::default() };
        player_halo(
            ctx.ui,
            ctx.host,
            mix_id(p.pid, 200 + i as u64),
            &sg.key,
            &sg.name,
            Rect::new(row.x + 8.0, row.cy() - 14.0, 28.0, 28.0),
            &hs,
        );
        txta(ctx.ui, ty::BODY_STRONG, row.x + 46.0, row.y + 5.0, &s(&sg.name), t.text, Align::Left, row.w - 56.0);
        txta(ctx.ui, ty::CAPTION, row.x + 46.0, row.y + 24.0, &sg.sub, t.text_faint, Align::Left, row.w - 56.0);
        y += p.item_h;
    }
    if p.can_add_name {
        let row = Rect::new(b.x + 5.0, y, b.w - 10.0, p.item_h);
        let (clicked, h, _) = ctx.ui.pressable(mix_id(p.pid, 99), &row);
        if clicked {
            ctx.state.pick = Some((ctx.state.add_query.as_bytes().to_vec(), Text::new()));
        }
        let ui = &mut *ctx.ui;
        if h {
            ui.r.round_rect(row, 9.0, t.surface_hover);
        }
        draw_icon(&mut ui.r, Icon::UserPlus, row.x + 13.0, row.cy() - 9.0, 18.0, t.accent, 1.6);
        txta(
            ui,
            ty::BODY_STRONG,
            row.x + 46.0,
            row.y + 5.0,
            &format!("Add \"{}\" by name", ctx.state.add_query),
            t.text,
            Align::Left,
            row.w - 56.0,
        );
        txta(
            ui,
            ty::CAPTION,
            row.x + 46.0,
            row.y + 24.0,
            "Follows their account once Vigil sees them",
            t.text_faint,
            Align::Left,
            row.w - 56.0,
        );
    }
    ctx.ui.r.pop_alpha();
    ctx.ui.r.pop_clip();
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    ctx.records.refresh_if_stale(ctx.e, ctx.ui.time);
    let top = page_header(ctx.ui, area, "Records", page_purpose(Page::Records));
    let list = Rect::new(area.x, top, 330.0, area.b() - top);
    record_list(ctx, list);
    let main = Rect::new(list.r() + 14.0, top, area.r() - list.r() - 14.0, area.b() - top);
    if ctx.state.selected_record.is_empty() {
        card(ctx.ui, main, false, -1.0);
        empty_state(
            ctx.ui,
            main,
            Icon::Records,
            "Your records",
            "Everything here is yours and stays on this computer: who you confirmed, watch, or exempted, and the profiles you saved. Vigil never adds to it on its own.",
        );
    } else if ctx.state.records_tab == 3 {
        let id = s(&ctx.state.selected_record).into_owned();
        snapshot_detail(ctx, &id, main);
    } else if let Some(m) = ctx.e.marks().find(&ctx.state.selected_record).cloned() {
        mark_detail(ctx, &m, main);
    } else {
        card(ctx.ui, main, false, -1.0);
        empty_state(ctx.ui, main, Icon::Records, "Select a record", "Choose someone on the left, or add a player.");
    }
    action_banner(ctx, main);
}
