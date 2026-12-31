//! The application shell — menu lifecycle, interface scale, the rail, the top
//! bar, page transitions, alert intake, the match briefing, keyboard routing and Escape layering.
//! Drawn natively with OpenGL inside the host's frame; the host forwards window input while the menu
//! is open.

use vigil_detection::engine::Engine;
use vigil_detection::evidence::Text;
use vigil_detection::rules::Game;
use vigil_formats::storage;
use vigil_ui::anim::{ease, motion, motion_level, set_motion_level};
use vigil_ui::cpp::{clampf, maxf, minf};
use vigil_ui::font::{Align, type_ as ty};
use vigil_ui::gfx::{Color, Rect};
use vigil_ui::icons::{Icon, draw_icon, draw_logo};
use vigil_ui::sound::Sound;
use vigil_ui::theme::{set_theme, tick_theme};
use vigil_ui::widgets::{
    Cursor, InputState, Key, Ui, format_clock, hash_id, hash_id_seed, icon_button, key_name, keycap, keycap_width,
    mix_id, status_dot, toggle, vk,
};

use crate::common::{
    HealthLevel, beta, beta_checks, compute_health, epoch_now_ms, health_color, page_icon, page_section, page_title,
    set_beta,
};
use crate::host::{self, ActivityKind, Host};
use crate::hud::{Hud, HudCtx, Places};
use crate::marked::Marked;
use crate::match_summary::Follower;
use crate::records::RecordsService;
use crate::settings::{ConfigCache, Settings};
use crate::state::{
    AppState, Ctx, MarkEdit, Overlay, PAGE_COUNT, Page, ProfileTab, lh, play, play_detection, play_sample, s, tw, txt,
    txta,
};
use crate::suspicion::build_briefing;
use crate::{common, discord_offer, onboarding, overlay_editor, pages, search, suspicion};

struct RailItem {
    page: Page,
    group: Option<&'static str>,
}

const RAIL: [RailItem; 10] = [
    RailItem { page: Page::Overview, group: Some("MONITOR") },
    RailItem { page: Page::Players, group: Some("INVESTIGATE") },
    RailItem { page: Page::Records, group: None },
    RailItem { page: Page::Matches, group: None },
    RailItem { page: Page::Replays, group: None },
    RailItem { page: Page::Checks, group: Some("CONFIGURE") },
    RailItem { page: Page::Utilities, group: None },
    RailItem { page: Page::Settings, group: None },
    RailItem { page: Page::Status, group: Some("SYSTEM") },
    RailItem { page: Page::Help, group: None },
];

/// The menu's open/close animation state.
#[derive(Clone, Copy, Debug, Default)]
struct Shell {
    open: bool,
    closing: bool,
    close_done: bool,
    opened_at: f64,
    closing_at: f64,
}

fn request_close(sh: &mut Shell, ui: &mut Ui, state: &mut AppState) {
    if !sh.open || sh.closing {
        return;
    }
    sh.closing = true;
    sh.closing_at = ui.time;
    ui.heard = Some(Sound::Close);
    ui.focus = 0;
    ui.popup = 0;
    ui.capture_key = 0;
    state.search_open = false;
}

pub fn open_search(ui: &mut Ui, state: &mut AppState) {
    state.search_open = true;
    state.search_query.clear();
    state.search_index = 0;
    state.search_changed_at = ui.time;
    ui.focus = hash_id("search-field");
    ui.kb_focus = ui.focus;
    ui.popup = 0;
}

/// So wide (at the scale 1) the window must be for the pages with two columns.
const NARROWEST: f32 = 1040.0;
/// So high it must be for the rail.
const LOWEST: f32 = 600.0;

/// The interface (`App`).
pub struct App {
    pub ui: Ui,
    pub state: AppState,
    hud: Hud,
    shell: Shell,
    pub settings: Settings,
    cache: ConfigCache,
    pub records: RecordsService,
    edits: Vec<MarkEdit>,
    overlays: Vec<Overlay>,
    /// The suspects on the screen, where the game's world is not drawn into (command 18).
    pub marked: Vec<Marked>,
    ready: bool,
    version: String,
    preview_framebuffer: bool,
    /// The menu key closes the menu too: not the press that opened it, nor its repetitions while it is held.
    menu_key_up: bool,
    /// Its last press. None: the press that opened the menu, until the first frame of it is drawn (the interface's
    /// time stands still while nothing is drawn).
    menu_key_at: Option<f64>,

    scale: f32,
    applied_user_scale: f32,
    raw_mx: f32,
    raw_my: f32,
    last_w: i32,
    last_h: i32,
    scale_changed_at: f64,

    shown_page: Page,
    page_changed_at: f64,
    alert_seq: u64,
    /// Alerts taken from the engine since start (the harness's probe, trace 3).
    alerts_taken: u64,
    generation: u64,
    pending_activation: bool,
    briefed_match: u64,
    briefing_due_ms: f64,
    briefing_scene: i32,
    matches: Follower,
    /// The sound pack of the last frame: another one is heard as soon as it is chosen.
    /// For touches and for alerts, as they were in the last frame.
    sound_packs: Option<[i32; 2]>,
    /// The alerts' volume, and when it last changed, until it is heard.
    alert_volume: Option<(i32, Option<f64>)>,
    /// When the history last asked who was reported.
    reports_asked_at: f64,
    last_scene: i32,
    pending_tabs: i32,
    pending_edit: bool,
    /// The marks and an empty session when no engine runs.
    standby: Option<Engine>,
    /// Fault injection (the runtime's failure tests): the next menu frame panics after GL `begin`.
    pub test_panic_in_frame: bool,
    /// A fresh interface that replaced a failed one: its first frame adopts the engine's alert sequence and match, so nothing
    /// already announced is announced again.
    resume_pending: bool,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("App")
    }
}

impl Default for App {
    fn default() -> Self {
        App::new()
    }
}

impl App {
    pub fn new() -> App {
        App {
            ui: Ui::new(),
            state: AppState::default(),
            hud: Hud::default(),
            shell: Shell::default(),
            settings: Settings::new(),
            cache: ConfigCache::default(),
            records: RecordsService::default(),
            edits: Vec::new(),
            overlays: Vec::new(),
            marked: Vec::new(),
            ready: false,
            version: String::new(),
            preview_framebuffer: false,
            menu_key_up: false,
            menu_key_at: None,
            scale: 1.0,
            applied_user_scale: -1.0,
            raw_mx: -1e5,
            raw_my: -1e5,
            last_w: 0,
            last_h: 0,
            scale_changed_at: -10.0,
            shown_page: Page::Overview,
            page_changed_at: -10.0,
            alert_seq: 0,
            alerts_taken: 0,
            generation: 0,
            pending_activation: false,
            briefed_match: 0,
            briefing_due_ms: -1.0,
            briefing_scene: -1,
            matches: Follower::default(),
            sound_packs: None,
            alert_volume: None,
            reports_asked_at: -100.0,
            last_scene: -1,
            pending_tabs: 0,
            pending_edit: false,
            standby: None,
            test_panic_in_frame: false,
            resume_pending: false,
        }
    }

    /// This interface replaced one that failed (the UI driver's restart):
    /// on its first frame it takes the engine's alerts and match briefing as already announced.
    pub fn resume(&mut self) {
        self.resume_pending = true;
    }

    /// The settings the runtime registered, the records folder, the version.
    pub fn initialize(&mut self, h: &mut dyn Host) {
        if self.ready {
            return;
        }
        self.settings.sync(h);
        let data = host::data_directory(h);
        if !data.is_empty() {
            self.records.configure(&data);
        }
        self.version = host::version(h).0;
        self.ready = true;
    }

