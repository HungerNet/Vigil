//! The interface's host: the runtime answers `vigil-app`'s queries and actions with `wire` records, in the form of the frozen
//! tapes.

use crate::registry::{SettingType, Settings};
use crate::services::ServicesDriver;
use crate::{log, secrets, utilities};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use vigil_app::compatibility::{Loader, Place};
use vigil_app::host::{ActivityKind, CopyState, FaceTexture, FilmsInfo, RuntimeStatus, TraceInfo};
use vigil_app::wire::{Reader, Writer};
use vigil_services::service::Profile;

/// `VIGIL_VERSION_STRING` and `VIGIL_BUILD_ID` (the build passes them as it does to the launcher).
pub const VERSION: &str = match option_env!("VIGIL_VERSION") {
    Some(v) => v,
    None => "0.0-unbuilt",
};
pub const BUILD_ID: &str = match option_env!("VIGIL_BUILD_ID") {
    Some(v) => v,
    None => "unbuilt",
};

/// The recording's version and build id, which a replay answers with (the tape header's `vigil`, `build`).
static IDENTITY: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();

/// Sets the version and build id this process reports instead of its own (once per process).
pub fn set_identity(version: &str, build: &str) {
    let _ = IDENTITY.set((version.to_string(), build.to_string()));
}

/// The version this runtime reports: [`VERSION`], or a replay's recording's.
pub fn version() -> &'static str {
    IDENTITY.get().map_or(VERSION, |(v, _)| v.as_str())
}

/// The build id this runtime reports: [`BUILD_ID`], or a replay's recording's.
pub fn build_id() -> &'static str {
    IDENTITY.get().map_or(BUILD_ID, |(_, b)| b.as_str())
}

static REFERENCE_MODE: AtomicBool = AtomicBool::new(false);

/// `RustUi::setReferenceMode`: the reference renderer's fixed version and log times.
pub fn set_reference_mode(on: bool) {
    REFERENCE_MODE.store(on, Ordering::SeqCst);
}

/// What the bridge reads and does: the settings, the identity service, the marks path, and what is the runtime's alone.
pub trait Host {
    fn settings(&mut self) -> &mut Settings;
    fn services(&self) -> &ServicesDriver;
    fn marks_path(&self) -> PathBuf;
    /// With the server's own command; `reason` is for one that wants it.
    fn report_player(&mut self, name: &[u8], reason: &[u8]);
    /// Who was reported since Vigil started, in small letters, and when (the engine's time).
    fn reported(&self) -> Vec<(Vec<u8>, f64)>;
    fn open_folder(&mut self, path: &[u8]);
    fn data_directory(&self) -> PathBuf;
    fn connected_to_hypixel(&self) -> bool;
    fn signal_summary(&self) -> String;
    fn new_session(&mut self);
    fn runtime_status(&self) -> RuntimeStatus;
    fn player_face(&mut self, key: &[u8]) -> Option<FaceTexture>;
    fn trace_info(&self) -> TraceInfo;
    fn set_trace_recording(&mut self, on: bool) -> bool;
    /// Begins a file with what `parts` says (`vigil_app::host::part`).
    fn package(&mut self, _parts: i32, _report: &[u8]) -> bool {
        false
    }
    /// Whether the checks may run on this server.
    fn checks_here(&self) -> bool {
        true
    }
    /// The matches that can be watched in the game again.
    fn films(&mut self) -> FilmsInfo {
        FilmsInfo::default()
    }
    /// Joins one of them, by its file's name.
    fn watch_film(&mut self, _file: &str) -> bool {
        false
    }
    fn delete_film(&mut self, _file: &str) -> bool {
        false
    }
    fn rename_film(&mut self, _file: &str, _name: &str) -> bool {
        false
    }
    fn keep_film(&mut self, _file: &str, _stays: bool) -> bool {
        false
    }
}

/// What the interface's callbacks reach (`RustUi::Impl::answer` and `perform`).
pub trait UiHost {
    fn answer(&mut self, kind: u32, arg: &[u8]) -> Vec<u8>;
    fn perform(&mut self, kind: u32, arg: &[u8], number: f64) -> i32;
    /// The values of the settings as a tape may hold them: without the user's key.
    fn values_for_a_tape(&mut self) -> Vec<u8> {
        Vec::new()
    }
}

