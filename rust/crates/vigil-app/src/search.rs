//! Global search — one palette over pages, players, checks, settings, evidence,
//! themes, utilities, investigation tools and actions. Ctrl+K or "/" anywhere in Vigil.

use vigil_detection::check::category_name;
use vigil_detection::evidence::Text;
use vigil_detection::marks::added_by_name;
use vigil_ui::anim::{ease, motion};
use vigil_ui::cpp::{clampi, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon};
use vigil_ui::theme::themes;
use vigil_ui::widgets::{
    begin_scroll, divider, end_scroll, hash_id, key_name, keycap, keycap_width, mix_id, text_field, vk,
};

use crate::common::{
    ago_label, check_icon, epoch_ago_label, find, key_label, page_icon, page_purpose, page_section, page_title,
    player_avatar, presence_label, sorted_players,
};
use crate::host::{self};
use crate::onboarding;
use crate::overlay_editor;
use crate::pages::settings::{reveal_setting, section_by_name, section_count, section_name};
use crate::settings::SettingType;
use crate::state::{Ctx, PAGE_COUNT, Page, ProfileTab, s, txt, txta};
use crate::suspicion::{Tier, suspicion_label, tier_name, tier_of};

pub const PLAYERS: i32 = 0;
pub const PAGES: i32 = 1;
pub const CHECKS: i32 = 2;
pub const SETTINGS: i32 = 3;
pub const UTILITIES: i32 = 4;
pub const EVIDENCE: i32 = 5;
pub const THEMES: i32 = 6;
pub const ACTIONS: i32 = 7;
/// What people open Vigil for: first while nothing is typed.
pub const COMMON: i32 = 8;
const GROUP_NAMES: [&str; 9] =
    ["PLAYERS", "PAGES", "CHECKS", "SETTINGS", "UTILITIES", "EVIDENCE", "THEMES", "ACTIONS", "COMMON"];

