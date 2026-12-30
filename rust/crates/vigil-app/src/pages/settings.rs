//! Everything outside individual checks and utilities, in tabs under a few headings: what is watched, how the user is told,
//! the menu itself, and what is kept.

use vigil_detection::marks::MarkKind;
use vigil_ui::anim::motion;
use vigil_ui::cpp::{clampi, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::Rect;
use vigil_ui::icons::{Icon, draw_icon, draw_logo};
use vigil_ui::sound::Sound;
use vigil_ui::theme::themes;
use vigil_ui::widgets::{
    ButtonKind, begin_scroll, button, button_width, card, empty_state, end_scroll, hash_id, hash_id_seed, icon_button,
    keycap, keycap_width, scroll_to_flash, section_header, segmented, slider, text_field, toggle,
};

use crate::common::{page_header, page_purpose};
use crate::host;
use crate::new_version::{self, How};
use crate::onboarding;
use crate::overlay_editor;
use crate::pages::{appearance, servers};
use crate::rows::{setting_row, setting_row_height};
use crate::settings::{Setting, SettingType};
use crate::state::{Ctx, MarkEdit, Page, lh, preview, s, txt, txta};

struct Section {
    /// What the tabs from this one on are about.
    over: Option<&'static str>,
    name: &'static str,
    icon: Icon,
    groups: &'static [&'static str],
    blurb: &'static str,
}

const SECTIONS: [Section; 18] = [
    Section {
        over: Some("DETECTION"),
        name: "General",
        icon: Icon::Pulse,
        groups: &["Monitoring", "Where checks run", "Start"],
        blurb: "When and where Vigil watches.",
    },
    Section {
        over: None,
        name: "Servers",
        icon: Icon::Globe,
        groups: &["Your servers"],
        blurb: "Servers other than Hypixel that Vigil watches on.",
    },
    Section {
        over: None,
        name: "Players",
        icon: Icon::Players,
        groups: &["Who is analyzed"],
        blurb: "Whom Vigil judges.",
    },
    Section {
        over: Some("ALERTS"),
        name: "Alerts",
        icon: Icon::Bell,
        groups: &["Alerts"],
        blurb: "What you are told, and how.",
    },
    Section {
        over: None,
        name: "On screen",
        icon: Icon::Layers,
        groups: &["On screen"],
        blurb: "Notifications over the game.",
    },
    Section {
        over: None,
        name: "Suspect Highlight",
        icon: Icon::Target,
        groups: &["Suspect Highlight"],
        blurb: "Outlines around suspicious players.",
    },
    Section {
        over: None,
        name: "Sounds",
        icon: Icon::Bolt,
        groups: &["Sounds"],
        blurb: "One pack for touches, another for alerts.",
    },
    Section {
        over: Some("MENU"),
        name: "Appearance",
        icon: Icon::Palette,
        groups: &["Appearance"],
        blurb: "Themes, or one of your own.",
    },
    Section {
        over: None,
        name: "Accessibility",
        icon: Icon::Accessibility,
        groups: &["Accessibility"],
        blurb: "Motion, contrast, and keyboard focus.",
    },
    Section {
        over: None,
        name: "Keybinds",
        icon: Icon::Keyboard,
        groups: &[],
        blurb: "Click a key, then press the new one.",
    },
    Section {
        over: Some("DATA"),
        name: "Replays",
        icon: Icon::Play,
        groups: &["Replays"],
        blurb: "What is kept to watch again.",
    },
    Section {
        over: None,
        name: "Data",
        icon: Icon::Database,
        groups: &["Data"],
        blurb: "What Vigil keeps on this computer.",
    },
    Section {
        over: None,
        name: "Storage",
        icon: Icon::Folder,
        groups: &["Storage"],
        blurb: "Where large files go. Paste a folder, for example on another drive.",
    },
    Section {
        over: None,
        name: "Check recordings",
        icon: Icon::Clock,
        groups: &["Check recordings"],
        blurb: "What the checks see, to find out why they missed somebody or were wrong. Start one on the Help page.",
    },
    Section {
        over: Some("MORE"),
        name: "Discord",
        icon: Icon::Chat,
        groups: &["Discord"],
        blurb: "What your Discord profile shows.",
    },
    Section {
        over: None,
        name: "Updates",
        icon: Icon::Plug,
        groups: &["Updates"],
        blurb: "What Vigil asks GitHub for.",
    },
    Section {
        over: None,
        name: "Advanced",
        icon: Icon::Settings,
        groups: &[],
        blurb: "Fine tuning. Vigil works well without changing these.",
    },
    Section { over: None, name: "About", icon: Icon::Info, groups: &[], blurb: "" },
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
    matches!(st.group.as_str(), "Calibration" | "Exemptions")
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
    ctx.state.settings_search.clear();
    ctx.state.focus_setting = key.to_string();
    ctx.state.focus_at = ctx.ui.time;
}