    /// The preview renders into its own framebuffer (`setPreviewMode`).
    pub fn set_preview_mode(&mut self, preview: bool) {
        self.preview_framebuffer = preview;
    }

    pub fn initialized(&self) -> bool {
        self.ready
    }

    fn standby(&mut self, h: &mut dyn Host) -> Engine {
        if let Some(e) = self.standby.take() {
            return e;
        }
        // The checks that the settings were declared with.
        let modern = self.settings.find("checks.fly.enabled").is_some();
        let mut e = Engine::of(if modern { Game::V1_21_11 } else { Game::V1_8_9 });
        let path = host::marks_path(h);
        if !path.is_empty() {
            e.set_marks_path(std::path::Path::new(&path));
        }
        e
    }

    // ── Settings ──────────────────────────────────────────────────────────────────────────────

    fn i(&self, key: &str) -> i32 {
        self.settings.find(key).map_or(0, |s| s.i())
    }
    fn f(&self, key: &str, fallback: f32) -> f32 {
        self.settings.find(key).map_or(fallback, |s| s.f())
    }

    fn apply_settings(&mut self, now_sec: f64) {
        let m = self.i("ui.motion");
        set_motion_level(if m == 0 {
            1.0
        } else if m == 1 {
            0.35
        } else {
            0.0
        });
        set_theme(
            self.i("ui.theme"),
            self.i("ui.accent"),
            &crate::pages::appearance::custom_theme(&self.settings),
            self.i("ui.contrast") == 1,
        );
        tick_theme(now_sec, motion_level());
        self.ui.focus_ring_always = self.i("ui.focusRing") == 1;
    }

    // ── Alerts ────────────────────────────────────────────────────────────────────────────────

    fn pull_alerts(&mut self, e: &Engine, h: &mut dyn Host, toasts: bool) {
        let scene = e.scene();
        if self.last_scene >= 0 && scene != self.last_scene {
            self.hud.on_scene_changed();
            self.state
                .unseen_players
                .retain(|k| e.session().find(k).is_some_and(|i| e.in_this_game(e.session().player(i))));
            self.state.confirm_key.clear();
            self.state.report_key.clear();
            self.state.more_key.clear();
        }
        self.last_scene = scene;
        for a in e.alerts() {
            if a.seq <= self.alert_seq {
                continue;
            }
            self.alert_seq = a.seq;
            self.alerts_taken += 1;
            let viewing =
                self.shell.open && self.state.page == Page::Players && self.state.selected_player == a.player_key;
            if !viewing {
                self.state.unseen_players.insert(a.player_key.clone());
                self.state.detection_pulse_at = self.ui.time;
            }
            if !self.shell.open && toasts {
                self.hud.on_alert(a, self.ui.time);
                play_detection(&self.settings);
            }
        }
        let m = e.match_tracker();
        if m.match_count() != self.briefed_match {
            self.briefed_match = m.match_count();
            self.briefing_due_ms = m.match_started_ms() + 3000.0;
            self.briefing_scene = m.match_scene();
        }
        if self.briefing_due_ms > 0.0 && e.last_time_ms() >= self.briefing_due_ms {
            self.briefing_due_ms = -1.0;
            if self.i("alerts.briefing") > 0 && !self.shell.open && m.in_match() && e.scene() == self.briefing_scene {
                let b = build_briefing(e, h);
                if !b.entries.is_empty() {
                    self.hud.show_briefing(&b, self.ui.time);
                    play(&self.settings, Sound::Briefing);
                }
            }
        }
        let ended = self.matches.follow(e, h);
        if let Some(sum) = ended.as_ref().filter(|_| self.i("data.matches") != 0) {
            self.records.matches.add(sum, e, h, epoch_now_ms());
        }
        if self.records.matches.has_work() {
            let cat = self.records.catalog(e);
            self.records.matches.work(e, &cat, &self.version);
        }
        if self.ui.time - self.reports_asked_at >= 2.0 && self.records.matches.may_be_reported() {
            self.reports_asked_at = self.ui.time;
            self.records.matches.note_reported(&host::reported(h));
        }
        if let Some(sum) = ended.filter(|_| self.i("utilities.matchSummary") != 0) {
            let line = format!("{} \u{b7} {}", sum.headline(), sum.outcome());
            host::activity_add(h, ActivityKind::MatchSummary, &line);
            if !self.shell.open {
                self.hud.show_summary(sum, self.ui.time);
                play(&self.settings, Sound::Briefing);
            }
        }
    }

    // ── One frame ─────────────────────────────────────────────────────────────────────────────

    /// Renders with the GL context current: the menu when open, the in-game HUD otherwise. `engine` is
    /// the running Rust engine (None: the standby marks store); `generation` changes when a fresh
    /// engine replaced a failed one. Returns the marks edits of the frame, which the caller applies to
    /// `engine` after it; edits for the standby are applied here.
    pub fn render(
        &mut self,
        h: &mut dyn Host,
        engine: Option<&Engine>,
        generation: u64,
        width: i32,
        height: i32,
        now_ms: f64,
        in_game_hud: bool,
    ) -> Vec<MarkEdit> {
        let mut frame_host = host::FrameCache::new(h);
        let h: &mut dyn Host = &mut frame_host;
        if !self.ready {
            self.initialize(h);
        }
        self.settings.sync(h);
        let text = |key: &str| self.settings.find(key).map_or(String::new(), |st| st.text.clone());
        self.records.follow_places(&text(storage::CARDS.0), &text(storage::EXPORTS.0));
        let mut standby = None;
        let e: &Engine = match engine {
            Some(e) => e,
            None => {
                standby = Some(self.standby(h));
                standby.as_ref().expect("standby")
            }
        };
        // B1: a fresh engine's alerts start a new sequence; none that was already
        // shown is announced again, and none of the new engine's is missed.
        if generation != self.generation {
            self.generation = generation;
            self.alert_seq = self.alert_seq.min(e.alert_seq());
        }
        if self.resume_pending {
            self.resume_pending = false;
            self.alert_seq = e.alert_seq();
            let m = e.match_tracker();
            self.briefed_match = m.match_count();
            self.briefing_due_ms = -1.0;
            self.last_scene = e.scene();
            self.matches.skip(e);
        }
        self.frame(h, e, width, height, now_ms, in_game_hud);
        let edits = std::mem::take(&mut self.edits);
        if let Some(mut sb) = standby {
            crate::state::apply_edits(&mut sb, edits);
            self.standby = Some(sb);
            return Vec::new();
        }
        edits
    }

