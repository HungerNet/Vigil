//! `src/game/runtime.cpp`: the runtime: initialization, the client pump, chat commands, the menu's
//! lifecycle, alerts, the match briefing, window input, the interface frame and Status.
//!
//! The C++ runtime was one object on the client thread (with a bootstrap thread that initialized it).
//! Here it is a [`Runtime`] behind one lock: initialization holds it, and every entry from the game
//! takes it without waiting (an entry that finds it held behaves as the C++ did before
//! initialization; in the newer versions it waits a moment for another thread). The interface's callbacks are answered by [`Core`], everything but the driver.

use super::alerts::{alert_marks, build_alert_json, build_alert_legacy, chat_prefix, clicked_player};
use super::chat::ChatReader;
use super::chat_language::{
    BriefingClock, HighlightSettings, HighlightStyle, NickInfo, briefing_line, build_briefing, highlight_style,
    highlight_trigger, resolve_player,
};
use super::class_finder::find_class;
use super::context::ContextDetector;
use super::jvm::{globals, minecraft};
use super::mc::{
    add_to_sent_history, chat_input_text, current_screen, display_screen, is_chat_screen, is_menu_screen,
    lets_vigil_open, menu_host_ready, new_blank_screen, offer_command, play_sound, print_chat, print_json_chat,
    send_chat_message, somebody_is_there,
};
use super::minecraft_util::{
    is_hypixel_server_active, is_valid_ign, lower_ascii, read_minecraft_server_host, trim,
    update_hypixel_server_whitelist,
};
use super::modern::extras::Extras;
use super::modern::highlight::Highlight;
use super::modern::input::{self, Input, Keyboard};
use super::modern::picture::{self, Picture};
use super::players::Players;
use super::servers::Servers;
use super::throws::Throws;
use super::utilities_runtime::{UtilitiesRuntime, bought};
use super::world_render::{is_render_global_hook_installed, render_suspect_highlights, try_install_render_global_hook};
use crate::combat_rules::{self, CombatRules, Wanted};
use crate::copy_to_send::{self, CopyToSend};
use crate::declarations::{
    register_combat_setting, register_engine_settings, register_interface_settings, register_mod_settings,
    register_recorder_setting, register_runtime_settings, register_trial_setting,
};
use crate::env::{Env, Platform};
use crate::game::failure;
use crate::host::{EngineHost, EngineState, HostFiles, HostOptions};
use crate::match_recorder::{self, MatchRecorder, Order};
use crate::registry::Settings;
use crate::services::{DriverState, ServicesCaller, ServicesDriver};
use crate::support::{SettingsSync, TraceWriter};
use crate::sys::services::IdentityHooks;
use crate::turns::Turns;
use crate::ui_driver::{Cursor, EngineRef, UiDriver, UiState};
use crate::ui_host::{Host, build_id, version};
use crate::utilities::{self, ActivityKind};
use crate::{clock, log, paths};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use vigil_app::host::{
    EngineInfo, FaceTexture, HostState, InterfaceInfo, RuntimeStatus, ServicesInfo, SignalStatus, TraceInfo,
};
use vigil_detection::rules::{Combat, Game, Rules};
use vigil_formats::servers::Kind;
use vigil_formats::trace::{GameContext, TraceHeader, WorldFrame};
use vigil_jni::jni::{Jni, Obj, jni_failed};
use vigil_services::service::{Config, FetchResult};

/// `nowMs()`: the high-resolution monotonic clock (the frequency is read once, on first use).
pub fn now_ms() -> f64 {
    static FREQ: OnceLock<i64> = OnceLock::new();
    let freq = *FREQ.get_or_init(clock::perf_frequency);
    let t = clock::perf_counter();
    t as f64 * 1000.0 / freq as f64
}

fn logf(channel: &[u8], line: String) {
    log::write(channel, line.as_bytes());
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// `scheduledPumps_` (counted outside the lock, as the C++ atomic is).
static SCHEDULED_PUMPS: AtomicI32 = AtomicI32::new(0);

/// `notePumpSource`.
pub fn note_pump_source(scheduled_task: bool) {
    if scheduled_task {
        SCHEDULED_PUMPS.fetch_add(1, Ordering::SeqCst);
    }
}

/// Everything of the runtime but the interface driver: it answers the interface's queries.
#[derive(Debug)]
pub struct Core {
    env: Env,
    dll_dir: PathBuf,
    data_dir: PathBuf,
    hwnd: usize,
    host: EngineHost,
    engine_generation: u64,
    settings: Settings,
    settings_sync: SettingsSync,
    trace: TraceWriter,
    last_trace_path: String,
    extras: Extras,
    extras_1_8_9: super::extras::Extras,
    throws: Throws,
    copy: CopyToSend,
    pending_world_change: bool,
    sampler: Players,
    highlight: Highlight,
    picture: Picture,
    keyboard: Keyboard,
    context: ContextDetector,
    chat: ChatReader,
    utilities: UtilitiesRuntime,
    caller_set: bool,
    services: ServicesDriver,
    identity_config: Arc<Mutex<Config>>,
    alert_seq: u64,
    pending_chat: Vec<Vec<u8>>,
    briefing_clock: BriefingClock,
    last_pump_ms: f64,
    last_hook_try_ms: f64,
    last_chat_ms: f64,
    last_offer_ms: f64,
    last_host_read: f64,
    started_ms: f64,
    in_pump: bool,
    server_host: Vec<u8>,
    servers: Servers,
    hypixel: bool,
    combat: CombatRules,
    recorder: MatchRecorder,
    pumps_in_window: i32,
    frames_in_window: i32,
    rate_window_start: f64,
    pump_rate: f64,
    frame_rate: f64,
    scheduled_rate: f64,
    scheduled_at_window_start: i32,
    launcher_signaled: bool,
    activation_chat_pending: bool,
    menu_screen: Obj,
    /// The screen that the menu was opened over, to go back to: a global reference, or null.
    screen_before: Obj,
    /// The same for the screen that a mod list was given last, which the game may show or not.
    before_offered: Obj,
    menu_on_screen: bool,
    open_request: u32,
    menu_visible: bool,
    screen_open: bool,
    chat_open: bool,
    chat_input: Vec<u8>,
    pending_command: Vec<u8>,
    pending_reports: VecDeque<Vec<u8>>,
    focus_request: Vec<u8>,
    open_page: Vec<u8>,
    search_request: Vec<u8>,
    search_requested: bool,
    new_session_requested: bool,
    world_hook_needed: bool,
    last_rendered_menu_state: bool,
    /// A key, a click or a movement for the open menu since the last pump; where the mouse was; when the game was told.
    menu_used: bool,
    menu_mouse: isize,
    menu_use_told: f64,
    /// The driver's status as of the interface call in progress (`uiDriver_.status()`).
    ui_status: InterfaceInfo,
}

/// `Runtime`.
#[derive(Debug)]
pub struct Runtime {
    initialized: bool,
    ui: UiDriver,
    core: Core,
}

static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);

/// The runtime, waiting for it (initialization and shutdown).
pub fn lock() -> MutexGuard<'static, Option<Runtime>> {
    RUNTIME.lock().unwrap_or_else(PoisonError::into_inner)
}

static TURNS: Turns = Turns::new();

/// Runs `f` on the initialized runtime if it is free now (a game entry); None otherwise. In the newer versions it waits a moment for another
/// thread (`turns.rs`).
pub fn with_runtime<R>(f: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
    let mut guard = TURNS.take(&RUNTIME, crate::sys::current_thread_id(), crate::names::is_modern())?;
    guard.as_mut().filter(|r| r.initialized).map(f)
}

/// Calls the interface driver with the core answering its callbacks.
macro_rules! app {
    ($rt:expr, $method:ident($($arg:expr),*)) => {{
        $rt.core.ui_status = $rt.ui.status();
        $rt.ui.$method(&mut $rt.core $(, $arg)*)
    }};
}

impl Core {
    fn offer(&mut self, env: &dyn Jni, before: Obj) {
        if !self.before_offered.is_null() {
            env.delete_global_ref(self.before_offered);
        }
        self.before_offered = if before.is_null() { Obj::NULL } else { env.new_global_ref(before) };
    }

    /// The menu's screen is this one now, and `before` the one to go back to. Whether Java keeps it.
    fn keep_menu_screen(&mut self, env: &dyn Jni, screen: Obj, before: Obj) -> bool {
        let kept = env.new_global_ref(screen);
        if kept.is_null() || env.exception_check() {
            jni_failed(env);
            return false;
        }
        if !self.menu_screen.is_null() {
            env.delete_global_ref(self.menu_screen);
        }
        self.menu_screen = kept;
        self.menu_on_screen = true;
        self.forget_the_screen_before(env);
        if !before.is_null() {
            self.screen_before = env.new_global_ref(before);
        }
        true
    }