impl<T: Host> UiHost for T {
    fn answer(&mut self, kind: u32, arg: &[u8]) -> Vec<u8> {
        answer(self, kind, arg)
    }
    fn perform(&mut self, kind: u32, arg: &[u8], number: f64) -> i32 {
        perform(self, kind, arg, number)
    }
    fn values_for_a_tape(&mut self) -> Vec<u8> {
        settings_values(self.settings(), true)
    }
}

fn path_text(p: &std::path::Path) -> Vec<u8> {
    p.to_string_lossy().into_owned().into_bytes()
}

fn type_of(t: SettingType) -> i32 {
    match t {
        SettingType::Bool => 0,
        SettingType::Int => 1,
        SettingType::Float => 2,
        SettingType::Choice => 3,
        SettingType::Key => 4,
        SettingType::Text => 5,
    }
}

fn profile(w: &mut Writer, p: &Profile) {
    w.bytes(&p.key).bytes(&p.name).bytes(&p.uuid).i32(p.uuid_version).bool(p.nicked);
    let t = &p.textures;
    w.bytes(&t.skin_url).bytes(&t.skin_hash).bytes(&t.profile_id).bytes(&t.profile_name);
    w.i32(p.skin as i32).i32(p.skin_lookup as i32).bytes(&p.real_name).bytes(&p.real_uuid).bytes(&p.skin_note);
    w.i32(p.number_lookup as i32).bytes(&p.finals_number).bytes(&p.beds_number);
    w.bool(p.finals_checked).bool(p.beds_checked);
    w.count(p.candidates.len());
    for c in &p.candidates {
        w.bytes(c);
    }
    w.bytes(&p.number_note).f64(p.updated_ms);
}

/// `settingAt`: the index and key the interface sent, else the key alone.
fn setting_at(s: &Settings, r: &mut Reader<'_>) -> Option<usize> {
    let index = r.u64().ok()?;
    let key = r.bytes().ok()?;
    let all = s.all();
    if let Some(i) = usize::try_from(index).ok().filter(|&i| i < all.len() && all[i].key.as_bytes() == key) {
        return Some(i);
    }
    s.index(std::str::from_utf8(key).ok()?)
}

fn kind_of(k: i32) -> ActivityKind {
    usize::try_from(k).ok().and_then(|k| ActivityKind::ALL.get(k)).copied().unwrap_or_default()
}

/// Every setting's declaration.
pub(crate) fn settings_list(s: &Settings) -> Vec<u8> {
    let mut w = Writer::new();
    w.count(s.all().len());
    for st in s.all() {
        w.bytes(st.key.as_bytes()).bytes(st.label.as_bytes()).bytes(st.tooltip.as_bytes());
        w.bytes(st.warning.as_bytes()).bytes(st.group.as_bytes()).i32(type_of(st.kind));
        let g = &st.range;
        w.f64(g.min).f64(g.max).f64(g.step).i32(g.decimals).bytes(g.unit.as_bytes());
        w.count(st.choices.len());
        for c in &st.choices {
            w.bytes(c.as_bytes());
        }
        w.bool(st.advanced).bool(st.deferred).f64(st.def).bytes(&st.text_def);
    }
    w.finish()
}

/// Every setting's value, on request without the user's key.
fn settings_values(s: &Settings, hidden: bool) -> Vec<u8> {
    let mut w = Writer::new();
    w.u64(s.revision()).count(s.all().len());
    for (i, st) in s.all().iter().enumerate() {
        w.f64(st.value);
        if hidden && st.key == secrets::KEY {
            w.bytes(&secrets::stars(&st.text))
        } else {
            w.bytes(&st.text)
        };
        w.bool(s.warning_active(i));
    }
    w.finish()
}