    fn frame(&mut self, h: &mut dyn Host, e: &Engine, width: i32, height: i32, now_ms: f64, in_game_hud: bool) {
        let now_sec = now_ms / 1000.0;
        if self.pending_activation {
            self.pending_activation = false;
            self.hud.show_activation(now_sec);
        }
        if !self.shell.open && self.marked.is_empty() && self.hud.idle(now_sec) {
            // Normal play with nothing to show: collect new alerts without touching any GL state.
            self.ui.time = now_sec;
            self.pull_alerts(e, h, in_game_hud);
            if self.hud.idle(now_sec) {
                // The world highlight reads the theme: the settings' theme from the first frame, and a crossfade started in the
                // menu completes while it is closed. No GL state is touched.
                self.apply_settings(now_sec);
                return;
            }
        }
        self.apply_settings(now_sec);
        {
            let scale_slider = mix_id(hash_id("ui.scale"), 2);
            let dragging = self.ui.active == scale_slider && self.ui.input.down[0];
            let user_scale = self.f("ui.scale", 1.0);
            if self.applied_user_scale < 0.0 || !dragging {
                let user_changed =
                    self.applied_user_scale >= 0.0 && (self.applied_user_scale - user_scale).abs() > 1e-4;
                self.applied_user_scale = user_scale;
                if user_changed && self.shell.open && self.state.page == Page::Settings {
                    self.state.focus_setting = "ui.scale".into();
                    self.state.focus_at = now_sec;
                }
            }
            // By the height, and in a window that is not much wider than high (the game beside another program) by the width, so that the
            // pages keep enough room for their columns.
            let fits = minf(height as f32 / 920.0, width as f32 / 1120.0);
            let fits = clampf(fits, 0.8, 1.8);
            // Whoever wants everything larger gets it as far as there is room: below NARROWEST the columns lie on top of each other.
            let most = maxf(fits, minf(width as f32 / NARROWEST, height as f32 / LOWEST));
            let raw = minf(fits * self.applied_user_scale, most);
            let scale = maxf(0.5, (raw * 20.0).round() / 20.0);
            if (scale - self.scale).abs() > 1e-4 || width != self.last_w || height != self.last_h {
                if self.last_w != 0 && (scale - self.scale).abs() > 1e-4 {
                    self.scale_changed_at = now_sec;
                }
                self.ui.snap_springs();
                self.scale = scale;
                self.last_w = width;
                self.last_h = height;
            }
            self.ui.input.mx = self.raw_mx / self.scale;
            self.ui.input.my = self.raw_my / self.scale;
        }
        self.ui.r.begin(width, height, self.scale, !self.preview_framebuffer);
        self.ui.fonts.set_scale(self.scale);
        if self.pending_tabs > 0 {
            self.pending_tabs -= 1;
            self.ui.input.keys.push(Key { vk: vk::TAB, down: true, ctrl: false, shift: false });
        } else if self.pending_edit {
            self.pending_edit = false;
            self.ui.input.keys.push(Key { vk: vk::RETURN, down: true, ctrl: false, shift: false });
        }
        self.ui.begin_frame(now_sec);
        if self.test_panic_in_frame {
            self.test_panic_in_frame = false;
            panic!("vigil_rs UI self-test panic inside a frame (expected)");
        }
        self.ui.flash_key = self.state.focus_setting.clone();
        self.ui.flash_at = self.state.focus_at;
        self.pull_alerts(e, h, in_game_hud);
        self.ui.cut_text = self.shell.open;
        if self.shell.open {
            self.menu_key_at.get_or_insert(now_sec);
            self.draw_menu(h, e);
        } else {
            crate::marked::draw(&mut self.ui.r, &self.marked);
            let life = self.f("ui.toastSeconds", 6.0);
            let places = Places::of(&self.settings);
            let detailed = self.i("ui.toastSize") == 1;
            let menu_key = key_name(self.i("ui.menuKey"));
            let mut hc = HudCtx {
                ui: &mut self.ui,
                e,
                host: h,
                settings: &self.settings,
                cache: &mut self.cache,
                now: now_sec,
                life_sec: life,
                places,
                detailed,
                menu_key,
                show_toasts: in_game_hud,
            };
            self.hud.draw(&mut hc);
        }
        // Escape closes the innermost layer: popup → field → overlay → menu.
        if self.shell.open && self.ui.consume_key(vk::ESCAPE).is_some() {
            if self.ui.popup != 0 {
                self.ui.popup = 0;
            } else if self.ui.focus != 0 && !self.state.search_open {
                self.ui.focus = 0;
            } else if self.state.search_open {
                self.state.search_open = false;
                self.ui.focus = 0;
            } else if self.state.onboarding_open {
                self.state.onboarding_open = false;
                self.settings.set_key(h, "ui.onboarded", 1.0);
                self.settings.set_key(h, "ui.discordSeen", 1.0);
            } else if self.state.overlay.open {
                self.state.overlay = Default::default();
            } else if self.state.replay_shown() {
                self.state.replay.evidence = 0;
            } else {
                request_close(&mut self.shell, &mut self.ui, &mut self.state);
            }
        }
        // The key that opens the menu closes it, unless the user is typing or choosing something.
        let menu_key = self.i("ui.menuKey");
        if self.shell.open && menu_key != 0 && self.ui.consume_key(menu_key).is_some() && !self.text_input_active() {
            request_close(&mut self.shell, &mut self.ui, &mut self.state);
        }
        // The pages' popovers, with the frame's other overlays.
        if !self.overlays.is_empty() {
            let overlays = std::mem::take(&mut self.overlays);
            let now = e.last_time_ms();
            let mut ctx = Ctx {
                ui: &mut self.ui,
                e,
                host: h,
                state: &mut self.state,
                now_ms: now,
                session_start_override: -1.0,
                snapshot: false,
                settings: &mut self.settings,
                cache: &mut self.cache,
                edits: &mut self.edits,
                records: &mut self.records,
                overlays: &mut self.overlays,
                version: &self.version,
            };
            ctx.ui.draw_over(true);
            for o in overlays {
                pages::draw_overlay(&mut ctx, o);
            }
            ctx.ui.draw_over(false);
        }
        if let Some(snd) = self.records.pending_sound.take() {
            play(&self.settings, snd);
        }
        self.ui.end_frame();
        let packs = ["ui.soundPack", "ui.alertSoundPack"].map(|key| self.i(key));
        let before = self.sound_packs.replace(packs).filter(|before| *before != packs);
        if let Some(before) = before.filter(|_| self.shell.open) {
            self.ui.heard = None;
            play_sample(&self.settings, before[0] != packs[0]);
        } else if self.alert_volume_heard() {
            self.ui.heard = None;
        } else if let Some(heard) = self.ui.heard.take() {
            play(&self.settings, heard);
        }
        self.ui.fonts.collect(&mut self.ui.r);
        self.ui.r.end();
    }

    /// The alerts' volume has a sound of its own, as soon as its slider rests: the ticks of a slider have the volume of touches.
    fn alert_volume_heard(&mut self) -> bool {
        const RESTS: f64 = 0.15;
        let now = self.ui.time;
        let volume = self.settings.find("ui.alertSoundVolume").map_or(0, |s| (s.f() * 100.0).round() as i32);
        let (before, moved) = self.alert_volume.unwrap_or((volume, None));
        let changed = before != volume && self.shell.open;
        let moved = if changed { Some(now) } else { moved };
        let rests = moved.is_some_and(|at| now - at >= RESTS);
        self.alert_volume = Some((volume, moved.filter(|_| !rests)));
        if rests {
            play_sample(&self.settings, false);
        }
        changed
    }

