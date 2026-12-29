//! The interface driver (`src/shadow/ui_driver.{h,cpp}`): the Rust interface's lifecycle, with one
//! restart after a failure (G15), and its frame timing. Every call that can reach the interface takes
//! the host that answers its callbacks for that call.

use crate::clock::{micros, steady_now};
use crate::host::EngineHost;
use crate::log;
use crate::parts::View;
use crate::parts::engine::Handle;
use crate::parts::interface::RustUi;
use crate::ui_host::UiHost;
use vigil_app::host::InterfaceInfo;
use vigil_app::marked::Marked;

/// `UiDriver::State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiState {
    Running,
    Restarted,
    Stopped,
    #[default]
    Unavailable,
}

/// `ui::Cursor`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    IBeam,
    Resize,
}

/// The engine that the interface reads during a frame (none when it does not run), and which one it is.
#[derive(Debug)]
pub struct EngineRef {
    pub engine: View<Handle>,
    pub generation: u64,
}

impl EngineRef {
    /// The engine host's engine as it is now.
    pub fn of(host: &mut EngineHost) -> EngineRef {
        let engine = if host.running() { host.rust().view() } else { View::default() };
        EngineRef { engine, generation: host.engine_generation() }
    }
}

/// `UiDriver`.
#[derive(Debug, Default)]
pub struct UiDriver {
    records_dir: Vec<u8>,
    preview_mode: bool,
    state: UiState,
    reason: String,
    rust: RustUi,
    was_open: bool,
    fail_next_start: bool,
    restarts: u32,
    thread: u64,
    other_thread_calls: u64,
    highlight_refused_logged: bool,
    /// The interface was told of suspects on the screen.
    marked: bool,
    frames: u64,
    timed_frames: u64,
    micros: f64,
    peak: f64,
}

fn current_thread_id() -> u64 {
    crate::sys::current_thread_id()
}

impl UiDriver {
    /// `start`.
    pub fn start(&mut self, host: &mut dyn UiHost) {
        self.thread = 0;
        self.reason.clear();
        self.restarts = 0;
        if self.fail_next_start {
            self.fail_next_start = false;
            self.state = UiState::Unavailable;
            self.reason = "the Rust interface could not start: refused by the harness".into();
            self.log_unavailable();
            return;
        }
        if self.create_interface(host) {
            self.state = UiState::Running;
            log::write(b"runtime", b"interface: the Rust UI draws");
            return;
        }
        self.state = UiState::Unavailable;
        self.reason = format!("the Rust interface could not start: {}", self.rust.failure());
        self.log_unavailable();
    }

    fn log_unavailable(&self) {
        let line = format!("interface: {}; no menu or HUD this game start (detection continues)", self.reason);
        log::write(b"runtime", line.as_bytes());
    }

    fn create_interface(&mut self, host: &mut dyn UiHost) -> bool {
        if !self.rust.create(host) {
            return false;
        }
        if !self.records_dir.is_empty() {
            let dir = self.records_dir.clone();
            if !self.rust.command(host, 13, &[&dir]) {
                return false;
            }
        }
        if self.preview_mode && !self.rust.command(host, 12, &[b"1"]) {
            return false;
        }
        true
    }

    pub fn state(&self) -> UiState {
        self.state
    }
    pub fn available(&self) -> bool {
        matches!(self.state, UiState::Running | UiState::Restarted)
    }
    pub fn other_thread_calls(&self) -> u64 {
        self.other_thread_calls
    }
    pub fn reset_timing(&mut self) {
        self.timed_frames = 0;
        self.micros = 0.0;
        self.peak = 0.0;
    }
    pub fn fail_next_start(&mut self) {
        self.fail_next_start = true;
    }
    pub fn rust(&mut self) -> &mut RustUi {
        &mut self.rust
    }