/// What choosing a result does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    OpenPlayer(Text, ProfileTab),
    Navigate(Page),
    Check(i32),
    SettingsSection(i32),
    OpenRecord(Text, i32),
    RevealSetting(String),
    Theme(usize, bool),
    NewSession,
    OpenDataFolder,
    ReplayIntro,
    /// The matches that the game can show again.
    FullMatches,
    /// A player, and which of their evidence.
    Replay(Text, u64),
    MoveOverlay,
    Monitoring(bool),
    AddByName,
    Evidence(Text, u64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Result {
    pub group: i32,
    pub icon: Icon,
    pub title: String,
    pub subtitle: String,
    pub score: i32,
    pub act: Act,
    pub avatar_key: Text,
    pub suspicion: f32,
}

fn lower(s: &str) -> Vec<u8> {
    vigil_detection::cpp::lower(s.as_bytes())
}

fn tokens(q: &str) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for c in lower(q) {
        // std::isspace in the "C" locale: space, \t \n \v \f \r.
        if c == b' ' || (0x09..=0x0D).contains(&c) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Every token must match the title, the location path or the keywords. Title prefix > title word
/// start > title substring > location path > keywords.
pub fn score(toks: &[Vec<u8>], title: &str, path: &str, keywords: &str) -> i32 {
    if toks.is_empty() {
        return 1;
    }
    let (t, p, k) = (lower(title), lower(path), lower(keywords));
    let mut total = 0i32;
    for tok in toks {
        let mut best = 0;
        match find(&t, tok) {
            Some(0) => best = 100,
            Some(at) => best = if t[at - 1] == b' ' || t[at - 1] == b'(' || t[at - 1] == b'-' { 70 } else { 40 },
            None => {
                if find(&p, tok).is_some() {
                    best = 32;
                } else if find(&k, tok).is_some() {
                    best = 16;
                }
            }
        }
        if best == 0 {
            return 0;
        }
        total += best;
    }
    total - (t.len() / 8) as i32
}

fn r(group: i32, icon: Icon, title: String, subtitle: String, act: Act) -> Result {
    Result { group, icon, title, subtitle, score: 0, act, avatar_key: Text::new(), suspicion: -1.0 }
}

/// The palette's results for `query`, in display order (`collect`).
pub fn results(ctx: &mut Ctx<'_>, query: &str) -> Vec<Result> {
    let toks = tokens(query);
    let mut out: Vec<Result> = Vec::new();
    let add = |out: &mut Vec<Result>, mut res: Result, keywords: &str| {
        res.score = score(&toks, &res.title, &res.subtitle, keywords);
        if res.score > 0 {
            out.push(res);
        }
    };
    let e = ctx.e;

    // What is looked for the most, in the words that people have for it.
    let group = if toks.is_empty() { COMMON } else { ACTIONS };
    let common = |icon, title: &str, place: &str, act| r(group, icon, title.into(), place.into(), act);
    if host::films(ctx.host).supported {
        let act = Act::FullMatches;
        add(
            &mut out,
            common(Icon::Play, "Watch a match in Minecraft", "Replays \u{203a} Full matches", act),
            "replay view rewatch video recording film local server world game walk around",
        );
    }
    for (icon, title, section, keywords) in [
        (Icon::Palette, "Change the theme or accent color", "Appearance", "colour look dark light skin design custom"),
        (Icon::Bolt, "Change the sounds or their volume", "Sounds", "loud quiet mute audio pack click alert"),
        (Icon::Bell, "Choose how alerts reach you", "Alerts", "chat notification message warning flag"),
        (Icon::Globe, "Add a server", "Servers", "ip address minemen pvphq hypixel watch where"),
    ] {
        let act = Act::SettingsSection(section_by_name(section));
        add(&mut out, common(icon, title, &format!("Settings \u{203a} {section}"), act), keywords);
    }
    add(
        &mut out,
        common(Icon::Info, "Send us a problem or a missed cheater", "Help", Act::Navigate(Page::Help)),
        "bug broken support report mail email files logs recording contact",
    );

    // Players (and nicked players by the name behind the nick).
    for p in sorted_players(e, 0, "", true) {
        let mut kw = s(&p.uuid).into_owned();
        let mut sub = format!("{} \u{b7} {}", tier_name(tier_of(p.suspicion)), presence_label(e, ctx.now_ms, p));
        if e.marks().confirmed(&p.key) {
            sub = format!("Confirmed by you \u{b7} {sub}");
            kw += " confirmed marked";
        } else if e.marks().exempt(&p.key) {
            sub = format!("Exempt \u{b7} {sub}");
            kw += " exempt marked";
        } else if e.marks().watched(&p.key) {
            sub = format!("Watching \u{b7} {sub}");
            kw += " watched marked";
        }
        if let Some(ip) = host::identity_find(ctx.host, &p.key) {
            if ip.nicked {
                kw += &format!(" nick nicked {}", ip.real_name);
                for c in &ip.candidates {
                    kw += &format!(" {c}");
                }
                sub += &format!(
                    " \u{b7} nicked{}",
                    if ip.real_name.is_empty() { String::new() } else { format!(" (skin of {})", ip.real_name) }
                );
            }
        }
        let mut res = r(
            PLAYERS,
            Icon::Players,
            s(&p.name).into_owned(),
            sub,
            Act::OpenPlayer(p.key.clone(), ProfileTab::Summary),
        );
        res.avatar_key = p.key.clone();
        res.suspicion = p.suspicion;
        add(&mut out, res, &kw);
        if toks.is_empty() && out.iter().filter(|r| r.group == PLAYERS).count() >= 4 {
            break;
        }
    }
    if toks.is_empty() {
        for i in 0..PAGE_COUNT {
            let pg = Page::from_index(i);
            add(
                &mut out,
                r(
                    PAGES,
                    page_icon(pg),
                    page_title(pg).into(),
                    format!("{} \u{b7} Ctrl {}", page_section(pg), i + 1),
                    Act::Navigate(pg),
                ),
                "",
            );
        }
        return out;
    }
    // Pages and settings sections.
    for i in 0..PAGE_COUNT {
        let pg = Page::from_index(i);
        add(
            &mut out,
            r(PAGES, page_icon(pg), page_title(pg).into(), page_purpose(pg).into(), Act::Navigate(pg)),
            page_section(pg),
        );
    }
    for i in 0..section_count() {
        let n = section_name(i);
        add(
            &mut out,
            r(
                PAGES,
                Icon::Settings,
                format!("Settings \u{203a} {n}"),
                "Settings section".into(),
                Act::SettingsSection(i),
            ),
            n,
        );
    }
    for (tname, pt) in [
        ("Summary", ProfileTab::Summary),
        ("Evidence", ProfileTab::Evidence),
        ("Behavior", ProfileTab::Behavior),
        ("Identity", ProfileTab::Identity),
    ] {
        if ctx.state.selected_player.is_empty() {
            break;
        }
        let Some(pi) = e.session().find(&ctx.state.selected_player) else { break };
        let p = e.session().player(pi);
        add(
            &mut out,
            r(
                PAGES,
                Icon::Players,
                format!("{} \u{203a} {tname}", s(&p.name)),
                "Profile tab".into(),
                Act::OpenPlayer(p.key.clone(), pt),
            ),
            "profile tab",
        );
    }
    // Records: marked players not in this session, and saved profiles.
    for m in e.marks().all() {
        if e.session().find(&m.key).is_some() {
            continue;
        }
        let tab = if m.confirmed {
            0
        } else if m.exempt {
            2
        } else {
            1
        };
        let what = if m.confirmed {
            "Confirmed by you"
        } else if m.exempt {
            "Exempt"
        } else {
            "Watching"
        };
        add(
            &mut out,
            r(
                PLAYERS,
                Icon::Records,
                s(&m.name).into_owned(),
                format!("{what} \u{b7} Records{}", if added_by_name(&m) { " \u{b7} added by name" } else { "" }),
                Act::OpenRecord(m.key.clone(), tab),
            ),
            &format!("record marked {what} {}", s(&m.note)),
        );
    }
    for sm in ctx.records.store().list() {
        add(
            &mut out,
            r(
                PLAYERS,
                Icon::Save,
                s(&sm.name).into_owned(),
                format!("Saved profile \u{b7} {}", epoch_ago_label(sm.saved_at_epoch_ms)),
                Act::OpenRecord(sm.id.as_bytes().to_vec(), 3),
            ),
            &format!("saved profile snapshot {}", s(&sm.note)),
        );
    }
    // Checks.
    for c in e.checks() {
        let idx = c.base.index;
        add(
            &mut out,
            r(CHECKS, check_icon(c.base.id), c.base.name.into(), c.base.summary.into(), Act::Check(idx)),
            &format!("{} check", category_name(c.base.category)),
        );
    }
    // Settings (every registered, visible setting).
    for st in ctx.settings.all() {
        if st.group.is_empty() {
            continue;
        }
        let mut where_ = st.group.clone();
        if let Some(rest) = st.key.strip_prefix("checks.") {
            let id = &rest[..rest.find('.').unwrap_or(rest.len())];
            if let Some(c) = e.check_by_id(id) {
                where_ = format!("{} \u{203a} {}", c.base.name, st.group);
            }
        }
        if st.ty == SettingType::Key {
            where_ = format!("Keybinds \u{b7} {}", key_name(st.i()));
        }
        add(
            &mut out,
            r(
                SETTINGS,
                if st.ty == SettingType::Key { Icon::Keyboard } else { Icon::Settings },
                st.label.clone(),
                where_,
                Act::RevealSetting(st.key.clone()),
            ),
            &format!("{}{}", st.tooltip, if st.ty == SettingType::Key { " hotkey shortcut keybind" } else { "" }),
        );
    }
    // Utilities and investigation tools.
    let tools = [
        ("Auto Who", Icon::Chat, "who hypixel utility bed wars game start", "utilities.autoWho"),
        ("Fast Buy", Icon::Shop, "quick buy shop hypixel utility instant", "utilities.fastBuy"),
        ("Party Detector", Icon::Party, "party lobby joined quit hypixel utility", "utilities.partyChat"),
        ("Party Queue Detector", Icon::Queue, "party queue entity id hypixel utility", "utilities.partyQueue"),
        ("Auto GLHF", Icon::Chat, "glhf good luck have fun chat match start begin utility", "utilities.autoGlhf"),
        ("Auto GG", Icon::Chat, "gg good game chat match end utility", "utilities.autoGg"),
        ("Match summary", Icon::Evidence, "match end card flagged reported utility", "utilities.matchSummary"),
        ("Report reminder", Icon::Report, "report confirmed match end chat utility", "utilities.reportReminder"),
        ("Skin denicker", Icon::Mask, "denick nick skin identity investigation tool", "identity.skinDenick"),
        (
            "Number denicker",
            Icon::Mask,
            "denick nick final bed number bordic hypixel identity investigation tool",
            "identity.numberDenick",
        ),
    ];
    for (name, icon, kw, setting) in tools {
        let Some(on) = ctx.settings.find(setting).map(|s| s.b()) else { continue }; // Fast Buy, but for 1.8.9
        add(
            &mut out,
            r(UTILITIES, icon, name.into(), (if on { "On" } else { "Off" }).into(), Act::RevealSetting(setting.into())),
            kw,
        );
    }
    // Evidence (recent observations).
    let mut ev_count = 0;
    for rec in e.session().players() {
        for ev in rec.evidence.iter().rev() {
            if ev_count >= 400 {
                break;
            }
            let c = &e.checks()[ev.check as usize];
            add(
                &mut out,
                r(
                    EVIDENCE,
                    check_icon(c.base.id),
                    s(&ev.summary).into_owned(),
                    format!("{} \u{b7} {} \u{b7} {}", s(&rec.name), c.base.name, ago_label(ctx.now_ms, ev.time_ms)),
                    Act::Evidence(rec.key.clone(), ev.id),
                ),
                &s(&rec.name),
            );
            ev_count += 1;
        }
    }
    // Themes.
    let th = themes();
    for i in 0..=th.len() {
        let custom = i == th.len();
        let name = if custom { "Custom theme".to_string() } else { format!("{} theme", th[i].name) };
        add(
            &mut out,
            r(
                THEMES,
                Icon::Palette,
                name,
                (if custom { "Build your own in the theme editor" } else { th[i].description }).into(),
                Act::Theme(i, custom),
            ),
            "appearance color look",
        );
    }
    // Actions.
    add(
        &mut out,
        r(
            ACTIONS,
            Icon::Reset,
            "Start a new session".into(),
            "Clears this session's players and evidence".into(),
            Act::NewSession,
        ),
        "reset clear session",
    );
    add(
        &mut out,
        r(
            ACTIONS,
            Icon::Folder,
            "Open data folder".into(),
            "Configuration, history, journals, and logs".into(),
            Act::OpenDataFolder,
        ),
        "files logs config",
    );
    add(
        &mut out,
        r(
            ACTIONS,
            Icon::Move,
            "Move the overlay".into(),
            "Drag notifications and cards to their place".into(),
            Act::MoveOverlay,
        ),
        "position hud notification toast card screen drag place custom",
    );
    add(
        &mut out,
        r(ACTIONS, Icon::Play, "Replay the introduction".into(), "The first-run tour".into(), Act::ReplayIntro),
        "onboarding tour help tutorial",
    );
    let watched = e.session().players().iter().filter_map(|p| Some((p, crate::pages::replay::latest(p)?)));
    if let Some((p, ev)) = watched.max_by(|a, b| a.1.time_ms.total_cmp(&b.1.time_ms)) {
        add(
            &mut out,
            r(
                ACTIONS,
                Icon::Play,
                "Watch the latest replay".into(),
                format!("{} \u{b7} {}", s(&p.name), s(&ev.summary)),
                Act::Replay(p.key.clone(), ev.id),
            ),
            "evidence clip watch again rewatch video",
        );
    }
    {
        let mon = ctx.settings.get_bool("general.monitoring", true);
        add(
            &mut out,
            r(
                ACTIONS,
                if mon { Icon::Minus } else { Icon::Play },
                (if mon { "Pause monitoring" } else { "Resume monitoring" }).into(),
                "Master switch".into(),
                Act::Monitoring(mon),
            ),
            "monitoring stop start",
        );
    }
    add(
        &mut out,
        r(
            ACTIONS,
            Icon::Keyboard,
            "Change the menu key".into(),
            format!("Currently {}", key_label(ctx.settings, "ui.menuKey")),
            Act::RevealSetting("ui.menuKey".into()),
        ),
        "hotkey keybind open shortcut right shift",
    );
    add(
        &mut out,
        r(
            ACTIONS,
            Icon::Status,
            "Check Vigil's status".into(),
            "Injection, hooks, engine, and signals".into(),
            Act::Navigate(Page::Status),
        ),
        "health diagnostics working injected",
    );
    add(
        &mut out,
        r(
            ACTIONS,
            Icon::UserPlus,
            "Confirm, watch, or exempt a player by name".into(),
            "Records".into(),
            Act::AddByName,
        ),
        "add player username confirm watch exempt friend party",
    );
    add(
        &mut out,
        r(
            ACTIONS,
            Icon::Import,
            "Import a profile".into(),
            "Records \u{203a} Saved".into(),
            Act::OpenRecord(Text::new(), 3),
        ),
        "import load file profile snapshot share",
    );
    add(
        &mut out,
        r(
            ACTIONS,
            Icon::Keyboard,
            "Keyboard shortcuts".into(),
            "Tab, Enter, arrows, and page shortcuts".into(),
            Act::SettingsSection(section_by_name("Keybinds")),
        ),
        "keyboard navigation focus tab accessibility shortcuts",
    );
    add(
        &mut out,
        r(
            ACTIONS,
            Icon::Pulse,
            "Copy a diagnostics report".into(),
            "Status \u{203a} Diagnostics".into(),
            Act::Navigate(Page::Status),
        ),
        "diagnostics report bug support log",
    );
    add(
        &mut out,
        r(ACTIONS, Icon::Dot, "Record what the checks see".into(), "Help".into(), Act::Navigate(Page::Help)),
        "record session recording trace send share copy cheater help",
    );

    // std::stable_sort by score (desc), then group.
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.group.cmp(&b.group)));
    // At most 6 per group, 24 total; then group for display, ordered by each group's best result.
    let mut trimmed: Vec<Result> = Vec::new();
    let mut per_group = [0i32; 8];
    for res in out {
        if per_group[res.group as usize] >= 6 || trimmed.len() >= 24 {
            continue;
        }
        per_group[res.group as usize] += 1;
        trimmed.push(res);
    }
    let mut group_order: Vec<i32> = Vec::new();
    for res in &trimmed {
        if !group_order.contains(&res.group) {
            group_order.push(res.group);
        }
    }
    let pos = |g: i32| group_order.iter().position(|&x| x == g).unwrap_or(group_order.len());
    trimmed.sort_by_key(|res| pos(res.group));
    trimmed
}