    fn draw_menu(&mut self, h: &mut dyn Host, e: &Engine) {
        let t = self.ui.th();
        let now = self.ui.time;
        let p;
        if self.shell.closing {
            let k = motion::progress(now, self.shell.closing_at, motion::MENU_CLOSE);
            p = 1.0 - ease::in_out_cubic(k);
            if k >= 1.0 {
                self.shell.open = false;
                self.shell.closing = false;
                self.shell.close_done = true;
                return;
            }
        } else {
            p = ease::emphasized(motion::progress(now, self.shell.opened_at, motion::MENU_OPEN));
        }
        let p = clampf(p, 0.0, 1.0);
        let blur = self.f("ui.blur", 1.0);
        // The first start's sample alert appears over the game: the window makes room for it.
        let sample = self.state.onboarding_open && onboarding::window_away(self.state.onboarding_step);
        let away = sample || self.state.overlay.open;
        let here = self.ui.anim(hash_id("onb-window"), if away { 0.0 } else { 1.0 }, motion::REVEAL);
        let here = if away && here < 0.01 { 0.0 } else { here };
        self.ui.r.backdrop(p * (0.3 + 0.7 * here), t.backdrop_blur * blur * here, t.backdrop_tint);

        let settle = ease::out_cubic(motion::progress(now, self.scale_changed_at, 0.26));
        let ww = minf(1180.0, self.ui.r.width() - 48.0);
        let hh = minf(780.0, self.ui.r.height() - 48.0);
        let win = Rect::new(
            (self.ui.r.width() - ww) * 0.5,
            (self.ui.r.height() - hh) * 0.5 + (1.0 - p) * motion::travel(14.0) + (1.0 - settle) * motion::travel(5.0),
            ww,
            hh,
        );
        if here > 0.0 {
            self.draw_window(h, e, win, p * (0.72 + 0.28 * settle) * here);
        }
        let mut ctx = Ctx {
            ui: &mut self.ui,
            e,
            host: h,
            state: &mut self.state,
            now_ms: e.last_time_ms(),
            session_start_override: -1.0,
            snapshot: false,
            settings: &mut self.settings,
            cache: &mut self.cache,
            edits: &mut self.edits,
            records: &mut self.records,
            overlays: &mut self.overlays,
            version: &self.version,
        };
        if ctx.state.onboarding_open && onboarding::window_away(ctx.state.onboarding_step) {
            ctx.ui.draw_behind(false);
            onboarding::draw_alert(&mut ctx, p * (1.0 - here));
        } else if ctx.state.overlay.open {
            ctx.ui.draw_behind(false);
            overlay_editor::draw(&mut ctx, p * (1.0 - here));
        }
        handle_keys(&mut ctx);
    }

    /// The window: the rail, the top bar, the page, and what lies over them.
    fn draw_window(&mut self, h: &mut dyn Host, e: &Engine, win: Rect, alpha: f32) {
        let t = self.ui.th();
        let now = self.ui.time;
        let ui = &mut self.ui;
        ui.r.push_alpha(alpha);
        if t.shadow_strength > 0.0 {
            ui.r.shadow(
                win,
                t.radius_window,
                70.0,
                Color::new(0.0, 0.0, 0.0, (if t.light { 0.18 } else { 0.55 }) * t.shadow_strength),
                24.0,
                0.0,
            );
        }
        ui.r.grain();
        ui.r.round_rect_smooth(win, t.radius_window, t.window_top, t.window_bottom);
        if t.glow > 0.0 && !t.light {
            ui.r.push_clip(win);
            ui.r.shadow(
                Rect::new(win.x + 40.0, win.y - 120.0, 260.0, 160.0),
                80.0,
                160.0,
                t.accent.with_alpha(0.05 * t.glow),
                0.0,
                0.0,
            );
            ui.r.pop_clip();
        }
        ui.r.round_rect_stroke(win, t.radius_window, 1.0, t.border_strong);

        let overlay = self.state.search_open || self.state.onboarding_open || self.state.overlay.open;
        self.ui.draw_behind(overlay);

        let mut body = win;
        let rail = body.take_left(232.0);
        let bar = Rect::new(body.x + 30.0, body.y + 14.0, body.w - 48.0, 44.0);
        let mut want_close = false;
        {
            let mut ctx = Ctx {
                ui: &mut self.ui,
                e,
                host: h,
                state: &mut self.state,
                now_ms: e.last_time_ms(),
                session_start_override: -1.0,
                snapshot: false,
                settings: &mut self.settings,
                cache: &mut self.cache,
                edits: &mut self.edits,
                records: &mut self.records,
                overlays: &mut self.overlays,
                version: &self.version,
            };
            draw_rail(&mut ctx, rail);
            draw_top_bar(&mut ctx, bar, &mut want_close);
        }
        if want_close {
            request_close(&mut self.shell, &mut self.ui, &mut self.state);
        }

        // Page transition: travels in the direction of navigation.
        let left = (self.state.page != self.shown_page).then_some(self.shown_page);
        if self.state.page != self.shown_page {
            self.shown_page = self.state.page;
            self.page_changed_at = now;
            if self.shown_page == Page::Players {
                let k = self.state.selected_player.clone();
                self.state.unseen_players.remove(&k);
            }
        }
        let a = ease::emphasized(motion::progress(now, self.page_changed_at, motion::PAGE));
        let content = Rect::new(body.x + 30.0, body.y + 70.0, body.w - 60.0, body.h - 94.0);
        self.ui.r.push_clip(Rect::new(body.x, body.y + 60.0, body.w, body.h - 60.0));
        self.ui.r.push_alpha(a);
        self.ui.r.push_offset(0.0, (1.0 - a) * motion::travel(motion::PAGE_TRAVEL) * self.state.nav_direction as f32);
        let shown = self.shown_page;
        let mut ctx = Ctx {
            ui: &mut self.ui,
            e,
            host: h,
            state: &mut self.state,
            now_ms: e.last_time_ms(),
            session_start_override: -1.0,
            snapshot: false,
            settings: &mut self.settings,
            cache: &mut self.cache,
            edits: &mut self.edits,
            records: &mut self.records,
            overlays: &mut self.overlays,
            version: &self.version,
        };
        // The hint of a page the user has left was seen.
        if let Some(page) = left {
            onboarding::see(&mut ctx, page);
        }
        let mut content = content;
        let offer = discord_offer::height(&mut ctx, content.w);
        if offer > 0.0 {
            let rc = content.take_top(offer);
            discord_offer::draw(&mut ctx, rc);
        }
        let hint = onboarding::hint_height(&mut ctx, shown);
        if hint > 0.0 {
            let rc = content.take_bottom(hint);
            onboarding::hint(&mut ctx, shown, rc);
        }
        match shown {
            Page::Overview => pages::overview::draw(&mut ctx, content),
            Page::Players => pages::players::draw(&mut ctx, content),
            Page::Records => pages::records::draw(&mut ctx, content),
            Page::Matches => pages::matches::draw(&mut ctx, content),
            Page::Replays => pages::replays::draw(&mut ctx, content),
            Page::Checks => pages::checks::draw(&mut ctx, content),
            Page::Utilities => pages::utilities::draw(&mut ctx, content),
            Page::Settings => pages::settings::draw(&mut ctx, content),
            Page::Status => pages::status::draw(&mut ctx, content),
            Page::Help => pages::help::draw(&mut ctx, content),
        }
        ctx.ui.r.pop_offset();
        ctx.ui.r.pop_alpha();
        ctx.ui.r.pop_clip();

        ctx.ui.draw_behind(false);
        if ctx.state.search_open {
            search::draw(&mut ctx, win);
        }
        if ctx.state.onboarding_open && !onboarding::window_away(ctx.state.onboarding_step) {
            onboarding::draw(&mut ctx, win);
        }
        ctx.ui.r.pop_alpha();
    }

    // ── Lifecycle (App's public interface) ─────────────────────────────────────────────────────

    pub fn open(&mut self) {
        if self.shell.open && !self.shell.closing {
            return;
        }
        self.shell.open = true;
        self.shell.closing = false;
        self.shell.close_done = false;
        self.shell.opened_at = self.ui.time;
        self.ui.input = InputState::default();
        self.ui.heard = Some(Sound::Open);
        self.ui.kb_focus = 0;
        self.ui.focus_visible = false;
        self.ui.editing_number = 0;
        let focus = self.hud.focus_candidate(self.ui.time);
        if !focus.is_empty() {
            self.state.open_player(&focus, ProfileTab::Summary);
        }
        self.hud.clear();
        self.menu_key_up = false;
        self.menu_key_at = None;
        self.state.overlay = Default::default();
        if self.settings.find("ui.onboarded").is_some_and(|s| !s.b()) {
            onboarding::start(&mut self.state, self.ui.time);
        }
    }

