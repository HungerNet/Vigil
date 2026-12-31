//! What the interface needs from outside: the host answers queries and performs actions. In `Vigil.dll` the host is the
//! runtime (vigil-runtime `ui_host.rs`), behind its `parts::interface`; its answers are `wire` records. Tests use their own hosts.
//!
//! The typed accessors below decode the records; a record that cannot be read gives the default: nothing hosted, no face, no
//! identity profile.

use crate::compatibility::{self, Loader, Place, Tested};
use crate::wire::{Bad, Reader, Writer};

/// The queries. A number keeps its meaning: the runtime tapes hold them (19 was the JNI shadow's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Query {
    SettingsDecls = 1,
    SettingsValues = 2,
    SettingsRevision = 3,
    RuntimeStatus = 10,
    TraceInfo = 11,
    DataDirectory = 12,
    ConnectedToHypixel = 13,
    SignalSummary = 14,
    Face = 15,
    MarksPath = 16,
    Version = 17,
    LogRecent = 18,
    IdentityFind = 20,
    IdentityFindByName = 21,
    IdentityNicked = 22,
    IdentityStats = 23,
    Activity = 30,
    ActivityCount = 31,
    LiveState = 32,
    Reported = 33,
    Films = 34,
    ChecksHere = 35,
}

/// The actions (`VIGIL_RS_UI_A_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Action {
    SetValue = 1,
    SetText = 2,
    Reset = 3,
    Report = 10,
    OpenFolder = 11,
    NewSession = 12,
    SetTrace = 13,
    Log = 14,
    WatchFilm = 16,
    DeleteFilm = 17,
    Package = 18,
    RenameFilm = 19,
    IdentityRequest = 20,
    ActivityAdd = 21,
    KeepFilm = 22,
}

/// The host. `query` returns a `wire` record (empty when it has nothing to say); `action` returns the
/// action's result (1 = done, 0 = not done).
pub trait Host {
    fn query(&mut self, q: Query, arg: &[u8]) -> Vec<u8>;
    fn action(&mut self, a: Action, arg: &[u8], number: f64) -> i32;
}

/// The host of one frame: the pages ask the same questions several times a frame
/// (the health summary, each card), and every answer crosses the C ABI as a `wire` record. Within a
/// frame a repeated query gets the answer the host gave first; any action clears what was kept, so a
/// question asked after an action sees its effect. The settings queries are never kept (they have
/// their own revision).
pub struct FrameCache<'h> {
    host: &'h mut dyn Host,
    answers: Vec<(Query, Vec<u8>, Vec<u8>)>,
}

impl<'h> FrameCache<'h> {
    pub fn new(host: &'h mut dyn Host) -> FrameCache<'h> {
        FrameCache { host, answers: Vec::new() }
    }
}

impl std::fmt::Debug for FrameCache<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FrameCache({} answers)", self.answers.len())
    }
}

impl Host for FrameCache<'_> {
    fn query(&mut self, q: Query, arg: &[u8]) -> Vec<u8> {
        if matches!(q, Query::SettingsDecls | Query::SettingsValues | Query::SettingsRevision) {
            return self.host.query(q, arg);
        }
        if let Some((_, _, a)) = self.answers.iter().find(|(kq, ka, _)| *kq == q && ka == arg) {
            return a.clone();
        }
        let a = self.host.query(q, arg);
        self.answers.push((q, arg.to_vec(), a.clone()));
        a
    }
    fn action(&mut self, a: Action, arg: &[u8], number: f64) -> i32 {
        self.answers.clear();
        self.host.action(a, arg, number)
    }
}

/// A host that has nothing (tests).
#[derive(Debug, Default)]
pub struct NullHost;

impl Host for NullHost {
    fn query(&mut self, _q: Query, _arg: &[u8]) -> Vec<u8> {
        Vec::new()
    }
    fn action(&mut self, _a: Action, _arg: &[u8], _number: f64) -> i32 {
        0
    }
}

// ── Types (app.h, identity.h, utilities.h) ─────────────────────────────────────────────────────