    /// `status`.
    pub fn status(&self) -> InterfaceInfo {
        let mode = match self.state {
            UiState::Running => "Rust",
            UiState::Restarted => "Rust \u{b7} restarted",
            UiState::Stopped => "Stopped",
            UiState::Unavailable => "Unavailable",
        };
        InterfaceInfo {
            mode: mode.into(),
            reason: self.reason.clone(),
            frames: self.frames,
            avg_micros: if self.timed_frames != 0 { self.micros / self.timed_frames as f64 } else { 0.0 },
            peak_micros: self.peak,
        }
    }

    fn on_thread(&mut self) {
        let t = current_thread_id();
        if self.thread == 0 {
            // The first call after start() names the client thread.
            self.thread = t;
        }
        if t == self.thread {
            return;
        }
        if self.other_thread_calls == 0 {
            let line: &[u8] = if crate::names::is_modern() {
                b"interface: the window has a thread of its own (a mod such as Ixeris)"
            } else {
                b"interface: called from a thread other than the client thread (a runtime bug; counted)"
            };
            log::write(b"runtime", line);
        }
        self.other_thread_calls += 1;
    }

    fn fail(&mut self, host: &mut dyn UiHost, why: String) {
        if !self.available() {
            return;
        }
        self.rust.destroy();
        if self.state == UiState::Running && self.restarts == 0 {
            self.restarts += 1;
            if self.create_interface(host) && self.rust.command(host, 17, &[]) {
                self.state = UiState::Restarted;
                self.reason = why.clone();
                let line = format!("interface: the Rust UI failed ({why}); a fresh one took over");
                log::write(b"runtime", line.as_bytes());
                if self.was_open && (!self.rust.command(host, 1, &[]) || !self.rust.command(host, 6, &[b"overview"])) {
                    let f = self.rust.failure().to_owned();
                    self.fail(host, f);
                }
                return;
            }
            let again = self.rust.failure().to_owned();
            self.rust.destroy();
            self.state = UiState::Stopped;
            self.reason = format!("{why}; a fresh interface could not start: {again}");
        } else {
            self.state = UiState::Stopped;
            let prefix = if self.restarts != 0 { "failed again after a restart: " } else { "" };
            self.reason = format!("{prefix}{why}");
        }
        self.was_open = false;
        let line = format!(
            "interface: the Rust UI stopped ({}); no menu or HUD this game start (detection continues)",
            self.reason
        );
        log::write(b"runtime", line.as_bytes());
    }

    fn fail_current(&mut self, host: &mut dyn UiHost) {
        let f = self.rust.failure().to_owned();
        self.fail(host, f);
    }

    fn command(&mut self, host: &mut dyn UiHost, kind: u32, args: &[&[u8]]) {
        self.on_thread();
        if self.available() && !self.rust.command(host, kind, args) {
            self.fail_current(host);
        }
    }

    fn input(&mut self, host: &mut dyn UiHost, kind: u32, v: [i32; 4], f: f64) {
        self.on_thread();
        if self.available() && !self.rust.input(host, kind, v[0], v[1], v[2], v[3], f) {
            self.fail_current(host);
        }
    }

    pub fn open(&mut self, host: &mut dyn UiHost) {
        self.command(host, 1, &[]);
    }
    pub fn request_close(&mut self, host: &mut dyn UiHost) {
        self.command(host, 2, &[]);
    }
    pub fn force_close(&mut self, host: &mut dyn UiHost) {
        self.on_thread();
        if !self.available() {
            return;
        }
        if !self.rust.command(host, 3, &[]) {
            self.fail_current(host);
        } else {
            self.was_open = false;
        }
    }

    pub fn is_open(&mut self, host: &mut dyn UiHost) -> bool {
        self.on_thread();
        if !self.available() {
            return false;
        }
        if let Some(st) = self.rust.state(host) {
            self.was_open = st.open;
            return st.open;
        }
        self.fail_current(host);
        self.available() && self.is_open(host)
    }