/// Runs a result's action.
pub fn run(ctx: &mut Ctx<'_>, act: Act) {
    match act {
        Act::OpenPlayer(key, tab) => ctx.open_player(&key, tab),
        Act::Navigate(p) => ctx.navigate(p),
        Act::Check(idx) => {
            ctx.navigate(Page::Checks);
            ctx.state.selected_check = idx;
        }
        Act::SettingsSection(i) => {
            ctx.navigate(Page::Settings);
            ctx.state.settings_section = i;
        }
        Act::OpenRecord(key, tab) => ctx.open_record(&key, tab),
        Act::RevealSetting(key) => reveal_setting(ctx, &key),
        Act::Theme(i, custom) => {
            ctx.settings.set_key(ctx.host, "ui.theme", i as f64);
            if custom {
                reveal_setting(ctx, "ui.custom.hue");
            }
        }
        Act::NewSession => host::new_session(ctx.host),
        Act::OpenDataFolder => {
            let d = host::data_directory(ctx.host);
            host::open_folder(ctx.host, &d);
        }
        Act::FullMatches => {
            ctx.navigate(Page::Replays);
            ctx.state.replays_tab = 2;
        }
        Act::MoveOverlay => overlay_editor::open(ctx),
        Act::ReplayIntro => {
            onboarding::repeat(ctx);
        }
        Act::Monitoring(mon) => ctx.settings.set_key(ctx.host, "general.monitoring", if mon { 0.0 } else { 1.0 }),
        Act::AddByName => {
            ctx.open_record(&[], 0);
            ctx.state.add_open = true;
            ctx.ui.focus = hash_id("picker-field");
            ctx.ui.kb_focus = ctx.ui.focus;
        }
        Act::Replay(key, id) => {
            let e = ctx.e;
            if let Some(p) = e.session().players().iter().find(|p| p.key == key) {
                crate::pages::replay::watch(ctx, p, id);
            }
        }
        Act::Evidence(key, id) => {
            ctx.open_player(&key, ProfileTab::Evidence);
            ctx.state.selected_evidence = id;
        }
    }
}