    pub fn request_close(&mut self) {
        request_close(&mut self.shell, &mut self.ui, &mut self.state);
    }

    pub fn force_close(&mut self) {
        self.shell.open = false;
        self.shell.closing = false;
        self.shell.close_done = true;
    }

    pub fn is_open(&self) -> bool {
        self.shell.open
    }
    pub fn close_finished(&self) -> bool {
        self.shell.close_done
    }
    pub fn acknowledge_closed(&mut self) {
        self.shell.close_done = false;
    }

    pub fn focus_player(&mut self, key: &[u8]) {
        self.state.open_player(key, ProfileTab::Evidence);
    }

    /// Deep link: page "overview" … "status"; optional player key, profile tab and settings section.
    pub fn open_to(&mut self, page: &str, player_key: &[u8], tab: &str, section: &str) {
        if !player_key.is_empty() {
            let pt = match tab {
                "evidence" => ProfileTab::Evidence,
                "behavior" => ProfileTab::Behavior,
                "identity" => ProfileTab::Identity,
                _ => ProfileTab::Summary,
            };
            self.state.open_player(player_key, pt);
            return;
        }
        for i in 0..PAGE_COUNT {
            let p = Page::from_index(i);
            if page_title(p).to_ascii_lowercase() == page {
                self.state.navigate(p);
            }
        }
        if !section.is_empty() {
            for i in 0..pages::settings::section_count() {
                if pages::settings::section_name(i).to_ascii_lowercase() == section {
                    self.state.navigate(Page::Settings);
                    self.state.settings_section = i;
                }
            }
        }
    }

    pub fn open_search_with(&mut self, query: &str) {
        open_search(&mut self.ui, &mut self.state);
        self.state.search_query = query.to_string();
    }

    /// Preview harness only.
    pub fn preview_option(&mut self, option: &str) {
        let st = &mut self.state;
        let num = |s: &str| -> i32 {
            // std::atoi: leading digits (with a sign), 0 when none.
            let b = s.as_bytes();
            let mut i = 0;
            let neg = !b.is_empty() && (b[0] == b'-' || b[0] == b'+');
            if neg {
                i = 1;
            }
            let mut v: i64 = 0;
            while i < b.len() && b[i].is_ascii_digit() {
                v = v * 10 + i64::from(b[i] - b'0');
                i += 1;
            }
            (if !b.is_empty() && b[0] == b'-' { -v } else { v }) as i32
        };
        if let Some(rest) = option.strip_prefix("check=") {
            st.selected_check = num(rest);
        } else if option == "status-details" {
            self.state.status_details = true;
        } else if let Some(rest) = option.strip_prefix("replays-tab=") {
            st.replays_tab = num(rest).clamp(0, 1);
        } else if let Some(rest) = option.strip_prefix("utility-tab=") {
            st.utility_tab = num(rest).clamp(0, 1);
        } else if let Some(rest) = option.strip_prefix("scope=") {
            st.roster_scope = num(rest).clamp(0, 3);
            st.earlier_open = true;
        } else if let Some(rest) = option.strip_prefix("records=") {
            st.records_tab = num(rest).clamp(0, 3);
            st.selected_record.clear();
        } else if option == "add" {
            st.add_open = true;
            self.ui.focus = hash_id("picker-field");
            self.ui.kb_focus = self.ui.focus;
        } else if option == "more" {
            st.more_key = st.selected_player.clone();
        } else if let Some(rest) = option.strip_prefix("tab=") {
            for _ in 0..num(rest) {
                self.pending_tabs += 1;
            }
        } else if option == "edit" {
            self.pending_edit = true;
        } else if option == "confirm" {
            st.confirm_key = st.selected_player.clone();
        } else if option == "report" {
            st.report_key = st.selected_player.clone();
        } else if option == "move-overlay" {
            st.overlay.open = true;
        } else if option == "details" {
            st.inspector_details = true;
        } else if let Some(rest) = option.strip_prefix("replay=") {
            // Which tick; "side" after it: from the side; "space", "behind", "suspect" or "target": in 3D.
            let (player, evidence) = (st.selected_player.clone(), crate::pages::replay::LATEST);
            use crate::pages::replay::{Replay, space};
            let seats = [
                ("space", space::Seat::Free),
                ("behind", space::Seat::Behind),
                ("suspect", space::Seat::Suspect),
                ("target", space::Seat::Target),
            ];
            let seat = seats.iter().find(|(name, _)| rest.ends_with(name)).map(|(_, seat)| *seat);
            let (at, side) = (num(rest) as f32, if seat.is_some() { 2 } else { i32::from(rest.ends_with("side")) });
            let camera = space::Camera::on(seat.unwrap_or_default());
            st.replay = Replay { player, evidence, at, side, camera, ..Default::default() };
        }
    }

    pub fn show_activation(&mut self) {
        self.pending_activation = true;
    }

    pub fn notify(&mut self, title: &str, body: &str) {
        self.hud.notify(title, body, self.ui.time);
    }

    // ── Input, in window client pixels ────────────────────────────────────────────────────────

    pub fn on_mouse_move(&mut self, x: i32, y: i32) {
        self.raw_mx = x as f32;
        self.raw_my = y as f32;
        self.ui.input.mx = self.raw_mx / self.scale;
        self.ui.input.my = self.raw_my / self.scale;
    }

    pub fn on_mouse_button(&mut self, button: i32, down: bool, x: i32, y: i32) {
        if !(0..=2).contains(&button) {
            return;
        }
        self.on_mouse_move(x, y);
        let b = button as usize;
        if down && !self.ui.input.down[b] {
            self.ui.input.pressed[b] = true;
        }
        if !down && self.ui.input.down[b] {
            self.ui.input.released[b] = true;
        }
        self.ui.input.down[b] = down;
    }

    pub fn on_mouse_wheel(&mut self, notches: f32) {
        self.ui.input.wheel += notches;
    }

    pub fn on_char(&mut self, cp: u32) {
        self.ui.input.chars.push(cp);
    }

    pub fn on_key(&mut self, code: i32, down: bool, ctrl: bool, shift: bool) {
        if code != 0 && code == self.i("ui.menuKey") {
            // Windows repeats a held key after a second at the latest.
            let fresh = self.menu_key_up || self.menu_key_at.is_some_and(|at| self.ui.time - at > 1.2);
            self.menu_key_at = self.menu_key_at.and(Some(self.ui.time));
            self.menu_key_up = !down;
            if down && !fresh {
                return;
            }
        }
        self.ui.input.keys.push(Key { vk: code, down, ctrl, shift });
    }

    pub fn cursor(&self) -> Cursor {
        self.ui.cursor
    }

    /// A field, key capture or overlay wants Escape and typing.
    pub fn text_input_active(&self) -> bool {
        self.ui.focus != 0
            || self.ui.capture_key != 0
            || self.ui.popup != 0
            || self.state.search_open
            || self.state.onboarding_open
    }

    /// Release GL objects (the context is about to be destroyed).
    pub fn release_graphics(&mut self) {
        self.ui.fonts.release_graphics(&mut self.ui.r);
        self.ui.r.release_resources();
    }