/// The settings of a group that its card shows: the advanced ones, or the others.
fn of_group(ctx: &Ctx<'_>, group: &str, advanced: bool) -> Vec<usize> {
    let shown = |st: &Setting| {
        st.group == group
            && in_advanced(st) == advanced
            && !matches!(st.key.as_str(), "ui.theme" | "ui.accent")
            // (The editor's own card has them as a colour to pick.)
            && !matches!(st.key.as_str(), "ui.custom.hue" | "ui.custom.saturation" | "ui.custom.brightness")
            && !st.key.starts_with("checks.")
            && !st.key.starts_with("servers.")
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

pub(super) fn group_card(ctx: &mut Ctx<'_>, g: &str, x: f32, y: f32, w: f32) -> f32 {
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
        let note = if g == "Hit attribution" { "who hit whom" } else { "" };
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

/// Where the files of each kind go now, and a button that brings the old ones along.
fn storage_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    use std::sync::Mutex;
    use vigil_formats::storage;
    /// What there is to say of the move; `None`: none was made.
    static MOVE: Mutex<Option<String>> = Mutex::new(None);
    const MOVING: &str = "Moving\u{2026}";
    let t = ctx.ui.th();
    let data = std::path::PathBuf::from(host::data_directory(ctx.host));
    let mut kinds = Vec::new();
    for (key, folder) in storage::ALL {
        let Some(st) = ctx.settings.find(key) else { continue };
        kinds.push((folder, st.label.clone(), st.text.clone(), storage::seen(&data, &st.text, folder)));
    }
    let elsewhere = kinds.iter().any(|k| !k.2.trim().is_empty() && k.3.as_ref().is_some_and(|p| p.1));
    let c = Rect::new(x, y, w, 50.0 + kinds.len() as f32 * 46.0 + if elsewhere { 46.0 } else { 4.0 });
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "SAVED IN", "");
    let mut ly = c.y + 44.0;
    for (folder, label, _, place) in &kinds {
        let (path, found) = place.clone().unwrap_or((data.join(folder), true));
        let path = path.to_string_lossy().into_owned();
        let right = c.r() - 56.0;
        txt(ctx.ui, ty::SMALL, c.x + 22.0, ly, label, t.text_muted);
        if !found {
            let why = "Folder not found, so they go here for now";
            txta(ctx.ui, ty::SMALL, right, ly, why, t.sev_notice, Align::Right, 0.0);
        }
        txta(ctx.ui, ty::MONO, c.x + 22.0, ly + 19.0, &path, t.text, Align::Left, right - c.x - 30.0);
        let rc = Rect::new(c.r() - 48.0, ly + 5.0, 28.0, 28.0);
        if icon_button(ctx.ui, hash_id_seed("open-storage", hash_id(folder)), rc, Icon::Folder, "Open", false) {
            let _ = std::fs::create_dir_all(&path);
            host::open_folder(ctx.host, &path);
        }
        ly += 46.0;
    }
    if elsewhere {
        let said = MOVE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let label = "Move older files there";
        let bw = button_width(ctx.ui, label, true);
        ctx.ui.disabled = said.as_deref() == Some(MOVING);
        let rc = Rect::new(c.x + 22.0, ly, bw, 32.0);
        let clicked = button(ctx.ui, hash_id("move-storage"), rc, label, ButtonKind::Secondary, Some(Icon::Folder));
        ctx.ui.disabled = false;
        if let Some(said) = &said {
            txta(ctx.ui, ty::SMALL, rc.r() + 14.0, ly + 8.0, said, t.text_muted, Align::Left, c.r() - rc.r() - 30.0);
        }
        if clicked {
            let tell = |what: String| *MOVE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(what);
            tell(MOVING.into());
            let work = move || {
                let (mut moved, mut stayed) = (0, 0);
                for (folder, _, chosen, _) in &kinds {
                    let (to, found) = storage::place(&data, chosen, folder);
                    if found && to != data.join(folder) {
                        let (m, s) = storage::move_all(&data.join(folder), &to);
                        (moved, stayed) = (moved + m, stayed + s);
                    }
                }
                let files = |n: usize| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
                tell(match stayed {
                    0 => format!("Moved {}.", files(moved)),
                    n => format!("Moved {}. {} could not be moved yet.", files(moved), files(n)),
                });
            };
            if std::thread::Builder::new().name("vigil-move".into()).spawn(work).is_err() {
                tell("That did not work.".into());
            }
        }
    }
    c.h + 14.0
}

fn data_actions(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) {
    let t = ctx.ui.th();
    let c = Rect::new(x, y, w, 142.0);
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "LOCATION & ACTIONS", "");
    let dir = host::data_directory(ctx.host);
    let ui = &mut *ctx.ui;
    txt(ui, ty::SMALL, c.x + 22.0, c.y + 44.0, "Everything Vigil keeps is in", t.text_muted);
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

/// Where the notifications and cards appear in the game: they are dragged there.
/// What the menu is made of, to hear what each of it sounds like, with the sounds off as well.
fn sounds_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let (c, left, gap) = (Rect::new(x, y, w, 0.0), x + 22.0, 10.0);
    let touches = [("Button", Sound::Click), ("Open", Sound::Open), ("Close", Sound::Close)];
    let alerts = [
        ("Alert", Sound::Notify),
        ("Briefing", Sound::Briefing),
        ("Confirmed", Sound::Confirm),
        ("Saved", Sound::Saved),
        ("Error", Sound::Error),
    ];
    // The buttons go into as many lines as they need.
    let mut places: Vec<(&str, Sound, Rect)> = Vec::new();
    let (top, mut heads) = (y + 44.0, [0.0; 2]);
    let mut at = (left, top + 22.0);
    for (i, group) in [&touches[..], &alerts[..]].into_iter().enumerate() {
        heads[i] = at.1 - 20.0;
        for &(label, sound) in group {
            let bw = button_width(ctx.ui, label, false);
            if at.0 > left && at.0 + bw > c.r() - 22.0 {
                at = (left, at.1 + 42.0);
            }
            places.push((label, sound, Rect::new(at.0, at.1, bw, 34.0)));
            at.0 += bw + gap;
        }
        // (A switch, a choice, and a slider, below the buttons of touches.)
        at = (left, at.1 + if i == 0 { 42.0 + 34.0 + 34.0 } else { 34.0 });
    }
    let c = Rect { h: at.1 + 18.0 - y, ..c };
    card(ctx.ui, c, false, -1.0);
    section_header(ctx.ui, left, y + 18.0, "TRY THEM", "");
    let outside = ctx.ui.heard.take();
    let ui = &mut *ctx.ui;
    for (head, at) in ["Touches", "Alerts"].into_iter().zip(heads) {
        txt(ui, ty::SMALL, left, at, head, t.text_muted);
    }
    let mut heard = None;
    for &(label, sound, rc) in &places {
        if button(ui, hash_id_seed(label, 8181), rc, label, ButtonKind::Secondary, None) {
            heard = Some(sound);
        }
    }
    let cy = places[touches.len() - 1].2.b() + 8.0 + 17.0;
    let state = |name| hash_id_seed(name, 8282);
    let on = *ui.value(state("switch"), 1.0) > 0.5;
    if toggle(ui, hash_id("try-switch"), Rect::new(left, cy - 12.0, 44.0, 24.0), on) {
        *ui.value(state("switch"), 1.0) = if on { 0.0 } else { 1.0 };
    }
    let mut choice = *ui.value(state("choice"), 0.0) as i32;
    let choices = ["One", "Two"].map(String::from);
    segmented(ui, hash_id("try-choice"), Rect::new(left + 62.0, cy - 15.0, 120.0, 30.0), &choices, &mut choice);
    *ui.value(state("choice"), 0.0) = choice as f32;
    let mut at = f64::from(*ui.value(state("slider"), 0.5));
    let long = minf(200.0, c.r() - 22.0 - (left + 204.0));
    slider(
        ui,
        hash_id("try-slider"),
        Rect::new(left + 204.0, cy - 10.0, long, 20.0),
        &mut at,
        0.0,
        1.0,
        0.1,
        0.5,
        false,
    );
    *ui.value(state("slider"), 0.5) = at as f32;
    let touched = ui.heard.take();
    ui.heard = outside;
    if let Some(sound) = heard.or(touched) {
        preview(ctx.settings, sound);
    }
    c.h + 14.0
}

