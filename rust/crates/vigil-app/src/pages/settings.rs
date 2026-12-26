//! Everything outside individual checks and utilities — monitoring scope,
//! alerts, keybinds, Suspect Highlight, exemptions, appearance (themes and the theme editor), accessibility, data, the
//! advanced settings and about.

use vigil_detection::marks::MarkKind;
use vigil_formats::servers::{self, Combat, Kind, Profile};
use vigil_ui::anim::motion;
use vigil_ui::cpp::{clampi, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Point, Rect, pt};
use vigil_ui::icons::{Icon, draw_icon, draw_logo};
use vigil_ui::theme::{CustomTheme, Theme, accent_choices, derive_custom_theme, hsv, themes};
use vigil_ui::widgets::{
    ButtonKind, Id, begin_scroll, button, button_width, card, end_scroll, hash_id, hash_id_seed, icon_button,
    info_icon, keycap, keycap_width, mix_id, scroll_to_flash, section_header, segmented, text_field,
};

use crate::common::{page_header, page_purpose};
use crate::host;
use crate::new_version::{self, How};
use crate::onboarding;
use crate::rows::{setting_row, setting_row_height};
use crate::settings::{Setting, SettingType};
use crate::state::{Ctx, MarkEdit, Page, ServerDraft, lh, s, tw, txt, txta};

/// The setting that keeps the user's server profiles (vigil-runtime's declarations.rs).
const OWN_SERVERS: &str = "servers.own";

struct Section {
    name: &'static str,
    icon: Icon,
    groups: &'static [&'static str],
    blurb: &'static str,
}

const SECTIONS: [Section; 10] = [
    Section {
        name: "General",
        icon: Icon::Pulse,
        groups: &["Monitoring", "Where checks run", "Your servers", "Who is analyzed", "Start"],
        blurb: "Where Vigil observes.",
    },
    Section {
        name: "Alerts",
        icon: Icon::Bell,
        groups: &["Alerts"],
        blurb: "How detections reach you while you play.",
    },
    Section {
        name: "Keybinds",
        icon: Icon::Keyboard,
        groups: &[],
        blurb: "Every shortcut in one place. Click a binding, then press the new key.",
    },
    Section {
        name: "Suspect Highlight",
        icon: Icon::Target,
        groups: &["Suspect Highlight"],
        blurb: "Outline suspicious players in the world, colored by severity.",
    },
    Section {
        name: "Exemptions",
        icon: Icon::Filter,
        groups: &["Exemptions"],
        blurb: "Players and situations Vigil deliberately does not judge, to avoid false positives.",
    },
    Section {
        name: "Appearance",
        icon: Icon::Palette,
        groups: &["Appearance"],
        blurb: "Themes are complete designs; the editor lets you make your own.",
    },
    Section {
        name: "Accessibility",
        icon: Icon::Accessibility,
        groups: &["Accessibility"],
        blurb: "Keyboard navigation, readability, motion and sound. Everything in Vigil can be used without a mouse.",
    },
    Section {
        name: "Data",
        icon: Icon::Database,
        groups: &["Data", "Online"],
        blurb: "What Vigil keeps on disk, and what it looks up.",
    },
    Section {
        name: "Advanced",
        icon: Icon::Settings,
        groups: &[],
        blurb: "Vigil works well without these. Change one when you know why.",
    },
    Section { name: "About", icon: Icon::Info, groups: &[], blurb: "" },
];

pub fn section_count() -> i32 {
    SECTIONS.len() as i32
}

pub fn section_name(i: i32) -> &'static str {
    SECTIONS[clampi(i, 0, section_count() - 1) as usize].name
}

pub fn section_by_name(name: &str) -> i32 {
    SECTIONS.iter().position(|s| s.name == name).map_or(0, |i| i as i32)
}

pub fn section_for_group(group: &str) -> i32 {
    if group == "Theme editor" {
        return section_by_name("Appearance");
    }
    if group == "Keybinds" {
        return section_by_name("Keybinds");
    }
    for (i, s) in SECTIONS.iter().enumerate() {
        if s.groups.contains(&group) {
            return i as i32;
        }
    }
    0
}

/// Whether the section "Advanced" has it: the settings a player need not know. The checks, the utilities and the keybinds have
/// places of their own for theirs.
fn in_advanced(st: &Setting) -> bool {
    st.group == "Calibration"
        || st.advanced
            && st.ty != SettingType::Key
            && !st.key.starts_with("checks.")
            && !matches!(st.group.as_str(), "" | "Utilities" | "Identity")
}

/// Reveals a setting: navigates to the page that owns it and flashes its row.
pub fn reveal_setting(ctx: &mut Ctx<'_>, key: &str) {
    let Some(st) = ctx.settings.find(key).cloned() else { return };
    if let Some(rest) = key.strip_prefix("checks.") {
        let id = &rest[..rest.find('.').unwrap_or(rest.len())];
        if let Some(c) = ctx.e.check_by_id(id) {
            ctx.state.selected_check = c.base.index;
        }
        ctx.navigate(Page::Checks);
    } else if (st.group == "Utilities" || st.group == "Identity") && st.ty != SettingType::Key {
        ctx.state.utility_tab = crate::pages::utilities::tab_of(key);
        ctx.navigate(Page::Utilities);
    } else {
        ctx.navigate(Page::Settings);
        ctx.state.settings_section = if st.ty == SettingType::Key {
            section_by_name("Keybinds")
        } else if in_advanced(&st) {
            section_by_name("Advanced")
        } else {
            section_for_group(&st.group)
        };
        if st.group == "Theme editor" {
            ctx.settings.set_key(ctx.host, "ui.theme", themes().len() as f64);
        }
    }
    if st.advanced {
        ctx.state.show_advanced = true;
    }
    ctx.state.focus_setting = key.to_string();
    ctx.state.focus_at = ctx.ui.time;
}

