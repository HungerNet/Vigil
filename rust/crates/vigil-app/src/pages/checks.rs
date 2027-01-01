//! The module manager — category → check list → detail with sensitivity
//! presets, indicators, thresholds, confidence behavior, sampling and debug. Every control is generated
//! from the settings each check declares.

use vigil_detection::check::{Check, CheckCategory, category_name};
use vigil_detection::config::ParamId;
use vigil_detection::rules::Standing;
use vigil_detection::session::Session;
use vigil_ui::cpp::{clampi, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::widgets::{
    ButtonKind, Ui, begin_scroll, button, button_width, card, chip, chip_width, divider, end_scroll, format_number,
    hash_bytes_seed, hash_id, hash_id_seed, mix_id, number_box, scroll_to, scroll_to_flash, section_header, segmented,
    slider, text_field, toggle,
};

use crate::common::{category_icon, check_icon, contains, page_header, page_purpose};
use crate::host;
use crate::rows::{setting_row, setting_row_height};
use crate::state::{Ctx, Page, lh, s, tw, txt, txta};

fn session_evidence(s: &Session, check: i32) -> i32 {
    s.players().iter().fold(0, |n, r| n.wrapping_add(r.checks[check as usize].evidence))
}

fn session_detections(s: &Session, check: i32) -> i32 {
    s.players().iter().fold(0, |n, r| n.wrapping_add(r.checks[check as usize].detections))
}

fn section_card(ui: &mut Ui, rc: Rect, title: &str, subtitle: &str) -> f32 {
    card(ui, rc, false, -1.0);
    section_header(ui, rc.x + 22.0, rc.y + 18.0, title, subtitle);
    rc.y + 44.0
}

/// `settingFor`: the registry entry of one of the check's parameters.
pub fn setting_for(ctx: &Ctx<'_>, param: ParamId) -> Option<usize> {
    if param < 0 {
        return None;
    }
    let spec = ctx.e.schema().params.get(param as usize)?;
    ctx.settings.index_of(&String::from_utf8_lossy(&spec.key))
}

/// `applyPreset`.
pub fn apply_preset(ctx: &mut Ctx<'_>, c: &Check, preset: i32) {
    if !(0..=2).contains(&preset) {
        return;
    }
    for e in &c.base.presets {
        if let Some(i) = setting_for(ctx, e.param) {
            let v = match preset {
                0 => e.relaxed,
                1 => e.balanced,
                _ => e.strict,
            };
            ctx.settings.set(ctx.host, i, v);
        }
    }
    if let Some(p) = setting_for(ctx, c.base.preset_param()) {
        ctx.settings.set(ctx.host, p, f64::from(preset));
    }
}

/// The preset all checks have in common, or -1.
pub fn common_preset(ctx: &Ctx<'_>) -> i32 {
    let of = |c: &Check| setting_for(ctx, c.base.preset_param()).map(|i| ctx.settings.get(i).i());
    let mut all = ctx.e.checks().iter().filter_map(of);
    let Some(first) = all.next() else { return -1 };
    if (0..=2).contains(&first) && all.all(|p| p == first) { first } else { -1 }
}

/// The sensitivity of all checks at once. Values that somebody set themselves are replaced only by a second click. Returns its height.
fn sensitivity_of_all(ctx: &mut Ctx<'_>, rc: Rect) -> f32 {
    const ASKS: f64 = 5.0;
    let t = ctx.ui.th();
    let common = common_preset(ctx);
    let mut names = vec!["Relaxed".to_string(), "Balanced".to_string(), "Strict".to_string()];
    if common < 0 {
        names.push("Custom".to_string());
    }
    let (asked, since) = (hash_id("all-preset-asked"), hash_id("all-preset-since"));
    let asks = ctx.ui.time - f64::from(*ctx.ui.value(since, -100.0)) < ASKS;
    let waiting = if asks { *ctx.ui.value(asked, -1.0) as i32 } else { -1 };
    let shown = if common < 0 { 3 } else { common };
    let mut chosen = shown;
    segmented(ctx.ui, hash_id("all-preset"), rc, &names, &mut chosen);
    if chosen != shown {
        if common < 0 && waiting != chosen {
            let now = ctx.ui.time as f32;
            *ctx.ui.value(asked, -1.0) = chosen as f32;
            *ctx.ui.value(since, -100.0) = now;
        } else {
            *ctx.ui.value(since, -100.0) = -100.0;
            let e = ctx.e;
            for c in e.checks() {
                apply_preset(ctx, c, chosen);
            }
        }
    }
    if waiting < 0 || common >= 0 {
        return rc.h;
    }
    let says = format!("Replaces your own values. Click {} again.", names[waiting as usize]);
    txta(ctx.ui, ty::CAPTION, rc.x + 6.0, rc.b() + 6.0, &says, t.sev_notice, Align::Left, rc.w - 12.0);
    rc.h + 20.0
}

fn is_preset_controlled(ctx: &Ctx<'_>, c: &Check, key: &str) -> bool {
    match ctx.e.schema().find(key.as_bytes()) {
        Some(id) => c.base.is_preset_controlled(id as ParamId),
        None => false,
    }
}

/// The row's `onEdited`: editing a controlled value switches the check to Custom.
fn on_edited(ctx: &mut Ctx<'_>, c: &Check, key: &str) {
    let Some(p) = setting_for(ctx, c.base.preset_param()) else { return };
    if is_preset_controlled(ctx, c, key) && ctx.settings.get(p).i() != 3 {
        ctx.settings.set(ctx.host, p, 3.0);
    }
}

/// In a version that is not the one the checks were made for: what this check does there, and why. Returns the next card's y.
fn standing_card(ctx: &mut Ctx<'_>, c: &Check, x: f32, y: f32, w: f32) -> f32 {
    let version = ctx.e.rules().game.version();
    let combat = ctx.e.rules().combat.name();
    let why = match c.base.standing {
        Standing::On => return y,
        Standing::Off(why) => {
            let body = format!(
                "{why} So this check rests with the combat rules \u{201c}{combat}\u{201d}. Settings \u{203a} General says which rules are used."
            );
            let t = ctx.ui.th();
            let lines = ctx.ui.fonts.wrap(&ty::SMALL, &body, w - 44.0).len() as f32;
            let rc = Rect::new(x, y, w, 62.0 + lines * (lh(ctx.ui, ty::SMALL) + 2.0));
            let cy = section_card(ctx.ui, rc, "NOT USED HERE", &format!("Minecraft {version}"));
            let ui = &mut *ctx.ui;
            ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, rc.x + 22.0, cy, rc.w - 44.0, &body, t.text_muted, 2.0, 0);
            return y + rc.h + 14.0;
        }
        Standing::Trial(why) => why,
    };
    let body = format!(
        "{why} Until recordings of honest play confirm its limits in {version}, this check writes down what it finds, but it does not \
         alert and does not make a player look suspicious, unless you switch the beta checks on."
    );
    let choice = ctx.settings.index_of("alerts.trial");
    let t = ctx.ui.th();
    let lines = ctx.ui.fonts.wrap(&ty::SMALL, &body, w - 44.0).len() as f32;
    let text_h = lines * (lh(ctx.ui, ty::SMALL) + 2.0);
    let rc = Rect::new(x, y, w, 62.0 + text_h + if choice.is_some() { 38.0 } else { 0.0 });
    let cy = section_card(ctx.ui, rc, "BETA", &format!("Minecraft {version}"));
    let ui = &mut *ctx.ui;
    ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, rc.x + 22.0, cy, rc.w - 44.0, &body, t.text_muted, 2.0, 0);
    if let Some(i) = choice {
        let on = ctx.settings.get(i).b();
        let at = cy + text_h + 12.0;
        txt(ctx.ui, ty::SMALL_STRONG, rc.x + 22.0, at + 2.0, "Beta checks: alert me as well", t.text);
        if toggle(ctx.ui, hash_id("trial-alerts"), Rect::new(rc.r() - 62.0, at, 40.0, 22.0), on) {
            ctx.settings.set(ctx.host, i, if on { 0.0 } else { 1.0 });
        }
    }
    y + rc.h + 14.0
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let t = ctx.ui.th();
    let e = ctx.e;
    let checks = e.checks();
    if checks.is_empty() {
        return;
    }
    ctx.state.selected_check = clampi(ctx.state.selected_check, 0, checks.len() as i32 - 1);
    let top = page_header(ctx.ui, area, "Checks", page_purpose(Page::Checks));
    let list = Rect::new(area.x, top, 300.0, area.b() - top);
    let detail = Rect::new(list.r() + 16.0, top, area.r() - list.r() - 16.0, area.b() - top);

    // ── List ──
    card(ctx.ui, list, false, -1.0);
    text_field(
        ctx.ui,
        hash_id("check-search"),
        Rect::new(list.x + 14.0, list.y + 14.0, list.w - 28.0, 34.0),
        &mut ctx.state.check_search,
        "Search checks",
        Icon::Search,
        false,
        64,
    );
    let bar = Rect::new(list.x + 14.0, list.y + 56.0, list.w - 28.0, 30.0);
    let mut above = 56.0 + sensitivity_of_all(ctx, bar) + 10.0;
    if let Some(on) = crate::common::beta(e, ctx.settings) {
        let rc = Rect::new(list.r() - 58.0, list.y + above, 36.0, 20.0);
        txt(ctx.ui, ty::SMALL, list.x + 20.0, list.y + above + 1.0, "Beta checks alert, too", t.text_muted);
        if toggle(ctx.ui, hash_id("beta-checks"), rc, on) {
            crate::common::set_beta(ctx, !on);
        }
        above += 30.0;
    }
    let lv = Rect::new(list.x + 6.0, list.y + above, list.w - 12.0, list.h - above - 6.0);
    let lsid = hash_id("checks-list");
    let rs = host::runtime_status(ctx.host);
    let missing_for = |check_name: &str| -> String {
        let mut missing = String::new();
        if !rs.hosted || !rs.sampler_resolved {
            return missing;
        }
        for sg in &rs.signals {
            if sg.available || !sg.feeds.contains(check_name) {
                continue;
            }
            if !missing.is_empty() {
                missing += ", ";
            }
            missing += &sg.name;
        }
        missing
    };
    let loff = begin_scroll(ctx.ui, lsid, lv);
    let mut y = lv.y + loff + 4.0;
    let q = vigil_detection::cpp::lower(ctx.state.check_search.as_bytes());
    for cat in [CheckCategory::Combat, CheckCategory::Movement, CheckCategory::World] {
        let mut header_drawn = false;
        for c in checks {
            if c.base.category != cat {
                continue;
            }
            if !q.is_empty()
                && !contains(&vigil_detection::cpp::lower(c.base.name.as_bytes()), &q)
                && !contains(&vigil_detection::cpp::lower(c.base.summary.as_bytes()), &q)
            {
                continue;
            }
            // Read for each row: a toggle in the row above shows on this frame.
            let on = {
                let l = ctx.live();
                c.base.enabled(&l)
            };
            let ui = &mut *ctx.ui;
            if !header_drawn {
                header_drawn = true;
                y += 8.0;
                draw_icon(&mut ui.r, category_icon(cat), lv.x + 12.0, y - 1.0, 13.0, t.text_faint, 1.5);
                txt(ui, ty::OVERLINE, lv.x + 31.0, y, &category_name(cat).to_ascii_uppercase(), t.text_faint);
                y += 22.0;
            }
            let summary_w = lv.w - 116.0;
            let lines = ui.fonts.wrap(&ty::SMALL, c.base.summary, summary_w).len().clamp(1, 2);
            let row = Rect::new(lv.x, y, lv.w, 58.0 + (lines - 1) as f32 * (lh(ui, ty::SMALL) + 1.0));
            let rid = hash_id_seed(c.base.id, 4242);
            let sel = ctx.state.selected_check == c.base.index;
            let toggle_rect = Rect::new(row.r() - 50.0, row.cy() - 10.0, 36.0, 20.0);
            let over_toggle = ui.hover(&toggle_rect.inset(-4.0));
            let (clicked, h, _) = ui.pressable(rid, &row);
            if clicked && !over_toggle {
                ctx.state.selected_check = c.base.index;
            }
            let hv = ui.anim(
                mix_id(rid, 1),
                if sel {
                    1.0
                } else if h {
                    0.5
                } else {
                    0.0
                },
                16.0,
            );
            if hv > 0.01 {
                ui.r.round_rect(
                    row.inset2(4.0, 2.0),
                    11.0,
                    (if sel { t.accent_soft() } else { t.surface_hover }).alpha(if sel { 1.0 } else { hv * 1.6 }),
                );
            }
            let ic = Rect::new(row.x + 14.0, row.cy() - 16.0, 32.0, 32.0);
            ui.r.round_rect(
                ic,
                9.0,
                (if on { t.accent } else { t.text_faint }).with_alpha(if t.light { 0.10 } else { 0.13 }),
            );
            draw_icon(
                &mut ui.r,
                check_icon(c.base.id),
                ic.x + 7.0,
                ic.y + 7.0,
                18.0,
                if on { t.accent } else { t.text_faint },
                1.6,
            );
            let ev = session_evidence(e.session(), c.base.index);
            let det = session_detections(e.session(), c.base.index);
            let mut name_w = row.w - 120.0;
            let version = e.rules().game.version();
            let combat = e.rules().combat.name();
            let mark = match c.base.standing {
                Standing::On => None,
                Standing::Trial(why) => Some(("Beta", format!("In beta in {version}. {why}"))),
                Standing::Off(why) => {
                    Some(("Not used", format!("It rests with the combat rules \u{201c}{combat}\u{201d}. {why}")))
                }
            };
            if let Some((label, tip)) = mark {
                let cw = chip_width(ui, label);
                let x = row.x + 56.0 + tw(ui, ty::BODY_STRONG, c.base.name) + 8.0;
                let at = Rect::new(x, row.y + 11.0, cw, 18.0);
                chip(ui, at, label, t.text_muted, false);
                ui.tooltip(mix_id(rid, 7), &at, tip);
            }
            if ev > 0 {
                let n = if ev > 999 { "999+".to_string() } else { ev.to_string() };
                let bw = maxf(22.0, tw(ui, ty::NUMERIC_CAPTION, &n) + 12.0);
                let badge = Rect::new(toggle_rect.x - 10.0 - bw, row.y + 11.0, bw, 18.0);
                let bc = if det > 0 { t.sev_alert } else { t.text_muted };
                ui.r.round_rect(badge, 9.0, bc.with_alpha(if det > 0 { 0.18 } else { 0.12 }));
                let l = lh(ui, ty::NUMERIC_CAPTION);
                txta(
                    ui,
                    ty::NUMERIC_CAPTION,
                    badge.cx(),
                    badge.cy() - l * 0.5,
                    &n,
                    if det > 0 { if t.light { bc.darker(0.15) } else { bc.lighter(0.1) } } else { t.text_muted },
                    Align::Center,
                    0.0,
                );
                let tip = format!(
                    "{ev}{} this session{}",
                    if ev == 1 { " observation" } else { " observations" },
                    if det > 0 {
                        format!(" \u{b7} {det}{}", if det == 1 { " detection" } else { " detections" })
                    } else {
                        " \u{b7} no detections".to_string()
                    }
                );
                ui.tooltip(mix_id(rid, 5), &badge, tip);
                name_w = badge.x - (row.x + 56.0) - 8.0;
            }
            let missing = missing_for(c.base.name);
            if !missing.is_empty() {
                let wr = Rect::new(row.x + 36.0, row.y + 6.0, 16.0, 16.0);
                ui.r.circle(wr.cx(), wr.cy(), 8.0, t.surface);
                draw_icon(&mut ui.r, Icon::Warning, wr.x + 1.0, wr.y + 1.0, 14.0, t.sev_notice, 1.7);
                ui.tooltip(
                    mix_id(rid, 6),
                    &wr.inset(-3.0),
                    format!("Missing game signal: {missing}. This check runs with reduced accuracy; see Status."),
                );
            }
            txta(
                ui,
                ty::BODY_STRONG,
                row.x + 56.0,
                row.y + 11.0,
                c.base.name,
                if on { t.text } else { t.text_muted },
                Align::Left,
                name_w,
            );
            let (r, x, at) = (&mut ui.r, row.x + 56.0, row.y + 31.0);
            ui.fonts.draw_wrapped(r, &ty::SMALL, x, at, summary_w, c.base.summary, t.text_faint, 1.0, 2);
            if let Some(en) = ctx.settings.index_of(&format!("{}enabled", c.base.settings_prefix())) {
                let b = ctx.settings.get(en).b();
                if toggle(ctx.ui, mix_id(rid, 2), toggle_rect, b) {
                    ctx.settings.set(ctx.host, en, if b { 0.0 } else { 1.0 });
                }
            }
            y += row.h + 2.0;
        }
    }
    end_scroll(ctx.ui, lsid, lv, y - (lv.y + loff) + 8.0);

    // ── Detail ──
    let c = &checks[ctx.state.selected_check as usize];
    let ci = c.base.index;
    let did = hash_id("check-detail");
    {
        let sel = ctx.state.selected_check as f32;
        let last_sel = ctx.ui.value(mix_id(did, 1), -1.0);
        if *last_sel != sel {
            *last_sel = sel;
            scroll_to(ctx.ui, did, 0.0);
        }
    }
    let dv = detail;
    let doff = begin_scroll(ctx.ui, did, dv);
    let mut dy = dv.y + doff;
    let w = detail.w - 10.0;
    let prefix = c.base.settings_prefix();

    // Header block.
    {
        let ui = &mut *ctx.ui;
        let about_lines = ui.fonts.wrap(&ty::BODY, c.base.about, w - 44.0);
        let reqs = c.imp.requirements();
        let hh = 104.0 + about_lines.len() as f32 * (lh(ui, ty::BODY) + 4.0) + if reqs.is_empty() { 0.0 } else { 30.0 };
        let hc = Rect::new(detail.x, dy, w, hh);
        card(ui, hc, false, -1.0);
        let ic = Rect::new(hc.x + 22.0, hc.y + 22.0, 44.0, 44.0);
        ui.r.round_rect(ic, 12.0, t.accent.with_alpha(0.13));
        if t.glow > 0.0 {
            ui.r.shadow(ic, 12.0, 18.0, t.accent.with_alpha(0.10 * t.glow), 0.0, 0.0);
        }
        draw_icon(&mut ui.r, check_icon(c.base.id), ic.x + 10.0, ic.y + 10.0, 24.0, t.accent, 1.6);
        txt(ui, ty::HEADING, ic.r() + 16.0, hc.y + 20.0, c.base.name, t.text);
        let cat = category_name(c.base.category);
        let cw = chip_width(ui, cat);
        chip(ui, Rect::new(ic.r() + 16.0, hc.y + 54.0, cw, 20.0), cat, t.accent, false);
        let ev = session_evidence(e.session(), ci);
        let det = session_detections(e.session(), ci);
        let mut counts = format!("{ev} observations \u{b7} {det} detections this session");
        let x = ic.r() + 24.0 + cw;
        if tw(ui, ty::SMALL, &counts) > hc.r() - 16.0 - x {
            counts = format!("{ev} observations \u{b7} {det} detections");
        }
        txta(ui, ty::SMALL, x, hc.y + 56.0, &counts, t.text_muted, Align::Left, hc.r() - 16.0 - x);
        if let Some(en) = ctx.settings.index_of(&format!("{prefix}enabled")) {
            let b = ctx.settings.get(en).b();
            let ui = &mut *ctx.ui;
            txta(
                ui,
                ty::SMALL_STRONG,
                hc.r() - 72.0,
                hc.y + 26.0,
                if b { "Enabled" } else { "Disabled" },
                if b { t.text } else { t.text_muted },
                Align::Right,
                0.0,
            );
            if toggle(ui, hash_id("detail-enable"), Rect::new(hc.r() - 62.0, hc.y + 24.0, 40.0, 22.0), b) {
                ctx.settings.set(ctx.host, en, if b { 0.0 } else { 1.0 });
            }
        }
        let ui = &mut *ctx.ui;
        let mut ay = hc.y + 88.0;
        for l in &about_lines {
            txt(ui, ty::BODY, hc.x + 22.0, ay, l, t.text_muted);
            ay += lh(ui, ty::BODY) + 4.0;
        }
        if !reqs.is_empty() {
            let mut rx = hc.x + 22.0;
            txt(ui, ty::CAPTION, rx, ay + 6.0, "Uses", t.text_faint);
            rx += tw(ui, ty::CAPTION, "Uses") + 10.0;
            for r in &reqs {
                let cw = chip_width(ui, r);
                if rx + cw > hc.r() - 20.0 {
                    break;
                }
                chip(ui, Rect::new(rx, ay + 4.0, cw, 19.0), r, t.text_muted, false);
                rx += cw + 6.0;
            }
        }
        let mine = ctx.settings.with_prefix(&prefix);
        let any_modified = mine.iter().any(|&i| !ctx.settings.get(i).is_default());
        if any_modified {
            let armed_id = hash_id_seed("check-reset-armed", ci as u64);
            let armed = *ctx.ui.value(armed_id, -100.0);
            let is_armed = ctx.ui.time - f64::from(armed) < 3.0;
            let lbl = if is_armed { "Confirm reset" } else { "Reset check" };
            let bw = button_width(ctx.ui, lbl, true);
            if button(
                ctx.ui,
                hash_id_seed("check-reset", ci as u64),
                Rect::new(hc.r() - bw - 20.0, hc.y + 56.0, bw, 30.0),
                lbl,
                if is_armed { ButtonKind::Danger } else { ButtonKind::Ghost },
                Some(Icon::Reset),
            ) {
                if is_armed {
                    for &i in &mine {
                        ctx.settings.reset(ctx.host, i);
                    }
                    *ctx.ui.value(armed_id, -100.0) = -100.0;
                } else {
                    let now = ctx.ui.time as f32;
                    *ctx.ui.value(armed_id, -100.0) = now;
                }
            }
        }
        dy += hh + 14.0;
    }

    dy = standing_card(ctx, c, detail.x, dy, w);

    // Sensitivity.
    {
        let preset = setting_for(ctx, c.base.preset_param());
        let pv = preset.map_or(1, |p| ctx.settings.get(p).i());
        let mut sel = pv.min(2);
        let custom = pv == 3;
        let explain = if custom {
            "You changed single values. Choosing a preset resets them."
        } else if sel == 0 {
            "Needs more evidence. Fewest false alarms."
        } else if sel == 1 {
            "Recommended."
        } else {
            "Needs less evidence. More false alarms."
        };
        let lines = ctx.ui.fonts.wrap(&ty::SMALL, explain, w - 44.0).len().max(1);
        let sc = Rect::new(detail.x, dy, w, 120.0 + (lines - 1) as f32 * (lh(ctx.ui, ty::SMALL) + 2.0));
        let cy = section_card(ctx.ui, sc, "SENSITIVITY", "");
        let opts = vec!["Relaxed".to_string(), "Balanced".to_string(), "Strict".to_string()];
        if segmented(
            ctx.ui,
            hash_id_seed("preset", ci as u64),
            Rect::new(sc.x + 22.0, cy, minf(330.0, sc.w - 120.0), 32.0),
            &opts,
            &mut sel,
        ) {
            apply_preset(ctx, c, sel);
        }
        let ui = &mut *ctx.ui;
        if custom {
            let cw = chip_width(ui, "Custom");
            let x = sc.x + 34.0 + minf(330.0, sc.w - 120.0);
            chip(ui, Rect::new(x, cy + 6.0, cw, 20.0), "Custom", t.accent, false);
        }
        let (r, c) = (&mut ui.r, if custom { t.accent } else { t.text_muted });
        ui.fonts.draw_wrapped(r, &ty::SMALL, sc.x + 22.0, cy + 44.0, sc.w - 44.0, explain, c, 2.0, 0);
        dy += sc.h + 14.0;
    }

    // Indicators.
    {
        let inds = &c.base.indicators;
        let text_w = w - 94.0;
        // On a narrow card the slider makes room for the names; the weight can be typed.
        let narrow = w < 500.0;
        let slider_w = if narrow { -8.0 } else { 120.0 };
        let line = lh(ctx.ui, ty::SMALL) + 2.0;
        let heights: Vec<f32> = inds
            .iter()
            .map(|ind| {
                let text = ind.unavailable.unwrap_or(ind.description);
                let lines = ctx.ui.fonts.wrap(&ty::SMALL, text, text_w).len().max(1);
                52.0 + lines as f32 * line
            })
            .collect();
        let ic = Rect::new(detail.x, dy, w, 52.0 + heights.iter().sum::<f32>());
        let mut iy = section_card(ctx.ui, ic, "INDICATORS", "");
        let mut counts = vec![0i32; inds.len()];
        for r in e.session().players() {
            let cr = &r.checks[ci as usize];
            for i in 0..cr.indicator_counts.len().min(counts.len()) {
                counts[i] = counts[i].wrapping_add(cr.indicator_counts[i]);
            }
        }
        for (i, ind) in inds.iter().enumerate() {
            let (Some(en), Some(ws)) = (setting_for(ctx, ind.enabled), setting_for(ctx, ind.weight)) else { continue };
            let iid = hash_id(&ctx.settings.get(en).key);
            let rx = ic.x + 22.0;
            let ends = |ui: &mut Ui| {
                if i + 1 < inds.len() {
                    divider(ui, ic.x + 22.0, ic.r() - 22.0, iy + heights[i] - 7.0);
                }
            };
            if let Some(why) = ind.unavailable {
                let ui = &mut *ctx.ui;
                txt(ui, ty::BODY_STRONG, rx + 50.0, iy + 4.0, ind.name, t.text_faint);
                ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, rx + 50.0, iy + 31.0, text_w, why, t.text_faint, 2.0, 0);
                let cw = chip_width(ui, "Not here");
                chip(ui, Rect::new(ic.r() - 22.0 - cw, iy + 6.0, cw, 20.0), "Not here", t.text_faint, false);
                ends(ui);
                iy += heights[i];
                continue;
            }
            let on = ctx.settings.get(en).b();
            if toggle(ctx.ui, iid, Rect::new(rx, iy + 6.0, 36.0, 20.0), on) {
                ctx.settings.set(ctx.host, en, if on { 0.0 } else { 1.0 });
            }
            let ui = &mut *ctx.ui;
            let c = if on { t.text } else { t.text_muted };
            let name_w = ic.r() - 166.0 - slider_w - 12.0 - rx - 50.0;
            txta(ui, ty::BODY_STRONG, rx + 50.0, iy + 4.0, ind.name, c, Align::Left, name_w);
            let (r, at) = (&mut ui.r, iy + 31.0);
            ui.fonts.draw_wrapped(r, &ty::SMALL, rx + 50.0, at, text_w, ind.description, t.text_muted, 2.0, 0);
            let wst = ctx.settings.get(ws).clone();
            let mut wv = wst.value;
            let sx = ic.r() - 166.0 - slider_w;
            if i == 0 {
                let both = tw(ui, ty::OVERLINE, "WEIGHT") + 12.0 + tw(ui, ty::OVERLINE, "THIS SESSION");
                let x = minf(sx, ic.r() - 22.0 - both);
                txt(ui, ty::OVERLINE, x, iy - 26.0, "WEIGHT", t.text_faint);
            }
            if !narrow
                && slider(
                    ui,
                    mix_id(iid, 7),
                    Rect::new(sx, iy + 10.0, slider_w, 14.0),
                    &mut wv,
                    wst.range.min,
                    wst.range.max,
                    wst.range.step,
                    wst.def,
                    true,
                )
            {
                ctx.settings.set(ctx.host, ws, wv);
            }
            let wst = ctx.settings.get(ws).clone();
            let ui = &mut *ctx.ui;
            ui.tooltip(mix_id(iid, 8), &Rect::new(sx, iy + 2.0, slider_w, 30.0), wst.tooltip.clone());
            let mut typed = wst.value;
            if number_box(
                ui,
                mix_id(iid, 13),
                mix_id(iid, 7),
                Rect::new(sx + slider_w + 8.0, iy + 4.0, 60.0, 24.0),
                &mut typed,
                wst.range.min,
                wst.range.max,
                wst.range.step,
                &format!("{}x", format_number(wst.value, 2)),
                !wst.is_default(),
            ) {
                ctx.settings.set(ctx.host, ws, typed);
            }
            let ui = &mut *ctx.ui;
            if i == 0 {
                txta(ui, ty::OVERLINE, ic.r() - 22.0, iy - 26.0, "THIS SESSION", t.text_faint, Align::Right, 0.0);
            }
            let cnt = counts[i].to_string();
            let cw = maxf(34.0, tw(ui, ty::SMALL_STRONG, &cnt) + 18.0);
            let cr = Rect::new(ic.r() - 22.0 - cw, iy + 5.0, cw, 22.0);
            ui.r.round_rect(cr, 11.0, if counts[i] != 0 { t.accent_soft() } else { t.inset });
            let l = lh(ui, ty::SMALL_STRONG);
            txta(
                ui,
                ty::SMALL_STRONG,
                cr.cx(),
                cr.cy() - l * 0.5,
                &cnt,
                if counts[i] != 0 { t.accent } else { t.text_faint },
                Align::Center,
                0.0,
            );
            let enst = ctx.settings.get(en).clone();
            if enst.warning_active {
                let nw = tw(ui, ty::BODY_STRONG, ind.name);
                draw_icon(&mut ui.r, Icon::Warning, rx + 50.0 + nw + 8.0, iy + 4.0, 14.0, t.sev_notice, 1.5);
                ui.tooltip(mix_id(iid, 9), &Rect::new(rx + 50.0 + nw + 4.0, iy, 22.0, 22.0), enst.warning.clone());
            }
            ends(ui);
            iy += heights[i];
        }
        dy += ic.h + 14.0;
    }

    // Grouped settings (Detection, Confidence, Sampling, Debug).
    let mine = ctx.settings.with_prefix(&prefix);
    let groups: [(&str, &str, &str); 4] = [
        ("Detection", "DETECTION", ""),
        ("Confidence", "CONFIDENCE", ""),
        ("Sampling", "SAMPLING", ""),
        ("Debug", "DEBUG", ""),
    ];
    for (gkey, gtitle, gsub) in groups {
        let mut rows: Vec<usize> = Vec::new();
        let mut has_advanced = false;
        for &i in &mine {
            let st = ctx.settings.get(i);
            if st.group != gkey {
                continue;
            }
            if st.advanced {
                has_advanced = true;
                if !ctx.state.show_advanced {
                    continue;
                }
            }
            rows.push(i);
        }
        if rows.is_empty() && !has_advanced {
            continue;
        }
        let mut h = 52.0f32;
        for &i in &rows {
            h += setting_row_height(ctx.ui, ctx.settings, i, w - 34.0);
        }
        if has_advanced {
            h += 36.0;
        }
        let live = ctx.live();
        let debug_on = gkey == "Debug" && c.base.debug(&live);
        if debug_on {
            h += 150.0;
        }
        let gc = Rect::new(detail.x, dy, w, h);
        let mut gy = section_card(ctx.ui, gc, gtitle, gsub);
        for &i in &rows {
            let key = ctx.settings.get(i).key.clone();
            let (rh, edited) = setting_row(ctx.ui, ctx.settings, ctx.host, i, gc.x + 12.0, gy, gc.w - 34.0);
            if edited {
                on_edited(ctx, c, &key);
            }
            gy += rh;
        }
        if has_advanced {
            let lbl = if ctx.state.show_advanced { "Hide advanced" } else { "Show advanced" };
            let chev = if ctx.state.show_advanced { Icon::ChevronDown } else { Icon::ChevronRight };
            let bw = button_width(ctx.ui, lbl, true);
            if button(
                ctx.ui,
                hash_id_seed("adv", hash_id_seed(gkey, ci as u64)),
                Rect::new(gc.x + 16.0, gy + 2.0, bw, 28.0),
                lbl,
                ButtonKind::Ghost,
                Some(chev),
            ) {
                ctx.state.show_advanced = !ctx.state.show_advanced;
            }
            gy += 36.0;
        }
        let live = ctx.live();
        if gkey == "Debug" && c.base.debug(&live) {
            let ui = &mut *ctx.ui;
            let log = Rect::new(gc.x + 22.0, gy + 4.0, gc.w - 44.0, 136.0);
            ui.r.round_rect(log, 10.0, t.inset);
            let mut ly = log.y + 10.0;
            let mut shown = 0;
            for dl in e.debug_log().iter().rev() {
                if shown >= 7 {
                    break;
                }
                if dl.check != ci {
                    continue;
                }
                txta(
                    ui,
                    ty::MONO,
                    log.x + 12.0,
                    ly,
                    &format!("{}  {}", s(&dl.player), s(&dl.text)),
                    t.text_muted,
                    Align::Left,
                    log.w - 24.0,
                );
                ly += 17.0;
                shown += 1;
            }
            if shown == 0 {
                txt(ui, ty::SMALL, log.x + 12.0, ly, "Waiting for the next evaluation\u{2026}", t.text_faint);
            }
        }
        dy += h + 14.0;
    }
    scroll_to_flash(ctx.ui, did, dv, dv.y + doff);
    end_scroll(ctx.ui, did, dv, dy - (dv.y + doff) + 10.0);
    let _ = hash_bytes_seed;
}
