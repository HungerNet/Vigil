//! What opens from a profile's buttons: confirming a player, and "More".

use crate::common::epoch_ago_label;
use crate::state::{Ctx, MarkEdit, Overlay, Page, lh, play, s, txt, txta};
use vigil_detection::evidence::Text;
use vigil_detection::session::PlayerRecord;
use vigil_ui::anim::motion;
use vigil_ui::cpp::maxf;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::sound::Sound;
use vigil_ui::widgets::{ButtonKind, Id, button, button_width, chip_width, hash_bytes, hash_id_seed, mix_id};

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

pub(super) fn confirm_popover(ctx: &mut Ctx<'_>, p: &PlayerRecord, anchor: Rect) {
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