    /// The frame was abandoned (a caught panic): nothing of it is drawn.
    pub fn abort_frame(&mut self) {
        self.ui.r.abort_frame();
    }

    /// Search results for a query as the palette lists them (tests, `RustUi::trace`).
    pub fn search_results(&mut self, h: &mut dyn Host, e: &Engine, query: &str) -> Vec<search::Result> {
        let mut ctx = Ctx {
            ui: &mut self.ui,
            e,
            host: h,
            state: &mut self.state,
            now_ms: e.last_time_ms(),
            session_start_override: -1.0,
            snapshot: false,
            settings: &mut self.settings,
            cache: &mut self.cache,
            edits: &mut self.edits,
            records: &mut self.records,
            overlays: &mut self.overlays,
            version: &self.version,
        };
        search::results(&mut ctx, query)
    }

    /// The words and judgements the pages show (trace 4): per player the tier,
    /// suspicion, concern, presence, marks and trend; the match briefing; the health summary.
    fn labels(&mut self, h: &mut dyn Host, e: &Engine) -> String {
        let f3 = |v: f32| vigil_ui::cpp::format_fixed(f64::from(v), 3);
        let mut out = String::new();
        let mut ctx = Ctx {
            ui: &mut self.ui,
            e,
            host: h,
            state: &mut self.state,
            now_ms: e.last_time_ms(),
            session_start_override: -1.0,
            snapshot: false,
            settings: &mut self.settings,
            cache: &mut self.cache,
            edits: &mut self.edits,
            records: &mut self.records,
            overlays: &mut self.overlays,
            version: &self.version,
        };
        for p in common::sorted_players(e, 0, "", true) {
            let m = suspicion::marks_of(e, ctx.host, &p.key);
            out += &format!(
                "player {} tier {} sus {} concern {} presence {} marks {}{}{}{} trend {}\n",
                s(&p.name),
                suspicion::tier_name(suspicion::tier_of(p.suspicion)),
                f3(p.suspicion),
                suspicion::concern_label(e, p),
                common::presence_label(e, ctx.now_ms, p),
                u8::from(m.watched),
                u8::from(m.confirmed),
                u8::from(m.exempt),
                u8::from(m.nicked),
                f3(common::confidence_trend(&p.suspicion_history, p.suspicion, ctx.now_ms, 60e3))
            );
        }
        let b = suspicion::build_briefing(e, ctx.host);
        out += &format!("briefing players {}\n", b.players);
        for en in &b.entries {
            out += &format!("entry {}|{}|{}|{}\n", s(&en.name), s(&en.reason), en.priority, f3(en.suspicion));
        }
        let hl = common::compute_health(&mut ctx);
        out += &format!("health {} {}|{}|{}\n", hl.level as i32, hl.title, hl.detail, hl.issues);
        out
    }

    /// What the tests ask about a frame: 1 the focus (the focused control and the focus order of the last frame), 2 the search
    /// results for `arg`, 3 the navigation state, 4 the labels, 5 the texts that did not fit (tools/ci/ui_cuts.py).
    pub fn trace(&mut self, h: &mut dyn Host, engine: Option<&Engine>, kind: u32, arg: &str) -> String {
        let mut out = String::new();
        match kind {
            1 => {
                // One decimal for every number, as in the frozen page references.
                let f = |v: f32| vigil_ui::cpp::format_fixed(f64::from(v), 1);
                let r = self.ui.focus_rect();
                out += &format!(
                    "focus {:016x} visible {} rect {} {} {} {}\n",
                    self.ui.kb_focus,
                    u8::from(self.ui.focus_visible),
                    f(r.x),
                    f(r.y),
                    f(r.w),
                    f(r.h)
                );
                for (id, rc) in self.ui.focus_order() {
                    out += &format!("{:016x} {} {} {} {}\n", id, f(rc.x), f(rc.y), f(rc.w), f(rc.h));
                }
            }
            2 => {
                let mut standby = None;
                let e: &Engine = match engine {
                    Some(e) => e,
                    None => {
                        standby = Some(self.standby(h));
                        standby.as_ref().expect("standby")
                    }
                };
                let results = self.search_results(h, e, arg);
                for l in search::result_lines(&results) {
                    out += &l;
                    out.push('\n');
                }
                if let Some(sb) = standby {
                    self.standby = Some(sb);
                }
            }
            4 => {
                let mut standby = None;
                let e: &Engine = match engine {
                    Some(e) => e,
                    None => {
                        standby = Some(self.standby(h));
                        standby.as_ref().expect("standby")
                    }
                };
                out = self.labels(h, e);
                if let Some(sb) = standby {
                    self.standby = Some(sb);
                }
            }
            5 => {
                for c in self.ui.fonts.cuts() {
                    let r = c.rc;
                    out += &format!(
                        "{:?} {:.0} {:.0} {:.0} {:.0}|{}\n",
                        c.layer,
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        c.text.replace('\n', " / ")
                    );
                }
            }
            _ => {
                let st = &self.state;
                out += &format!(
                    "open {} page {} tab {} player {} records {} record {} search {} index {} onboarding {} step {} scope {} sort {} check {} section {} history {} focus {:016x} popup {:016x} alerts {}\n",
                    u8::from(self.shell.open),
                    st.page as i32,
                    st.profile_tab as i32,
                    s(&st.selected_player),
                    st.records_tab,
                    s(&st.selected_record),
                    u8::from(st.search_open),
                    st.search_index,
                    u8::from(st.onboarding_open),
                    st.onboarding_step,
                    st.roster_scope,
                    st.players_sort,
                    st.selected_check,
                    st.settings_section,
                    st.history.len(),
                    self.ui.focus,
                    self.ui.popup,
                    self.alerts_taken
                );
            }
        }
        out
    }

    /// The standby engine for an offline host (tests).
    pub fn standby_engine(&mut self, h: &mut dyn Host) -> &Engine {
        let e = self.standby(h);
        self.standby = Some(e);
        self.standby.as_ref().expect("standby")
    }

    /// The selected player's key (tests).
    pub fn selected_player(&self) -> &Text {
        &self.state.selected_player
    }
}

fn beta_switch(ctx: &mut Ctx<'_>, rc: Rect, on: bool) {
    let t = ctx.ui.th();
    let id = hash_id("rail-beta");
    let ui = &mut *ctx.ui;
    let k = ui.anim(mix_id(id, 1), if on { 1.0 } else { 0.0 }, motion::SELECT);
    ui.r.round_rect(rc, 12.0, t.inset.alpha(if t.light { 0.9 } else { 0.7 }).mix(&t.accent_soft(), k));
    ui.r.round_rect_stroke(rc, 12.0, 1.0, t.border.mix(&t.accent.with_alpha(0.6), k));
    txt(ui, ty::BODY_STRONG, rc.x + 14.0, rc.y + 6.0, "Beta checks", t.text);
    let (names, all) = beta_checks(ctx.e);
    let state = match (on, all) {
        (true, _) => "On: they alert".to_string(),
        (false, true) => "Off: no alerts".to_string(),
        (false, false) => format!("Off: {} stay silent", names.len()),
    };
    txt(ui, ty::CAPTION, rc.x + 14.0, rc.y + 24.0, &state, if on { t.accent } else { t.text_muted });
    let switched = toggle(ui, mix_id(id, 3), Rect::new(rc.r() - 54.0, rc.cy() - 11.0, 40.0, 22.0), on);
    let version = ctx.e.rules().game.version();
    let which = if all {
        format!("The checks for Minecraft {version} are in beta")
    } else {
        format!("In beta for Minecraft {version}: {}", names.join(", "))
    };
    ctx.ui.tooltip(
        mix_id(id, 4),
        &rc,
        format!(
            "{which}. Their limits are not confirmed yet. Off: they only collect evidence. On: they alert and highlight players; expect more \
             false alarms."
        ),
    );
    if switched {
        set_beta(ctx, !on);
    }
}