    pub fn close_finished(&mut self, host: &mut dyn UiHost) -> bool {
        self.on_thread();
        if !self.available() {
            return true;
        }
        if let Some(st) = self.rust.state(host) {
            return st.close_finished;
        }
        self.fail_current(host);
        !self.available() || self.close_finished(host)
    }

    pub fn acknowledge_closed(&mut self, host: &mut dyn UiHost) {
        self.command(host, 4, &[]);
    }
    pub fn focus_player(&mut self, host: &mut dyn UiHost, key: &[u8]) {
        self.command(host, 5, &[key]);
    }
    pub fn open_to(&mut self, host: &mut dyn UiHost, page: &[u8], player_key: &[u8], tab: &[u8], section: &[u8]) {
        self.command(host, 6, &[page, player_key, tab, section]);
    }
    pub fn open_search(&mut self, host: &mut dyn UiHost, query: &[u8]) {
        self.command(host, 7, &[query]);
    }
    pub fn preview_option(&mut self, host: &mut dyn UiHost, option: &[u8]) {
        self.command(host, 8, &[option]);
    }
    pub fn show_activation(&mut self, host: &mut dyn UiHost) {
        self.command(host, 9, &[]);
    }
    pub fn notify(&mut self, host: &mut dyn UiHost, title: &[u8], body: &[u8]) {
        self.command(host, 10, &[title, body]);
    }
    /// The suspects on the screen, for the next frame (`vigil_app::marked`). Nothing is said while there are none.
    pub fn set_marked(&mut self, host: &mut dyn UiHost, marked: &[Marked]) {
        if !marked.is_empty() || self.marked {
            self.marked = !marked.is_empty();
            self.command(host, 18, &[&vigil_app::marked::encode(marked)]);
        }
    }
    pub fn on_mouse_move(&mut self, host: &mut dyn UiHost, x: i32, y: i32) {
        self.input(host, 1, [x, y, 0, 0], 0.0);
    }
    pub fn on_mouse_button(&mut self, host: &mut dyn UiHost, button: i32, down: bool, x: i32, y: i32) {
        self.input(host, 2, [button, i32::from(down), x, y], 0.0);
    }
    pub fn on_mouse_wheel(&mut self, host: &mut dyn UiHost, notches: f32) {
        self.input(host, 3, [0; 4], f64::from(notches));
    }
    pub fn on_char(&mut self, host: &mut dyn UiHost, codepoint: u32) {
        self.input(host, 4, [codepoint as i32, 0, 0, 0], 0.0);
    }
    pub fn on_key(&mut self, host: &mut dyn UiHost, vk: i32, down: bool, ctrl: bool, shift: bool) {
        self.input(host, 5, [vk, i32::from(down), i32::from(ctrl), i32::from(shift)], 0.0);
    }

    pub fn cursor(&mut self, host: &mut dyn UiHost) -> Cursor {
        self.on_thread();
        if !self.available() {
            return Cursor::Arrow;
        }
        let Some(st) = self.rust.state(host) else {
            self.fail_current(host);
            return Cursor::Arrow;
        };
        match st.cursor {
            1 => Cursor::Hand,
            2 => Cursor::IBeam,
            3 => Cursor::Resize,
            _ => Cursor::Arrow,
        }
    }

    pub fn text_input_active(&mut self, host: &mut dyn UiHost) -> bool {
        self.on_thread();
        if !self.available() {
            return false;
        }
        if let Some(st) = self.rust.state(host) {
            return st.text_input_active;
        }
        self.fail_current(host);
        false
    }

    /// `render`. `engine` is read before the frame; the caller notes the external change after it
    /// (`engineHost_->noteExternalChange()`).
    pub fn render(
        &mut self,
        host: &mut dyn UiHost,
        engine: &EngineRef,
        width: i32,
        height: i32,
        now_ms: f64,
        hud: bool,
    ) {
        self.on_thread();
        if !self.available() {
            return;
        }
        let t0 = steady_now();
        if self.rust.render(host, &engine.engine, engine.generation, width, height, now_ms, hud) {
            match self.rust.state(host) {
                Some(st) => self.was_open = st.open,
                None => self.fail_current(host),
            }
        } else {
            self.fail_current(host);
            if self.available()
                && !self.rust.render(host, &engine.engine, engine.generation, width, height, now_ms, hud)
            {
                self.fail_current(host);
            }
        }
        self.finish_frame(t0);
    }

