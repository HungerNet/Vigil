//! A profile's head: who it is, how suspicious, and what you can do about it.

use super::cat;
use super::popovers::{What, more_menu, why_popover};
use crate::common::{confidence_trend, epoch_now_ms, player_avatar, presence_label, trend_label};
use crate::host;
use crate::pages::servers::report_here;
use crate::state::{Ctx, MarkEdit, lh, s, txt, txta};
use crate::suspicion::{mark_chip, mark_chip_width, marks_of, suspicion_label};
use vigil_detection::evidence::Text;
use vigil_detection::session::PlayerRecord;
use vigil_formats::servers;
use vigil_ui::anim::motion;
use vigil_ui::cpp::maxf;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    ButtonKind, Ui, button, button_width, card, chip, chip_width, format_number, hash_bytes, hash_id_seed, icon_button,
    mix_id,
};

pub(super) fn profile_header(ctx: &mut Ctx<'_>, p: &PlayerRecord, rc: Rect) {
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
    let confirm_label = if marks.confirmed { "Confirmed" } else { "Confirm" };
    let mut report_r = None;
    let compact = {
        let ui = &mut *ctx.ui;
        let confirm = button_width(ui, confirm_label, true) + 6.0;
        let buttons = button_width(ui, "Report", true) + 10.0 + 34.0 + confirm + 3.0 * 40.0;
        nx + ui.fonts.width(&ty::HEADING, &name) + 12.0 > ax - buttons
    };
    if !p.local {
        let ui = &mut *ctx.ui;
        let armed_id = hash_id_seed("report-armed", kh);
        let armed_at = *ui.value(armed_id, -100.0);
        let armed = ui.time - f64::from(armed_at) < 3.0;
        let command = report_here(ctx);
        let asks = command.contains(servers::REASON);
        let line = s(&servers::report_line(&command, &p.name, b"")).into_owned();
        let ui = &mut *ctx.ui;
        let word = line.split(' ').next().unwrap_or_default().to_string();
        let sure = if word.chars().count() > 12 { "Send it?".to_string() } else { format!("Send {word}?") };
        let label = if armed { sure.as_str() } else { "Report" };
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
        if pressed && asks {
            ctx.state.report_key = if ctx.state.report_key == p.key { Text::new() } else { p.key.clone() };
            ctx.state.confirm_key.clear();
            ctx.state.more_key.clear();
            if ctx.state.report_key.is_empty() {
                ctx.ui.popup = 0;
            }
        } else if pressed {
            if armed {
                host::report_player(ctx.host, &p.name, b"");
                *ctx.ui.value(armed_id, -100.0) = -100.0;
            } else {
                let now = ctx.ui.time as f32;
                *ctx.ui.value(armed_id, -100.0) = now;
            }
        }
        ctx.ui.tooltip(
            hash_id_seed("report-tip", kh),
            &br,
            if asks {
                format!("Choose the reason, then Vigil sends {word} to the server.")
            } else {
                format!(
                    "Sends {line} to the server. Click twice. A server's profile in Settings can hold another command."
                )
            },
        );
        report_r = Some(br);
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
        ctx.state.report_key.clear();
        if ctx.state.more_key.is_empty() {
            ctx.ui.popup = 0;
        }
    }
    ax -= 6.0;
    let mut confirm_r = more_r;
    if !p.local {
        let cw = if compact { 34.0 } else { button_width(ctx.ui, confirm_label, true) };
        ax -= cw;
        let cr = Rect::new(ax, ay, cw, 34.0);
        confirm_r = cr;
        let cid = hash_id_seed("confirm", kh);
        let (clicked, ch, _) = ctx.ui.pressable(cid, &cr);
        if clicked {
            ctx.state.confirm_key = if ctx.state.confirm_key == p.key { Text::new() } else { p.key.clone() };
            ctx.state.more_key.clear();
            ctx.state.report_key.clear();
            if ctx.state.confirm_key.is_empty() {
                ctx.ui.popup = 0;
            }
        }
        let ui = &mut *ctx.ui;
        let lit = marks.confirmed || ctx.state.confirm_key == p.key;
        let hv = ui.anim(mix_id(cid, 1), if ch || lit { 1.0 } else { 0.0 }, motion::HOVER);
        ui.r.round_rect(cr, t.radius_control, t.verdict.with_alpha(0.10 + 0.12 * hv));
        ui.r.round_rect_stroke(cr, t.radius_control, 1.0, t.verdict.with_alpha(0.35 + 0.3 * hv));
        let icon = if marks.confirmed { Icon::ShieldCheck } else { Icon::Shield };
        let ix = if compact { cr.x + 8.0 } else { cr.x + 12.0 };
        draw_icon(&mut ui.r, icon, ix, cr.cy() - 8.5, 17.0, t.verdict, 1.7);
        if !compact {
            let l = lh(ui, ty::BODY_STRONG);
            txt(ui, ty::BODY_STRONG, cr.x + 34.0, cr.cy() - l * 0.5, confirm_label, t.text);
        }
        ui.tooltip(
            mix_id(cid, 2),
            &cr,
            (if marks.confirmed {
                "Confirmed by you: see why, or take it back"
            } else {
                "You are sure that this player cheats"
            })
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
    ax -= 40.0;
    let card_tip = "Evidence card: a picture with the strongest evidence, to send to others";
    let card_r = Rect::new(ax, ay, 34.0, 34.0);
    if icon_button(ctx.ui, hash_id_seed("card", kh), card_r, Icon::Picture, card_tip, false) {
        let res = ctx.records.save_card(ctx.e, p, ctx.version, epoch_now_ms());
        ctx.records.announce(res, ctx.ui.time);
    }
    if !p.local {
        why_popover(ctx, p, confirm_r, What::Confirm);
    }
    if let Some(at) = report_r {
        why_popover(ctx, p, at, What::Report);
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