fn draw_rail(ctx: &mut Ctx<'_>, rail: Rect) {
    let t = ctx.ui.th();
    let ui = &mut *ctx.ui;
    if t.rail.a > 0.0 {
        ui.r.push_clip(rail);
        ui.r.round_rect(Rect::new(rail.x, rail.y, rail.w + 30.0, rail.h), t.radius_window, t.rail);
        ui.r.pop_clip();
    }
    ui.r.rect(Rect::new(rail.r() - 1.0, rail.y + 16.0, 1.0, rail.h - 32.0), t.divider);

    // Brand.
    let (lx, ly) = (rail.x + 22.0, rail.y + 24.0);
    if t.glow > 0.0 {
        ui.r.shadow(Rect::new(lx + 14.0, ly + 14.0, 2.0, 2.0), 1.0, 40.0, t.accent.with_alpha(0.14 * t.glow), 0.0, 0.0);
    }
    draw_logo(&mut ui.r, lx, ly, 30.0, t.text, t.accent);
    txt(ui, ty::WORDMARK, lx + 42.0, ly + 2.0, "VIGIL", t.text);
    txt(ui, ty::CAPTION, lx + 42.0, ly + 19.0, "Detection & analysis", t.text_faint);

    // As much room as they like, or as the card below them leaves in a low window.
    let headings = 30.0 * RAIL.iter().filter(|it| it.group.is_some()).count() as f32;
    let step = minf(38.0, (rail.h - 84.0 - headings - 108.0) / RAIL.len() as f32);
    let item_h = step - 2.0;
    let mut y = rail.y + 84.0;
    let mut positions: Vec<(Page, f32)> = Vec::new();
    for it in &RAIL {
        if let Some(g) = it.group {
            y += 10.0;
            txt(ui, ty::OVERLINE, rail.x + 26.0, y, g, t.text_faint.alpha(0.85));
            y += 20.0;
        }
        positions.push((it.page, y));
        y += step;
    }
    let mut target_y = -1.0f32;
    for p in &positions {
        if p.0 == ctx.state.page {
            target_y = p.1;
        }
    }
    let ui = &mut *ctx.ui;
    let indicator_alpha = ui.anim(hash_id("nav-ind-alpha"), if target_y >= 0.0 { 1.0 } else { 0.0 }, motion::SELECT);
    if target_y >= 0.0 || indicator_alpha > 0.01 {
        let last_y = ui.value(hash_id("nav-ind-last"), target_y);
        if target_y >= 0.0 {
            *last_y = target_y;
        }
        let last_y = *last_y;
        let iy = ui.spring_to(hash_id("nav-indicator"), last_y, motion::INDICATOR.stiffness, motion::INDICATOR.damping);
        let pill = Rect::new(rail.x + 12.0, iy, rail.w - 24.0, item_h);
        ui.r.push_alpha(indicator_alpha);
        ui.r.round_rect(pill, 10.0, t.accent_soft());
        ui.r.round_rect(Rect::new(pill.x, pill.y + 10.0, 3.0, item_h - 20.0), 1.5, t.accent);
        ui.r.pop_alpha();
    }
    for &(page, py) in &positions {
        let rc = Rect::new(rail.x + 12.0, py, rail.w - 24.0, item_h);
        let id = hash_id_seed(page_title(page), 77);
        let (clicked, hovered, _) = ctx.ui.pressable(id, &rc);
        if clicked {
            ctx.navigate(page);
        }
        let ui = &mut *ctx.ui;
        let sel = ctx.state.page == page;
        let hv = ui.anim(
            mix_id(id, 1),
            if sel {
                1.0
            } else if hovered {
                0.55
            } else {
                0.0
            },
            motion::HOVER,
        );
        if hovered && !sel {
            ui.r.round_rect(rc, 10.0, t.surface_hover.alpha(0.6));
        }
        let c = t.text_muted.mix(if sel { &t.accent } else { &t.text }, hv);
        draw_icon(&mut ui.r, page_icon(page), rc.x + 14.0, rc.cy() - 9.0, 18.0, c, 1.6);
        let l = lh(ui, ty::LABEL);
        txt(
            ui,
            ty::LABEL,
            rc.x + 44.0,
            rc.cy() - l * 0.5,
            page_title(page),
            if sel { t.text } else { t.text_muted.mix(&t.text, hv) },
        );
        if page == Page::Players && !ctx.state.unseen_players.is_empty() {
            let n = ctx.state.unseen_players.len().min(99).to_string();
            let bw = maxf(20.0, tw(ui, ty::CAPTION, &n) + 12.0);
            let b = Rect::new(rc.r() - bw - 10.0, rc.cy() - 10.0, bw, 20.0);
            let p = motion::pulse(ui.time, ctx.state.detection_pulse_at);
            if p > 0.01 {
                ui.r.round_rect(b.inset(-5.0 * p), 14.0, t.sev_alert.with_alpha(0.25 * p));
            }
            ui.r.round_rect(b, 10.0, t.sev_alert);
            let l = lh(ui, ty::CAPTION);
            txta(ui, ty::CAPTION, b.cx(), b.cy() - l * 0.5, &n, Color::rgb(0x1A0A08), Align::Center, 0.0);
            let tip =
                format!("{n}{}", if n == "1" { " player has new detections" } else { " players have new detections" });
            ui.tooltip(mix_id(id, 9), &b, tip);
        }
    }

    let sc = Rect::new(rail.x + 14.0, rail.b() - 100.0, rail.w - 28.0, 84.0);
    // Beta checks, from every page (where a low window leaves room; the overview has it as well).
    if let Some(on) = beta(ctx.e, ctx.settings)
        && y + 54.0 <= sc.y
    {
        beta_switch(ctx, Rect::new(sc.x, sc.y - 54.0, sc.w, 44.0), on);
    }

    // Health card → Status.
    let hl = compute_health(ctx);
    let sid = hash_id("rail-health");
    let (clicked, sh, _) = ctx.ui.pressable(sid, &sc);
    if clicked {
        ctx.navigate(Page::Status);
    }
    let on_status = ctx.state.page == Page::Status;
    let ui = &mut *ctx.ui;
    let shv = ui.anim(
        mix_id(sid, 1),
        if on_status {
            1.0
        } else if sh {
            0.6
        } else {
            0.0
        },
        motion::HOVER,
    );
    ui.r.round_rect(sc, 12.0, t.inset.alpha(if t.light { 0.9 } else { 0.7 }).mix(&t.accent_soft(), shv * 0.6));
    ui.r.round_rect_stroke(
        sc,
        12.0,
        1.0,
        if on_status { t.accent.with_alpha(0.6) } else { t.border.mix(&t.border_strong, shv) },
    );
    let dot_c = health_color(&t, hl.level);
    status_dot(ui, sc.x + 18.0, sc.y + 21.0, dot_c, hl.level == HealthLevel::Active);
    txt(ui, ty::BODY_STRONG, sc.x + 32.0, sc.y + 12.0, &hl.title, t.text);
    draw_icon(&mut ui.r, Icon::ChevronRight, sc.r() - 24.0, sc.y + 13.0, 14.0, t.text_faint.mix(&t.text, shv), 1.6);
    txta(ui, ty::SMALL, sc.x + 32.0, sc.y + 31.0, &hl.detail, t.text_muted, Align::Left, sc.w - 44.0);
    let session_sec = (ctx.e.last_time_ms() - ctx.e.session().start_ms()) / 1000.0;
    draw_icon(&mut ui.r, Icon::Clock, sc.x + 11.0, sc.y + 56.0, 14.0, t.text_faint, 1.4);
    txt(ui, ty::CAPTION, sc.x + 31.0, sc.y + 57.0, &format!("Session {}", format_clock(session_sec)), t.text_faint);
    ui.tooltip(mix_id(sid, 2), &sc, "Open Status: injection, hooks, detection engine, and signals.".to_string());
}