/// The settings of a group that its card shows: the advanced ones, or the others.
fn of_group(ctx: &Ctx<'_>, group: &str, advanced: bool) -> Vec<usize> {
    let shown = |st: &Setting| {
        st.group == group
            && in_advanced(st) == advanced
            && !matches!(st.key.as_str(), "ui.theme" | "ui.accent" | OWN_SERVERS)
            && !st.key.starts_with("checks.")
    };
    (0..ctx.settings.all().len()).filter(|&i| shown(ctx.settings.get(i))).collect()
}

/// Draws a card with these settings; returns its height, 0 without any.
fn rows_card(ctx: &mut Ctx<'_>, title: &str, note: &str, rows: &[usize], x: f32, y: f32, w: f32) -> f32 {
    if rows.is_empty() {
        return 0.0;
    }
    let rows_h: f32 = rows.iter().map(|&i| setting_row_height(ctx.ui, ctx.settings, i, w - 34.0)).sum();
    let c = Rect::new(x, y, w, 52.0 + rows_h);
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, &title.to_ascii_uppercase(), note);
    let mut gy = c.y + 44.0;
    for &i in rows {
        gy += setting_row(ctx.ui, ctx.settings, ctx.host, i, c.x + 12.0, gy, c.w - 34.0).0;
    }
    c.h + 14.0
}

fn group_card(ctx: &mut Ctx<'_>, g: &str, x: f32, y: f32, w: f32) -> f32 {
    let rows = of_group(ctx, g, false);
    rows_card(ctx, g, "", &rows, x, y, w)
}

/// The advanced settings of every group, one card each, in the order they are declared.
fn advanced(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let all: Vec<usize> = (0..ctx.settings.all().len()).filter(|&i| in_advanced(ctx.settings.get(i))).collect();
    let mut groups: Vec<String> = Vec::new();
    for &i in &all {
        let g = &ctx.settings.get(i).group;
        if !groups.contains(g) {
            groups.push(g.clone());
        }
    }
    let mut h = 0f32;
    for g in &groups {
        let note = if g == "Hit attribution" { "who hit whom: KillAura, Reach and Velocity use it" } else { "" };
        let rows = of_group(ctx, g, true);
        h += rows_card(ctx, g, note, &rows, x, y + h, w);
    }
    if all.iter().any(|&i| !ctx.settings.get(i).is_default()) {
        let bw = button_width(ctx.ui, "Reset all advanced settings", true);
        let rc = Rect::new(x + 4.0, y + h, bw, 30.0);
        let id = hash_id("reset-advanced");
        if button(ctx.ui, id, rc, "Reset all advanced settings", ButtonKind::Ghost, Some(Icon::Reset)) {
            for &i in &all {
                ctx.settings.reset(ctx.host, i);
            }
        }
        h += 44.0;
    }
    h
}

fn hue_of(c: Color) -> f32 {
    let mx = maxf(maxf(c.r, c.g), c.b);
    let mn = minf(minf(c.r, c.g), c.b);
    let d = mx - mn;
    if d < 1e-4 {
        return 220.0;
    }
    let mut h = if mx == c.r {
        ((c.g - c.b) / d) % 6.0
    } else if mx == c.g {
        (c.b - c.r) / d + 2.0
    } else {
        (c.r - c.g) / d + 4.0
    };
    h *= 60.0;
    if h < 0.0 { h + 360.0 } else { h }
}