pub fn draw(ctx: &mut Ctx<'_>, win: Rect) {
    let t = ctx.ui.th();
    let field_id = hash_id("search-field");
    let inn = ease::emphasized(motion::progress(ctx.ui.time, ctx.state.search_changed_at, motion::MODAL_IN));

    ctx.ui.r.round_rect(win, t.radius_window, Color::new(0.0, 0.0, 0.0, (if t.light { 0.18 } else { 0.38 }) * inn));

    let query = ctx.state.search_query.clone();
    let results = results(ctx, &query);
    ctx.state.search_index = clampi(ctx.state.search_index, 0, 0.max(results.len() as i32 - 1));
    fn close(ctx: &mut Ctx<'_>) {
        ctx.state.search_open = false;
        ctx.ui.focus = 0;
    }

    // Keyboard first (before the text field consumes Enter/Escape).
    if ctx.ui.consume_key(vk::ESCAPE).is_some() {
        close(ctx);
        return;
    }
    if ctx.ui.consume_key(vk::DOWN).is_some() {
        ctx.state.search_index = (ctx.state.search_index + 1).min(results.len() as i32 - 1);
    }
    if ctx.ui.consume_key(vk::UP).is_some() {
        ctx.state.search_index = (ctx.state.search_index - 1).max(0);
    }
    if ctx.ui.consume_key(vk::RETURN).is_some() && !results.is_empty() {
        let act = results[ctx.state.search_index as usize].act.clone();
        close(ctx);
        run(ctx, act);
        return;
    }

    let w = minf(660.0, win.w - 80.0);
    let row_h = 46.0f32;
    let mut list_h = 0f32;
    let mut last_group = -1;
    for res in &results {
        if res.group != last_group {
            list_h += 28.0;
            last_group = res.group;
        }
        list_h += row_h;
    }
    let max_list = win.h - 220.0;
    let panel_h = 64.0 + minf(list_h, max_list) + if results.is_empty() { 90.0 } else { 12.0 } + 36.0;
    let panel =
        Rect::new(win.cx() - w * 0.5, win.y + 76.0 - (1.0 - inn) * motion::travel(motion::MODAL_TRAVEL), w, panel_h);
    let ui = &mut *ctx.ui;
    ui.r.push_alpha(inn);
    ui.r.shadow(panel, 16.0, 44.0, Color::new(0.0, 0.0, 0.0, if t.light { 0.22 } else { 0.6 }), 16.0, 0.0);
    ui.r.round_rect(panel, 16.0, t.surface_raised);
    ui.r.round_rect_stroke(panel, 16.0, 1.0, t.border_strong);

    // Field.
    let field = Rect::new(panel.x + 12.0, panel.y + 12.0, panel.w - 24.0, 42.0);
    ui.focus = field_id;
    if text_field(
        ui,
        field_id,
        field,
        &mut ctx.state.search_query,
        "Search players, checks, settings, evidence, themes\u{2026}",
        Icon::Search,
        false,
        64,
    ) {
        ctx.state.search_index = 0;
    }
    ui.focus = field_id;
    divider(ui, panel.x, panel.r(), field.b() + 10.0);

    // Results.
    let view = Rect::new(panel.x + 6.0, field.b() + 12.0, panel.w - 12.0, minf(list_h, max_list) + 4.0);
    if results.is_empty() {
        txta(
            ui,
            ty::BODY_STRONG,
            panel.cx(),
            view.y + 26.0,
            &format!("No results for \u{201c}{}\u{201d}", ctx.state.search_query),
            t.text,
            Align::Center,
            0.0,
        );
        txta(
            ui,
            ty::SMALL,
            panel.cx(),
            view.y + 50.0,
            "Try a player name, a check, or a setting such as \u{201c}reach\u{201d}.",
            t.text_muted,
            Align::Center,
            0.0,
        );
    } else {
        let sid = hash_id("search-results");
        let off = begin_scroll(ui, sid, view);
        let mut y = view.y + off;
        last_group = -1;
        let mut sel_y = -1.0f32;
        for (i, res) in results.iter().enumerate() {
            if res.group != last_group {
                last_group = res.group;
                let label = if ctx.state.search_query.is_empty() && res.group == PLAYERS {
                    "SUGGESTED"
                } else {
                    GROUP_NAMES[res.group as usize]
                };
                txt(ctx.ui, ty::OVERLINE, view.x + 12.0, y + 10.0, label, t.text_faint);
                y += 28.0;
            }
            let row = Rect::new(view.x, y, view.w, row_h);
            let rid = mix_id(hash_id("sr"), (i as u64).wrapping_mul(131).wrapping_add(res.group as u64));
            let (clicked, h, _) = ctx.ui.pressable(rid, &row);
            let last_mx = *ctx.ui.value(hash_id("search-last-mx"), 0.0);
            if h && ctx.ui.input.mx != last_mx {
                ctx.state.search_index = i as i32;
            }
            let sel = ctx.state.search_index == i as i32;
            if sel {
                sel_y = y;
            }
            let hv = ctx.ui.anim(rid, if sel { 1.0 } else { 0.0 }, motion::HOVER);
            if hv > 0.01 {
                ctx.ui.r.round_rect(row.inset2(4.0, 1.0), 9.0, t.accent_soft().alpha(hv * 1.2));
            }
            let mut drew_avatar = false;
            if !res.avatar_key.is_empty() {
                drew_avatar = true;
                if let Some(pi) = ctx.e.session().find(&res.avatar_key) {
                    let p = ctx.e.session().player(pi);
                    player_avatar(
                        ctx,
                        p,
                        Rect::new(row.x + 14.0, row.cy() - 14.0, 28.0, 28.0),
                        Color::new(0.0, 0.0, 0.0, 0.0),
                    );
                }
            }
            let ui = &mut *ctx.ui;
            if !drew_avatar {
                let ic = Rect::new(row.x + 14.0, row.cy() - 14.0, 28.0, 28.0);
                ui.r.round_rect(ic, 8.0, t.inset);
                draw_icon(
                    &mut ui.r,
                    res.icon,
                    ic.x + 6.0,
                    ic.y + 6.0,
                    16.0,
                    if sel { t.accent } else { t.text_muted },
                    1.6,
                );
            }
            txta(ui, ty::BODY_STRONG, row.x + 54.0, row.y + 6.0, &res.title, t.text, Align::Left, row.w - 170.0);
            txta(ui, ty::CAPTION, row.x + 54.0, row.y + 25.0, &res.subtitle, t.text_faint, Align::Left, row.w - 170.0);
            if res.suspicion >= 0.0 {
                if tier_of(res.suspicion) != Tier::Clear {
                    suspicion_label(ui, row.r() - 16.0, row.y + 14.0, res.suspicion, Align::Right, true);
                }
            } else if sel {
                let kw = keycap_width(ui, "Enter");
                keycap(ui, Rect::new(row.r() - 16.0 - kw, row.cy() - 10.0, kw, 20.0), "Enter");
            }
            if clicked {
                let act = res.act.clone();
                close(ctx);
                ctx.ui.r.pop_clip();
                ctx.ui.r.pop_alpha();
                run(ctx, act);
                return;
            }
            y += row_h;
        }
        let ui = &mut *ctx.ui;
        let mx = ui.input.mx;
        *ui.value(hash_id("search-last-mx"), 0.0) = mx;
        let ss = ui.scroll_state(sid);
        if sel_y >= 0.0 {
            let cy = sel_y - (view.y + off);
            if cy < ss.target {
                ss.target = cy - 30.0;
            } else if cy + row_h > ss.target + view.h {
                ss.target = cy + row_h - view.h + 6.0;
            }
        }
        end_scroll(ui, sid, view, y - (view.y + off) + 4.0);
    }
    let ui = &mut *ctx.ui;
    let fy = panel.b() - 30.0;
    divider(ui, panel.x, panel.r(), fy - 6.0);
    let mut fx = panel.x + 16.0;
    for (k, label) in [("\u{2191}\u{2193}", "move"), ("Enter", "open"), ("Esc", "close")] {
        let kw = keycap_width(ui, k);
        keycap(ui, Rect::new(fx, fy, kw, 20.0), k);
        fx += kw + 6.0;
        fx += txt(ui, ty::CAPTION, fx, fy + 3.0, label, t.text_faint) + 16.0;
    }
    ui.r.pop_alpha();
}

/// Results as text lines (kind, title, subtitle), for the comparison with the frozen search results.
pub fn result_lines(results: &[Result]) -> Vec<String> {
    results
        .iter()
        .map(|r| format!("{}\t{}\t{}\t{}", GROUP_NAMES[r.group as usize], r.score, r.title, r.subtitle))
        .collect()
}