    fn forget_the_screen_before(&mut self, env: &dyn Jni) {
        if !self.screen_before.is_null() {
            env.delete_global_ref(self.screen_before);
            self.screen_before = Obj::NULL;
        }
    }

    fn highlight_settings(&self) -> HighlightSettings {
        HighlightSettings {
            threshold: self.settings.find("highlight.threshold").map_or(0.0, |s| s.f()),
            fill: self.on("highlight.fill"),
            confirmed_too: self.on("highlight.confirmed"),
            markers: self.on("highlight.markers"),
        }
    }

    fn new(platform: Box<dyn Platform>) -> Core {
        Core {
            env: Env(platform),
            dll_dir: PathBuf::new(),
            data_dir: PathBuf::new(),
            hwnd: 0,
            host: EngineHost::new(),
            engine_generation: 0,
            settings: Settings::new(version().as_bytes()),
            settings_sync: SettingsSync::default(),
            trace: TraceWriter::default(),
            last_trace_path: String::new(),
            extras: Extras::new(find_class),
            extras_1_8_9: super::extras::Extras::default(),
            throws: Throws::default(),
            copy: CopyToSend::default(),
            pending_world_change: false,
            sampler: Players::default(),
            highlight: Highlight::default(),
            picture: Picture::default(),
            keyboard: Keyboard::default(),
            context: ContextDetector::default(),
            chat: ChatReader::default(),
            utilities: UtilitiesRuntime::default(),
            caller_set: false,
            services: ServicesDriver::new(),
            identity_config: Arc::default(),
            alert_seq: 0,
            pending_chat: Vec::new(),
            briefing_clock: BriefingClock::default(),
            last_pump_ms: 0.0,
            last_hook_try_ms: 0.0,
            last_chat_ms: 0.0,
            last_offer_ms: 0.0,
            last_host_read: 0.0,
            started_ms: 0.0,
            in_pump: false,
            server_host: Vec::new(),
            servers: Servers::default(),
            hypixel: false,
            combat: CombatRules::default(),
            recorder: MatchRecorder::default(),
            pumps_in_window: 0,
            frames_in_window: 0,
            rate_window_start: 0.0,
            pump_rate: 0.0,
            frame_rate: 0.0,
            scheduled_rate: 0.0,
            scheduled_at_window_start: 0,
            launcher_signaled: false,
            activation_chat_pending: false,
            menu_screen: Obj::NULL,
            screen_before: Obj::NULL,
            before_offered: Obj::NULL,
            menu_on_screen: false,
            open_request: 0,
            menu_visible: false,
            screen_open: false,
            chat_open: false,
            chat_input: Vec::new(),
            pending_command: Vec::new(),
            pending_reports: VecDeque::new(),
            focus_request: Vec::new(),
            open_page: Vec::new(),
            search_request: Vec::new(),
            search_requested: false,
            new_session_requested: false,
            world_hook_needed: false,
            last_rendered_menu_state: false,
            menu_used: false,
            menu_mouse: 0,
            menu_use_told: 0.0,
            ui_status: InterfaceInfo::default(),
        }
    }

    fn on(&self, key: &str) -> bool {
        self.settings.get_bool(key, false)
    }

    /// `identity::currentConfig()`, as of the last settings change (the worker reads this snapshot).
    fn identity_config(&self) -> Config {
        crate::services::identity_config(&self.settings)
    }

    /// How people fight on this server, by what was read last.
    fn follow_combat(&mut self, now: f64) {
        if !crate::names::is_modern() {
            return;
        }
        let wanted = match (Wanted::of(self.settings.get_number(combat_rules::SETTING, 0.0)), self.servers.combat()) {
            (Wanted::Automatic, Some(there)) => Wanted::There(there),
            (wanted, _) => wanted,
        };
        if self.combat.follow(wanted, self.hypixel, self.sampler.attack_speed(), now) {
            logf(b"runtime", format!("combat rules: {} ({})", self.combat.rules().name(), self.combat.why()));
        }
    }

    /// Records the match that is going on, if that is wanted.
    fn record_matches(&mut self, now: f64) {
        if !crate::names::is_modern() {
            return;
        }
        let in_match = self.host.query_state().in_match;
        match self.recorder.follow(self.on(match_recorder::SETTING), in_match, self.trace.active(), now) {
            Some(Order::Start) => {
                match_recorder::make_room(&self.data_dir.join("traces"));
                self.record_to(
                    &match_recorder::name(&stamp()),
                    match_recorder::MOST_FRAMES,
                    match_recorder::MOST_BYTES,
                );
            }
            Some(Order::Stop) => self.stop_recording("the match is over"),
            None => {}
        }
    }

    fn stop_recording(&mut self, why: &str) {
        if self.trace.active() {
            self.trace.stop(why);
            let (f, b) = (self.trace.frames(), self.trace.bytes());
            logf(b"runtime", format!("trace recording stopped: {f} frames, {b} bytes"));
        }
    }

    fn record_to(&mut self, name: &str, most_frames: i32, most_bytes: u64) -> bool {
        let path = self.data_dir.join("traces").join(name);
        let path = path.to_string_lossy().into_owned();
        let header = TraceHeader {
            vigil: version().as_bytes().to_vec(),
            build: build_id().as_bytes().to_vec(),
            started_epoch_ms: clock::epoch_ms(),
            note: self.server_host.clone(),
            game: match crate::names::game() {
                Game::V1_8_9 => Vec::new(),
                other => other.version().into(),
            },
            modern_combat: self.combat.rules() == Combat::Modern,
            ..TraceHeader::default()
        };
        if !self.trace.start_with(&path, &header, most_frames, most_bytes) {
            logf(b"runtime", format!("trace recording could not start: {path}"));
            return false;
        }
        logf(b"runtime", format!("trace recording started: {path}"));
        self.last_trace_path = path;
        self.extras.begin();
        self.extras_1_8_9.begin();
        true
    }

    /// `syncSettings`: the registry to the engine host when it changed.
    fn sync_settings(&mut self) {
        self.host.set_rules(Rules {
            game: crate::names::game(),
            trial_alerts: self.on("alerts.trial"),
            combat: self.combat.rules(),
        });
        crate::compatibility::allow(self.on("general.compatibility") && self.on("ui.onboarded"));
        crate::new_version::allow(self.on("mod.looksForUpdates") && self.on("ui.onboarded"));
        crate::new_version::fetch_by_itself(self.on("mod.updatesItself") && !self.host.query_state().in_match);
        if let Some(config) = self.settings_sync.sync(self.host.schema(), &self.settings) {
            self.host.set_config(&config);
            *self.identity_config.lock().unwrap_or_else(PoisonError::into_inner) = self.identity_config();
        }
    }

    fn follow_engine(&mut self) {
        if self.host.engine_generation() == self.engine_generation {
            return;
        }
        self.engine_generation = self.host.engine_generation();
        self.alert_seq = self.alert_seq.min(self.host.query_state().alert_seq);
        let reason = self.host.status().reason;
        logf(b"runtime", format!("the runtime follows the restarted Rust engine ({reason})"));
    }

    /// A key, a button, the wheel, or a mouse that really moved (Windows also sends "moved" when a window under it changes).
    fn note_use_of_the_menu(&mut self, msg: u32, lparam: isize) {
        self.menu_used |= match msg {
            WM_MOUSEMOVE => std::mem::replace(&mut self.menu_mouse, lparam) != lparam,
            WM_KEYDOWN..=WM_CHAR | WM_SYSKEYDOWN | WM_LBUTTONDOWN..=WM_MOUSEWHEEL => true,
            _ => false,
        };
    }

    fn update_rates(&mut self, now: f64) {
        if self.rate_window_start <= 0.0 {
            self.rate_window_start = now;
        }
        let span = now - self.rate_window_start;
        if span >= 1000.0 {
            self.pump_rate = f64::from(self.pumps_in_window) * 1000.0 / span;
            self.frame_rate = f64::from(self.frames_in_window) * 1000.0 / span;
            let scheduled = SCHEDULED_PUMPS.load(Ordering::SeqCst);
            self.scheduled_rate = f64::from(scheduled - self.scheduled_at_window_start) * 1000.0 / span;
            self.scheduled_at_window_start = scheduled;
            self.pumps_in_window = 0;
            self.frames_in_window = 0;
            self.rate_window_start = now;
        }
    }