fn theme_tile(ctx: &mut Ctx<'_>, th: &Theme, rc: Rect, sel: bool, id: Id) -> bool {
    let ui = &mut *ctx.ui;
    let cur = ui.th();
    let (clicked, h, _) = ui.pressable(id, &rc);
    let hv = ui.anim(
        mix_id(id, 1),
        if sel {
            1.0
        } else if h {
            0.5
        } else {
            0.0
        },
        motion::HOVER,
    );
    ui.r.shadow(rc, 12.0, 14.0, Color::new(0.0, 0.0, 0.0, 0.25 * hv), 4.0, 0.0);
    ui.r.round_rect_gradient(rc, 12.0, th.window_top, th.window_bottom);
    let mut mini = rc.inset(10.0);
    mini.h = 62.0;
    let rail_r = Rect::new(mini.x, mini.y, 20.0, mini.h);
    ui.r.round_rect(rail_r, 6.0, if th.rail.a > 0.0 { th.rail.with_alpha(1.0) } else { th.surface });
    for k in 0..3 {
        ui.r.round_rect(
            Rect::new(rail_r.x + 5.0, rail_r.y + 8.0 + k as f32 * 11.0, 10.0, 4.0),
            2.0,
            if k == 0 { th.accent } else { th.text_faint },
        );
    }
    let card1 = Rect::new(rail_r.r() + 6.0, mini.y, mini.w - 26.0, 26.0);
    ui.r.round_rect(card1, 6.0, th.surface);
    ui.r.round_rect_stroke(card1, 6.0, 1.0, th.border);
    let room_for_ring = card1.w >= 64.0;
    let text_room = card1.w - 16.0 - if room_for_ring { 22.0 } else { 0.0 };
    ui.r.round_rect(Rect::new(card1.x + 8.0, card1.y + 7.0, minf(30.0, text_room * 0.6), 4.0), 2.0, th.text);
    ui.r.round_rect(Rect::new(card1.x + 8.0, card1.y + 15.0, minf(46.0, text_room), 4.0), 2.0, th.text_faint);
    if room_for_ring {
        ui.r.arc(card1.r() - 12.0, card1.cy(), 6.0, 2.0, 0.0, 4.0, th.severity(80.0), true);
    }
    let card2 = Rect::new(rail_r.r() + 6.0, card1.b() + 6.0, mini.w - 26.0, 30.0);
    ui.r.round_rect(card2, 6.0, th.surface);
    ui.r.round_rect_stroke(card2, 6.0, 1.0, th.border);
    let spark: Vec<Point> = (0..8)
        .map(|k| {
            pt(
                card2.x + 8.0 + k as f32 * (card2.w - 16.0) / 7.0,
                card2.b() - 8.0 - (k % 3) as f32 * 4.0 - k as f32 * 1.1,
            )
        })
        .collect();
    ui.r.polyline(&spark, 1.4, th.accent, false);
    txt(ui, ty::BODY_STRONG, rc.x + 12.0, rc.b() - 54.0, th.name, th.text);
    ui.fonts.draw_wrapped(
        &mut ui.r,
        &ty::CAPTION,
        rc.x + 12.0,
        rc.b() - 36.0,
        rc.w - 20.0,
        th.description,
        th.text_muted,
        0.0,
        2,
    );
    ui.r.round_rect_stroke(
        rc,
        12.0,
        if sel { 2.0 } else { 1.0 },
        if sel { cur.accent } else { th.border_strong.mix(&cur.accent.with_alpha(0.5), hv * 0.5) },
    );
    if sel {
        ui.r.circle(rc.r() - 16.0, rc.y + 16.0, 9.0, cur.accent);
        draw_icon(&mut ui.r, Icon::Check, rc.r() - 23.0, rc.y + 9.0, 14.0, cur.text_on_accent, 2.0);
    }
    clicked
}

