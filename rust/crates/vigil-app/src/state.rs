//! The information architecture, the state the shell and the pages share, and the context every page draws with.
//!
//! ```text
//!   MONITOR      Overview
//!   INVESTIGATE  Players (live: profile tabs Summary · Evidence · Behavior · Identity)
//!                Records (yours, kept across sessions: Confirmed · Watching · Exempt · Saved)
//!                Matches (each match after it ended, and what they come to on each server)
//!   CONFIGURE    Checks · Utilities · Settings
//!   SYSTEM       Status (rail footer)
//! ```

use std::collections::BTreeSet;

use vigil_detection::engine::Engine;
use vigil_detection::evidence::Text;
use vigil_detection::marks::MarkKind;
use vigil_formats::config::EngineConfig;
use vigil_ui::font::{Align, TextStyle};
use vigil_ui::gfx::Color;
use vigil_ui::sound::{Pack, Sound};
use vigil_ui::widgets::Ui;

use crate::host::Host;
use crate::overlay_editor::Editor;
use crate::pages::replay::Replay;
use crate::records::RecordsService;
use crate::settings::{ConfigCache, Settings};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    #[default]
    Overview = 0,
    Players = 1,
    Records = 2,
    Checks = 3,
    Utilities = 4,
    Settings = 5,
    Status = 6,
    Matches = 7,
    Replays = 8,
    Help = 9,
}

pub const PAGE_COUNT: i32 = 10;

impl Page {
    pub fn from_index(i: i32) -> Page {
        match i {
            1 => Page::Players,
            2 => Page::Records,
            3 => Page::Checks,
            4 => Page::Utilities,
            5 => Page::Settings,
            6 => Page::Status,
            7 => Page::Matches,
            8 => Page::Replays,
            9 => Page::Help,
            _ => Page::Overview,
        }
    }
}

/// What is done with a file for whoever is to find a fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Email,
    Folder,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileTab {
    #[default]
    Summary = 0,
    Evidence = 1,
    Behavior = 2,
    Identity = 3,
}