    /// The frame's timing: the clock is read last.
    fn finish_frame(&mut self, t0: i64) {
        let us = micros(t0, steady_now());
        self.frames += 1;
        self.timed_frames += 1;
        self.micros += us;
        self.peak = self.peak.max(us);
    }

    pub fn release_graphics(&mut self, host: &mut dyn UiHost) {
        self.on_thread();
        if self.rust.exists() {
            self.rust.command(host, 11, &[]);
        }
    }

    /// `highlightColors`: (severity, verdict); neutral grey when the library refuses.
    pub fn highlight_colors(&mut self, confidence: f32) -> (u32, u32) {
        if let Some(c) = crate::parts::interface::theme_highlight(confidence) {
            return c;
        }
        if !self.highlight_refused_logged {
            self.highlight_refused_logged = true;
            let line = b"interface: the highlight colors were refused by the library; neutral colors are used";
            log::write(b"runtime", line);
        }
        (0xC8C8C8, 0xC8C8C8)
    }

    pub fn set_preview_mode(&mut self, host: &mut dyn UiHost, preview: bool) {
        self.preview_mode = preview;
        if self.rust.exists() {
            self.rust.command(host, 12, &[if preview { b"1" } else { b"0" }]);
        }
    }

    pub fn configure_records(&mut self, host: &mut dyn UiHost, data_dir: &[u8]) {
        self.records_dir = data_dir.to_vec();
        if self.rust.exists() {
            self.rust.command(host, 13, &[data_dir]);
        }
    }

    pub fn trace(&mut self, host: &mut dyn UiHost, engine: &View<Handle>, kind: u32, arg: &[u8]) -> Vec<u8> {
        if !self.available() {
            return Vec::new();
        }
        self.rust.trace(host, engine, kind, arg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Settings;
    use crate::services::ServicesDriver;
    use crate::ui_host::Host;
    use std::path::PathBuf;
    use vigil_app::compatibility::{Loader, Place};
    use vigil_app::host::{FaceTexture, RuntimeStatus, TraceInfo};

    struct TestHost {
        settings: Settings,
        services: ServicesDriver,
        queries: usize,
        status: RuntimeStatus,
    }

    impl TestHost {
        fn new(settings: Settings) -> TestHost {
            TestHost { settings, services: ServicesDriver::new(), queries: 0, status: RuntimeStatus::default() }
        }
    }

    impl Host for TestHost {
        fn settings(&mut self) -> &mut Settings {
            self.queries += 1;
            &mut self.settings
        }
        fn services(&self) -> &ServicesDriver {
            &self.services
        }
        fn marks_path(&self) -> PathBuf {
            PathBuf::new()
        }
        fn report_player(&mut self, _: &[u8], _: &[u8]) {}
        fn reported(&self) -> Vec<(Vec<u8>, f64)> {
            Vec::new()
        }
        fn open_folder(&mut self, _: &[u8]) {}
        fn data_directory(&self) -> PathBuf {
            PathBuf::new()
        }
        fn connected_to_hypixel(&self) -> bool {
            false
        }
        fn signal_summary(&self) -> String {
            String::new()
        }
        fn new_session(&mut self) {}
        fn runtime_status(&self) -> RuntimeStatus {
            self.status.clone()
        }
        fn player_face(&mut self, _: &[u8]) -> Option<FaceTexture> {
            None
        }
        fn trace_info(&self) -> TraceInfo {
            TraceInfo::default()
        }
        fn set_trace_recording(&mut self, _: bool) -> bool {
            false
        }
        fn copy_trace(&mut self, _: bool, _: bool) -> bool {
            false
        }
    }

    #[test]
    fn the_interface_starts_opens_and_answers_through_the_host() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner()); // it logs
        let mut settings = Settings::new(b"test");
        settings.add_bool("alerts.chat", "Chat alerts", true, "");
        let mut h = TestHost::new(settings);
        let mut ui = UiDriver::default();
        ui.start(&mut h);
        assert_eq!(ui.state(), UiState::Running, "{}", ui.status().reason);
        assert!(h.queries > 0, "creating the interface reads the declarations through the host");
        assert!(!ui.is_open(&mut h));
        ui.open(&mut h);
        assert!(ui.is_open(&mut h));
        assert_eq!(ui.status().mode, "Rust");
        assert!(!ui.text_input_active(&mut h));
    }