    fn read_chat(&mut self, env: &dyn Jni, mc: Obj, now: f64) {
        if now - self.last_chat_ms < 50.0 {
            return;
        }
        self.last_chat_ms = now;
        for line in self.chat.poll(env, mc) {
            let c = self.caller_set.then_some(&self.services as &dyn ServicesCaller);
            let pregame = self.context.bedwars_pregame();
            self.utilities.on_chat(c, &self.settings, &line, pregame, self.hypixel, now);
            self.services.on_chat_line(&line);
            if self.pending_chat.len() < 64 {
                self.pending_chat.push(line);
            }
        }
    }

    fn dispatch_alerts(&mut self, env: &dyn Jni, mc: Obj) {
        if self.host.query_state().alert_seq <= self.alert_seq {
            return;
        }
        for a in self.host.query_alerts(self.alert_seq) {
            if a.seq <= self.alert_seq {
                continue;
            }
            self.alert_seq = a.seq;
            if self.on("alerts.chat") {
                let cm = alert_marks(&a);
                if !print_json_chat(env, mc, &build_alert_json(&a, self.on("alerts.clickReport"), &cm)) {
                    print_chat(env, mc, &build_alert_legacy(&a, &cm));
                }
            }
            if self.on("alerts.sound") {
                play_sound(env, mc, c"note.pling", 1.6);
            }
        }
    }

    fn announce_match(&mut self, env: &dyn Jni, mc: Obj) {
        if !self.briefing_clock.due(self.host.query_state()) {
            return;
        }
        if self.settings.find("alerts.briefing").is_none_or(|m| m.i() != 2) {
            return;
        }
        let services = &self.services;
        let nicks = |key: &[u8]| {
            services.facade().find(key).map(|p| NickInfo {
                nicked: p.nicked,
                real_name: p.real_name.clone(),
                candidates: p.candidates.clone(),
            })
        };
        let line = briefing_line(&build_briefing(self.host.query_players(), Some(&nicks)));
        if !line.is_empty() {
            print_chat(env, mc, &line);
        }
    }

    fn ensure_hooks(&mut self, env: &dyn Jni, mc: Obj) {
        let now = now_ms();
        // 1.21.11 has no such class; its highlight is drawn with the interface (`mark_suspects`).
        if !self.on("highlight.enabled") || is_render_global_hook_installed() || crate::names::is_modern() {
            return;
        }
        if !self.world_hook_needed {
            let threshold = self.settings.find("highlight.threshold").map_or(0.0, |s| s.f());
            let confirmed = self.on("highlight.confirmed");
            let Some(r) = highlight_trigger(self.host.query_players(), threshold, confirmed) else { return };
            let name = String::from_utf8_lossy(&r.name).into_owned();
            self.world_hook_needed = true;
            logf(b"runtime", format!("world highlight needed ({name}); installing the RenderGlobal hook"));
        }
        if now - self.last_hook_try_ms < 2000.0 {
            return;
        }
        self.last_hook_try_ms = now;
        let loader = globals().inject_class_loader;
        try_install_render_global_hook(env, mc, loader);
    }

    /// `runCommand`: `/vigil …` typed in chat.
    fn run_command(&mut self, env: &dyn Jni, mc: Obj, raw: &[u8]) {
        let args = trim(if raw.len() > 6 { &raw[6..] } else { b"" }).to_vec();
        let lower = lower_ascii(&args);
        const PAGES: [&[u8]; 7] =
            [b"overview", b"players", b"records", b"checks", b"utilities", b"settings", b"status"];
        if lower.is_empty() {
            self.open_request = 2;
            return;
        }
        if lower == b"help" {
            let line = cat(&[
                &chat_prefix(),
                "\u{a7}f/vigil \u{a7}7open  \u{a7}f/vigil <player> \u{a7}7investigate  \u{a7}f/vigil search <text>  "
                    .as_bytes(),
                "\u{a7}f/vigil status  \u{a7}f/vigil reset \u{a7}7new session".as_bytes(),
            ]);
            print_chat(env, mc, &line);
            return;
        }
        if lower == b"reset" {
            self.new_session_requested = true;
            return;
        }
        if let Some(p) = PAGES.iter().find(|p| **p == lower.as_slice()) {
            self.open_page = p.to_vec();
            self.open_request = 2;
            return;
        }
        if lower.starts_with(b"search") {
            self.search_request = trim(&args[6..]).to_vec();
            self.search_requested = true;
            self.open_request = 2;
            return;
        }
        self.open_player(&args);
    }

    /// Opens the menu on a player, or on a search for the name if the match has none like it.
    fn open_player(&mut self, name: &[u8]) {
        self.focus_request = resolve_player(self.host.query_players(), &lower_ascii(name));
        if self.focus_request.is_empty() {
            self.search_request = name.to_vec();
            self.search_requested = true;
        }
        self.open_request = 2;
    }

    fn signal_summary_text(&self) -> String {
        if !self.sampler.resolved() {
            return "Waiting for the game world".into();
        }
        let s = self.sampler.signals();
        let missing: Vec<&str> = [
            (s.server_positions, "server positions"),
            (s.head_rotation, "head rotation"),
            (s.move_attribute, "movement attribute"),
            (s.potions, "potion effects"),
            (s.blocks, "block probes"),
            (s.held_item, "held items"),
            (s.swing, "arm swings"),
            (s.hurt, "hurt animations"),
        ]
        .into_iter()
        .filter(|(ok, _)| !ok)
        .map(|(_, what)| what)
        .collect();
        if missing.is_empty() { "All signals available".into() } else { format!("Unavailable: {}", missing.join(", ")) }
    }
}

fn host_state_of(e: EngineState) -> HostState {
    match e {
        EngineState::Unavailable => HostState::Unavailable,
        EngineState::Running => HostState::Running,
        EngineState::Restarted => HostState::Restarted,
        EngineState::Stopped => HostState::Stopped,
    }
}

