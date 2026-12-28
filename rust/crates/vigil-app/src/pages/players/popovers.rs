//! What opens from a profile's buttons: confirming or reporting a player with the reasons for it, and "More".

use crate::common::{epoch_ago_label, epoch_now_ms};
use crate::host;
use crate::pages::servers::report_here;
use crate::state::{Ctx, MarkEdit, Overlay, Page, lh, play, s, txt, txta};
use vigil_detection::evidence::Text;
use vigil_detection::session::PlayerRecord;
use vigil_formats::servers;
use vigil_ui::anim::motion;
use vigil_ui::cpp::maxf;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::sound::Sound;
use vigil_ui::widgets::{ButtonKind, Id, Ui, button, button_width, format_number, hash_bytes, hash_id_seed, mix_id};

/// What the popover is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    Confirm,
    /// With a reason, for a server whose command wants one.
    Report,
}

/// Something the player may have done: the word that is kept or sent, and how sure Vigil is of it.
#[derive(Clone, Debug)]
pub(crate) struct Why {
    pub word: String,
    pub label: String,
    pub value: Option<f32>,
}

/// The popover's contents (drawn with the frame's overlays).
#[derive(Clone, Debug)]
pub struct ConfirmPopover {
    what: What,
    pid: Id,
    pop: Rect,
    key: Text,
    name: Text,
    confirmed: bool,
    /// The most suspicious first.
    reasons: Vec<Why>,
    when: String,
    why: String,
    /// What a report would send.
    command: String,
    open_t: f32,
}

const WHY_ROW: f32 = 34.0;
/// So many checks at the most: whoever is caught by more needs no longer list.
const MOST_WHY: usize = 6;
const WIDTH: f32 = 348.0;
const ABOUT: &str = "Only you see this. Vigil\u{2019}s own confidence stays as it is.";

fn reasons_for(ctx: &Ctx<'_>, p: &PlayerRecord, what: What) -> Vec<Why> {
    let mut found: Vec<Why> = Vec::new();
    for (i, c) in p.checks.iter().enumerate().filter(|(_, c)| c.evidence > 0) {
        let name = ctx.e.checks()[i].base.name.to_string();
        let word = if what == What::Report { servers::reason_of(&name).to_string() } else { name };
        let value = Some(c.model.value().max(0.0));
        match found.iter_mut().find(|w| w.word == word) {
            Some(same) => same.value = same.value.zip(value).map(|(a, b)| a.max(b)),
            None => found.push(Why { label: word.clone(), word, value }),
        }
    }
    found.sort_by(|a, b| b.value.unwrap_or(0.0).total_cmp(&a.value.unwrap_or(0.0)));
    found.truncate(MOST_WHY);
    let (word, label) = if what == What::Report { ("Cheating", "Cheating") } else { ("Other", "Something else") };
    found.push(Why { word: word.into(), label: label.into(), value: None });
    found
}

pub(super) fn why_popover(ctx: &mut Ctx<'_>, p: &PlayerRecord, anchor: Rect, what: What) {
    let pid =
        hash_id_seed(if what == What::Confirm { "confirm-popover" } else { "report-popover" }, hash_bytes(&p.key));
    let shown_id = mix_id(pid, 7);
    let open = if what == What::Confirm { &ctx.state.confirm_key } else { &ctx.state.report_key };
    if *open != p.key {
        *ctx.ui.value(shown_id, 0.0) = 0.0;
        return;
    }
    let was_shown = *ctx.ui.value(shown_id, 0.0) > 0.5;
    if was_shown && ctx.ui.popup != pid {
        close(ctx, what);
        *ctx.ui.value(shown_id, 0.0) = 0.0;
        return;
    }
    ctx.ui.popup = pid;
    *ctx.ui.value(shown_id, 0.0) = 1.0;
    let confirmed = what == What::Confirm && ctx.e.marks().confirmed(&p.key);
    let reasons = reasons_for(ctx, p, what);
    if !was_shown {
        // What Vigil detected is ticked already: mostly that is why somebody is here.
        let detected = |w: &&Why| w.value.is_some_and(|v| v >= 50.0);
        let begin: Vec<Text> = match what {
            What::Confirm => reasons.iter().filter(detected).map(|w| w.word.as_bytes().to_vec()).collect(),
            What::Report => reasons.first().map(|w| w.word.as_bytes().to_vec()).into_iter().collect(),
        };
        ctx.state.confirm_reasons = begin.into_iter().collect();
    }
    let ui = &mut *ctx.ui;
    let about_h = ui.fonts.wrap(&ty::SMALL, ABOUT, WIDTH - 36.0).len() as f32 * (lh(ui, ty::SMALL) + 3.0);
    let list_h = reasons.len() as f32 * WHY_ROW;
    let h = match what {
        What::Confirm if confirmed => 176.0,
        What::Confirm => 46.0 + about_h + 32.0 + list_h + 66.0,
        What::Report => 46.0 + 24.0 + list_h + 66.0,
    };
    let left = maxf(anchor.r() - WIDTH + ui.r.offset_x(), 8.0);
    let pop = Rect::new(left, anchor.b() + 8.0 + ui.r.offset_y(), WIDTH, h);
    ui.popup_rect = pop;
    if ui.input.pressed[0] && !pop.contains(ui.input.mx, ui.input.my) && !ui.hover_raw(&anchor) {
        ui.popup = 0;
        close(ctx, what);
        return;
    }
    let (mut when, mut why) = (String::new(), String::new());
    if let Some(m) = ctx.e.marks().find(&p.key) {
        when = epoch_ago_label(m.confirmed_at_epoch_ms);
        why = m.reasons.iter().map(|r| s(r).into_owned()).collect::<Vec<_>>().join(", ");
    }
    let command = if what == What::Report { report_here(ctx) } else { String::new() };
    let open_t = ctx.ui.anim(mix_id(pid, 1), 1.0, 3.0 / motion::POPOVER);
    ctx.overlays.push(Overlay::Confirm(ConfirmPopover {
        what,
        pid,
        pop,
        key: p.key.clone(),
        name: p.name.clone(),
        confirmed,
        reasons,
        when,
        why,
        command,
        open_t,
    }));
}