fn appearance(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let cur = ctx.ui.th();
    let theme_i = ctx.settings.index_of("ui.theme");
    let accent_i = ctx.settings.index_of("ui.accent");
    let all = themes();
    let custom_index = all.len() as i32;
    let theme_v = theme_i.map_or(0, |i| ctx.settings.get(i).i());
    let is_custom = theme_v == custom_index;
    let gap = 12.0f32;
    // Where five are too narrow for what they say, four.
    let cols = if (w - 36.0 - gap * 4.0) / 5.0 < 100.0 { 4 } else { 5 };
    let cw = (w - 36.0 - gap * (cols - 1) as f32) / cols as f32;
    let ch = 136.0f32;
    let tiles = custom_index + 1;
    let rows = (tiles + cols - 1) / cols;
    let accent_h = if is_custom { 0.0 } else { 52.0 };
    let card_h = 46.0 + rows as f32 * ch + (rows - 1) as f32 * gap + 22.0 + accent_h;
    card(ctx.ui, Rect::new(x, y, w, card_h), false, -1.0);
    section_header(ctx.ui, x + 22.0, y + 16.0, "THEME", "");
    let fval = |ctx: &Ctx<'_>, k: &str, d: f32| ctx.settings.find(k).map_or(d, Setting::f);
    for i in 0..tiles {
        let rc =
            Rect::new(x + 18.0 + (cw + gap) * (i % cols) as f32, y + 42.0 + (ch + gap) * (i / cols) as f32, cw, ch);
        if i < custom_index {
            let th = all[i as usize];
            if theme_tile(ctx, &th, rc, theme_v == i, hash_id_seed(th.name, 31337)) {
                if let Some(ti) = theme_i {
                    ctx.settings.set(ctx.host, ti, f64::from(i));
                }
            }
        } else {
            let d = CustomTheme::default();
            let preview = CustomTheme {
                base: ctx.settings.find("ui.custom.base").map_or(0, Setting::i),
                hue: fval(ctx, "ui.custom.hue", d.hue),
                tint: fval(ctx, "ui.custom.tint", d.tint),
                contrast: fval(ctx, "ui.custom.contrast", d.contrast),
                radius: fval(ctx, "ui.custom.radius", d.radius),
                glow: fval(ctx, "ui.custom.glow", d.glow),
            };
            let th = derive_custom_theme(&preview);
            if theme_tile(ctx, &th, rc, is_custom, hash_id("custom-theme-tile")) && !is_custom {
                ctx.settings.set_key(ctx.host, "ui.custom.base", f64::from(theme_v.min(custom_index - 1)));
                ctx.settings.set_key(ctx.host, "ui.custom.hue", f64::from(hue_of(cur.accent).round()));
                if let Some(ti) = theme_i {
                    ctx.settings.set(ctx.host, ti, f64::from(custom_index));
                }
            }
        }
    }
    let yy = y + 42.0 + rows as f32 * ch + (rows - 1) as f32 * gap + 22.0;
    if !is_custom {
        let ui = &mut *ctx.ui;
        txt(ui, ty::BODY_STRONG, x + 28.0, yy, "Accent", cur.text);
        let tip = accent_i.map(|i| ctx.settings.get(i).tooltip.clone()).unwrap_or_default();
        let aw = tw(ui, ty::BODY_STRONG, "Accent");
        info_icon(ui, hash_id("accent-info"), x + 28.0 + aw + 7.0, yy + 0.5, tip);
        let mut sx = x + 160.0;
        let acc = accent_choices();
        let theme_now = theme_i.map_or(0, |i| ctx.settings.get(i).i());
        for (i, (aname, acolor)) in acc.iter().enumerate() {
            let sw = Rect::new(sx, yy - 6.0, 30.0, 30.0);
            let id = hash_id_seed(aname, 4545);
            let (clicked, h, _) = ctx.ui.pressable(id, &sw);
            if clicked {
                if let Some(ai) = accent_i {
                    ctx.settings.set(ctx.host, ai, i as f64);
                }
            }
            let sel = accent_i.is_some_and(|ai| ctx.settings.get(ai).i() == i as i32);
            let ui = &mut *ctx.ui;
            let c = if i == 0 { all[theme_now.min(custom_index - 1) as usize].accent } else { *acolor };
            let grow = ui.spring_to(
                mix_id(id, 1),
                if sel {
                    1.0
                } else if h {
                    0.5
                } else {
                    0.0
                },
                motion::GROW.stiffness,
                motion::GROW.damping,
            );
            if sel {
                ui.r.ring(sw.cx(), sw.cy(), 14.0 + 2.0 * grow, 2.0, c);
            }
            ui.r.circle(sw.cx(), sw.cy(), 9.0 + 1.5 * grow, c);
            if i == 0 {
                ui.r.ring(sw.cx(), sw.cy(), 9.0, 1.5, cur.text.alpha(0.5));
            }
            ui.tooltip(mix_id(id, 2), &sw, aname.to_string());
            sx += 42.0;
        }
    }
    let mut total = card_h + 14.0;
    if is_custom {
        let ed_y = y + total;
        let h = group_card(ctx, "Theme editor", x, ed_y, w);
        let spec = Rect::new(x + w - 272.0, ed_y + 44.0 + 54.0 + 27.0 + 9.0, 164.0, 3.0);
        for i in 0..36 {
            ctx.ui.r.rect(
                Rect::new(spec.x + spec.w * i as f32 / 36.0, spec.y, spec.w / 36.0 + 0.5, spec.h),
                hsv(i as f32 * 10.0, 0.55, 1.0),
            );
        }
        total += h;
    }
    total
}

fn data_actions(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) {
    let t = ctx.ui.th();
    let c = Rect::new(x, y, w, 142.0);
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "LOCATION & ACTIONS", "");
    let dir = host::data_directory(ctx.host);
    let ui = &mut *ctx.ui;
    txt(
        ui,
        ty::SMALL,
        c.x + 22.0,
        c.y + 44.0,
        "Vigil keeps its configuration, player history, session journals and logs in",
        t.text_muted,
    );
    txta(ui, ty::MONO, c.x + 22.0, c.y + 63.0, &dir, t.text, Align::Left, c.w - 80.0);
    if icon_button(
        ui,
        hash_id("copy-dir"),
        Rect::new(c.r() - 50.0, c.y + 56.0, 28.0, 28.0),
        Icon::Copy,
        "Copy path",
        false,
    ) {
        vigil_ui::sys::copy_to_clipboard(dir.as_bytes());
    }
    let b1 = button_width(ui, "Open data folder", true);
    if button(
        ui,
        hash_id("open-folder"),
        Rect::new(c.x + 22.0, c.y + 94.0, b1, 34.0),
        "Open data folder",
        ButtonKind::Secondary,
        Some(Icon::Folder),
    ) {
        host::open_folder(ctx.host, &dir);
    }
    let ui = &mut *ctx.ui;
    let b2 = button_width(ui, "Start a new session", true);
    let armed = *ui.value(hash_id("new-session-armed"), -100.0);
    let is_armed = ui.time - f64::from(armed) < 3.0;
    if button(
        ui,
        hash_id("new-session"),
        Rect::new(c.x + 34.0 + b1, c.y + 94.0, b2 + if is_armed { 30.0 } else { 0.0 }, 34.0),
        if is_armed { "Confirm new session" } else { "Start a new session" },
        if is_armed { ButtonKind::Danger } else { ButtonKind::Ghost },
        Some(Icon::Reset),
    ) {
        if is_armed {
            host::new_session(ctx.host);
            *ctx.ui.value(hash_id("new-session-armed"), -100.0) = -100.0;
        } else {
            let now = ctx.ui.time as f32;
            *ctx.ui.value(hash_id("new-session-armed"), -100.0) = now;
        }
    }
}