/// `Impl::answer`: the record for a query (empty: none).
pub fn answer(h: &mut dyn Host, kind: u32, arg: &[u8]) -> Vec<u8> {
    let mut w = Writer::new();
    let mut r = Reader::new(arg);
    match kind {
        1 => return settings_list(h.settings()),
        2 => return settings_values(h.settings(), false),
        3 => {
            w.u64(h.settings().revision());
        }
        10 => {
            let st = h.runtime_status();
            w.bool(st.hosted).f64(st.uptime_sec).bool(st.jvm_attached).bool(st.client_pump);
            w.f64(st.pumps_per_second).bool(st.present_hook).i32(st.present_slots).f64(st.frames_per_second);
            w.bool(st.input_hook).bool(st.menu_host).bool(st.world_hook).bool(st.world_hook_wanted);
            w.bool(st.sampler_resolved).count(st.signals.len());
            for sg in &st.signals {
                w.bytes(sg.name.as_bytes()).bool(sg.available).bytes(sg.feeds.as_bytes());
            }
            w.bool(st.hypixel).bytes(st.server.as_bytes()).bool(st.chat_reader).i32(st.chat_lines);
            w.bytes(st.data_dir.as_bytes()).bytes(st.runtime_version.as_bytes()).bytes(st.runtime_build.as_bytes());
            w.i32(st.bindings_total).i32(st.bindings_missing).i32(st.bindings_obfuscated);
            w.count(st.binding_notes.len());
            for n in &st.binding_notes {
                w.bytes(n.as_bytes());
            }
            let e = &st.engine;
            w.i32(e.state as i32).bytes(e.reason.as_bytes()).u64(u64::from(e.restarts)).bytes(e.build_info.as_bytes());
            w.u64(u64::from(e.abi)).u64(e.frames).u64(e.queries).f64(e.host_avg_micros).f64(e.host_peak_micros);
            let v = &st.services;
            w.i32(v.state as i32).bytes(v.reason.as_bytes()).u64(u64::from(v.restarts)).u64(v.calls).u64(v.sections);
            w.u64(v.view_checks).u64(v.requests).f64(v.avg_micros).f64(v.peak_micros).bytes(v.build_info.as_bytes());
            w.u64(u64::from(v.abi));
            let i = &st.interface;
            w.bytes(i.mode.as_bytes()).bytes(i.reason.as_bytes()).u64(i.frames).f64(i.avg_micros).f64(i.peak_micros);
            // Nothing is said about where Vigil always ran: so the answer there is the one that recordings hold.
            if st.place != Place::default() {
                let loader = Loader::ALL.iter().position(|l| *l == st.place.loader).unwrap_or(0);
                w.bool(st.place.by_mod).bool(st.place.lunar).i32(loader as i32).bytes(st.place.minecraft.as_bytes());
                if !st.combat.is_empty() {
                    w.bytes(st.combat.as_bytes()).bytes(st.combat_why.as_bytes());
                }
            }
        }
        11 => {
            let ti = h.trace_info();
            w.bool(ti.supported).bool(ti.active).bytes(ti.path.as_bytes()).i32(ti.frames).u64(ti.bytes);
            w.bytes(ti.stop_reason.as_bytes());
            match &ti.copy {
                CopyState::Idle => {}
                CopyState::Working(percent) => {
                    w.i32(1).i32(*percent).bytes(b"");
                }
                CopyState::Done(path) => {
                    w.i32(2).i32(100).bytes(path.as_bytes());
                }
                CopyState::Failed(why) => {
                    w.i32(3).i32(0).bytes(why.as_bytes());
                }
            }
        }
        12 => {
            w.bytes(&path_text(&h.data_directory()));
        }
        13 => {
            w.bool(h.connected_to_hypixel());
        }
        14 => {
            w.bytes(h.signal_summary().as_bytes());
        }
        15 => {
            let Some(f) = h.player_face(arg).filter(|f| f.texture != 0) else { return Vec::new() };
            w.u64(u64::from(f.texture));
            for v in [f.u0, f.v0, f.u1, f.v1, f.hu0, f.hv0, f.hu1, f.hv1] {
                w.f64(f64::from(v));
            }
        }
        16 => {
            w.bytes(&path_text(&h.marks_path()));
        }
        17 => {
            if REFERENCE_MODE.load(Ordering::SeqCst) {
                w.bytes(b"1.0-reference").bytes(b"reference");
            } else {
                w.bytes(version().as_bytes()).bytes(build_id().as_bytes());
            }
        }
        18 => {
            let n = r.i32().unwrap_or(0);
            let lines = log::recent(usize::try_from(n).unwrap_or(0));
            w.count(lines.len());
            let reference = REFERENCE_MODE.load(Ordering::SeqCst);
            for l in &lines {
                if reference && l.len() >= 8 && l[2] == b':' && l[5] == b':' {
                    let mut t = b"00:00:00".to_vec();
                    t.extend_from_slice(&l[8..]);
                    w.bytes(&t);
                } else {
                    w.bytes(l);
                }
            }
        }
        35 => {
            w.bool(h.checks_here());
        }
        20 => {
            let Some(p) = h.services().facade().find(arg) else { return Vec::new() };
            profile(&mut w, &p);
        }
        21 => {
            let Some(p) = h.services().facade().find_by_name(arg) else { return Vec::new() };
            profile(&mut w, &p);
        }
        22 => {
            let list = h.services().facade().nicked();
            w.count(list.len());
            for p in &list {
                profile(&mut w, p);
            }
        }
        23 => {
            let st = h.services().facade().stats();
            w.i32(st.requests).i32(st.failures).i32(st.pending).bytes(&st.last_error).f64(st.last_request_ms);
        }
        30 => {
            let which = r.i32().unwrap_or(0);
            let max = r.i32().unwrap_or(0);
            let kind = (which >= 0).then(|| kind_of(which));
            let list = utilities::recent(kind, usize::try_from(max).unwrap_or(0));
            w.count(list.len());
            for e in &list {
                w.f64(e.time_ms).i32(e.kind as i32).bytes(e.text.as_bytes()).bool(e.highlight);
            }
        }
        31 => {
            w.i32(utilities::count(kind_of(r.i32().unwrap_or(0))));
        }
        32 => {
            let l = utilities::live_state();
            w.bool(l.hosted).bool(l.hypixel).bool(l.chat_reader).bool(l.bedwars_pregame).bytes(l.mode.as_bytes());
            w.i32(l.queue_max_party).bool(l.quick_buy_open);
        }
        33 => {
            let list = h.reported();
            w.count(list.len());
            for (name, at) in &list {
                w.bytes(name).f64(*at);
            }
        }
        34 => {
            let f = h.films();
            w.bool(f.supported).bool(f.recording).bool(f.opening).bool(f.leaves).bytes(f.problem.as_bytes());
            w.count(f.list.len());
            for one in &f.list {
                w.bytes(one.file.as_bytes()).bytes(one.server.as_bytes()).bytes(one.mode.as_bytes());
                w.f64(one.when).f64(one.length_ms).u64(one.bytes).bool(one.kept);
            }
        }
        _ => return Vec::new(),
    }
    w.finish()
}