impl ProfileTab {
    pub fn from_index(i: i32) -> ProfileTab {
        match i {
            1 => ProfileTab::Evidence,
            2 => ProfileTab::Behavior,
            3 => ProfileTab::Identity,
            _ => ProfileTab::Summary,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavEntry {
    pub page: Page,
    pub player: Text,
    pub tab: ProfileTab,
    pub settings_section: i32,
    pub selected_check: i32,
}

/// `AppState`.
#[derive(Clone, Debug)]
pub struct AppState {
    pub page: Page,
    pub nav_direction: i32,

    // Overview: 0 the most suspicious first, 1 the latest.
    pub overview_order: i32,

    // Players.
    pub selected_player: Text,
    pub profile_tab: ProfileTab,
    pub profile_tab_shown: ProfileTab,
    pub profile_tab_changed_at: f64,
    pub player_search: String,
    pub roster_scope: i32,
    pub players_sort: i32,
    pub earlier_open: bool,
    pub selected_evidence: u64,
    pub selected_detection: u64,
    pub evidence_filter_check: i32,
    pub timeline_window: i32,
    pub inspector_tab: i32,
    pub inspector_details: bool,
    /// The open replay of the Evidence tab.
    pub replay: Replay,

    // Confirm flow.
    pub confirm_key: Text,
    /// Whose report is being given a reason.
    pub report_key: Text,
    pub confirm_reasons: BTreeSet<Text>,
    pub more_key: Text,

    // Records.
    pub records_tab: i32,
    /// Whose reasons are being chosen in Records.
    pub reasons_key: Text,
    /// Utilities: 0 what works on Hypixel only, 1 on every server.
    pub utility_tab: i32,
    pub records_search: String,
    pub selected_record: Text,
    pub add_open: bool,
    pub add_query: String,
    pub snapshot_tab: ProfileTab,

    // Matches: 0 the matches, 1 the servers.
    pub matches_tab: i32,
    pub matches_search: String,
    /// When the shown match began; 0: none.
    pub selected_match: f64,
    pub selected_server: String,
    /// The file of the kept profile that is open; empty: none.
    pub match_profile: String,

    /// Status: whether more than the problems is shown.
    pub status_details: bool,

    // Replays: 0 the matches, 1 the clips; and the match that is chosen.
    pub replays_tab: i32,
    pub replays_match: String,
    /// The replay that is being renamed, and what was typed.
    pub replays_rename: Option<(String, String)>,

    // Checks.
    pub selected_check: i32,
    pub check_search: String,

    // Settings.
    pub settings_section: i32,
    /// What is looked for in the settings, and the section that was shown when it was typed.
    pub settings_search: String,
    pub settings_section_seen: i32,
    pub show_advanced: bool,

    // Attention.
    pub unseen_players: BTreeSet<Text>,
    pub detection_pulse_at: f64,

    /// "Move the overlay".
    pub overlay: Editor,

    // History (Back).
    pub history: Vec<NavEntry>,

    // Deep links.
    pub focus_setting: String,
    pub focus_at: f64,

    // Overlays.
    pub search_open: bool,
    pub search_changed_at: f64,
    pub search_query: String,
    pub search_index: i32,
    pub onboarding_open: bool,
    pub onboarding_step: i32,
    pub onboarding_step_at: f64,

    // Help: what was done last.
    pub record_note: &'static str,
    pub record_note_at: f64,
    /// Whether the next copy of a recording keeps the players' names. Asked anew after each start of the game.
    pub copy_names: bool,
    /// Whether all recordings go into the file, or the last one.
    pub help_all: bool,
    /// Help: what goes into the file, what is done with it when it is there, and its size then.
    pub help_parts: i32,
    pub help_then: Option<Then>,
    /// Whether there is a tape to send. `None`: not looked yet.
    pub help_tape: Option<bool>,
    pub help_file: Option<(u64, bool)>,
    // Records: the note being edited (`noteField`'s statics) and the picker's hand-off (`g_pick`).
    pub note_owner: String,
    pub note_buffer: String,
    pub pick: Option<(Text, Text)>,
    // Settings: the user's servers while somebody edits them (`pages/servers.rs`), and the text that was made of the profiles.
    pub own_servers: Vec<ServerDraft>,
    pub own_servers_text: String,
    pub new_server: AddressField,
    /// What the next one will be: 0 SMP, 1 PvP.
    pub new_server_kind: i32,
    // The theme editor (`pages/appearance.rs`): what is typed, and what came of the last action.
    pub theme_hex: String,
    pub theme_code: String,
    pub theme_note: &'static str,
    pub theme_note_until: f64,
}

/// An address that somebody types, and why the last one was not taken.
#[derive(Clone, Debug, Default)]
pub struct AddressField {
    pub text: String,
    pub refused: String,
}

/// A server profile while somebody edits it.
#[derive(Clone, Debug, Default)]
pub struct ServerDraft {
    pub name: String,
    /// 0 SMP, 1 PvP.
    pub kind: i32,
    /// 0 automatic, 1 with 1.8's rules, 2 modern.
    pub combat: i32,
    pub addresses: Vec<String>,
    /// How a player is reported there: 0 with the server's own window, 1 with a reason, 2 with `report`.
    pub reports: i32,
    pub report: String,
    pub new_address: AddressField,
    /// Whether it is open to be edited.
    pub open: bool,
    /// Its controls' own number.
    pub number: u64,
}

impl Default for AppState {
    fn default() -> Self {
        AppState {
            page: Page::Overview,
            nav_direction: 1,
            overview_order: 0,
            selected_player: Text::new(),
            profile_tab: ProfileTab::Summary,
            profile_tab_shown: ProfileTab::Summary,
            profile_tab_changed_at: -10.0,
            player_search: String::new(),
            roster_scope: 0,
            players_sort: 0,
            earlier_open: false,
            selected_evidence: 0,
            selected_detection: 0,
            evidence_filter_check: -1,
            timeline_window: 1,
            inspector_tab: 0,
            inspector_details: false,
            replay: Replay::default(),
            confirm_key: Text::new(),
            report_key: Text::new(),
            confirm_reasons: BTreeSet::new(),
            more_key: Text::new(),
            records_tab: 0,
            reasons_key: Text::new(),
            utility_tab: 0,
            records_search: String::new(),
            selected_record: Text::new(),
            add_open: false,
            add_query: String::new(),
            snapshot_tab: ProfileTab::Summary,
            matches_tab: 0,
            matches_search: String::new(),
            selected_match: 0.0,
            selected_server: String::new(),
            match_profile: String::new(),
            status_details: false,
            replays_tab: 0,
            replays_match: String::new(),
            replays_rename: None,
            selected_check: 0,
            check_search: String::new(),
            settings_section: 0,
            settings_search: String::new(),
            settings_section_seen: -1,
            show_advanced: false,
            unseen_players: BTreeSet::new(),
            detection_pulse_at: -10.0,
            overlay: Editor::default(),
            history: Vec::new(),
            focus_setting: String::new(),
            focus_at: -10.0,
            search_open: false,
            search_changed_at: 0.0,
            search_query: String::new(),
            search_index: 0,
            onboarding_open: false,
            onboarding_step: 0,
            onboarding_step_at: 0.0,
            record_note: "",
            record_note_at: -100.0,
            copy_names: false,
            help_all: false,
            help_parts: crate::host::part::REPORT | crate::host::part::LOGS,
            help_then: None,
            help_tape: None,
            help_file: None,
            note_owner: String::new(),
            note_buffer: String::new(),
            pick: None,
            own_servers: Vec::new(),
            own_servers_text: String::new(),
            new_server: AddressField::default(),
            new_server_kind: 0,
            theme_hex: String::new(),
            theme_code: String::new(),
            theme_note: "",
            theme_note_until: -1.0,
        }
    }
}

/// A change to the user's marks, made in a frame and applied to the engine after it. Each is one call of `Marks`.
#[derive(Clone, Debug, PartialEq)]
pub enum MarkEdit {
    Watch { key: Text, name: Text, on: bool },
    Confirm { key: Text, name: Text, reasons: Vec<Text>, confidence: f32 },
    Unconfirm { key: Text },
    Exempt { key: Text, name: Text, on: bool },
    Note { key: Text, note: Text },
    Reasons { key: Text, reasons: Vec<Text> },
    Remove { key: Text },
    AddByName { name: Text, kind: MarkKind, known_key: Text },
}

/// Applies the edits in order.
pub fn apply_edits(e: &mut Engine, edits: Vec<MarkEdit>) {
    let m = e.marks_mut();
    for ed in edits {
        match ed {
            MarkEdit::Watch { key, name, on } => m.set_watch(&key, &name, on),
            MarkEdit::Confirm { key, name, reasons, confidence } => m.confirm(&key, &name, reasons, confidence),
            MarkEdit::Unconfirm { key } => m.unconfirm(&key),
            MarkEdit::Exempt { key, name, on } => m.set_exempt(&key, &name, on),
            MarkEdit::Note { key, note } => m.set_note(&key, &note),
            MarkEdit::Reasons { key, reasons } => m.set_reasons(&key, reasons),
            MarkEdit::Remove { key } => m.remove(&key),
            MarkEdit::AddByName { name, kind, known_key } => {
                m.add_by_name(&name, kind, &known_key);
            }
        }
    }
}

/// A popover a page asked for this frame; the shell draws it with the frame's overlays.
#[derive(Clone, Debug)]
pub enum Overlay {
    Confirm(crate::pages::players::ConfirmPopover),
    More(crate::pages::players::MoreMenu),
    Picker(crate::pages::records::PickerList),
}

/// `PageContext`.
pub struct Ctx<'a> {
    pub ui: &'a mut Ui,
    pub e: &'a Engine,
    pub host: &'a mut dyn Host,
    pub state: &'a mut AppState,
    /// Engine clock (ms) for "ago" labels.
    pub now_ms: f64,
    /// Session start for clock labels: a saved profile carries its own session (records page).
    pub session_start_override: f64,
    /// Drawing a saved profile: read-only, no live actions.
    pub snapshot: bool,
    pub settings: &'a mut Settings,
    pub cache: &'a mut ConfigCache,
    pub edits: &'a mut Vec<MarkEdit>,
    pub records: &'a mut RecordsService,
    pub overlays: &'a mut Vec<Overlay>,
    /// `VIGIL_VERSION_STRING` (saved profiles).
    pub version: &'a str,
}

impl std::fmt::Debug for Ctx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ctx")
    }
}