fn records_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let marks = ctx.e.marks();
    let c = Rect::new(x, y, w, 150.0);
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "YOUR RECORDS", "history/marks.json \u{b7} profiles/");
    let confirmed = marks.confirmed_count();
    let watched = marks.watched_count() - confirmed;
    let exempt = marks.exempt_count();
    let saved = ctx.records.store().list().len();
    let ui = &mut *ctx.ui;
    txt(
        ui,
        ty::BODY,
        c.x + 22.0,
        c.y + 45.0,
        &format!(
            "{confirmed} confirmed \u{b7} {watched} watching \u{b7} {exempt} exempt \u{b7} {saved} saved profiles"
        ),
        t.text,
    );
    let sub = if marks.read_only() {
        format!("{}.", s(marks.load_note()))
    } else {
        "Your decisions and saved investigations, stored only on this computer. Checks never read them.".to_string()
    };
    txta(
        ui,
        ty::SMALL,
        c.x + 22.0,
        c.y + 70.0,
        &sub,
        if marks.read_only() { t.sev_notice } else { t.text_muted },
        Align::Left,
        c.w - 44.0,
    );
    let b1 = button_width(ui, "Manage in Records", true);
    if button(
        ui,
        hash_id("marks-review"),
        Rect::new(c.x + 22.0, c.y + 100.0, b1, 34.0),
        "Manage in Records",
        ButtonKind::Secondary,
        Some(Icon::Records),
    ) {
        ctx.navigate(Page::Records);
    }
    let ui = &mut *ctx.ui;
    let all = marks.all();
    let armed = *ui.value(hash_id("marks-clear-armed"), -100.0);
    let is_armed = ui.time - f64::from(armed) < 3.0;
    let lbl =
        if is_armed { format!("Click again to clear {} marks", all.len()) } else { "Clear all marks".to_string() };
    if !all.is_empty() {
        let bw = button_width(ui, &lbl, true);
        if button(
            ui,
            hash_id("marks-clear"),
            Rect::new(c.x + 34.0 + b1, c.y + 100.0, bw, 34.0),
            &lbl,
            if is_armed { ButtonKind::Danger } else { ButtonKind::Ghost },
            Some(Icon::Reset),
        ) {
            if is_armed {
                for m in &all {
                    ctx.edits.push(MarkEdit::Remove { key: m.key.clone() });
                }
                *ctx.ui.value(hash_id("marks-clear-armed"), -100.0) = -100.0;
            } else {
                let now = ctx.ui.time as f32;
                *ctx.ui.value(hash_id("marks-clear-armed"), -100.0) = now;
            }
        }
    }
    c.h + 14.0
}

fn exempt_players_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let exempt = ctx.e.marks().search(b"", MarkKind::Exempt as i32);
    let c = Rect::new(x, y, w, 132.0);
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "EXEMPT PLAYERS", "listed, never judged");
    let mut names = String::new();
    for (i, m) in exempt.iter().take(5).enumerate() {
        if i > 0 {
            names += ", ";
        }
        names += &s(&m.name);
    }
    if exempt.len() > 5 {
        names += &format!(" and {} more", exempt.len() - 5);
    }
    let ui = &mut *ctx.ui;
    txta(
        ui,
        ty::BODY,
        c.x + 22.0,
        c.y + 44.0,
        if exempt.is_empty() { "Nobody is exempt." } else { &names },
        if exempt.is_empty() { t.text_muted } else { t.text },
        Align::Left,
        c.w - 44.0,
    );
    txta(
        ui,
        ty::SMALL,
        c.x + 22.0,
        c.y + 66.0,
        "For friends and party members: listed, but no evidence, alerts or highlight.",
        t.text_muted,
        Align::Left,
        c.w - 44.0,
    );
    let lbl = if exempt.is_empty() { "Exempt a player" } else { "Manage exemptions" };
    let bw = button_width(ui, lbl, true);
    if button(
        ui,
        hash_id("exempt-manage"),
        Rect::new(c.x + 22.0, c.y + 88.0, bw, 32.0),
        lbl,
        ButtonKind::Secondary,
        Some(Icon::Exempt),
    ) {
        ctx.open_record(&[], 2);
        if exempt.is_empty() {
            ctx.state.add_open = true;
            ctx.ui.focus = hash_id("picker-field");
            ctx.ui.kb_focus = ctx.ui.focus;
        }
    }
    c.h + 14.0
}

fn draft_of(p: &Profile, number: u64) -> ServerDraft {
    ServerDraft {
        name: p.name.clone(),
        kind: i32::from(p.kind != Kind::Smp),
        combat: match p.combat {
            Combat::Automatic => 0,
            Combat::OneEight => 1,
            Combat::Modern => 2,
        },
        addresses: p.addresses.join(", "),
        number,
    }
}

/// What a draft still needs before Vigil can use it.
fn needs(drafts: &[ServerDraft], i: usize) -> Option<&'static str> {
    let name = drafts[i].name.trim();
    if name.is_empty() {
        Some("Give it a name.")
    } else if drafts[..i].iter().any(|d| d.name.trim() == name) {
        Some("Another one has this name already.")
    } else if servers::addresses(drafts[i].addresses.as_bytes()).is_empty() {
        Some("Add its address, for example play.example.net.")
    } else {
        None
    }
}