/// `Impl::perform`: an action's result.
pub fn perform(h: &mut dyn Host, kind: u32, arg: &[u8], number: f64) -> i32 {
    let mut r = Reader::new(arg);
    match kind {
        1 => match setting_at(h.settings(), &mut r) {
            Some(i) => {
                h.settings().set(i, number);
                1
            }
            None => 0,
        },
        2 => {
            let i = setting_at(h.settings(), &mut r);
            let (Some(i), Ok(text)) = (i, r.bytes()) else { return 0 };
            h.settings().set_text(i, text);
            1
        }
        3 => match setting_at(h.settings(), &mut r) {
            Some(i) => {
                h.settings().reset(i);
                1
            }
            None => 0,
        },
        10 => {
            let mut parts = arg.splitn(2, |b| *b == b'\n');
            let (name, reason) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
            h.report_player(name, reason);
            1
        }
        11 => {
            h.open_folder(arg);
            1
        }
        12 => {
            h.new_session();
            1
        }
        13 => i32::from(h.set_trace_recording(number != 0.0)),
        14 => {
            if let (Ok(channel), Ok(message)) = (r.bytes(), r.bytes()) {
                log::write(channel, message);
            }
            1
        }
        16 => i32::from(h.watch_film(&String::from_utf8_lossy(arg))),
        17 => i32::from(h.delete_film(&String::from_utf8_lossy(arg))),
        18 => i32::from(h.package(number as i32, arg)),
        19 => match (r.bytes(), r.bytes()) {
            (Ok(file), Ok(name)) => {
                i32::from(h.rename_film(&String::from_utf8_lossy(file), &String::from_utf8_lossy(name)))
            }
            _ => 0,
        },
        22 => i32::from(h.keep_film(&String::from_utf8_lossy(arg), number != 0.0)),
        20 => {
            h.services().request_skin_lookup(arg);
            1
        }
        21 => {
            let (Ok(k), Ok(text)) = (r.i32(), r.bytes()) else { return 0 };
            utilities::add(kind_of(k), String::from_utf8_lossy(text).into_owned(), false);
            1
        }
        _ => 0,
    }
}
