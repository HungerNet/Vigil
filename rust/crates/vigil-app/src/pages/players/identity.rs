//! The tab Identity: the account, a nick, and what the denickers found.

use crate::host::{self, Lookup, SkinKind, lookup_name};
use crate::pages::settings::reveal_setting;
use crate::state::{Ctx, s, tw, txt, txta};
use vigil_detection::session::PlayerRecord;
use vigil_ui::cpp::maxf;
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    ButtonKind, Id, Ui, button, button_width, card, hash_bytes, hash_id, hash_id_seed, icon_button, section_header,
};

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

pub(super) fn identity_tab(ctx: &mut Ctx<'_>, p: &PlayerRecord, area: Rect) {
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