/// A player's face from their skin texture (`FaceTexture`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceTexture {
    pub texture: u32,
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub hu0: f32,
    pub hv0: f32,
    pub hu1: f32,
    pub hv1: f32,
}

impl Default for FaceTexture {
    fn default() -> Self {
        FaceTexture {
            texture: 0,
            u0: 8.0 / 64.0,
            v0: 8.0 / 64.0,
            u1: 16.0 / 64.0,
            v1: 16.0 / 64.0,
            hu0: 40.0 / 64.0,
            hv0: 8.0 / 64.0,
            hu1: 48.0 / 64.0,
            hv1: 16.0 / 64.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignalStatus {
    pub name: String,
    pub available: bool,
    pub feeds: String,
}

/// `EngineInfo::State` and `ServicesInfo::State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HostState {
    #[default]
    Unavailable,
    Running,
    Restarted,
    Stopped,
}

impl HostState {
    fn of(v: i32) -> HostState {
        match v {
            1 => HostState::Running,
            2 => HostState::Restarted,
            3 => HostState::Stopped,
            _ => HostState::Unavailable,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineInfo {
    pub state: HostState,
    pub reason: String,
    pub restarts: u32,
    pub build_info: String,
    pub abi: u32,
    pub frames: u64,
    /// The runtime's reads of the engine (chat alerts, the briefing, the highlight, `/vigil`).
    pub queries: u64,
    pub host_avg_micros: f64,
    pub host_peak_micros: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServicesInfo {
    pub state: HostState,
    pub reason: String,
    pub restarts: u32,
    pub calls: u64,
    pub sections: u64,
    pub view_checks: u64,
    pub requests: u64,
    pub avg_micros: f64,
    pub peak_micros: f64,
    pub build_info: String,
    pub abi: u32,
}

/// The interface itself (the Diagnostics row *Interface*).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InterfaceInfo {
    /// "Rust", "Rust · restarted", "Stopped", "Unavailable".
    pub mode: String,
    pub reason: String,
    pub frames: u64,
    pub avg_micros: f64,
    pub peak_micros: f64,
}

/// `RuntimeStatus`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuntimeStatus {
    pub hosted: bool,
    pub uptime_sec: f64,
    pub jvm_attached: bool,
    pub client_pump: bool,
    pub pumps_per_second: f64,
    pub present_hook: bool,
    pub present_slots: i32,
    pub frames_per_second: f64,
    pub input_hook: bool,
    pub menu_host: bool,
    pub world_hook: bool,
    pub world_hook_wanted: bool,
    /// Which combat rules are used, and why; empty in 1.8.9, where there is no choice.
    pub combat: String,
    pub combat_why: String,
    pub sampler_resolved: bool,
    pub signals: Vec<SignalStatus>,
    pub hypixel: bool,
    pub server: String,
    pub chat_reader: bool,
    pub chat_lines: i32,
    pub data_dir: String,
    pub runtime_version: String,
    pub runtime_build: String,
    pub bindings_total: i32,
    pub bindings_missing: i32,
    pub bindings_obfuscated: i32,
    pub binding_notes: Vec<String>,
    pub engine: EngineInfo,
    pub services: ServicesInfo,
    pub interface: InterfaceInfo,
    /// Which Vigil this is, and the game it is in.
    pub place: Place,
}

/// What [`RuntimeStatus::server`] says while a recorded match is watched.
pub const REPLAY: &str = "Replay";

impl RuntimeStatus {
    /// The server's address; empty without one, and in a replay.
    pub fn address(&self) -> &str {
        if self.server == REPLAY { "" } else { self.server.split(" \u{b7} ").next().unwrap_or_default() }
    }
    /// The game Vigil is in, for the user.
    pub fn game(&self) -> String {
        self.place.game()
    }

    /// How far this Vigil was tried in that game (docs/COMPATIBILITY.md).
    pub fn tested(&self) -> Tested {
        compatibility::current().about(&self.place, &self.runtime_version)
    }
}

/// The copy of a recording that can be given away.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CopyState {
    #[default]
    Idle,
    /// So many percent are done.
    Working(i32),
    /// Where it is.
    Done(String),
    Failed(String),
}

/// `TraceInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TraceInfo {
    pub supported: bool,
    pub active: bool,
    pub path: String,
    pub frames: i32,
    pub bytes: u64,
    pub stop_reason: String,
    pub copy: CopyState,
}

/// A whole match that can be watched in the game again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilmInfo {
    pub file: String,
    pub server: String,
    pub mode: String,
    /// When it began, and how long it is (ms).
    pub when: f64,
    pub length_ms: f64,
    pub bytes: u64,
    /// It stays when the oldest ones make room.
    pub kept: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilmsInfo {
    /// Whether this version of the game can record and show them.
    pub supported: bool,
    pub recording: bool,
    /// One is being opened: the game joins it in a moment.
    pub opening: bool,
    /// The game is on a server, which it leaves to watch one.
    pub leaves: bool,
    /// Why the last one did not open.
    pub problem: String,
    /// The newest first.
    pub list: Vec<FilmInfo>,
}

/// `identity::SkinKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkinKind {
    #[default]
    Unknown,
    Own,
    NickPool,
    Foreign,
}

/// `identity::Lookup`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lookup {
    #[default]
    Idle,
    Pending,
    Done,
    Failed,
    Disabled,
}