impl Ctx<'_> {
    pub fn session_start(&self) -> f64 {
        if self.session_start_override >= 0.0 { self.session_start_override } else { self.e.session().start_ms() }
    }

    /// `liveConfig`: the registry's values as the engine's parameters right now (a toggle reads back
    /// its new state on the same frame).
    pub fn live(&mut self) -> EngineConfig {
        self.cache.get(self.settings, self.e).clone()
    }

    pub fn navigate(&mut self, p: Page) {
        self.state.navigate(p);
    }
    pub fn open_record(&mut self, key: &[u8], tab: i32) {
        self.state.open_record(key, tab);
    }
    pub fn open_player(&mut self, key: &[u8], tab: ProfileTab) {
        self.state.open_player(key, tab);
    }
    pub fn back(&mut self) -> bool {
        self.state.back()
    }
}

impl AppState {
    /// Whether a replay is on the page.
    pub fn replay_shown(&self) -> bool {
        self.replay.evidence != 0
            && match self.page {
                Page::Players => self.profile_tab == ProfileTab::Evidence && self.replay.player == self.selected_player,
                Page::Records => self.records_tab == 3 && self.snapshot_tab == ProfileTab::Evidence,
                Page::Matches => !self.match_profile.is_empty() && self.snapshot_tab == ProfileTab::Evidence,
                _ => false,
            }
    }