fn overlay_card(ctx: &mut Ctx<'_>, x: f32, y: f32, w: f32) -> f32 {
    let t = ctx.ui.th();
    let c = Rect::new(x, y, w, 76.0);
    card(ctx.ui, c, false, -1.0);
    let ui = &mut *ctx.ui;
    let bw = button_width(ui, "Move the overlay", true);
    let b = Rect::new(c.r() - 20.0 - bw, c.cy() - 17.0, bw, 34.0);
    txt(ui, ty::BODY_STRONG, c.x + 22.0, c.y + 18.0, "Place on the screen", t.text);
    let sub = "Drag notifications and match cards to where you want them.";
    txta(ui, ty::SMALL, c.x + 22.0, c.y + 40.0, sub, t.text_muted, Align::Left, b.x - c.x - 34.0);
    if button(ui, hash_id("move-overlay"), b, "Move the overlay", ButtonKind::Secondary, Some(Icon::Move)) {
        overlay_editor::open(ctx);
    }
    c.h + 12.0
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
        "Your marks and saved profiles. They stay on this computer.".to_string()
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
    section_header(ctx.ui, c.x + 22.0, c.y + 18.0, "EXEMPT PLAYERS", "");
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
        "Listed, but no evidence, alerts, or highlight.",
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
        txt(ctx.ui, ty::CAPTION, c.x + 22.0, gy + 12.0, "All at their defaults.", t.text_faint);
    }
    let total = c.h + 14.0;
    let shortcuts: [(&str, &str); 12] = [
        ("Ctrl K  or  /", "Search everything"),
        ("Ctrl 1 \u{2026} 9", "Go to a page"),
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
        "Vigil compares how the players around you play with what vanilla Minecraft allows. Every alert comes with its evidence: what was measured, and the limit.",
        "Vigil has no analytics, telemetry, or usage tracking and never reports anyone on its own. It contacts the network for the identity tools you enable (Mojang's public profile service and, with your key, Bordic; only for nicked players), and GitHub for what is switched on under Updates. If you show Vigil on Discord, the Discord app on this computer is told what you share.",
        "Typography: Inter, by Rasmus Andersson and the Inter Project Authors, used under the SIL Open Font License 1.1.",
    ];
    let ui = &mut *ctx.ui;
    for p in paras {
        yy += ui.fonts.draw_wrapped(&mut ui.r, &ty::BODY, x + 10.0, yy, w - 20.0, p, t.text_muted, 5.0, 0) + 14.0;
    }
}