/// `identity::lookupName`.
pub fn lookup_name(l: Lookup) -> &'static str {
    match l {
        Lookup::Idle => "Not looked up",
        Lookup::Pending => "Looking up",
        Lookup::Done => "Done",
        Lookup::Failed => "Failed",
        Lookup::Disabled => "Off",
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Textures {
    pub skin_url: String,
    pub skin_hash: String,
    pub profile_id: String,
    pub profile_name: String,
}

/// `identity::Profile`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IdentityProfile {
    pub key: String,
    pub name: String,
    pub uuid: String,
    pub uuid_version: i32,
    pub nicked: bool,
    pub textures: Textures,
    pub skin: SkinKind,
    pub skin_lookup: Lookup,
    pub real_name: String,
    pub real_uuid: String,
    pub skin_note: String,
    pub number_lookup: Lookup,
    pub finals_number: String,
    pub beds_number: String,
    pub finals_checked: bool,
    pub beds_checked: bool,
    pub candidates: Vec<String>,
    pub number_note: String,
    pub updated_ms: f64,
}

/// `identity::ServiceStats`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IdentityStats {
    pub requests: i32,
    pub failures: i32,
    pub pending: i32,
    pub last_error: String,
    pub last_request_ms: f64,
}

/// `utilities::Kind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivityKind {
    #[default]
    AutoWho = 0,
    FastBuy = 1,
    PartyChat = 2,
    PartyQueue = 3,
    AutoGg = 4,
    MatchSummary = 5,
    ReportReminder = 6,
    AutoGlhf = 7,
}

impl ActivityKind {
    /// Each at the place of its number.
    pub const ALL: [ActivityKind; 8] = [
        ActivityKind::AutoWho,
        ActivityKind::FastBuy,
        ActivityKind::PartyChat,
        ActivityKind::PartyQueue,
        ActivityKind::AutoGg,
        ActivityKind::MatchSummary,
        ActivityKind::ReportReminder,
        ActivityKind::AutoGlhf,
    ];
}

/// `utilities::kindName`.
pub fn kind_name(k: ActivityKind) -> &'static str {
    match k {
        ActivityKind::AutoWho => "Auto Who",
        ActivityKind::FastBuy => "Fast Buy",
        ActivityKind::PartyChat => "Party Detector",
        ActivityKind::PartyQueue => "Party Queue Detector",
        ActivityKind::AutoGg => "Auto GG",
        ActivityKind::MatchSummary => "Match summary",
        ActivityKind::ReportReminder => "Report reminder",
        ActivityKind::AutoGlhf => "Auto GLHF",
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActivityEntry {
    pub time_ms: f64,
    pub kind: ActivityKind,
    pub text: String,
    pub highlight: bool,
}

/// `utilities::LiveState`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveState {
    pub hosted: bool,
    pub hypixel: bool,
    pub chat_reader: bool,
    pub bedwars_pregame: bool,
    pub mode: String,
    pub queue_max_party: i32,
    pub quick_buy_open: bool,
}