fn driver_state_of(d: DriverState) -> HostState {
    match d {
        DriverState::Unavailable => HostState::Unavailable,
        DriverState::Running => HostState::Running,
        DriverState::Restarted => HostState::Restarted,
        DriverState::Stopped => HostState::Stopped,
    }
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

impl Host for Core {
    fn settings(&mut self) -> &mut Settings {
        &mut self.settings
    }
    fn services(&self) -> &ServicesDriver {
        &self.services
    }
    fn marks_path(&self) -> PathBuf {
        self.data_dir.join("history").join("marks.json")
    }
    fn report_player(&mut self, name: &[u8]) {
        if is_valid_ign(name) {
            self.pending_reports.push_back(name.to_vec());
        }
    }
    fn open_folder(&mut self, path: &[u8]) {
        self.env.shell_open(path);
    }
    fn data_directory(&self) -> PathBuf {
        self.data_dir.clone()
    }
    fn connected_to_hypixel(&self) -> bool {
        is_hypixel_server_active()
    }
    fn signal_summary(&self) -> String {
        self.signal_summary_text()
    }
    fn new_session(&mut self) {
        self.new_session_requested = true;
    }

    fn runtime_status(&self) -> RuntimeStatus {
        let mut st = RuntimeStatus {
            hosted: true,
            uptime_sec: (now_ms() - self.started_ms) / 1000.0,
            jvm_attached: self.env.jvm_attached(),
            client_pump: self.scheduled_rate > 0.5,
            pumps_per_second: self.pump_rate,
            place: crate::names::place(),
            ..RuntimeStatus::default()
        };
        // The game itself calls Vigil: one place.
        st.present_slots = if picture::calls() { 1 } else { self.env.present_hook_slots() };
        st.present_hook = st.present_slots > 0;
        st.frames_per_second = self.frame_rate;
        // Where the game hands on what is pressed and clicked, Vigil needs no hook of the window.
        st.input_hook = self.env.window_hook_active() || input::from_the_game();
        st.menu_host = menu_host_ready();
        st.world_hook_wanted = self.on("highlight.enabled") && self.world_hook_needed;
        st.world_hook = is_render_global_hook_installed();
        st.sampler_resolved = self.sampler.resolved();
        if self.sampler.resolved() {
            let s = self.sampler.signals();
            let sig = |name: &str, available: bool, feeds: &str| SignalStatus {
                name: name.into(),
                available,
                feeds: feeds.into(),
            };
            st.signals = vec![
                sig("Server positions", s.server_positions, "Speed, BHop, Reach, KillAura"),
                sig("Head rotation", s.head_rotation, "KillAura"),
                sig("Movement attribute", s.move_attribute, "Speed, BHop, NoSlow"),
                sig("Potion effects", s.potions, "Speed, BHop"),
                sig("Block probes", s.blocks, "Speed, BHop, Velocity, Scaffold"),
                sig("Held items", s.held_item, "AutoBlock, NoSlow, Scaffold"),
                sig("Arm swings", s.swing, "AutoClicker, KillAura, Reach"),
                sig("Hurt animations", s.hurt, "Velocity, hit attribution"),
                sig("Player list", s.tab_list, "NPC and bot filtering"),
                sig("Player latency", s.latency, "Velocity response window"),
                sig("Player skins", s.skins, "player faces"),
            ];
        }
        st.hypixel = self.hypixel;
        if crate::names::is_modern() {
            (st.combat, st.combat_why) = (self.combat.in_short(), self.combat.why().into());
        }
        st.server = self.servers.shown(&text(&self.server_host));
        st.chat_reader = self.chat.available();
        st.chat_lines = self.chat.lines_read();
        st.data_dir = self.data_dir.to_string_lossy().into_owned();
        st.runtime_version = version().into();
        st.runtime_build = build_id().into();
        if self.sampler.resolved() {
            let b = self.sampler.bindings();
            st.bindings_total = b.total;
            st.bindings_missing = b.missing;
            st.bindings_obfuscated = b.obfuscated;
            st.binding_notes = b.notes.clone();
        }
        let hs = self.host.status();
        st.engine = EngineInfo {
            state: host_state_of(hs.state),
            reason: hs.reason,
            restarts: hs.restarts,
            build_info: text(&hs.rust_build),
            abi: hs.abi,
            frames: hs.frames,
            queries: hs.queries,
            host_avg_micros: hs.avg_micros,
            host_peak_micros: hs.peak_micros,
        };
        let ds = self.services.status();
        st.services = ServicesInfo {
            state: driver_state_of(ds.state),
            reason: ds.reason,
            restarts: ds.restarts,
            calls: ds.calls,
            sections: ds.sections,
            view_checks: ds.view_checks,
            requests: ds.requests,
            avg_micros: ds.avg_micros,
            peak_micros: ds.peak_micros,
            build_info: text(&ds.build_info),
            abi: ds.abi,
        };
        st.interface = self.ui_status.clone();
        st
    }

    fn player_face(&mut self, key: &[u8]) -> Option<FaceTexture> {
        let texture = self.sampler.face_texture(key)?;
        Some(FaceTexture { texture, ..FaceTexture::default() })
    }

    fn trace_info(&self) -> TraceInfo {
        let active = self.trace.active();
        TraceInfo {
            supported: true,
            active,
            path: if active { self.trace.path().to_owned() } else { self.last_trace_path.clone() },
            frames: self.trace.frames(),
            bytes: self.trace.bytes(),
            stop_reason: self.trace.stop_reason().to_owned(),
            copy: self.copy.state(),
        }
    }

    fn copy_trace(&mut self) -> bool {
        let last = Some(PathBuf::from(&self.last_trace_path)).filter(|p| p.is_file());
        let Some(last) = last.or_else(|| copy_to_send::newest(&self.data_dir.join("traces"))) else { return false };
        !self.trace.active() && self.copy.start(&last)
    }

    fn set_trace_recording(&mut self, on: bool) -> bool {
        if !on {
            self.stop_recording("stopped by you");
            return true;
        }
        if self.trace.active() {
            return true;
        }
        let name = format!("trace-{}.vtrace", stamp());
        self.record_to(&name, TraceWriter::DEFAULT_MAX_FRAMES, TraceWriter::DEFAULT_MAX_BYTES)
    }
}

/// The time now, as it stands in the name of a file.
fn stamp() -> String {
    let t = clock::local_time(clock::time_now());
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.year + 1900, t.mon + 1, t.mday, t.hour, t.min, t.sec)
}

// Window messages and keys (winuser.h).
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_SETCURSOR: u32 = 0x0020;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_RBUTTONDBLCLK: u32 = 0x0206;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MBUTTONUP: u32 = 0x0208;
const WM_MOUSEWHEEL: u32 = 0x020A;
const VK_RETURN: i32 = 0x0D;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const VK_ESCAPE: i32 = 0x1B;
const VK_F2: i32 = 0x71;
const VK_F4: i32 = 0x73;
const VK_F11: i32 = 0x7A;
const VK_LCONTROL: i32 = 0xA2;
const VK_RCONTROL: i32 = 0xA3;
const VK_LMENU: i32 = 0xA4;
const VK_RMENU: i32 = 0xA5;
const MAPVK_VSC_TO_VK_EX: u32 = 3;
const HTCLIENT: usize = 1;
const IDC_ARROW: usize = 32512;
const IDC_IBEAM: usize = 32513;
const IDC_SIZEWE: usize = 32644;
const IDC_HAND: usize = 32649;

fn x_of(lparam: isize) -> i32 {
    i32::from(lparam as u16 as i16)
}

fn y_of(lparam: isize) -> i32 {
    i32::from((lparam >> 16) as u16 as i16)
}

/// Whether the window hears of a key or a button that is let go while the menu is open. The modern games' windows (GLFW, SDL) remember what is
/// down: without its end, the F11 that they were left would be held for ever and the next one only a repetition, and a key held when the
/// menu opened would still be held after it. An end without a beginning they leave alone. (1.8.9 does not mind; its recordings say that
/// the menu keeps them.)
fn window_hears_the_end() -> bool {
    crate::names::is_modern()
}

/// Alt, while the menu is open. The window of 26.3 and later (SDL) makes "close" of Alt+F4 itself, and only if it saw Alt go down.
/// (1.8.9 leaves that to Windows; its recordings say that the menu keeps the key.)
fn is_for_the_window_too(vk: i32) -> bool {
    (vk == VK_LMENU || vk == VK_RMENU) && crate::names::is_modern()
}

impl Runtime {
    /// A runtime that is not initialized yet, over the platform.
    pub fn new(platform: Box<dyn Platform>) -> Runtime {
        Runtime { initialized: false, ui: UiDriver::default(), core: Core::new(platform) }
    }

    pub fn initialized(&self) -> bool {
        self.initialized
    }

    /// The restart of the failure policy (`failure`, D11): the adapter's caches and bindings are dropped,
    /// to be resolved again; the engine, services, interface and registry are kept.
    pub fn restart_adapter(&mut self) {
        let c = &mut self.core;
        // The failed pump did not come to its end: without this every later one would return at once.
        c.in_pump = false;
        c.sampler = Players::default();
        c.context = ContextDetector::default();
        c.chat = ChatReader::default();
        c.utilities = UtilitiesRuntime::default();
        c.highlight = Highlight::default();
        crate::game::mc::drop_bindings();
        crate::game::world_render::drop_bindings();
    }

    /// After the policy's stop: the menu host screen's global reference is released (once).
    pub fn release_menu_screen(&mut self, env: &dyn Jni) {
        let c = &mut self.core;
        if !c.menu_screen.is_null() {
            env.delete_global_ref(c.menu_screen);
            c.menu_screen = Obj::NULL;
        }
        c.forget_the_screen_before(env);
        c.offer(env, Obj::NULL);
    }