/// The sections, one below the other. The list scrolls where the window is low.
fn tabs(ctx: &mut Ctx<'_>, nav: Rect) {
    const ITEM: f32 = 28.0;
    const OVER: f32 = 23.0;
    let t = ctx.ui.th();
    let mut places = [0.0f32; SECTIONS.len()];
    let mut end = 0.0f32;
    for (place, sec) in places.iter_mut().zip(&SECTIONS) {
        end += if sec.over.is_some() { OVER } else { 0.0 };
        *place = end;
        end += ITEM + 2.0;
    }
    let chosen = ctx.state.settings_section;
    let to = places[chosen as usize];
    let sid = hash_id("settings-tabs");
    // One that a search or a link chose is scrolled into sight.
    let last = ctx.ui.value(hash_id("settings-tab-last"), -1.0);
    if *last != chosen as f32 {
        *last = chosen as f32;
        let st = ctx.ui.scroll_state(sid);
        st.target = st.target.max(to + ITEM - nav.h + 8.0).min(maxf(0.0, to - OVER));
    }
    let off = begin_scroll(ctx.ui, sid, nav);
    let w = nav.w - 8.0;
    let (stiff, damp) = (motion::INDICATOR.stiffness, motion::INDICATOR.damping);
    let ind = nav.y + off + ctx.ui.spring_to(hash_id("set-ind"), to, stiff, damp);
    ctx.ui.r.round_rect(Rect::new(nav.x, ind, w, ITEM), 8.0, t.accent_soft());
    for (i, sec) in SECTIONS.iter().enumerate() {
        let rc = Rect::new(nav.x, nav.y + off + places[i], w, ITEM);
        let ui = &mut *ctx.ui;
        if let Some(over) = sec.over {
            txt(ui, ty::OVERLINE, rc.x + 12.0, rc.y - 16.0, over, t.text_faint.alpha(0.85));
        }
        let (clicked, h, _) = ui.pressable(hash_id_seed(sec.name, 1212), &rc);
        if clicked {
            ctx.state.settings_section = i as i32;
            ctx.state.settings_search.clear();
        }
        let sel = ctx.state.settings_section == i as i32;
        if h && !sel {
            ui.r.round_rect(rc, 8.0, t.surface_hover.alpha(0.7));
        }
        let c = if sel { t.accent } else { t.text_muted };
        draw_icon(&mut ui.r, sec.icon, rc.x + 12.0, rc.cy() - 8.0, 16.0, c, 1.6);
        let l = lh(ui, ty::BODY_STRONG);
        txt(ui, ty::BODY_STRONG, rc.x + 38.0, rc.cy() - l * 0.5, sec.name, if sel { t.text } else { t.text_muted });
    }
    end_scroll(ctx.ui, sid, nav, end);
}