// ── Typed access ───────────────────────────────────────────────────────────────────────────────

fn decode<T: Default>(bytes: &[u8], f: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>) -> T {
    if bytes.is_empty() {
        return T::default();
    }
    f(&mut Reader::new(bytes)).unwrap_or_default()
}

fn read_engine(r: &mut Reader<'_>) -> Result<EngineInfo, Bad> {
    Ok(EngineInfo {
        state: HostState::of(r.i32()?),
        reason: r.string()?,
        restarts: r.u64()? as u32,
        build_info: r.string()?,
        abi: r.u64()? as u32,
        frames: r.u64()?,
        queries: r.u64()?,
        host_avg_micros: r.f64()?,
        host_peak_micros: r.f64()?,
    })
}

fn read_services(r: &mut Reader<'_>) -> Result<ServicesInfo, Bad> {
    Ok(ServicesInfo {
        state: HostState::of(r.i32()?),
        reason: r.string()?,
        restarts: r.u64()? as u32,
        calls: r.u64()?,
        sections: r.u64()?,
        view_checks: r.u64()?,
        requests: r.u64()?,
        avg_micros: r.f64()?,
        peak_micros: r.f64()?,
        build_info: r.string()?,
        abi: r.u64()? as u32,
    })
}

fn read_status(r: &mut Reader<'_>) -> Result<RuntimeStatus, Bad> {
    let mut s = RuntimeStatus {
        hosted: r.bool()?,
        uptime_sec: r.f64()?,
        jvm_attached: r.bool()?,
        client_pump: r.bool()?,
        pumps_per_second: r.f64()?,
        present_hook: r.bool()?,
        present_slots: r.i32()?,
        frames_per_second: r.f64()?,
        input_hook: r.bool()?,
        menu_host: r.bool()?,
        world_hook: r.bool()?,
        world_hook_wanted: r.bool()?,
        sampler_resolved: r.bool()?,
        ..RuntimeStatus::default()
    };
    for _ in 0..r.count()? {
        let mut signal = SignalStatus { name: r.string()?, available: r.bool()?, feeds: r.string()? };
        // The frozen recordings hold the runtime's word for it; people read a shorter and plainer one.
        if signal.name == "Movement attribute" {
            signal.name = "Movement speed".into();
        }
        s.signals.push(signal);
    }
    s.hypixel = r.bool()?;
    s.server = r.string()?;
    s.chat_reader = r.bool()?;
    s.chat_lines = r.i32()?;
    s.data_dir = r.string()?;
    s.runtime_version = r.string()?;
    s.runtime_build = r.string()?;
    s.bindings_total = r.i32()?;
    s.bindings_missing = r.i32()?;
    s.bindings_obfuscated = r.i32()?;
    for _ in 0..r.count()? {
        s.binding_notes.push(r.string()?);
    }
    s.engine = read_engine(r)?;
    s.services = read_services(r)?;
    s.interface = InterfaceInfo {
        mode: r.string()?,
        reason: r.string()?,
        frames: r.u64()?,
        avg_micros: r.f64()?,
        peak_micros: r.f64()?,
    };
    if !r.done() {
        s.place = Place { by_mod: r.bool()?, lunar: r.bool()?, loader: Loader::None, minecraft: String::new() };
        let loader = r.i32()?;
        s.place.loader = *Loader::ALL.get(usize::try_from(loader).map_err(|_| Bad)?).ok_or(Bad)?;
        s.place.minecraft = r.string()?;
        if !r.done() {
            (s.combat, s.combat_why) = (r.string()?, r.string()?);
        }
    }
    Ok(s)
}

fn lookup_of(v: i32) -> Lookup {
    match v {
        1 => Lookup::Pending,
        2 => Lookup::Done,
        3 => Lookup::Failed,
        4 => Lookup::Disabled,
        _ => Lookup::Idle,
    }
}