    /// The Evidence tab of the profile that is on the page, a player's or a saved one's, with this evidence.
    pub fn show_evidence(&mut self, id: u64) {
        match self.page {
            Page::Records | Page::Matches => self.snapshot_tab = ProfileTab::Evidence,
            _ => self.profile_tab = ProfileTab::Evidence,
        }
        self.selected_evidence = id;
        self.selected_detection = 0;
    }

    pub fn current(&self) -> NavEntry {
        NavEntry {
            page: self.page,
            player: self.selected_player.clone(),
            tab: self.profile_tab,
            settings_section: self.settings_section,
            selected_check: self.selected_check,
        }
    }

    fn push_history(&mut self) {
        let cur = self.current();
        self.history.push(cur);
        if self.history.len() > 32 {
            self.history.remove(0);
        }
    }

    /// What plays on the page Replays does not go on in a profile.
    fn leave_replays(&mut self) {
        if self.page == Page::Replays {
            self.replay.evidence = 0;
        }
    }

    pub fn navigate(&mut self, p: Page) {
        if p == self.page {
            return;
        }
        self.push_history();
        self.leave_replays();
        self.nav_direction = if p as i32 >= self.page as i32 { 1 } else { -1 };
        self.page = p;
    }

    /// Opens a record (mark key or saved-profile id) on the Records page.
    pub fn open_record(&mut self, key: &[u8], tab: i32) {
        if self.page != Page::Records || self.selected_record != key {
            self.push_history();
        }
        self.leave_replays();
        self.nav_direction = if Page::Records as i32 >= self.page as i32 { 1 } else { -1 };
        self.page = Page::Records;
        self.records_tab = tab;
        self.selected_record = key.to_vec();
    }