    /// `initialize`: on the bootstrap thread, holding the runtime's lock.
    pub fn initialize(&mut self, dll_directory: &Path, game_window: usize) {
        if self.initialized {
            return;
        }
        let c = &mut self.core;
        c.dll_dir = dll_directory.to_path_buf();
        c.hwnd = game_window;
        c.started_ms = now_ms();
        c.data_dir = paths::data_directory(&c.dll_dir);
        let logs = c.data_dir.join("logs");
        let _ = std::fs::create_dir_all(&logs);
        log::init(&logs);
        log::write(b"vigil", b"Vigil starting");
        if paths::migrate_legacy_data(&c.dll_dir.join("vigil"), &c.data_dir) {
            log::write(b"vigil", b"migrated settings and history from the previous data folder");
        }
        c.host.set_rules(Rules { game: crate::names::game(), ..Rules::default() });
        c.host.initialize();
        let schema = c.host.schema().clone();
        register_engine_settings(&mut c.settings, &schema);
        register_runtime_settings(&mut c.settings);
        if crate::names::is_modern() || crate::replay::has_settings_of(4) {
            register_trial_setting(&mut c.settings);
        }
        if crate::names::is_modern() {
            register_combat_setting(&mut c.settings);
            register_recorder_setting(&mut c.settings);
        }
        register_interface_settings(&mut c.settings);
        if crate::names::place().by_mod && crate::replay::has_settings_of(5) {
            register_mod_settings(&mut c.settings);
        }
        let s = &mut c.settings;
        s.set_path(&c.data_dir.join("config.json"));
        if !s.load() {
            let legacy = c.dll_dir.join("vigil_toggles.json");
            let n = s.import_legacy(
                &legacy,
                &[
                    ("anticheat", "general.monitoring"),
                    ("ac_flagsound", "alerts.sound"),
                    ("ac_killaura", "checks.killaura.enabled"),
                    ("ac_bhop", "checks.bhop.enabled"),
                    ("ac_autoblock", "checks.autoblock.enabled"),
                    ("ac_noslow", "checks.noslow.enabled"),
                    ("ac_scaffold", "checks.keepy.enabled"),
                    ("ac_scaffoldb", "checks.flatscaff.enabled"),
                    ("ac_legitscaff", "checks.legitscaff.enabled"),
                    ("autoWho", "utilities.autoWho"),
                    ("fastBuy", "utilities.fastBuy"),
                    ("partyDetector", "utilities.partyChat"),
                ],
            );
            if n > 0 {
                logf(b"vigil", format!("migrated {n} legacy settings"));
            }
            s.save();
        }
        {
            let history = c.data_dir.join("history");
            let files = HostFiles {
                history: history.join("players.json"),
                marks: history.join("marks.json"),
                journal: c.data_dir.join("sessions"),
            };
            c.sync_settings();
            let now = now_ms();
            c.host.start(files, HostOptions::default(), now);
            c.engine_generation = c.host.engine_generation();
        }
        let st = c.host.query_state();
        if st.marks_read_only {
            let note = text(&st.marks_load_note);
            logf(b"vigil", format!("records: {note}"));
        }
        {
            *c.identity_config.lock().unwrap_or_else(PoisonError::into_inner) = c.identity_config();
            let config = Arc::clone(&c.identity_config);
            let hooks = IdentityHooks {
                config: Some(Arc::new(move || config.lock().unwrap_or_else(PoisonError::into_inner).clone())),
                fetch: Some(Arc::new(|url: &[u8]| {
                    // The transport is the environment's: on the tape, so strict replay answers it.
                    let ins = vigil_jni::record::exchange(
                        vigil_jni::tape::tag::PLATFORM,
                        vigil_jni::taps::platform::HTTP_GET,
                        vec![vigil_jni::tape::Value::Bytes(vigil_jni::taps::mask_url(url))],
                        || {
                            let (ok, r) = match crate::sys::http::get(url, version().as_bytes(), 8000) {
                                Ok(r) => (true, r),
                                Err(r) => (false, r),
                            };
                            vec![
                                vigil_jni::tape::Value::Bool(ok),
                                vigil_jni::tape::Value::Int(r.status),
                                vigil_jni::tape::Value::Bytes(r.body),
                                vigil_jni::tape::Value::Bytes(r.error.into_bytes()),
                            ]
                        },
                    );
                    let bytes = |k: usize| ins.get(k).map_or_else(Vec::new, |v| v.as_bytes().to_vec());
                    FetchResult {
                        ok: ins.first().is_some_and(vigil_jni::tape::Value::as_bool),
                        status: ins.get(1).map_or(0, |v| v.as_i64() as i32),
                        body: bytes(2),
                        error: bytes(3),
                    }
                })),
                log: Some(Arc::new(|line: &[u8]| log::write(b"identity", line))),
                ..IdentityHooks::default()
            };
            c.services.start(hooks);
            c.caller_set = true;
        }
        app!(self, start());
        if !vigil_jni::record::replaying() {
            crate::compatibility::start(&self.core.data_dir);
            if self.core.settings.find("mod.looksForUpdates").is_some() {
                crate::new_version::start(&self.core.data_dir);
            }
        }
        self.initialized = true;
    }

    /// `pump`: the client pump (about every 15 ms on the client thread).
    pub fn pump(&mut self, env: &dyn Jni, mc: Obj) {
        if !self.initialized || mc.is_null() || self.core.in_pump {
            return;
        }
        let now = now_ms();
        let c = &mut self.core;
        if now - c.last_pump_ms < 15.0 {
            return;
        }
        c.last_pump_ms = now;
        c.in_pump = true;
        c.picture.begin(env, find_class, mc);
        if input::from_the_game() {
            c.keyboard.begin(env, find_class, mc);
        }
        if c.menu_used && now - c.menu_use_told >= 1000.0 {
            (c.menu_used, c.menu_use_told) = (false, now);
            somebody_is_there(env, mc);
        }
        c.pumps_in_window += 1;
        c.update_rates(now);
        c.follow_combat(now);
        c.sync_settings();
        let mc_class = env.get_object_class(mc);
        update_hypixel_server_whitelist(env, mc, mc_class);
        if now - c.last_host_read > 2000.0 {
            c.last_host_read = now;
            c.server_host = read_minecraft_server_host(env, mc, mc_class).unwrap_or_default();
        }
        env.delete_local_ref(mc_class);
        jni_failed(env);
        c.hypixel = is_hypixel_server_active();
        if crate::replay::has_settings_of(6) && c.servers.follow(&c.settings, &c.server_host) {
            logf(b"runtime", format!("server profile: {}", c.servers.name()));
        }
        let allowed = c.hypixel || c.servers.are_wanted() || c.on("general.anyServer");
        if allowed {
            c.context.poll(env, mc, now);
        }
        c.read_chat(env, mc, now);
        let mut frame = WorldFrame::default();
        let mut world_changed = false;
        let sampled = {
            let services = &c.services;
            let observe = |k: &[u8], n: &[u8], u: &[u8], t: &[u8]| services.observe(k, n, u, t);
            c.sampler.sample(env, mc, &mut frame, &mut world_changed, &observe)
        };
        if sampled {
            failure::plant_inside(failure::entry::PUMP);
        }
        if world_changed {
            c.host.world_changed();
            c.follow_engine();
            let caller = c.caller_set.then_some(&c.services as &dyn ServicesCaller);
            c.utilities.on_world_changed(caller);
            c.services.reset_game();
            c.context.world_changed();
            c.pending_world_change = true;
        }
        if sampled {
            frame.time_ms = now;
            let mut bodies = c.sampler.take_bodies();
            if !crate::names::is_modern()
                && crate::replay::sees_throws()
                && c.throws.may_have_thrown(&frame, world_changed)
            {
                let potions = c.extras_1_8_9.potions(env, mc);
                c.throws.tell(&frame, &potions, &mut bodies);
            }
            let (context, detail) = if !allowed {
                (GameContext::Unknown, &b""[..])
            } else if c.servers.kind() == Kind::Smp && !c.hypixel {
                c.context.of_an_smp()
            } else if c.hypixel || !c.servers.are_wanted() && !crate::names::is_modern() {
                c.context.of_this_world()
            } else {
                c.context.anywhere(&frame, &bodies)
            };
            (frame.context, frame.context_detail) = (context, detail.to_vec());
            frame.chat = std::mem::take(&mut c.pending_chat);
            frame.world_changed = c.pending_world_change;
            c.pending_world_change = false;
            if c.trace.active() {
                let more = if crate::names::is_modern() {
                    c.extras.read(env, mc, &frame)
                } else {
                    c.extras_1_8_9.read(env, mc, &frame)
                };
                c.trace.write(&frame, &bodies, &more);
                if !c.trace.active() {
                    logf(b"runtime", format!("trace recording stopped: {}", c.trace.stop_reason()));
                }
            }
            c.host.set_bodies(bodies);
            c.host.frame(&frame);
            c.follow_engine();
            let spawns = c.sampler.take_spawns();
            let caller = c.caller_set.then_some(&c.services as &dyn ServicesCaller);
            c.utilities.on_spawns(caller, &spawns, now);
            c.announce_match(env, mc);
            c.record_matches(now);
            // (Only the mod looks for one. A tape would not know why this is said.)
            if !vigil_jni::record::active()
                && let Some((newer, words)) = crate::new_version::to_tell()
            {
                let line = format!("\u{a7}fVigil {newer} {words}");
                print_chat(env, mc, &cat(&[&chat_prefix(), line.as_bytes()]));
            }
        }
        {
            let caller = c.caller_set.then_some(&c.services as &dyn ServicesCaller);
            let available = c.chat.available();
            c.utilities.update(caller, &c.settings, env, mc, &c.context, c.hypixel, available, now);
        }
        for a in c.services.take_announcements() {
            let Some(bar) = a.iter().position(|&b| b == b'|') else { continue };
            let (name, real) = (&a[..bar], &a[bar + 1..]);
            let line = cat(&[
                &chat_prefix(),
                "\u{a7}f".as_bytes(),
                name,
                " \u{a7}8\u{2192} \u{a7}a".as_bytes(),
                real,
                " \u{a7}7(likely; see /vigil ".as_bytes(),
                name,
                b")",
            ]);
            print_chat(env, mc, &line);
        }
        c.services.flush();
        if std::mem::take(&mut c.new_session_requested) {
            c.host.reset_session(now);
            c.follow_engine();
            c.alert_seq = c.host.query_state().alert_seq;
            print_chat(env, mc, &cat(&[&chat_prefix(), "\u{a7}7Started a new session.".as_bytes()]));
        }
        if std::mem::take(&mut c.activation_chat_pending) {
            let key = match c.settings.find("ui.menuKey").map(|k| k.i()) {
                Some(vk) => c.env.key_name(vk),
                None => b"Right Shift".to_vec(),
            };
            let line = cat(&[
                &chat_prefix(),
                "\u{a7}aActive. \u{a7}7Press \u{a7}f".as_bytes(),
                &key,
                "\u{a7}7 or type \u{a7}f/vigil\u{a7}7 to open Vigil.".as_bytes(),
            ]);
            print_chat(env, mc, &line);
        }
        c.dispatch_alerts(env, mc);
        if now - c.last_offer_ms >= 1000.0 {
            c.last_offer_ms = now;
            offer_command(env, mc);
        }
        self.handle_menu(env, mc);
        if input::from_the_game() {
            self.keys_of_the_game(env, mc);
        }
        let c = &mut self.core;
        c.ensure_hooks(env, mc);
        c.settings.tick(now);
        jni_failed(env);
        c.in_pump = false;
    }