fn read_profile(r: &mut Reader<'_>) -> Result<IdentityProfile, Bad> {
    let mut p = IdentityProfile {
        key: r.string()?,
        name: r.string()?,
        uuid: r.string()?,
        uuid_version: r.i32()?,
        nicked: r.bool()?,
        textures: Textures {
            skin_url: r.string()?,
            skin_hash: r.string()?,
            profile_id: r.string()?,
            profile_name: r.string()?,
        },
        skin: match r.i32()? {
            1 => SkinKind::Own,
            2 => SkinKind::NickPool,
            3 => SkinKind::Foreign,
            _ => SkinKind::Unknown,
        },
        skin_lookup: lookup_of(r.i32()?),
        real_name: r.string()?,
        real_uuid: r.string()?,
        skin_note: r.string()?,
        number_lookup: lookup_of(r.i32()?),
        finals_number: r.string()?,
        beds_number: r.string()?,
        finals_checked: r.bool()?,
        beds_checked: r.bool()?,
        ..IdentityProfile::default()
    };
    for _ in 0..r.count()? {
        p.candidates.push(r.string()?);
    }
    p.number_note = r.string()?;
    p.updated_ms = r.f64()?;
    Ok(p)
}

fn read_activity(r: &mut Reader<'_>) -> Result<Vec<ActivityEntry>, Bad> {
    let mut v = Vec::new();
    for _ in 0..r.count()? {
        v.push(ActivityEntry {
            time_ms: r.f64()?,
            kind: usize::try_from(r.i32()?).ok().and_then(|n| ActivityKind::ALL.get(n)).copied().unwrap_or_default(),
            text: r.string()?,
            highlight: r.bool()?,
        });
    }
    Ok(v)
}

/// `Host::runtimeStatus`.
pub fn runtime_status(h: &mut dyn Host) -> RuntimeStatus {
    decode(&h.query(Query::RuntimeStatus, &[]), read_status)
}

/// `Host::traceInfo`.
pub fn trace_info(h: &mut dyn Host) -> TraceInfo {
    decode(&h.query(Query::TraceInfo, &[]), |r| {
        Ok(TraceInfo {
            supported: r.bool()?,
            active: r.bool()?,
            path: r.string()?,
            frames: r.i32()?,
            bytes: r.u64()?,
            stop_reason: r.string()?,
            // Nothing is said about a copy that nobody made: recordings of the interface from before there were any hold just that.
            copy: if r.done() {
                CopyState::Idle
            } else {
                match (r.i32()?, r.i32()?, r.string()?) {
                    (1, percent, _) => CopyState::Working(percent),
                    (2, _, path) => CopyState::Done(path),
                    (_, _, why) => CopyState::Failed(why),
                }
            },
        })
    })
}

fn one_string(h: &mut dyn Host, q: Query) -> String {
    decode(&h.query(q, &[]), |r| r.string())
}

pub fn data_directory(h: &mut dyn Host) -> String {
    one_string(h, Query::DataDirectory)
}

pub fn connected_to_hypixel(h: &mut dyn Host) -> bool {
    decode(&h.query(Query::ConnectedToHypixel, &[]), |r| r.bool())
}

pub fn signal_summary(h: &mut dyn Host) -> String {
    one_string(h, Query::SignalSummary)
}

pub fn marks_path(h: &mut dyn Host) -> String {
    one_string(h, Query::MarksPath)
}

/// `VIGIL_VERSION_STRING` and `VIGIL_BUILD_ID`.
pub fn version(h: &mut dyn Host) -> (String, String) {
    decode(&h.query(Query::Version, &[]), |r| Ok((r.string()?, r.string()?)))
}

/// `log::recent(n)`: the newest runtime log lines, oldest first.
pub fn log_recent(h: &mut dyn Host, n: i32) -> Vec<String> {
    let arg = Writer::new().i32(n).finish();
    decode(&h.query(Query::LogRecent, &arg), |r| {
        let mut v = Vec::new();
        for _ in 0..r.count()? {
            v.push(r.string()?);
        }
        Ok(v)
    })
}