/// Whether each word is somewhere in one of these texts.
fn says(query: &str, texts: &[&str]) -> bool {
    let all = texts.join(" ").to_lowercase();
    query.to_lowercase().split_whitespace().all(|word| all.contains(word))
}

/// The sections and settings that have these words, each setting as it is in its own section.
fn found(ctx: &mut Ctx<'_>, query: &str, panel: Rect) {
    let t = ctx.ui.th();
    let sections: Vec<usize> =
        (0..SECTIONS.len()).filter(|&i| says(query, &[SECTIONS[i].name, SECTIONS[i].blurb])).collect();
    // (Those of the checks and the utilities have pages of their own; the keys, the theme, and the accent have other rows.)
    let elsewhere = |st: &Setting| {
        st.group.is_empty()
            || st.ty == SettingType::Key
            || matches!(st.group.as_str(), "Utilities" | "Identity" | "Theme editor")
            || matches!(st.key.as_str(), "ui.theme" | "ui.accent")
            || st.key.starts_with("checks.")
            || st.key.starts_with("servers.")
    };
    let rows: Vec<usize> = (0..ctx.settings.all().len())
        .filter(|&i| {
            let st = ctx.settings.get(i);
            !elsewhere(st) && says(query, &[&st.label, &st.tooltip, &st.group])
        })
        .collect();
    if sections.is_empty() && rows.is_empty() {
        card(ctx.ui, panel, false, -1.0);
        let body = "The checks and the utilities have their settings on their own pages.";
        empty_state(ctx.ui, panel, Icon::Search, "Nothing found", body);
        return;
    }
    let sid = hash_id("settings-found");
    let off = begin_scroll(ctx.ui, sid, panel);
    let (mut y, w) = (panel.y + off, panel.w - 8.0);
    for i in sections {
        let sec = &SECTIONS[i];
        let rc = Rect::new(panel.x, y, w, 52.0);
        card(ctx.ui, rc, false, -1.0);
        let (clicked, h, _) = ctx.ui.pressable(hash_id_seed(sec.name, 1313), &rc);
        let ui = &mut *ctx.ui;
        if h {
            ui.r.round_rect(rc, t.radius_card, t.surface_hover.alpha(0.7));
        }
        draw_icon(&mut ui.r, sec.icon, rc.x + 20.0, rc.cy() - 9.0, 18.0, t.accent, 1.6);
        txt(ui, ty::BODY_STRONG, rc.x + 52.0, rc.y + 8.0, sec.name, t.text);
        txta(ui, ty::SMALL, rc.x + 52.0, rc.y + 28.0, sec.blurb, t.text_muted, Align::Left, rc.w - 90.0);
        draw_icon(&mut ui.r, Icon::ChevronRight, rc.r() - 30.0, rc.cy() - 7.0, 14.0, t.text_faint, 1.6);
        if clicked {
            ctx.state.settings_section = i as i32;
            ctx.state.settings_search.clear();
        }
        y += rc.h + 10.0;
    }
    let mut groups: Vec<String> = Vec::new();
    for &i in &rows {
        let group = &ctx.settings.get(i).group;
        if !groups.contains(group) {
            groups.push(group.clone());
        }
    }
    for g in groups {
        let of: Vec<usize> = rows.iter().copied().filter(|&i| ctx.settings.get(i).group == g).collect();
        y += rows_card(ctx, &g, "", &of, panel.x, y, w);
    }
    end_scroll(ctx.ui, sid, panel, y - (panel.y + off));
}