    /// Without a hook of the window: the keys that work outside the menu, asked for with every pump.
    fn keys_of_the_game(&mut self, env: &dyn Jni, mc: Obj) {
        const KEYS: [&str; 5] = [
            "ui.menuKey",
            "utilities.autoWho.key",
            "utilities.fastBuy.key",
            "utilities.partyChat.key",
            "utilities.partyQueue.key",
        ];
        let c = &mut self.core;
        c.keyboard.take_text(env, mc, c.menu_on_screen);
        if c.menu_on_screen {
            // For the places of the mouse.
            c.keyboard.size(env, mc);
        }
        let keys = KEYS.map(|key| c.settings.find(key).map_or(0, |k| k.i()));
        // (Also with the menu open: a key that is still down when it closes was not pressed then.)
        for vk in c.keyboard.pressed(env, mc, &keys) {
            if !self.core.menu_on_screen {
                self.key_outside_the_menu(vk, false);
            }
        }
    }

    fn clear_open_requests(&mut self) {
        let c = &mut self.core;
        c.focus_request.clear();
        c.open_page.clear();
        c.search_requested = false;
        c.search_request.clear();
    }

    /// `handleMenu`: the menu's host screen, chat commands and reports.
    fn handle_menu(&mut self, env: &dyn Jni, mc: Obj) {
        let screen = current_screen(env, mc);
        let chat = !screen.is_null() && is_chat_screen(env, screen);
        let c = &mut self.core;
        c.screen_open = !screen.is_null();
        c.chat_open = chat;
        let mut clicked = None;
        if chat {
            let before = std::mem::replace(&mut c.chat_input, chat_input_text(env, screen));
            // Once a click: the game may refuse to close the chat.
            if c.chat_input != before {
                clicked = clicked_player(&c.chat_input).map(<[u8]>::to_vec);
            }
        }
        c.menu_on_screen = !screen.is_null() && !c.menu_screen.is_null() && env.is_same_object(screen, c.menu_screen);
        if chat && clicked.is_none() && input::from_the_game() {
            let own = c.keyboard.own_chat(env, screen, &c.chat_input);
            if !own.is_null() {
                display_screen(env, mc, own);
                env.delete_local_ref(own);
            }
        }
        let command = std::mem::take(&mut c.pending_command);
        let reports = std::mem::take(&mut c.pending_reports);
        if !command.is_empty() {
            if chat {
                display_screen(env, mc, Obj::NULL);
            }
            add_to_sent_history(env, mc, &command);
            c.run_command(env, mc, &command);
        } else if let Some(name) = clicked {
            log::write(b"runtime", b"a chat alert was clicked");
            display_screen(env, mc, Obj::NULL);
            c.open_player(&name);
        }
        for name in reports {
            send_chat_message(env, mc, &cat(&[b"/wdr ", &name]));
        }
        let from_a_list = crate::names::place().by_mod && !self.core.menu_on_screen && self.ui.available();
        if from_a_list && is_menu_screen(env, screen) {
            let before = std::mem::replace(&mut self.core.before_offered, Obj::NULL);
            if self.core.keep_menu_screen(env, screen, before) {
                log::write(b"runtime", b"menu opened from a list of mods");
                app!(self, open());
            }
            if !before.is_null() {
                env.delete_global_ref(before);
            }
        }
        let open_reason = std::mem::take(&mut self.core.open_request);
        let refused = open_reason != 0 && !self.core.menu_on_screen && !self.ui.available();
        if refused {
            logf(b"runtime", format!("menu open request refused: the interface is {}", self.ui.status().mode));
            let why = if self.ui.state() == UiState::Stopped { "stopped after an error" } else { "could not start" };
            let line = cat(&[
                &chat_prefix(),
                "\u{a7}cVigil's menu is unavailable until the game restarts \u{a7}7(its interface ".as_bytes(),
                why.as_bytes(),
                b"). Detection, chat alerts and the highlight continue.",
            ]);
            print_chat(env, mc, &line);
            self.clear_open_requests();
        } else if open_reason != 0 && !self.core.menu_on_screen {
            let what = if open_reason == 1 { "key binding" } else { "chat command" };
            logf(b"runtime", format!("menu open request: {what}"));
            let blank = new_blank_screen(env);
            if blank.is_null() {
                log::write(b"runtime", b"menu open failed: could not create the host screen");
                let line = cat(&[
                    &chat_prefix(),
                    "\u{a7}cVigil could not open its menu. Open Status with /vigil status after reopening.".as_bytes(),
                ]);
                print_chat(env, mc, &line);
            } else if display_screen(env, mc, blank) {
                // (Its key lets it open only over some screens. Not back to the chat that a command was typed in.)
                let before = if open_reason == 1 { screen } else { Obj::NULL };
                if !self.core.keep_menu_screen(env, blank, before) {
                    log::write(b"runtime", b"menu open failed: NewGlobalRef(host screen) returned null");
                    display_screen(env, mc, Obj::NULL);
                    let line = cat(&[
                        &chat_prefix(),
                        "\u{a7}cVigil could not retain its menu screen. See the runtime log.".as_bytes(),
                    ]);
                    print_chat(env, mc, &line);
                } else {
                    app!(self, open());
                    log::write(b"runtime", b"menu opened successfully");
                    if !self.core.focus_request.is_empty() {
                        let key = std::mem::take(&mut self.core.focus_request);
                        app!(self, focus_player(&key));
                    }
                    if !self.core.open_page.is_empty() {
                        let page = std::mem::take(&mut self.core.open_page);
                        app!(self, open_to(&page, b"", b"", b""));
                    }
                    if self.core.search_requested {
                        let query = std::mem::take(&mut self.core.search_request);
                        app!(self, open_search(&query));
                        self.core.search_requested = false;
                    }
                }
            } else {
                log::write(b"runtime", b"menu open failed: host rejected the screen");
                let line =
                    cat(&[&chat_prefix(), "\u{a7}cVigil could not open its menu. See the runtime log.".as_bytes()]);
                print_chat(env, mc, &line);
            }
            if !blank.is_null() {
                env.delete_local_ref(blank);
            }
        }
        if app!(self, is_open()) && !self.core.menu_on_screen && !self.core.menu_screen.is_null() {
            log::write(b"runtime", b"menu host screen is no longer current; closing Vigil UI");
            app!(self, force_close());
        }
        if app!(self, close_finished()) {
            if self.core.menu_on_screen && !display_screen(env, mc, self.core.screen_before) {
                let which = if self.core.screen_before.is_null() { "a null screen" } else { "the screen before" };
                logf(b"runtime", format!("menu close failed: Minecraft did not accept {which}"));
            }
            self.core.forget_the_screen_before(env);
            app!(self, acknowledge_closed());
            let c = &mut self.core;
            if !c.menu_screen.is_null() {
                env.delete_global_ref(c.menu_screen);
                c.menu_screen = Obj::NULL;
            }
            c.menu_on_screen = false;
        }
        self.core.menu_visible = app!(self, is_open());
        if !screen.is_null() {
            env.delete_local_ref(screen);
        }
    }