/// `Host::playerFace`: None when the host has no face for this player.
pub fn player_face(h: &mut dyn Host, key: &[u8]) -> Option<FaceTexture> {
    let rec = h.query(Query::Face, key);
    if rec.is_empty() {
        return None;
    }
    let mut r = Reader::new(&rec);
    let f = (|| {
        Ok::<_, Bad>(FaceTexture {
            texture: r.u64()? as u32,
            u0: r.f64()? as f32,
            v0: r.f64()? as f32,
            u1: r.f64()? as f32,
            v1: r.f64()? as f32,
            hu0: r.f64()? as f32,
            hv0: r.f64()? as f32,
            hu1: r.f64()? as f32,
            hv1: r.f64()? as f32,
        })
    })();
    f.ok()
}

/// `identity::Service::find`.
pub fn identity_find(h: &mut dyn Host, key: &[u8]) -> Option<IdentityProfile> {
    let rec = h.query(Query::IdentityFind, key);
    if rec.is_empty() {
        return None;
    }
    read_profile(&mut Reader::new(&rec)).ok()
}

/// `identity::Service::findByName`.
pub fn identity_find_by_name(h: &mut dyn Host, name: &[u8]) -> Option<IdentityProfile> {
    let rec = h.query(Query::IdentityFindByName, name);
    if rec.is_empty() {
        return None;
    }
    read_profile(&mut Reader::new(&rec)).ok()
}

/// `identity::Service::nicked`.
pub fn identity_nicked(h: &mut dyn Host) -> Vec<IdentityProfile> {
    decode(&h.query(Query::IdentityNicked, &[]), |r| {
        let mut v = Vec::new();
        for _ in 0..r.count()? {
            v.push(read_profile(r)?);
        }
        Ok(v)
    })
}

/// `identity::Service::stats`.
pub fn identity_stats(h: &mut dyn Host) -> IdentityStats {
    decode(&h.query(Query::IdentityStats, &[]), |r| {
        Ok(IdentityStats {
            requests: r.i32()?,
            failures: r.i32()?,
            pending: r.i32()?,
            last_error: r.string()?,
            last_request_ms: r.f64()?,
        })
    })
}

/// `Activity::recent(max)` (kind None) or `recent(kind, max)`: newest first.
pub fn activity(h: &mut dyn Host, kind: Option<ActivityKind>, max: i32) -> Vec<ActivityEntry> {
    let arg = Writer::new().i32(kind.map_or(-1, |k| k as i32)).i32(max).finish();
    decode(&h.query(Query::Activity, &arg), read_activity)
}

/// `Activity::count(kind)`.
pub fn activity_count(h: &mut dyn Host, kind: ActivityKind) -> i32 {
    let arg = Writer::new().i32(kind as i32).finish();
    decode(&h.query(Query::ActivityCount, &arg), |r| r.i32())
}

/// `utilities::liveState`.
pub fn live_state(h: &mut dyn Host) -> LiveState {
    decode(&h.query(Query::LiveState, &[]), |r| {
        Ok(LiveState {
            hosted: r.bool()?,
            hypixel: r.bool()?,
            chat_reader: r.bool()?,
            bedwars_pregame: r.bool()?,
            mode: r.string()?,
            queue_max_party: r.i32()?,
            quick_buy_open: r.bool()?,
        })
    })
}

pub fn report_player(h: &mut dyn Host, name: &[u8], reason: &[u8]) {
    let both = if reason.is_empty() { name.to_vec() } else { [name, b"\n", reason].concat() };
    h.action(Action::Report, &both, 0.0);
}

/// Who was reported since Vigil started, in small letters, and when (the engine's time).
pub fn reported(h: &mut dyn Host) -> Vec<(Vec<u8>, f64)> {
    decode(&h.query(Query::Reported, &[]), |r| (0..r.count()?).map(|_| Ok((r.bytes()?.to_vec(), r.f64()?))).collect())
}

pub fn open_folder(h: &mut dyn Host, path: &str) {
    h.action(Action::OpenFolder, path.as_bytes(), 0.0);
}