    pub fn open_player(&mut self, key: &[u8], tab: ProfileTab) {
        if self.page != Page::Players || self.selected_player != key {
            self.push_history();
        }
        self.nav_direction = if Page::Players as i32 >= self.page as i32 { 1 } else { -1 };
        self.page = Page::Players;
        self.selected_player = key.to_vec();
        self.profile_tab = tab;
        self.selected_evidence = 0;
        self.selected_detection = 0;
        self.replay.evidence = 0;
        self.unseen_players.remove(key);
    }

    pub fn back(&mut self) -> bool {
        let Some(e) = self.history.pop() else { return false };
        self.leave_replays();
        self.nav_direction = if e.page as i32 >= self.page as i32 { 1 } else { -1 };
        self.page = e.page;
        self.selected_player = e.player;
        self.profile_tab = e.tab;
        self.settings_section = e.settings_section;
        self.selected_check = e.selected_check;
        true
    }
}

/// A sound with the user's settings (Settings → Sounds).
pub fn play(settings: &Settings, snd: Sound) {
    let on = |key: &str| settings.find(key).is_some_and(|s| s.i() != 0);
    let words = |key: &str| if on(key) { "on" } else { "off" };
    let (all, clicks) = (words("ui.sounds"), words("ui.clickSounds"));
    vigil_ui::sound::report_settings(format!("interface sounds are {all}, click sounds {clicks}"));
    play_if(settings, snd, on("ui.sounds") && (!snd.is_touch() || on("ui.clickSounds")));
}

/// A detection sounds as its own setting says, whether or not the menu has sounds.
pub fn play_detection(settings: &Settings) {
    let tone = settings.find("alerts.tone").map_or(0, |s| s.i());
    play_if(settings, Sound::Notify, matches!(tone, 2 | 3));
}

/// What a pack that was just chosen is like, the one for clicks or the one for alerts: heard with the sounds off, too.
pub fn play_sample(settings: &Settings, touch: bool) {
    play_if(settings, if touch { Sound::On } else { Sound::Notify }, true);
}

/// The pack of this sound. For alerts the first choice is the one that clicks have.
pub fn pack_for(settings: &Settings, snd: Sound) -> Pack {
    let chosen = |key: &str| settings.find(key).map_or(0, |s| s.i());
    match chosen("ui.alertSoundPack") {
        own if own > 0 && !snd.is_touch() => Pack::of(own - 1),
        _ => Pack::of(chosen("ui.soundPack")),
    }
}

/// This sound with the chosen pack and volume, however the switches are.
pub fn preview(settings: &Settings, snd: Sound) {
    play_if(settings, snd, true);
}

fn play_if(settings: &Settings, snd: Sound, enabled: bool) {
    let pack = pack_for(settings, snd);
    let volume = if snd.is_touch() { "ui.soundVolume" } else { "ui.alertSoundVolume" };
    let volume = settings.find(volume).map_or(0.5, |s| s.f());
    vigil_ui::sound::play_sound(snd, enabled, pack, volume);
}

// ── Drawing shorthands ─────────────────────────────────────────────────────────────────────────

/// Bytes as text (player names and keys are bytes; invalid UTF-8 is drawn replaced).
pub fn s(b: &[u8]) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(b)
}

/// `ui.fonts.draw(ui.r, st, x, y, text, c)`.
pub fn txt(ui: &mut Ui, st: TextStyle, x: f32, y: f32, text: &str, c: Color) -> f32 {
    ui.text(&st, x, y, text, c, Align::Left, 0.0)
}

/// `ui.fonts.draw(ui.r, st, x, y, text, c, align, maxWidth)`.
pub fn txta(ui: &mut Ui, st: TextStyle, x: f32, y: f32, text: &str, c: Color, align: Align, max_w: f32) -> f32 {
    ui.text(&st, x, y, text, c, align, max_w)
}

pub fn lh(ui: &mut Ui, st: TextStyle) -> f32 {
    ui.fonts.line_height(&st)
}

pub fn tw(ui: &mut Ui, st: TextStyle, text: &str) -> f32 {
    ui.fonts.width(&st, text)
}