pub fn draw(ctx: &mut Ctx<'_>, area: Rect) {
    let t = ctx.ui.th();
    let top = page_header(ctx.ui, area, "Settings", page_purpose(Page::Settings));
    let nav = Rect::new(area.x, top, 212.0, area.b() - top);
    ctx.state.settings_section = clampi(ctx.state.settings_section, 0, SECTIONS.len() as i32 - 1);

    // (Whatever leads to another section ends the search.)
    if ctx.state.settings_section_seen != ctx.state.settings_section {
        ctx.state.settings_search.clear();
        ctx.state.settings_section_seen = ctx.state.settings_section;
    }
    let field = Rect::new(nav.x, nav.y, nav.w - 8.0, 32.0);
    let id = hash_id("settings-search");
    let mut query = std::mem::take(&mut ctx.state.settings_search);
    text_field(ctx.ui, id, field, &mut query, "Find a setting", Icon::Search, false, 40);
    ctx.state.settings_search = query.clone();
    tabs(ctx, Rect::new(nav.x, nav.y + 42.0, nav.w, nav.h - 42.0));
    if !query.trim().is_empty() {
        found(ctx, &query, Rect::new(nav.r() + 16.0, top, area.r() - nav.r() - 16.0, area.b() - top));
        return;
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
        y += appearance::draw(ctx, panel.x, y, w);
    }
    if name == "Keybinds" {
        y += keybinds(ctx, panel.x, y, w);
    }
    for g in sec.groups {
        y += group_card(ctx, g, panel.x, y, w);
        if *g == "On screen" {
            y += overlay_card(ctx, panel.x, y, w);
        }
        if *g == "Sounds" {
            y += sounds_card(ctx, panel.x, y, w);
        }
        if *g == "Your servers" {
            y += servers::draw(ctx, panel.x, y, w);
        }
    }
    if name == "Players" {
        y += exempt_players_card(ctx, panel.x, y, w);
    }
    if name == "Advanced" {
        y += advanced(ctx, panel.x, y, w);
    }
    if name == "Data" {
        y += records_card(ctx, panel.x, y, w);
        data_actions(ctx, panel.x, y, w);
        y += 156.0;
    }
    if name == "Storage" {
        y += storage_card(ctx, panel.x, y, w);
    }
    scroll_to_flash(ctx.ui, sid, panel, panel.y + off);
    end_scroll(ctx.ui, sid, panel, y - (panel.y + off));
}
