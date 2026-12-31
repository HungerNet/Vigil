//! The runtime: initialization, the client pump, chat commands, the menu's lifecycle, alerts, the match briefing, window input, the
//! interface frame and Status.
//!
//! It is one [`Runtime`] behind one lock: initialization holds it, and every entry from the game takes it without waiting. An entry
//! that finds it held does what it does before initialization; in the newer versions it waits a moment for another thread. The
//! interface's callbacks are answered by [`Core`], everything but the driver.

/// Calls the interface driver with the core answering its callbacks.
macro_rules! app {
    ($rt:expr, $method:ident($($arg:expr),*)) => {{
        $rt.core.ui_status = $rt.ui.status();
        $rt.ui.$method(&mut $rt.core $(, $arg)*)
    }};
}

mod answers;
mod films;
mod keys;
mod pictures;
mod record;
mod talk;

use super::after_match::AfterMatch;
use super::alerts::chat_prefix;
use super::chat::ChatReader;
use super::chat_language::{BriefingClock, HighlightSettings, highlight_trigger};
use super::class_finder::find_class;
use super::context::ContextDetector;
use super::greeting::Greeting;
use super::jvm::globals;
use super::mc::{offer_command, print_chat, somebody_is_there};
use super::minecraft_util::{is_hypixel_server_active, read_minecraft_server_host, update_hypixel_server_whitelist};
use super::modern::extras::Extras;
use super::modern::highlight::Highlight;
use super::modern::input::{self, Keyboard};
use super::modern::picture::Picture;
use super::players::Players;
use super::presence::Presence;
use super::servers::Servers;
use super::throws::Throws;
use super::utilities_runtime::UtilitiesRuntime;
use super::world_render::{is_render_global_hook_installed, try_install_render_global_hook};
use crate::combat_rules::{self, CombatRules, Wanted};
use crate::copy_to_send::CopyToSend;
use crate::declarations::{
    register_combat_setting, register_engine_settings, register_film_settings, register_interface_settings,
    register_mod_settings, register_recorder_setting, register_runtime_settings, register_storage_settings,
    register_trial_setting,
};
use crate::env::{Env, Platform};
use crate::game::failure;
use crate::host::{EngineHost, HostFiles, HostOptions};
use crate::match_recorder::MatchRecorder;
use crate::parts::services::IdentityHooks;
use crate::registry::Settings;
use crate::services::{ServicesCaller, ServicesDriver};
use crate::support::{SettingsSync, TraceWriter, changed_settings};
use crate::turns::Turns;
use crate::ui_driver::UiDriver;
use crate::ui_host::version;
use crate::{clock, log, paths};
use answers::text;
use films::Films;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use vigil_app::host::InterfaceInfo;
use vigil_detection::rules::Rules;
use vigil_formats::config::EngineConfig;
use vigil_formats::servers::Kind;
use vigil_formats::trace::{GameContext, WorldFrame};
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