/// The profiles as they are kept. (One without an address stays: somebody is still typing it.)
fn text_of(drafts: &[ServerDraft]) -> String {
    let mut own: Vec<Profile> = Vec::new();
    for d in drafts {
        let name = d.name.trim().to_string();
        if name.is_empty() || own.iter().any(|p| p.name == name) {
            continue;
        }
        own.push(Profile {
            name,
            kind: if d.kind == 0 { Kind::Smp } else { Kind::Pvp },
            combat: [Combat::Automatic, Combat::OneEight, Combat::Modern][d.combat.clamp(0, 2) as usize],
            addresses: servers::addresses(d.addresses.as_bytes()),
        });
    }
    s(&servers::to_text(&own)).into_owned()
}

/// The server profiles that the user makes: a name, an SMP or a server for PvP, how people fight there, and the addresses.
fn own_servers_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let Some(kept) = ctx.settings.find(OWN_SERVERS).map(|st| st.text.clone()) else { return 0.0 };
    if ctx.state.own_servers_text != kept {
        let own = servers::from_text(kept.as_bytes());
        ctx.state.own_servers = own.iter().enumerate().map(|(i, p)| draft_of(p, i as u64)).collect();
        ctx.state.own_servers_text = kept;
    }
    let t = ctx.ui.th();
    // (1.8.9 has only its own way to fight.)
    let has_combat = ctx.settings.find("combat.rules").is_some();
    let mut drafts = std::mem::take(&mut ctx.state.own_servers);
    let missing: Vec<_> = (0..drafts.len()).map(|i| needs(&drafts, i)).collect();
    let height = |m: &Option<&str>| if m.is_some() { 110.0 } else { 90.0 };
    let c = Rect::new(x, y, w, 118.0 + missing.iter().map(height).sum::<f32>());
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "YOUR SERVER PROFILES", "asked before the lists above");
    let (left, inner) = (c.x + 22.0, c.w - 44.0);
    let mut yy = c.y + 44.0;
    let (mut edited, mut gone) = (false, None);
    for (i, d) in drafts.iter_mut().enumerate() {
        let ui = &mut *ctx.ui;
        let id = |part: &str| hash_id_seed(part, d.number);
        let (kinds_w, combat_w) = (130.0, if has_combat { 230.0 } else { 0.0 });
        let right = left + inner - 32.0;
        let combat_x = right - combat_w - if has_combat { 10.0 } else { 0.0 };
        let kinds_x = combat_x - kinds_w - 10.0;
        let name = Rect::new(left, yy, kinds_x - left - 10.0, 30.0);
        edited |=
            text_field(ui, id("server-name"), name, &mut d.name, "Name, for example My SMP", Icon::Edit, false, 40);
        let kinds = ["SMP".to_string(), "PvP".to_string()];
        edited |= segmented(ui, id("server-kind"), Rect::new(kinds_x, yy, kinds_w, 30.0), &kinds, &mut d.kind);
        if has_combat {
            let ways = ["Automatic", "1.8", "Modern"].map(String::from);
            edited |= segmented(ui, id("server-combat"), Rect::new(combat_x, yy, combat_w, 30.0), &ways, &mut d.combat);
        }
        let bin = Rect::new(right + 2.0, yy, 30.0, 30.0);
        if icon_button(ui, id("server-remove"), bin, Icon::Trash, "Remove this profile", false) {
            gone = Some(i);
        }
        let addresses = Rect::new(left, yy + 38.0, inner - 32.0, 30.0);
        let hint = "Addresses, with commas between them";
        edited |= text_field(ui, id("server-addresses"), addresses, &mut d.addresses, hint, Icon::Globe, false, 1000);
        if let Some(what) = missing[i] {
            let tone = if t.light { t.sev_notice.darker(0.2) } else { t.sev_notice };
            draw_icon(&mut ui.r, Icon::Warning, left, yy + 75.0, 14.0, t.sev_notice, 1.5);
            txta(ui, ty::SMALL, left + 20.0, yy + 74.0, what, tone, Align::Left, inner - 60.0);
        }
        yy += height(&missing[i]);
    }
    if let Some(i) = gone {
        drafts.remove(i);
        (ctx.ui.focus, ctx.ui.kb_focus) = (0, 0);
        edited = true;
    }
    let about = "An SMP is watched as soon as you join, a PvP server from the first hit on.";
    txta(ctx.ui, ty::SMALL, left, yy, about, t.text_muted, Align::Left, inner);
    let lbl = "Add a server profile";
    let bw = button_width(ctx.ui, lbl, true);
    let add = Rect::new(left, yy + 26.0, bw, 32.0);
    if button(ctx.ui, hash_id("server-add"), add, lbl, ButtonKind::Secondary, Some(Icon::Plus)) {
        let number = drafts.iter().map(|d| d.number + 1).max().unwrap_or(0);
        drafts.push(ServerDraft { number, ..ServerDraft::default() });
        ctx.ui.focus = hash_id_seed("server-name", number);
        ctx.ui.kb_focus = ctx.ui.focus;
    }
    if edited {
        let text = text_of(&drafts);
        if let (true, Some(i)) = (text != ctx.state.own_servers_text, ctx.settings.index_of(OWN_SERVERS)) {
            ctx.settings.set_text(ctx.host, i, &text);
            ctx.state.own_servers_text = text;
        }
    }
    ctx.state.own_servers = drafts;
    c.h + 14.0
}