fn close(ctx: &mut Ctx<'_>, what: What) {
    if what == What::Confirm {
        ctx.state.confirm_key.clear();
    } else {
        ctx.state.report_key.clear();
    }
    ctx.state.confirm_reasons.clear();
}

/// One reason: a box to tick, or a dot where only one can be chosen, and how sure Vigil is. True when it was pressed.
pub(crate) fn why_row(ui: &mut Ui, id: Id, rc: Rect, w: &Why, on: bool, one: bool, tone: Color) -> bool {
    let t = ui.th();
    let (clicked, h, _) = ui.pressable(id, &rc);
    let lit = ui.anim(mix_id(id, 1), if on { 1.0 } else { 0.0 }, motion::HOVER);
    if h {
        ui.r.round_rect(rc, 9.0, t.surface_hover);
    }
    let mark = Rect::new(rc.x + 10.0, rc.cy() - 8.5, 17.0, 17.0);
    let radius = if one { 8.5 } else { 5.0 };
    ui.r.round_rect(mark, radius, t.inset.mix(&tone, lit));
    ui.r.round_rect_stroke(mark, radius, 1.2, t.border_strong.mix(&tone, lit));
    if on && one {
        ui.r.circle(mark.cx(), mark.cy(), 3.2, t.text_on_accent);
    } else if on {
        draw_icon(&mut ui.r, Icon::Check, mark.x + 2.0, mark.y + 2.0, 13.0, t.text_on_accent, 2.2);
    }
    let l = lh(ui, ty::BODY);
    let room = rc.w - 38.0 - if w.value.is_some() { 58.0 } else { 6.0 };
    txta(
        ui,
        ty::BODY,
        rc.x + 38.0,
        rc.cy() - l * 0.5,
        &w.label,
        if on { t.text } else { t.text_muted },
        Align::Left,
        room,
    );
    if let Some(v) = w.value {
        let l = lh(ui, ty::SMALL);
        let words = format!("{}%", format_number(f64::from(v), 0));
        txta(ui, ty::SMALL, rc.r() - 12.0, rc.cy() - l * 0.5, &words, t.severity(v), Align::Right, 0.0);
    }
    clicked
}

/// The button that ends it; its width.
fn last_button(ui: &mut Ui, id: Id, b: Rect, label: &str, icon: Icon, tone: Color) -> (bool, f32) {
    let t = ui.th();
    let bw = button_width(ui, label, true);
    let rc = Rect::new(b.r() - 18.0 - bw, b.b() - 50.0, bw, 34.0);
    let (clicked, h, _) = ui.pressable(id, &rc);
    ui.r.round_rect(rc, t.radius_control, tone.lighter(if h { 0.08 } else { 0.0 }));
    draw_icon(&mut ui.r, icon, rc.x + 12.0, rc.cy() - 8.0, 16.0, t.text_on_accent, 1.7);
    let l = lh(ui, ty::BODY_STRONG);
    txt(ui, ty::BODY_STRONG, rc.x + 34.0, rc.cy() - l * 0.5, label, t.text_on_accent);
    (clicked, bw)
}