/// How many pumps are scheduled (counted outside the lock).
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
    recorder: MatchRecorder,
    films: Films,
    /// The recording that goes to the user's folder when it is whole, and the ones on their way.
    trace_to_move: Option<PathBuf>,
    trace_moves: Vec<std::sync::mpsc::Receiver<PathBuf>>,
    /// The engine's settings as the recording has them; `None` before its first frame.
    trace_settings: Option<EngineConfig>,
    extras: Extras,
    extras_1_8_9: super::extras::Extras,
    throws: Throws,
    copy: CopyToSend,
    /// The chat has said that the checks do not run on a server.
    told_no_checks: bool,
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
    after_match: AfterMatch,
    greeting: Greeting,
    presence: Presence,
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
            recorder: MatchRecorder::default(),
            films: Films::default(),
            trace_to_move: None,
            trace_moves: Vec::new(),
            trace_settings: None,
            extras: Extras::new(find_class),
            extras_1_8_9: super::extras::Extras::default(),
            throws: Throws::default(),
            copy: CopyToSend::default(),
            told_no_checks: false,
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
            after_match: AfterMatch::default(),
            greeting: Greeting::default(),
            presence: Presence::default(),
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

    /// `syncSettings`: the registry to the engine host when it changed.
    fn sync_settings(&mut self) {
        self.host.set_rules(Rules {
            game: crate::names::game(),
            trial_alerts: self.on("alerts.trial"),
            combat: self.combat.rules(),
        });
        self.host.set_replays(crate::declarations::replays(&self.settings));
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
        register_trial_setting(&mut c.settings);
        if crate::names::is_modern() {
            register_combat_setting(&mut c.settings);
            register_recorder_setting(&mut c.settings);
        }
        register_film_settings(&mut c.settings);
        register_storage_settings(&mut c.settings);
        register_interface_settings(&mut c.settings);
        if crate::names::place().by_mod {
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
            let data = c.data_dir.clone();
            let chosen = [c.chosen(vigil_formats::storage::REPLAYS), c.chosen(vigil_formats::storage::CHECKS)];
            let port = move || {
                let n = crate::old_names::port(&data, &chosen);
                if n > 0 {
                    logf(
                        b"vigil",
                        format!("{n} replays and recordings have the names and folders of this version now"),
                    );
                }
            };
            let _ = std::thread::Builder::new().name("vigil-old-names".into()).spawn(port);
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
        if c.servers.follow(&c.settings, &c.server_host) {
            logf(b"runtime", format!("server profile: {}", c.servers.name()));
        }
        c.join_a_film(env, mc);
        c.move_traces();
        let allowed = !c.in_a_film() && c.may_check();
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
            c.leave_the_match(now);
            c.end_film(env);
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
            frame.chat = std::mem::take(&mut c.pending_chat);
            let mut bodies = c.sampler.take_bodies();
            if !crate::names::is_modern() && c.throws.may_have_thrown(&frame, world_changed) {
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
                c.context.anywhere(&frame, &bodies, c.servers.kind() == Kind::Pvp)
            };
            (frame.context, frame.context_detail) = (context, detail.to_vec());
            c.context.no_teammate(&mut frame);
            frame.world_changed = c.pending_world_change;
            c.pending_world_change = false;
            if c.trace.active() {
                let mut more = if crate::names::is_modern() {
                    c.extras.read(env, mc, &frame)
                } else {
                    c.extras_1_8_9.read(env, mc, &frame)
                };
                let (schema, config) = (c.host.schema(), c.host.config());
                more.settings = changed_settings(schema, c.trace_settings.as_ref(), config);
                if !more.settings.is_empty() || c.trace_settings.is_none() {
                    c.trace_settings = Some(config.clone());
                }
                c.trace.write(&frame, &bodies, &more);
                if !c.trace.active() {
                    logf(b"runtime", format!("trace recording stopped: {}", c.trace.stop_reason()));
                }
            }
            c.host.set_bodies(bodies);
            c.host.frame(&frame);
            crate::new_version::in_a_world(&c.data_dir, now);
            c.follow_engine();
            let spawns = c.sampler.take_spawns();
            let caller = c.caller_set.then_some(&c.services as &dyn ServicesCaller);
            c.utilities.on_spawns(caller, &spawns, now);
            c.announce_match(env, mc);
            c.greet(env, mc, &frame, now);
            c.after_the_match(env, mc, now);
            c.record_matches(now);
            c.record_film(env, mc, &frame, now);
            c.presence.in_world(now);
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
        // Once after each start: who plays elsewhere only would wait for alerts that never come.
        if !c.told_no_checks
            && !allowed
            && sampled
            && !c.server_host.is_empty()
            && !c.in_a_film()
            && c.on("general.monitoring")
        {
            c.told_no_checks = true;
            let line = "\u{a7}eNot checking on this server. \u{a7}7Open Vigil to turn it on.";
            print_chat(env, mc, &cat(&[&chat_prefix(), line.as_bytes()]));
        }
        c.dispatch_alerts(env, mc);
        c.tell_discord(now);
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

    /// Whether a fetched version is to take the place of the mod's own file.
    pub fn replaces_the_mods_file(&self) -> bool {
        self.initialized && self.core.on("mod.replacesFile")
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
        c.finish_films();
        c.finish_traces();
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