fn keybinds(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let keys: Vec<usize> =
        (0..ctx.settings.all().len()).filter(|&i| ctx.settings.get(i).ty == SettingType::Key).collect();
    let rows_h: f32 = keys.iter().map(|&i| setting_row_height(ctx.ui, ctx.settings, i, w - 34.0)).sum();
    let c = Rect::new(x, y, w, 52.0 + rows_h + 44.0);
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "BINDINGS", "");
    let mut gy = c.y + 44.0;
    for &i in &keys {
        gy += setting_row(ctx.ui, ctx.settings, ctx.host, i, c.x + 12.0, gy, c.w - 34.0).0;
    }
    let any_modified = keys.iter().any(|&i| !ctx.settings.get(i).is_default());
    if any_modified {
        let bw = button_width(ctx.ui, "Reset all keybinds", true);
        if button(
            ctx.ui,
            hash_id("reset-keys"),
            Rect::new(c.x + 16.0, gy + 4.0, bw, 30.0),
            "Reset all keybinds",
            ButtonKind::Ghost,
            Some(Icon::Reset),
        ) {
            for &i in &keys {
                ctx.settings.reset(ctx.host, i);
            }
        }
    } else {
        txt(ctx.ui, ty::CAPTION, c.x + 22.0, gy + 12.0, "All bindings are at their defaults.", t.text_faint);
    }
    let total = c.h + 14.0;
    let shortcuts: [(&str, &str); 12] = [
        ("Ctrl K  or  /", "Search everything"),
        ("Ctrl 1 \u{2026} 7", "Go to a page"),
        ("Tab  \u{b7}  Shift Tab", "Move between controls"),
        ("Enter  \u{b7}  Space", "Activate the focused control"),
        ("\u{2190} \u{2192}  \u{b7}  Shift", "Adjust a slider or choice (Shift: 10 steps)"),
        ("\u{2191} \u{2193}", "Move through player and record lists"),
        ("Enter on a slider", "Type an exact value"),
        ("Backspace", "Back"),
        ("Esc", "Close the innermost layer, then Vigil"),
        ("/vigil", "Open Vigil from chat"),
        ("/vigil <player>", "Investigate a player"),
        ("/vigil reset", "Start a new session"),
    ];
    let sh = 52.0 + 30.0 * shortcuts.len() as f32;
    let sc = Rect::new(x, y + total, w, sh);
    let ui = &mut *ctx.ui;
    card(ui, sc, false, -1.0);
    section_header(ui, sc.x + 22.0, sc.y + 18.0, "BUILT-IN SHORTCUTS", "not rebindable");
    let mut sy = sc.y + 46.0;
    for (k, what) in shortcuts {
        let kw = keycap_width(ui, k);
        keycap(ui, Rect::new(sc.x + 22.0, sy - 2.0, kw, 22.0), k);
        txt(ui, ty::SMALL, sc.x + 40.0 + maxf(kw, 120.0), sy + 1.0, what, t.text_muted);
        sy += 30.0;
    }
    total + sh + 14.0
}