fn draw_top_bar(ctx: &mut Ctx<'_>, bar: Rect, want_close: &mut bool) {
    let t = ctx.ui.th();
    let mut x = bar.x;
    let can_back = !ctx.state.history.is_empty();
    let back_a = ctx.ui.anim(hash_id("back-a"), if can_back { 1.0 } else { 0.0 }, motion::REVEAL);
    if back_a > 0.01 {
        ctx.ui.r.push_alpha(back_a);
        if icon_button(
            ctx.ui,
            hash_id("back"),
            Rect::new(x, bar.cy() - 15.0, 30.0, 30.0),
            Icon::Back,
            "Back \u{b7} Backspace",
            false,
        ) && can_back
        {
            ctx.back();
        }
        ctx.ui.r.pop_alpha();
        x += 38.0 * back_a;
    }
    // Breadcrumb.
    let mut crumbs: Vec<String> =
        vec![page_section(ctx.state.page).to_string(), page_title(ctx.state.page).to_string()];
    if ctx.state.page == Page::Players && !ctx.state.selected_player.is_empty() {
        if let Some(i) = ctx.e.session().find(&ctx.state.selected_player) {
            crumbs.push(s(&ctx.e.session().player(i).name).into_owned());
        }
    }
    let ui = &mut *ctx.ui;
    let cy = bar.cy() - lh(ui, ty::SMALL) * 0.5;
    for (i, c) in crumbs.iter().enumerate() {
        let last = i + 1 == crumbs.len();
        let st = if last { ty::SMALL_STRONG } else { ty::SMALL };
        let w = txt(ui, st, x, cy, c, if last { t.text } else { t.text_faint });
        x += w;
        if !last {
            draw_icon(&mut ui.r, Icon::ChevronRight, x + 3.0, bar.cy() - 6.0, 12.0, t.text_faint.alpha(0.7), 1.6);
            x += 20.0;
        }
    }
    // Search field (opens the palette).
    let sw = 330.0f32;
    let sr = Rect::new(bar.r() - 46.0 - sw, bar.cy() - 17.0, sw, 34.0);
    let id = hash_id("open-search");
    let (clicked, hovered, _) = ui.pressable(id, &sr);
    if clicked {
        // At once: the rest of this frame sees the palette open.
        open_search(ui, ctx.state);
    }
    let hv = ui.anim(mix_id(id, 1), if hovered { 1.0 } else { 0.0 }, motion::HOVER);
    ui.r.round_rect(sr, t.radius_control, t.inset.mix(&t.surface_hover, hv * 0.5));
    ui.r.round_rect_stroke(sr, t.radius_control, 1.0, t.border.mix(&t.border_strong, hv));
    draw_icon(&mut ui.r, Icon::Search, sr.x + 11.0, sr.cy() - 8.0, 16.0, t.text_faint.mix(&t.text_muted, hv), 1.6);
    let l = lh(ui, ty::BODY);
    txta(
        ui,
        ty::BODY,
        sr.x + 36.0,
        sr.cy() - l * 0.5,
        "Search players, checks, settings",
        t.text_faint,
        Align::Left,
        sw - 110.0,
    );
    let k2 = keycap_width(ui, "K");
    let k1 = keycap_width(ui, "Ctrl");
    keycap(ui, Rect::new(sr.r() - 10.0 - k2, sr.cy() - 10.0, k2, 20.0), "K");
    keycap(ui, Rect::new(sr.r() - 14.0 - k2 - k1, sr.cy() - 10.0, k1, 20.0), "Ctrl");
    if icon_button(
        ui,
        hash_id("close"),
        Rect::new(bar.r() - 32.0, bar.cy() - 16.0, 32.0, 32.0),
        Icon::Close,
        "Close \u{b7} Esc",
        false,
    ) {
        *want_close = true;
    }
}

fn handle_keys(ctx: &mut Ctx<'_>) {
    // Tab / Shift+Tab: move through every control on screen, in reading order.
    if ctx.ui.capture_key == 0 {
        if let Some((_, shift)) = ctx.ui.consume_key(vk::TAB) {
            ctx.ui.move_focus(if shift { -1 } else { 1 });
        }
    }
    // (The keys 1 to 9.)
    for i in 0..PAGE_COUNT.min(9) {
        if let Some((ctrl, _)) = ctx.ui.consume_key(i32::from(b'1') + i) {
            if ctrl && !ctx.state.search_open && !ctx.state.onboarding_open {
                ctx.navigate(Page::from_index(i));
            }
        }
    }
    if !ctx.state.search_open && !ctx.state.onboarding_open {
        if ctx.ui.consume_key(i32::from(b'K')).is_some_and(|(ctrl, _)| ctrl) {
            open_search(ctx.ui, ctx.state);
        }
        if ctx.ui.focus == 0 && ctx.ui.capture_key == 0 {
            if ctx.ui.consume_key(0xBF).is_some() {
                open_search(ctx.ui, ctx.state);
            }
            if ctx.ui.consume_key(vk::BACK).is_some() {
                ctx.back();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Query;
    use crate::wire::Writer;
    use vigil_detection::marks::MarkKind;

    /// A host that only knows where the user's marks file is.
    struct MarksHost(String);

    impl Host for MarksHost {
        fn query(&mut self, q: Query, _arg: &[u8]) -> Vec<u8> {
            if q == Query::MarksPath { Writer::new().bytes(self.0.as_bytes()).finish() } else { Vec::new() }
        }
        fn action(&mut self, _a: crate::host::Action, _arg: &[u8], _number: f64) -> i32 {
            0
        }
    }

    /// The only store without an engine: when none runs (the engine host stopped or never started), the interface's standby
    /// store loads the user's marks file and saves every edit.
    #[test]
    fn without_an_engine_the_standby_store_saves_the_users_edits() {
        let dir = std::env::temp_dir().join(format!("vigil-app-standby-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("marks.json");
        std::fs::write(
            &path,
            br#"{"format":2,"players":{"name:Before":{"name":"Before","watch":true,"updated":1700000000000}}}"#,
        )
        .unwrap();
        let mut app = App::new();
        let mut h = MarksHost(path.to_string_lossy().into_owned());
        let mut sb = app.standby(&mut h);
        assert!(sb.marks().watched(b"name:Before"), "the standby store loads the user's file");
        crate::state::apply_edits(
            &mut sb,
            vec![
                MarkEdit::Watch { key: b"name:AfterStop".to_vec(), name: b"AfterStop".to_vec(), on: true },
                MarkEdit::AddByName { name: b"Later".to_vec(), kind: MarkKind::Exempt, known_key: Vec::new() },
            ],
        );
        app.standby = Some(sb);
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("\"name:AfterStop\"") && saved.contains("\"name:Before\""), "{saved}");
        assert!(saved.contains("\"Later\""), "{saved}");
        // The next frame without an engine reuses the same store (nothing is reloaded or lost).
        let again = app.standby(&mut h);
        assert!(again.marks().watched(b"name:AfterStop"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
