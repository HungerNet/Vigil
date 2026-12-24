//! What the interface asks for and has done: the runtime as its host.

use super::super::mc::menu_host_ready;
use super::super::minecraft_util::{is_hypixel_server_active, is_valid_ign};
use super::super::modern::input;
use super::super::modern::picture;
use super::super::world_render::is_render_global_hook_installed;
use super::{Core, logf, now_ms};
use crate::clock;
use crate::host::EngineState;
use crate::registry::Settings;
use crate::services::{DriverState, ServicesDriver};
use crate::ui_host::{Host, build_id, version};
use std::path::PathBuf;
use vigil_app::host::{EngineInfo, FaceTexture, HostState, RuntimeStatus, ServicesInfo, SignalStatus, TraceInfo};
use vigil_detection::rules::{Combat, Game};
use vigil_formats::trace::TraceHeader;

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

pub(super) fn text(b: &[u8]) -> String {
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
        st.server = text(&self.server_host);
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
        }
    }

    fn set_trace_recording(&mut self, on: bool) -> bool {
        if !on {
            if self.trace.active() {
                self.trace.stop("stopped by you");
                let (f, b) = (self.trace.frames(), self.trace.bytes());
                logf(b"runtime", format!("trace recording stopped: {f} frames, {b} bytes"));
            }
            return true;
        }
        if self.trace.active() {
            return true;
        }
        let t = clock::local_time(clock::time_now());
        let stamp = format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.year + 1900, t.mon + 1, t.mday, t.hour, t.min, t.sec);
        let path = self.data_dir.join("traces").join(format!("trace-{stamp}.vtrace"));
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
        if !self.trace.start(&path, &header) {
            logf(b"runtime", format!("trace recording could not start: {path}"));
            return false;
        }
        logf(b"runtime", format!("trace recording started: {path}"));
        self.last_trace_path = path;
        true
    }
}
