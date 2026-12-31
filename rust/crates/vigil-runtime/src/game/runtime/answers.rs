//! What the interface asks for and has done: the runtime as its host.

use super::super::mc::menu_host_ready;
use super::super::minecraft_util::{is_hypixel_server_active, is_valid_ign};
use super::super::modern::input;
use super::super::modern::picture;
use super::super::world_render::is_render_global_hook_installed;
use super::record::stamp;
use super::{Core, now_ms};
use crate::host::EngineState;
use crate::match_recorder;
use crate::registry::Settings;
use crate::services::{DriverState, ServicesDriver};
use crate::ui_host::{Host, build_id, version};
use std::path::PathBuf;
use vigil_app::host::{
    EngineInfo, FaceTexture, FilmsInfo, HostState, RuntimeStatus, ServicesInfo, SignalStatus, TraceInfo,
};
use vigil_formats::storage;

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
    fn report_player(&mut self, name: &[u8], reason: &[u8]) {
        if is_valid_ign(name) {
            let line = vigil_formats::servers::report_line(self.servers.report(), name, reason);
            self.pending_reports.push_back(line);
            self.after_match.note_report(name, self.last_pump_ms);
        }
    }
    fn reported(&self) -> Vec<(Vec<u8>, f64)> {
        self.after_match.reported().to_vec()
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
        st.server = if self.in_a_film() {
            vigil_app::host::REPLAY.into()
        } else {
            self.servers.shown(&text(&self.server_host))
        };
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

    fn films(&mut self) -> FilmsInfo {
        self.films_info()
    }
    fn watch_film(&mut self, file: &str) -> bool {
        self.open_film(file)
    }
    fn delete_film(&mut self, file: &str) -> bool {
        self.delete_a_film(file)
    }

    fn checks_here(&self) -> bool {
        self.server_host.is_empty() || self.in_a_film() || self.may_check()
    }
    fn package(&mut self, parts: i32, report: &[u8]) -> bool {
        use crate::copy_to_send::{Parts, all_recordings, files};
        use vigil_app::host::part;
        let has = |what: i32| parts & what != 0;
        // (One that is being written has no end yet.)
        if has(part::RECORDINGS) && self.trace.active() {
            return false;
        }
        let folders = storage::places(&self.data_dir, &self.chosen(storage::CHECKS), storage::CHECKS.1);
        let of = |what: i32, list: Vec<PathBuf>| if has(what) { list } else { Vec::new() };
        let sessions = of(part::DETECTIONS, files(&self.data_dir.join("sessions"), &[".jsonl"]));
        let kept = |kind: (&str, &str)| storage::places(&self.data_dir, &self.chosen(kind), kind.1);
        let within = |folder: PathBuf, end: &str| files(&folder, &[end]);
        // (The list has only those that are whole.)
        let films = kept(storage::REPLAYS);
        let film = |f: &vigil_app::host::FilmInfo| films.iter().map(|at| at.join(&f.file)).find(|f| f.is_file());
        let mut whole = vec![
            (storage::REPLAYS.1, of(part::REPLAYS, self.films.list.iter().filter_map(film).collect())),
            (storage::DEVELOPER, of(part::DEVELOPER, within(self.data_dir.join(storage::DEVELOPER), ".vdev"))),
        ];
        if has(part::RECORDS) {
            for (name, folder) in
                [("history", "history"), ("past matches", "matches"), ("profiles", "profiles"), ("imports", "imports")]
            {
                whole.push((name, within(self.data_dir.join(folder), "")));
            }
            for (name, kind) in [("exports", storage::EXPORTS), ("cards", storage::CARDS)] {
                whole.push((name, kept(kind).into_iter().flat_map(|f| within(f, "")).collect()));
            }
            whole.iter_mut().for_each(|(_, files)| files.retain(|f| f.is_file()));
        }
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
        self.copy.start_package(Parts {
            to: self.data_dir.join("diagnostics").join(format!("Vigil help {}.zip", match_recorder::dated(&stamp()))),
            report: if has(part::REPORT) { report.to_vec() } else { Vec::new() },
            logs: of(part::LOGS, files(&self.data_dir.join("logs"), &[".log", ".log.old"])),
            detections: sessions,
            recordings: of(part::RECORDINGS, all_recordings(&folders)),
            whole,
            settings: has(part::SETTINGS).then(|| self.data_dir.join("config.json")),
            names: has(part::NAMES),
            home: home.to_string_lossy().into_owned().into_bytes(),
        })
    }
    fn copy_trace(&mut self, names: bool) -> bool {
        let last = Some(PathBuf::from(&self.last_trace_path)).filter(|p| p.is_file());
        let Some(last) = last.or_else(|| {
            let folders = storage::places(&self.data_dir, &self.chosen(storage::CHECKS), storage::CHECKS.1);
            folders.iter().find_map(|f| crate::copy_to_send::recordings(f).pop())
        }) else {
            return false;
        };
        !self.trace.active() && self.copy.start(&last, names)
    }

    fn set_trace_recording(&mut self, on: bool) -> bool {
        if !on {
            self.stop_recording("stopped by you");
            return true;
        }
        if self.trace.active() {
            return true;
        }
        let name = match_recorder::name_by_hand(&stamp());
        self.record_to(&name)
    }
}