pub fn draw_confirm(ctx: &mut Ctx<'_>, o: ConfirmPopover) {
    let t = ctx.ui.th();
    let tone = if o.what == What::Confirm { t.verdict } else { t.accent };
    let ui = &mut *ctx.ui;
    let (rw, rh) = (ui.r.width(), ui.r.height());
    ui.r.push_clip(Rect::new(0.0, 0.0, rw, rh));
    ui.r.push_alpha(o.open_t);
    let b = o.pop.offset(0.0, (1.0 - o.open_t) * -motion::travel(motion::POPOVER_TRAVEL));
    ui.r.shadow(b, 14.0, 28.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.16 } else { 0.5 }), 10.0, 0.0);
    ui.r.round_rect(b, 14.0, t.surface_raised);
    ui.r.round_rect_stroke(b, 14.0, 1.0, tone.with_alpha(0.45));
    let (x, iw) = (b.x + 18.0, b.w - 36.0);
    let mut y = b.y + 16.0;
    let name = s(&o.name).into_owned();
    let (icon, title) = match o.what {
        What::Confirm if o.confirmed => (Icon::ShieldCheck, "Confirmed by you".to_string()),
        What::Confirm => (Icon::Shield, format!("{name} is cheating")),
        What::Report => (Icon::Report, format!("Report {name}")),
    };
    draw_icon(&mut ui.r, icon, x, y, 18.0, tone, 1.7);
    txta(ui, ty::TITLE, x + 26.0, y, &title, t.text, Align::Left, iw - 26.0);
    y += 30.0;
    if o.confirmed {
        let because = if o.why.is_empty() { String::new() } else { format!(" \u{b7} {}", o.why) };
        txta(ui, ty::SMALL, x, y, &format!("Confirmed {}{because}", o.when), t.text_muted, Align::Left, iw);
        y += 26.0;
        ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, x, y, iw, ABOUT, t.text_faint, 3.0, 0);
        let label = "Remove confirmation";
        let bw = button_width(ui, label, false);
        let at = Rect::new(b.r() - 18.0 - bw, b.b() - 50.0, bw, 34.0);
        let removed = button(ui, mix_id(o.pid, 10), at, label, ButtonKind::Danger, None);
        let at = Rect::new(at.x - 88.0, at.y, 80.0, 34.0);
        let closed = button(ui, mix_id(o.pid, 11), at, "Close", ButtonKind::Ghost, None);
        if removed {
            ctx.edits.push(MarkEdit::Unconfirm { key: o.key.clone() });
        }
        if removed || closed {
            ctx.ui.popup = 0;
            close(ctx, o.what);
        }
    } else {
        if o.what == What::Confirm {
            y += ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, x, y, iw, ABOUT, t.text_muted, 3.0, 0) + 12.0;
            txt(ui, ty::OVERLINE, x, y, "WHAT DID THEY DO?", t.text_faint);
            y += 20.0;
        } else {
            txt(ui, ty::OVERLINE, x, y + 2.0, "WHAT FOR?", t.text_faint);
            y += 24.0;
        }
        let one = o.what == What::Report;
        for (i, w) in o.reasons.iter().enumerate() {
            let rc = Rect::new(x - 10.0, y, iw + 20.0, WHY_ROW);
            let word = w.word.as_bytes().to_vec();
            let on = ctx.state.confirm_reasons.contains(&word);
            if why_row(ctx.ui, mix_id(o.pid, 100 + i as u64), rc, w, on, one, tone) {
                if one {
                    ctx.state.confirm_reasons.clear();
                }
                if one || !on {
                    ctx.state.confirm_reasons.insert(word);
                } else {
                    ctx.state.confirm_reasons.remove(&word);
                }
            }
            y += WHY_ROW;
        }
        let chosen = |ctx: &Ctx<'_>| -> Vec<Text> {
            let words = o.reasons.iter().map(|w| w.word.as_bytes().to_vec());
            words.filter(|w| ctx.state.confirm_reasons.contains(w)).collect()
        };
        let picked = chosen(ctx);
        let (label, icon) = if one { ("Send", Icon::Report) } else { ("Confirm", Icon::ShieldCheck) };
        let (clicked, bw) = last_button(ctx.ui, mix_id(o.pid, 12), b, label, icon, tone);
        let at = Rect::new(b.r() - 26.0 - bw - 80.0, b.b() - 50.0, 80.0, 34.0);
        let cancelled = button(ctx.ui, mix_id(o.pid, 13), at, "Cancel", ButtonKind::Ghost, None);
        let reason = picked.first().cloned().unwrap_or_default();
        if one {
            let line = servers::report_line(&o.command, &o.name, &reason);
            let l = lh(ctx.ui, ty::CAPTION);
            txta(ctx.ui, ty::CAPTION, x, at.cy() - l * 0.5, &s(&line), t.text_faint, Align::Left, at.x - x - 4.0);
        }
        if clicked && one {
            host::report_player(ctx.host, &o.name, &reason);
        } else if clicked {
            let confidence = ctx.e.session().find(&o.key).map_or(-1.0, |i| ctx.e.session().player(i).suspicion);
            ctx.edits.push(MarkEdit::Confirm { key: o.key.clone(), name: o.name.clone(), reasons: picked, confidence });
        }
        if clicked {
            play(ctx.settings, Sound::Confirm);
        }
        if clicked || cancelled {
            ctx.ui.popup = 0;
            close(ctx, o.what);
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

pub(super) fn more_menu(ctx: &mut Ctx<'_>, p: &PlayerRecord, anchor: Rect) {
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
        MoreItem { icon: Icon::Picture, label: "Evidence card", hint: "A picture for Discord or a report", action: 5 },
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
            if it.action == 5 {
                if let Some(r) = rec {
                    let res = ctx.records.save_card(e, r, ctx.version, epoch_now_ms());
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