    /// For a mod list (`sys/entries.rs`): a new screen for the menu, which opens once the game shows it; null when there is no menu.
    pub fn screen_for_a_mod_list(&mut self, env: &dyn Jni, before: Obj) -> Obj {
        if !self.initialized || !menu_host_ready() || !self.ui.available() {
            return Obj::NULL;
        }
        self.core.offer(env, before);
        new_blank_screen(env)
    }

    /// `onRenderEntities`: the suspect highlight in the world pass.
    pub fn on_render_entities(&mut self, env: &dyn Jni, mc: Obj, _mc_class: Obj) {
        let c = &mut self.core;
        if !self.initialized || !c.on("highlight.enabled") {
            return;
        }
        let hs = c.highlight_settings();
        let thickness = c.settings.get_number("highlight.thickness", 2.0);
        let ui = RefCell::new(&mut self.ui);
        let colors = |confidence: f32| {
            let (sev, ver) = ui.borrow_mut().highlight_colors(confidence);
            (sev as i32, ver as i32)
        };
        let players = c.host.query_players();
        render_suspect_highlights(env, mc, thickness, &mut |id: i32, s: &mut HighlightStyle| match highlight_style(
            players, id, &hs, &colors,
        ) {
            Some(style) => {
                *s = style;
                true
            }
            None => false,
        });
    }

    /// The suspect highlight of a game without that pass (1.21.11), after it has drawn a frame: where the suspects are on the screen, for
    /// the interface to draw. In 1.8.9 it does nothing.
    pub fn mark_suspects(&mut self, env: &dyn Jni, mc: Obj) {
        if !crate::names::is_modern() {
            return;
        }
        let c = &mut self.core;
        let mut suspects: Vec<(i32, HighlightStyle)> = Vec::new();
        if c.on("highlight.enabled") && !c.menu_on_screen {
            let mut hs = c.highlight_settings();
            // What checks in beta find accuses nobody, unless the user wants that. Whom the user confirmed is shown.
            if !c.on("alerts.trial") {
                hs.threshold = f32::INFINITY;
            }
            let ui = RefCell::new(&mut self.ui);
            let colors = |confidence: f32| {
                let (sev, ver) = ui.borrow_mut().highlight_colors(confidence);
                (sev as i32, ver as i32)
            };
            let players = c.host.query_players();
            let style = |id: i32| Some((id, highlight_style(players, id, &hs, &colors)?));
            suspects.extend(players.iter().filter(|p| p.present && !p.local).filter_map(|p| style(p.entity_id)));
        }
        let mut marked = Vec::new();
        if !suspects.is_empty() {
            let line = c.settings.get_number("highlight.thickness", 2.0) as f32;
            marked = c.highlight.marked(env, mc, find_class, &suspects, line);
        }
        app!(self, set_marked(&marked));
    }

    /// `onSwapBuffers`: the interface frame.
    pub fn on_swap_buffers(&mut self, hdc: usize) {
        if !self.initialized || hdc == 0 {
            return;
        }
        let c = &mut self.core;
        let wnd = c.env.window_from_dc(hdc);
        let render_window = if wnd != 0 { wnd } else { c.hwnd };
        if render_window == 0 {
            return;
        }
        if c.hwnd == 0 {
            c.hwnd = render_window;
        }
        self.frame_in(render_window);
    }

    /// A frame for which the game calls Vigil, where it draws Vigil's picture (`modern/picture.rs`).
    pub fn on_game_draws(&mut self, env: &dyn Jni, mc: Obj, graphics: Obj) {
        if !self.initialized {
            return;
        }
        // The window that Vigil began with may be gone: NeoForge has one of its own while it loads.
        match self.core.env.game_window() {
            0 => {}
            now => self.core.hwnd = now,
        }
        let window = self.core.hwnd;
        if input::from_the_game() {
            let Some((w, h)) = self.core.keyboard.size(env, mc) else { return };
            self.frame(window, w, h);
            if self.core.menu_visible {
                let shape = app!(self, cursor());
                self.core.keyboard.point(env, graphics, shape);
            }
        } else if window != 0 {
            self.frame_in(window);
        } else {
            return;
        }
        self.core.picture.show(env, mc, graphics);
    }

    fn frame_in(&mut self, window: usize) {
        if let Some([l, t, r, b]) = self.core.env.client_rect(window) {
            self.frame(window, r - l, b - t);
        }
    }

    fn frame(&mut self, window: usize, w: i32, h: i32) {
        let c = &mut self.core;
        if w <= 0 || h <= 0 {
            return;
        }
        c.frames_in_window += 1;
        if !c.launcher_signaled {
            logf(b"runtime", format!("UI render path active (window={window:016X}, size={w}x{h})"));
            log::write(b"vigil", b"Vigil ready");
            app!(self, show_activation());
            failure::plant_inside(failure::entry::SWAP_BUFFERS);
            self.core.env.signal_launcher();
            crate::new_version::it_draws(&self.core.data_dir);
            // Last: after a failure on the way here the next frame does it.
            self.core.launcher_signaled = true;
            self.core.activation_chat_pending = true;
        }
        let hud = self.core.on("alerts.toast");
        let now = now_ms();
        let c = &mut self.core;
        let engine = EngineRef::of(&mut c.host);
        let available = self.ui.available();
        failure::plant_inside(failure::entry::SWAP_BUFFERS);
        app!(self, render(engine, w, h, now, hud));
        if available {
            self.core.host.note_external_change();
        }
        let visible = app!(self, is_open());
        if visible != self.core.last_rendered_menu_state {
            let state = if visible { "visible" } else { "hidden" };
            logf(b"runtime", format!("menu render state changed: {state} ({w}x{h})"));
            self.core.last_rendered_menu_state = visible;
        }
        self.core.menu_visible = visible;
    }

    fn resolve_virtual_key(&self, wparam: usize, lparam: isize) -> i32 {
        let scan = ((lparam >> 16) & 0xFF) as u32;
        let extended = (lparam >> 24) & 1 != 0;
        match wparam as i32 {
            VK_SHIFT => self.core.env.map_virtual_key(scan, MAPVK_VSC_TO_VK_EX) as i32,
            VK_CONTROL => {
                if extended {
                    VK_RCONTROL
                } else {
                    VK_LCONTROL
                }
            }
            VK_MENU => {
                if extended {
                    VK_RMENU
                } else {
                    VK_LMENU
                }
            }
            other => other,
        }
    }