    /// What the interface is told of the settings goes on a tape too: with as many stars as the key has characters.
    #[test]
    fn a_tape_gets_the_settings_without_the_key() {
        use crate::ui_host::UiHost;
        let mut settings = Settings::new(b"test");
        settings.add_text("another.text", "Another", b"shown", "");
        let key = settings.add_text(crate::secrets::KEY, "Key", b"", "");
        let mut h = TestHost::new(settings);
        let values = vigil_app::host::Query::SettingsValues as u32;
        assert_eq!(h.values_for_a_tape(), h.answer(values, &[]), "without a key they are the same");
        h.settings.set_text(key, b"5ecret-key");
        let (told, taped) = (h.answer(values, &[]), h.values_for_a_tape());
        assert!(told.windows(10).any(|w| w == b"5ecret-key") && !taped.windows(10).any(|w| w == b"5ecret-key"));
        h.settings.set_text(key, b"**********");
        let replayed = h.answer(values, &[]);
        assert_eq!(replayed[8..], taped[8..], "a replay says what is on the tape (but for the count of changes)");
    }

    /// The pages read what the runtime writes about itself. Only another game than Lunar Client is named: an answer without a name is the
    /// one that recordings hold.
    #[test]
    fn the_pages_read_the_status_with_and_without_another_game() {
        struct Pages(TestHost);
        impl vigil_app::host::Host for Pages {
            fn query(&mut self, q: vigil_app::host::Query, arg: &[u8]) -> Vec<u8> {
                crate::ui_host::answer(&mut self.0, q as u32, arg)
            }
            fn action(&mut self, _: vigil_app::host::Action, _: &[u8], _: f64) -> i32 {
                0
            }
        }
        let mut pages = Pages(TestHost::new(Settings::new(b"test")));
        let lunar = RuntimeStatus { hosted: true, server: "mc.hypixel.net".into(), ..RuntimeStatus::default() };
        let place = |by_mod, loader, version: &str| Place { by_mod, lunar: false, loader, minecraft: version.into() };
        let forge = RuntimeStatus { place: place(false, Loader::Forge, "1.8.9"), ..lunar.clone() };
        let new = RuntimeStatus { place: place(true, Loader::Fabric, "26.2"), ..lunar.clone() };
        let mut answers = Vec::new();
        for (status, edition, game) in [
            (lunar, "Vigil Inject", "Lunar Client 1.8.9"),
            (forge, "Vigil Inject", "Minecraft 1.8.9 with Forge"),
            (new, "Vigil Mod", "Minecraft 26.2 with Fabric"),
        ] {
            pages.0.status = status.clone();
            let read = vigil_app::host::runtime_status(&mut pages);
            assert_eq!(read, status);
            assert_eq!((read.place.edition(), read.game().as_str()), (edition, game));
            assert!(!read.tested().name.is_empty());
            answers.push(crate::ui_host::answer(&mut pages.0, vigil_app::host::Query::RuntimeStatus as u32, &[]));
        }
        assert!(answers[1].starts_with(&answers[0]) && answers[1].len() > answers[0].len());
    }
}
