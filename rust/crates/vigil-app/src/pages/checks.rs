//! `src/ui/page_checks.cpp`: the module manager — category → check list → detail with sensitivity
//! presets, indicators, thresholds, confidence behavior, sampling and debug. Every control is generated
//! from the settings each check declares.

use vigil_detection::check::{Check, CheckCategory, category_name};
use vigil_detection::config::ParamId;
use vigil_detection::session::Session;
use vigil_ui::cpp::{clampi, maxf};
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
use crate::rows::setting_row;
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
    let lv = Rect::new(list.x + 6.0, list.y + 58.0, list.w - 12.0, list.h - 64.0);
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
            // `liveConfig` per row: a toggle in the row above shows on this frame, as in C++.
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
            let row = Rect::new(lv.x, y, lv.w, 58.0);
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
            txta(ui, ty::SMALL, row.x + 56.0, row.y + 31.0, c.base.summary, t.text_faint, Align::Left, row.w - 120.0);
            if let Some(en) = ctx.settings.index_of(&format!("{}enabled", c.base.settings_prefix())) {
                let b = ctx.settings.get(en).b();
                if toggle(ctx.ui, mix_id(rid, 2), toggle_rect, b) {
                    ctx.settings.set(ctx.host, en, if b { 0.0 } else { 1.0 });
                }
            }
            y += 60.0;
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
        let counts = format!("{ev} observations \u{b7} {det} detections this session");
        let cw2 = chip_width(ui, cat);
        txt(ui, ty::SMALL, ic.r() + 24.0 + cw2, hc.y + 56.0, &counts, t.text_muted);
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

    // Sensitivity.
    {
        let preset = setting_for(ctx, c.base.preset_param());
        let sc = Rect::new(detail.x, dy, w, 120.0);
        let cy = section_card(ctx.ui, sc, "SENSITIVITY", "");
        let pv = preset.map_or(1, |p| ctx.settings.get(p).i());
        let mut sel = pv.min(2);
        let custom = pv == 3;
        let opts = vec!["Relaxed".to_string(), "Balanced".to_string(), "Strict".to_string()];
        if segmented(
            ctx.ui,
            hash_id_seed("preset", ci as u64),
            Rect::new(sc.x + 22.0, cy, 330.0, 32.0),
            &opts,
            &mut sel,
        ) {
            apply_preset(ctx, c, sel);
        }
        let ui = &mut *ctx.ui;
        if custom {
            let cw = chip_width(ui, "Custom");
            chip(ui, Rect::new(sc.x + 364.0, cy + 6.0, cw, 20.0), "Custom", t.accent, false);
        }
        let explain = if custom {
            "You have adjusted individual thresholds. Choose a preset to return to a tested combination."
        } else if sel == 0 {
            "Favors certainty: requires stronger and more frequent evidence before reporting."
        } else if sel == 1 {
            "The tested balance between reporting early and avoiding false positives."
        } else {
            "Reports earlier and on subtler evidence, with a higher risk of false positives."
        };
        txta(
            ui,
            ty::SMALL,
            sc.x + 22.0,
            cy + 44.0,
            explain,
            if custom { t.accent } else { t.text_muted },
            Align::Left,
            sc.w - 44.0,
        );
        dy += sc.h + 14.0;
    }

    // Indicators.
    {
        let inds = &c.base.indicators;
        let row_h = 62.0f32;
        let ic = Rect::new(detail.x, dy, w, 52.0 + row_h * inds.len() as f32);
        let mut iy = section_card(ctx.ui, ic, "INDICATORS", "independent evidence sources");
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
            let on = ctx.settings.get(en).b();
            if toggle(ctx.ui, iid, Rect::new(rx, iy + 6.0, 36.0, 20.0), on) {
                ctx.settings.set(ctx.host, en, if on { 0.0 } else { 1.0 });
            }
            let ui = &mut *ctx.ui;
            txt(ui, ty::BODY_STRONG, rx + 50.0, iy + 4.0, ind.name, if on { t.text } else { t.text_muted });
            let text_w = ic.w - 50.0 - 22.0 - 300.0;
            txta(ui, ty::SMALL, rx + 50.0, iy + 24.0, ind.description, t.text_faint, Align::Left, text_w);
            ui.tooltip(mix_id(iid, 10), &Rect::new(rx + 50.0, iy + 22.0, text_w, 18.0), ind.description.to_string());
            let wst = ctx.settings.get(ws).clone();
            let mut wv = wst.value;
            let sx = ic.r() - 286.0;
            if i == 0 {
                txt(ui, ty::OVERLINE, sx, iy - 20.0, "WEIGHT", t.text_faint);
            }
            if slider(
                ui,
                mix_id(iid, 7),
                Rect::new(sx, iy + 10.0, 120.0, 14.0),
                &mut wv,
                wst.range.min,
                wst.range.max,
                wst.range.step,
                wst.def,
                true,
            ) {
                ctx.settings.set(ctx.host, ws, wv);
            }
            let wst = ctx.settings.get(ws).clone();
            let ui = &mut *ctx.ui;
            ui.tooltip(mix_id(iid, 8), &Rect::new(sx, iy + 2.0, 120.0, 30.0), wst.tooltip.clone());
            let mut typed = wst.value;
            if number_box(
                ui,
                mix_id(iid, 13),
                mix_id(iid, 7),
                Rect::new(sx + 128.0, iy + 4.0, 60.0, 24.0),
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
                txta(ui, ty::OVERLINE, ic.r() - 22.0, iy - 20.0, "THIS SESSION", t.text_faint, Align::Right, 0.0);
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
            if i + 1 < inds.len() {
                divider(ui, ic.x + 22.0, ic.r() - 22.0, iy + row_h - 7.0);
            }
            iy += row_h;
        }
        dy += ic.h + 14.0;
    }

    // Grouped settings (Detection, Confidence, Sampling, Debug).
    let mine = ctx.settings.with_prefix(&prefix);
    let groups: [(&str, &str, &str); 4] = [
        ("Detection", "DETECTION", "thresholds"),
        ("Confidence", "CONFIDENCE", "how evidence becomes a detection"),
        ("Sampling", "SAMPLING", "optional performance mode"),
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
            h += 54.0 + if ctx.settings.get(i).warning_active { 26.0 } else { 0.0 };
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