    /// `onWindowMessage`: whether the runtime handled the message, and its result.
    pub fn on_window_message(&mut self, msg: u32, wparam: usize, lparam: isize) -> (bool, isize) {
        if !self.initialized {
            return (false, 0);
        }
        let visible = self.core.menu_visible;
        if visible {
            self.core.note_use_of_the_menu(msg, lparam);
        }
        match msg {
            WM_CLOSE | WM_DESTROY => {
                if crate::replay::saves_at_close() {
                    self.save_unsaved();
                }
                (false, 0)
            }
            _ if input::from_the_game() => (false, 0),
            // Alt+F4 is Windows' own, also while the menu is open: the game's window makes "close" of it.
            WM_SYSKEYDOWN | WM_SYSKEYUP if wparam as i32 == VK_F4 => (false, 0),
            WM_KEYDOWN | WM_SYSKEYDOWN => (self.on_key_down(visible, wparam, lparam), 0),
            WM_KEYUP | WM_SYSKEYUP => {
                if visible {
                    let vk = self.resolve_virtual_key(wparam, lparam);
                    app!(self, on_key(vk, false, false, false));
                    return (!window_hears_the_end(), 0);
                }
                (false, 0)
            }
            WM_CHAR => {
                if visible {
                    app!(self, on_char(wparam as u32));
                    return (true, 0);
                }
                (false, 0)
            }
            WM_MOUSEMOVE => {
                if visible {
                    app!(self, on_mouse_move(x_of(lparam), y_of(lparam)));
                    return (true, 0);
                }
                (false, 0)
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP
            | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK => {
                if visible {
                    let button = match msg {
                        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => 0,
                        WM_RBUTTONDOWN | WM_RBUTTONUP | WM_RBUTTONDBLCLK => 1,
                        _ => 2,
                    };
                    let down = matches!(
                        msg,
                        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK
                    );
                    app!(self, on_mouse_button(button, down, x_of(lparam), y_of(lparam)));
                    return (down || !window_hears_the_end(), 0);
                }
                let fast_buy = self.core.on("utilities.fastBuy");
                failure::plant_inside(failure::entry::WINDOW_MESSAGE);
                (self.core.utilities.input.on_mouse(fast_buy, msg), 0)
            }
            WM_MOUSEWHEEL => {
                if visible {
                    let delta = f32::from((wparam >> 16) as u16 as i16);
                    app!(self, on_mouse_wheel(delta / 120.0));
                    return (true, 0);
                }
                (false, 0)
            }
            WM_SETCURSOR => {
                if visible && (lparam as usize & 0xFFFF) == HTCLIENT {
                    let id = match app!(self, cursor()) {
                        Cursor::Hand => IDC_HAND,
                        Cursor::IBeam => IDC_IBEAM,
                        Cursor::Resize => IDC_SIZEWE,
                        Cursor::Arrow => IDC_ARROW,
                    };
                    self.core.env.set_cursor(id);
                    return (true, 1);
                }
                (false, 0)
            }
            _ => (false, 0),
        }
    }

    /// What the menu's screen in the game was told (`VigilInputScreen`), as `window_message` has it from Windows.
    pub fn on_screen_input(&mut self, what: i32, number: i32, modifiers: i32, x: f64, y: f64) {
        if !self.initialized || !self.core.menu_visible {
            return;
        }
        for happened in self.core.keyboard.told(what, number, modifiers, x, y).into_iter().flatten() {
            match happened {
                Input::Key { vk: VK_F2 | VK_F11, down: true, .. } => {}
                Input::Key { vk: VK_ESCAPE, down: true, .. } if !app!(self, text_input_active()) => {
                    app!(self, request_close());
                    return;
                }
                Input::Key { vk, down, ctrl, shift } => app!(self, on_key(vk, down, ctrl, shift)),
                Input::Char(c) => app!(self, on_char(c)),
                Input::Button { button, down, x, y } => app!(self, on_mouse_button(button, down, x, y)),
                Input::Move { x, y } => app!(self, on_mouse_move(x, y)),
                Input::Wheel(turns) => app!(self, on_mouse_wheel(turns)),
            }
        }
    }

    fn on_key_down(&mut self, visible: bool, wparam: usize, lparam: isize) -> bool {
        let vk = self.resolve_virtual_key(wparam, lparam);
        if visible {
            if vk == VK_F11 || vk == VK_F2 {
                // Fullscreen and screenshot keep working.
                return false;
            }
            if vk == VK_ESCAPE && !app!(self, text_input_active()) {
                app!(self, request_close());
                return true;
            }
            // MSVC evaluates onKey's arguments right to left: Shift is read before Ctrl.
            let shift = self.core.env.key_state(VK_SHIFT) as u16 & 0x8000 != 0;
            let ctrl = self.core.env.key_state(VK_CONTROL) as u16 & 0x8000 != 0;
            app!(self, on_key(vk, true, ctrl, shift));
            return !is_for_the_window_too(vk);
        }
        self.key_outside_the_menu(vk, lparam & (1 << 30) != 0)
    }

    /// A key that went down while the menu is closed. Whether Vigil took it.
    fn key_outside_the_menu(&mut self, vk: i32, repeat: bool) -> bool {
        let mut screen_open = self.core.screen_open;
        let mut may_open = !screen_open;
        let menu_key = self.core.settings.find("ui.menuKey").map(|k| k.i());
        if menu_key == Some(vk) {
            self.core.env.with_current_env(&mut |env: &dyn Jni| {
                let mc = minecraft(env);
                if !mc.is_null() {
                    let screen = current_screen(env, mc);
                    screen_open = !screen.is_null();
                    may_open = !screen_open || crate::replay::has_settings_of(5) && lets_vigil_open(env, screen);
                    if !screen.is_null() {
                        env.delete_local_ref(screen);
                    }
                    env.delete_local_ref(mc);
                }
                jni_failed(env);
            });
        }
        if menu_key == Some(vk) && may_open {
            self.core.open_request = 1;
            log::write(b"runtime", b"menu key received");
            return true;
        }
        if !screen_open && !repeat {
            let c = &mut self.core;
            if let Some(i) = c.utilities.on_hotkey(&mut c.settings, vk) {
                let key = c.settings.get(i).key.clone();
                let kind = match key.as_str() {
                    "utilities.autoWho" => ActivityKind::AutoWho,
                    "utilities.fastBuy" => ActivityKind::FastBuy,
                    "utilities.partyChat" => ActivityKind::PartyChat,
                    _ => ActivityKind::PartyQueue,
                };
                let label = c.settings.get(i).label.clone();
                let on = c.settings.get(i).b();
                let name = c.env.key_name(vk);
                let title = format!("{label}{}", if on { " on" } else { " off" });
                app!(self, notify(title.as_bytes(), &name));
                let turned = if on { " turned on" } else { " turned off" };
                utilities::add(kind, format!("{label}{turned} with its shortcut"), false);
                return true;
            }
        }
        if vk == VK_RETURN {
            let mut typed = Vec::new();
            let mut chat = self.core.chat_open;
            self.core.env.with_current_env(&mut |env: &dyn Jni| {
                let mc = minecraft(env);
                if !mc.is_null() {
                    let screen = current_screen(env, mc);
                    chat = !screen.is_null() && is_chat_screen(env, screen);
                    if chat {
                        typed = chat_input_text(env, screen);
                    }
                    if !screen.is_null() {
                        env.delete_local_ref(screen);
                    }
                    env.delete_local_ref(mc);
                }
                jni_failed(env);
            });
            if !chat {
                return false;
            }
            if typed.is_empty() {
                typed = self.core.chat_input.clone();
            }
            return self.on_chat_entered(&typed);
        }
        false
    }

    /// Something was entered in the chat. Whether it is for Vigil: then no server is to see it.
    pub fn on_chat_entered(&mut self, typed: &[u8]) -> bool {
        let lower = lower_ascii(trim(typed));
        let ours = lower == b"/vigil" || lower.starts_with(b"/vigil ");
        if ours {
            self.core.pending_command = trim(typed).to_vec();
            log::write(b"runtime", b"received /vigil command from chat");
        }
        ours
    }

    /// A click in the shop's chest, where Vigil hears it from the game (`VigilShopScreen`): whether Fast Buy has the page. `slot`: the place that
    /// is being bought, or below 0.
    pub fn on_shop_click(&mut self, slot: i32) -> bool {
        let taken = self.core.on("utilities.fastBuy") && self.core.utilities.input.page_is_open();
        if taken && slot >= 0 {
            bought(slot);
        }
        taken
    }

    /// Writes what is not on the disk yet: a setting changed in the last second, the history since its last minute. For
    /// a window that closes. That may be the game's end, or a change to full screen: nothing stops.
    fn save_unsaved(&mut self) {
        let c = &mut self.core;
        c.settings.save_changes();
        // "Player history" may have changed since the last pump.
        c.sync_settings();
        c.host.save_history();
    }

    /// Whether the user wants the JVM's shutdown to wait for Vigil: `diagnostics.shutdownHook` in config.json, which
    /// nothing else shows.
    pub fn wants_shutdown_hook(&self) -> bool {
        self.core.settings.unknown_bool("diagnostics.shutdownHook").unwrap_or(true)
    }

    /// The game ends: what is unsaved is written, and no entry does anything after it. No call into Java. The services
    /// hold nothing to save, and stopping them would wait for a request on its way: they end with the process.
    pub fn shutdown(&mut self) {
        if !self.initialized {
            return;
        }
        let c = &mut self.core;
        c.settings.save_changes();
        if c.trace.active() {
            c.trace.stop("the game closed");
            logf(b"runtime", format!("trace recording stopped: {}", c.trace.stop_reason()));
        }
        c.sync_settings();
        c.host.shutdown();
        c.copy.stop();
        self.initialized = false;
        log::write(b"vigil", b"Vigil stopped");
    }
}

/// Installs a runtime over `platform` (the entries' first step; it is initialized afterwards).
pub fn install(platform: Box<dyn Platform>) {
    let mut guard = lock();
    if guard.is_none() {
        *guard = Some(Runtime::new(platform));
    }
}