pub fn new_session(h: &mut dyn Host) {
    h.action(Action::NewSession, &[], 0.0);
}

/// What a file for whoever is to find a fault holds, bit by bit.
pub mod part {
    pub const REPORT: i32 = 1;
    pub const LOGS: i32 = 2;
    pub const DETECTIONS: i32 = 4;
    /// The replays, without the chat, and the check recordings of older versions.
    pub const RECORDINGS: i32 = 8;
    /// The recordings keep the players' names.
    pub const NAMES: i32 = 16;
    /// Of the recordings only the last one.
    pub const LAST: i32 = 32;
    /// Every call between Vigil and the game.
    pub const DEVELOPER: i32 = 64;
    /// Players, notes, past matches, profiles, and evidence cards.
    pub const RECORDS: i32 = 128;
    /// Without the user's key.
    pub const SETTINGS: i32 = 256;
}

/// Begins such a file; `report` goes into it as it is. `TraceInfo::copy` says how far it is.
pub fn package(h: &mut dyn Host, parts: i32, report: &str) -> bool {
    h.action(Action::Package, report.as_bytes(), f64::from(parts)) != 0
}

/// Whether the checks may run on the server that the player is on. In no server they may.
pub fn checks_here(h: &mut dyn Host) -> bool {
    let answer = h.query(Query::ChecksHere, &[]);
    answer.is_empty() || decode(&answer, |r| r.bool())
}

pub fn films(h: &mut dyn Host) -> FilmsInfo {
    decode(&h.query(Query::Films, &[]), |r| {
        let (supported, recording, opening, leaves) = (r.bool()?, r.bool()?, r.bool()?, r.bool()?);
        let problem = r.string()?;
        let list = (0..r.count()?).map(|_| {
            Ok(FilmInfo {
                file: r.string()?,
                server: r.string()?,
                mode: r.string()?,
                when: r.f64()?,
                length_ms: r.f64()?,
                bytes: r.u64()?,
                kept: r.bool()?,
            })
        });
        Ok(FilmsInfo { supported, recording, opening, leaves, problem, list: list.collect::<Result<_, Bad>>()? })
    })
}

/// The game leaves where it is, and joins this match.
pub fn watch_film(h: &mut dyn Host, file: &str) -> bool {
    h.action(Action::WatchFilm, file.as_bytes(), 0.0) != 0
}

pub fn delete_film(h: &mut dyn Host, file: &str) -> bool {
    h.action(Action::DeleteFilm, file.as_bytes(), 0.0) != 0
}

/// Gives a replay this name, or without one its first name again.
pub fn rename_film(h: &mut dyn Host, file: &str, name: &str) -> bool {
    let arg = Writer::new().bytes(file.as_bytes()).bytes(name.as_bytes()).finish();
    h.action(Action::RenameFilm, &arg, 0.0) != 0
}

pub fn keep_film(h: &mut dyn Host, file: &str, stays: bool) -> bool {
    h.action(Action::KeepFilm, file.as_bytes(), if stays { 1.0 } else { 0.0 }) != 0
}

pub fn set_trace_recording(h: &mut dyn Host, on: bool) -> bool {
    h.action(Action::SetTrace, &[], if on { 1.0 } else { 0.0 }) != 0
}

/// `log::write(channel, message)`.
pub fn log(h: &mut dyn Host, channel: &str, message: &str) {
    let arg = Writer::new().bytes(channel.as_bytes()).bytes(message.as_bytes()).finish();
    h.action(Action::Log, &arg, 0.0);
}

/// `identity::Service::requestSkinLookup`.
pub fn identity_request(h: &mut dyn Host, key: &[u8]) {
    h.action(Action::IdentityRequest, key, 0.0);
}

/// A line for the utilities' activity (the log stays with the runtime).
pub fn activity_add(h: &mut dyn Host, kind: ActivityKind, text: &str) {
    let arg = Writer::new().i32(kind as i32).bytes(text.as_bytes()).finish();
    h.action(Action::ActivityAdd, &arg, 0.0);
}