fn about(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) {
    let t = ctx.ui.th();
    let ui = &mut *ctx.ui;
    if t.glow > 0.0 {
        ui.r.circle(x + 44.0, y + 38.0, 44.0, t.accent.with_alpha(0.08 * t.glow));
    }
    draw_logo(&mut ui.r, x + 10.0, y + 6.0, 68.0, t.text, t.accent);
    txt(ui, ty::HERO, x + 100.0, y + 4.0, "Vigil", t.text);
    txt(
        ui,
        ty::BODY,
        x + 102.0,
        y + 48.0,
        &format!("Cheat detection and player analysis \u{b7} version {}", ctx.version),
        t.text_muted,
    );
    let mut yy = y + 104.0;
    let bw = button_width(ui, "Replay the introduction", true);
    if button(
        ui,
        hash_id("replay-intro"),
        Rect::new(x + 10.0, yy, bw, 34.0),
        "Replay the introduction",
        ButtonKind::Secondary,
        Some(Icon::Play),
    ) {
        onboarding::repeat(ctx);
    }
    if let Some(news) = new_version::get() {
        let ui = &mut *ctx.ui;
        let version = &news.version;
        let (label, note) = match &news.how {
            How::ByHand => (format!("Get version {version}"), String::new()),
            How::Fetch => (format!("Update to {version}"), String::new()),
            How::Fetching => (String::new(), format!("Getting version {version}\u{2026}")),
            How::Failed(why) => (format!("Try again: {version}"), format!("It could not be fetched: {why}.")),
            How::Ready => (String::new(), format!("Version {version} is ready. It starts with your next game.")),
            How::DidNotWork => (
                format!("Try {version} again"),
                format!(
                    "The game crashed or was stopped twice with version {version}, so Vigil went back to {}.",
                    ctx.version
                ),
            ),
        };
        if !label.is_empty() {
            let at = Rect::new(x + 20.0 + bw, yy, button_width(ui, &label, true), 34.0);
            if button(ui, hash_id("new-version"), at, &label, ButtonKind::Primary, Some(Icon::ArrowRight)) {
                if news.how == How::ByHand {
                    host::open_folder(ctx.host, &new_version::page(version));
                } else {
                    new_version::ask();
                }
            }
        }
        if !note.is_empty() {
            let ui = &mut *ctx.ui;
            yy += 46.0;
            yy += ui.fonts.draw_wrapped(&mut ui.r, &ty::BODY, x + 10.0, yy, w - 20.0, &note, t.text, 5.0, 0) - 40.0;
        }
    }
    yy += 54.0;
    let paras = [
        "Vigil observes the players around you, measures their behavior against what vanilla Minecraft allows, and reports only what it can explain. Every detection is backed by recorded evidence with the measured values, the limits they were compared against and the reasoning that connects them.",
        "Vigil has no analytics, telemetry or usage tracking and never reports anyone on its own. It contacts the network for the identity tools you enable (Mojang's public profile service and, with your key, Bordic; only for nicked players), and GitHub for what is switched on under Data.",
        "Typography: Inter, by Rasmus Andersson and the Inter Project Authors, used under the SIL Open Font License 1.1.",
    ];
    let ui = &mut *ctx.ui;
    for p in paras {
        yy += ui.fonts.draw_wrapped(&mut ui.r, &ty::BODY, x + 10.0, yy, w - 20.0, p, t.text_muted, 5.0, 0) + 14.0;
    }
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let t = ctx.ui.th();
    let top = page_header(ctx.ui, area, "Settings", page_purpose(Page::Settings));
    let nav = Rect::new(area.x, top, 212.0, area.b() - top);
    ctx.state.settings_section = clampi(ctx.state.settings_section, 0, SECTIONS.len() as i32 - 1);

    let item_h = 36.0f32;
    let ind = ctx.ui.spring_to(
        hash_id("set-ind"),
        nav.y + ctx.state.settings_section as f32 * (item_h + 2.0),
        motion::INDICATOR.stiffness,
        motion::INDICATOR.damping,
    );
    ctx.ui.r.round_rect(Rect::new(nav.x, ind, nav.w, item_h), 10.0, t.accent_soft());
    for (i, sec) in SECTIONS.iter().enumerate() {
        let rc = Rect::new(nav.x, nav.y + i as f32 * (item_h + 2.0), nav.w, item_h);
        let id = hash_id_seed(sec.name, 1212);
        let ui = &mut *ctx.ui;
        let (clicked, h, _) = ui.pressable(id, &rc);
        if clicked {
            ctx.state.settings_section = i as i32;
        }
        let sel = ctx.state.settings_section == i as i32;
        if h && !sel {
            ui.r.round_rect(rc, 10.0, t.surface_hover.alpha(0.7));
        }
        draw_icon(
            &mut ui.r,
            sec.icon,
            rc.x + 12.0,
            rc.cy() - 8.0,
            16.0,
            if sel { t.accent } else { t.text_muted },
            1.6,
        );
        let l = lh(ui, ty::BODY_STRONG);
        txt(ui, ty::BODY_STRONG, rc.x + 38.0, rc.cy() - l * 0.5, sec.name, if sel { t.text } else { t.text_muted });
    }

    let sec = &SECTIONS[ctx.state.settings_section as usize];
    let panel = Rect::new(nav.r() + 16.0, top, area.r() - nav.r() - 16.0, area.b() - top);
    let sid = hash_id_seed("settings-scroll", ctx.state.settings_section as u64);
    let off = begin_scroll(ctx.ui, sid, panel);
    let mut y = panel.y + off;
    let w = panel.w - 8.0;
    let name = sec.name;

    if name == "About" {
        let c = Rect::new(panel.x, y, w, 470.0);
        card(ctx.ui, c, false, -1.0);
        about(ctx, c.x + 18.0, c.y + 22.0, c.w - 36.0);
        y += c.h;
        end_scroll(ctx.ui, sid, panel, y - (panel.y + off));
        return;
    }

    txt(ctx.ui, ty::TITLE, panel.x + 4.0, y, sec.name, t.text);
    let ui = &mut *ctx.ui;
    let more = lh(ui, ty::SMALL) + 2.0;
    y +=
        ui.fonts.draw_wrapped(&mut ui.r, &ty::SMALL, panel.x + 4.0, y + 24.0, w - 4.0, sec.blurb, t.text_muted, 2.0, 0);
    y += 56.0 - more;

    if name == "Appearance" {
        y += appearance(ctx, panel.x, y, w);
    }
    if name == "Keybinds" {
        y += keybinds(ctx, panel.x, y, w);
    }
    if name == "Exemptions" {
        y += exempt_players_card(ctx, panel.x, y, w);
    }
    for g in sec.groups {
        y += group_card(ctx, g, panel.x, y, w);
        if *g == "Your servers" {
            y += own_servers_card(ctx, panel.x, y, w);
        }
    }
    if name == "Advanced" {
        y += advanced(ctx, panel.x, y, w);
    }
    if name == "Data" {
        y += records_card(ctx, panel.x, y, w);
        data_actions(ctx, panel.x, y, w);
        y += 156.0;
    }
    scroll_to_flash(ctx.ui, sid, panel, panel.y + off);
    end_scroll(ctx.ui, sid, panel, y - (panel.y + off));
}
