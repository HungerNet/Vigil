//! The engine host (`src/shadow/host.cpp`, `engine_queries.cpp`): it starts the Rust engine, keeps its
//! configuration pushed and verified, runs its frames, restarts it once after a failure, and answers the
//! runtime's reads from the engine's query records. Calls go through `sys::engine` in the order and with the
//! arguments the C++ host used, so the frozen tapes match.

use crate::clock::{micros, steady_now};
use crate::declarations::engine_declaration;
use crate::log;
use crate::sys::engine::{LogLine, RustEngine};
use std::path::PathBuf;
use vigil_detection::body::Body;
use vigil_detection::rules::Rules;
use vigil_formats::config::{EngineConfig, Schema};
use vigil_formats::trace::WorldFrame;
use vigil_rs::handle::{QUERY_ALERTS, QUERY_PLAYERS, QUERY_STATE};

/// `VIGIL_RS_DIGEST_CONFIG`.
const DIGEST_CONFIG: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineState {
    Unavailable,
    Running,
    Restarted,
    Stopped,
}

#[derive(Clone, Debug, Default)]
pub struct HostFiles {
    pub history: PathBuf,
    pub marks: PathBuf,
    pub journal: PathBuf,
}

/// Where the engine's own log lines go (`HostOptions::log`); `None` writes them to the Vigil log.
pub type LogSink = Box<dyn FnMut(&[u8], &[u8]) + Send>;

/// `afterRustCall`: runs after each successful engine step (the instruments' digests).
pub type AfterRustCall = Box<dyn FnMut(&mut RustEngine) + Send>;

pub struct HostOptions {
    pub restarts: i32,
    pub log: Option<LogSink>,
}

impl std::fmt::Debug for HostOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostOptions").field("restarts", &self.restarts).field("log", &self.log.is_some()).finish()
    }
}

impl Default for HostOptions {
    fn default() -> Self {
        HostOptions { restarts: 1, log: None }
    }
}

#[derive(Clone, Debug)]
pub struct HostStatus {
    pub state: EngineState,
    pub reason: String,
    pub restarts: u32,
    pub rust_build: Vec<u8>,
    pub abi: u32,
    pub frames: u64,
    pub queries: u64,
    pub avg_micros: f64,
    pub peak_micros: f64,
    pub declaration: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuntimeState {
    pub alert_seq: u64,
    pub match_count: u64,
    pub match_started_ms: f64,
    pub last_time_ms: f64,
    pub in_match: bool,
    pub marks_read_only: bool,
    pub marks_load_note: Vec<u8>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        RuntimeState {
            alert_seq: 0,
            match_count: 0,
            match_started_ms: -1.0,
            last_time_ms: 0.0,
            in_match: false,
            marks_read_only: false,
            marks_load_note: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuntimeAlert {
    pub seq: u64,
    pub player_key: Vec<u8>,
    pub name: Vec<u8>,
    pub check: i32,
    pub check_name: Vec<u8>,
    pub confidence: f32,
    pub reasons: Vec<Vec<u8>>,
    pub confirmed: bool,
    pub watched: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuntimePlayer {
    pub key: Vec<u8>,
    pub name: Vec<u8>,
    pub entity_id: i32,
    pub present: bool,
    pub local: bool,
    pub participant: bool,
    pub in_this_game: bool,
    pub suspicion: f32,
    pub peak_suspicion: f32,
    pub scenes_seen: i32,
    pub prior_detections: i32,
    pub watched: bool,
    pub confirmed: bool,
    pub exempt: bool,
    pub first_reason: Vec<u8>,
}

/// `engine_queries.cpp`'s reader: little-endian fields; any overrun or a flag above 1 fails the record.
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
    ok: bool,
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Reader { b, at: 0, ok: true }
    }
    fn raw<const N: usize>(&mut self) -> [u8; N] {
        let mut v = [0u8; N];
        if self.ok && self.b.len() - self.at >= N {
            v.copy_from_slice(&self.b[self.at..self.at + N]);
            self.at += N;
        } else {
            self.ok = false;
        }
        v
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.raw())
    }
    fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.raw())
    }
    fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.raw())
    }
    fn f32(&mut self) -> f32 {
        f32::from_le_bytes(self.raw())
    }
    fn f64(&mut self) -> f64 {
        f64::from_le_bytes(self.raw())
    }
    fn flag(&mut self) -> bool {
        let [v] = self.raw::<1>();
        if v > 1 {
            self.ok = false;
        }
        v == 1
    }
    fn text(&mut self) -> Vec<u8> {
        let n = self.u32() as usize;
        if !self.ok || self.b.len() - self.at < n {
            self.ok = false;
            return Vec::new();
        }
        let s = self.b[self.at..self.at + n].to_vec();
        self.at += n;
        s
    }
    fn count(&mut self, min_bytes: usize) -> u32 {
        let n = self.u32();
        if self.ok && (n as u64) * (min_bytes as u64) > (self.b.len() - self.at) as u64 {
            self.ok = false;
        }
        if self.ok { n } else { 0 }
    }
    fn done(&self) -> bool {
        self.ok && self.at == self.b.len()
    }
}

/// `decodeState`.
pub fn decode_state(bytes: &[u8]) -> Option<RuntimeState> {
    let mut r = Reader::new(bytes);
    let s = RuntimeState {
        alert_seq: r.u64(),
        match_count: r.u64(),
        match_started_ms: r.f64(),
        last_time_ms: r.f64(),
        in_match: r.flag(),
        marks_read_only: r.flag(),
        marks_load_note: r.text(),
    };
    r.done().then_some(s)
}

/// `decodeAlerts`.
pub fn decode_alerts(bytes: &[u8]) -> Option<Vec<RuntimeAlert>> {
    let mut r = Reader::new(bytes);
    let n = r.count(8 + 4 + 4 + 4 + 4 + 4 + 4 + 1 + 1);
    let mut v = Vec::with_capacity(n as usize);
    for _ in 0..n {
        if !r.ok {
            break;
        }
        let (seq, player_key, name, check, check_name, confidence) =
            (r.u64(), r.text(), r.text(), r.i32(), r.text(), r.f32());
        let count = r.count(4);
        let mut reasons = Vec::new();
        for _ in 0..count {
            if !r.ok {
                break;
            }
            reasons.push(r.text());
        }
        let (confirmed, watched) = (r.flag(), r.flag());
        v.push(RuntimeAlert { seq, player_key, name, check, check_name, confidence, reasons, confirmed, watched });
    }
    r.done().then_some(v)
}

/// `decodePlayers`.
pub fn decode_players(bytes: &[u8]) -> Option<Vec<RuntimePlayer>> {
    let mut r = Reader::new(bytes);
    let n = r.count(4 + 4 + 4 + 4 + 4 + 4 + 4 + 4 + 4 + 3 + 4);
    let mut v = Vec::with_capacity(n as usize);
    for _ in 0..n {
        if !r.ok {
            break;
        }
        v.push(RuntimePlayer {
            key: r.text(),
            name: r.text(),
            entity_id: r.i32(),
            present: r.flag(),
            local: r.flag(),
            participant: r.flag(),
            in_this_game: r.flag(),
            suspicion: r.f32(),
            peak_suspicion: r.f32(),
            scenes_seen: r.i32(),
            prior_detections: r.i32(),
            watched: r.flag(),
            confirmed: r.flag(),
            exempt: r.flag(),
            first_reason: r.text(),
        });
    }
    r.done().then_some(v)
}

/// `configDigest`.
pub fn config_digest(c: &EngineConfig) -> u64 {
    let mut h: u64 = 1469598103934665603;
    let mut word = |v: u64| {
        let x = (h ^ v).wrapping_mul(1099511628211);
        h = x ^ (x >> 32);
    };
    word(c.values.len() as u64);
    for v in &c.values {
        word(v.to_bits());
    }
    h
}

fn runtime_log(message: &str) {
    log::write(b"runtime", message.as_bytes());
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Frame,
    World,
    Reset,
}

/// `EngineHost`.
pub struct EngineHost {
    files: HostFiles,
    options: HostOptions,
    rust: RustEngine,
    schema: Schema,
    declaration: String,
    config: EngineConfig,
    rules: Rules,
    bodies: Vec<(i32, Body)>,
    revision: u64,
    state_rev: u64,
    players_rev: u64,
    state_cache: RuntimeState,
    players_cache: Vec<RuntimePlayer>,
    queries: u64,
    state: EngineState,
    closed: bool,
    reason: String,
    restarts: u32,
    generation: u64,
    failure: String,
    config_pushed: bool,
    pushed_config: u64,
    pushed_rules: Rules,
    careful: bool,
    frames: u64,
    timed_frames: u64,
    host_micros: f64,
    host_peak: f64,
    last_frame_ms: f64,
    pub after_rust_call: Option<AfterRustCall>,
}

impl std::fmt::Debug for EngineHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineHost").field("state", &self.state).field("generation", &self.generation).finish()
    }
}

impl Default for EngineHost {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineHost {
    pub fn new() -> Self {
        let schema = Schema::default();
        let config = EngineConfig::defaults(&schema);
        EngineHost {
            files: HostFiles::default(),
            options: HostOptions::default(),
            rust: RustEngine::default(),
            schema,
            declaration: String::new(),
            config,
            rules: Rules::default(),
            bodies: Vec::new(),
            revision: 1,
            state_rev: 0,
            players_rev: 0,
            state_cache: RuntimeState::default(),
            players_cache: Vec::new(),
            queries: 0,
            state: EngineState::Unavailable,
            closed: false,
            reason: String::new(),
            restarts: 0,
            generation: 0,
            failure: String::new(),
            config_pushed: false,
            pushed_config: 0,
            pushed_rules: Rules::default(),
            careful: true,
            frames: 0,
            timed_frames: 0,
            host_micros: 0.0,
            host_peak: 0.0,
            last_frame_ms: 0.0,
            after_rust_call: None,
        }
    }

    /// `initialize`: the declaration for the version that [`EngineHost::set_rules`] named, or none (with the reason logged).
    pub fn initialize(&mut self) {
        match engine_declaration(self.rules.game, !self.careful || !crate::replay::newer_checks()) {
            Ok(schema) => {
                self.schema = schema;
                self.declaration = "rust".into();
            }
            Err(why) => {
                self.schema = Schema::default();
                runtime_log(&format!("engine host: {why}; no engine parameters are declared"));
                self.declaration = why;
            }
        }
        self.config = EngineConfig::defaults(&self.schema);
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// `setConfig`: values for this host's schema. A configuration of another length (another schema) gives
    /// the defaults, as a config of an incompatible schema does in C++.
    pub fn set_config(&mut self, config: &EngineConfig) {
        self.config = if config.values.len() == self.schema.params.len() {
            config.clone()
        } else {
            EngineConfig::defaults(&self.schema)
        };
    }

    /// Before [`EngineHost::initialize`]: off where the engine is compared with the C++ one (`Engine::set_careful`).
    pub fn set_careful(&mut self, on: bool) {
        self.careful = on;
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// The version that is played, and with it what each check may do; an engine that restarts gets it again.
    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
    }

    /// The bodies of the next frame's players (none in 1.8.9).
    pub fn set_bodies(&mut self, bodies: Vec<(i32, Body)>) {
        self.bodies = bodies;
    }

    pub fn start(&mut self, files: HostFiles, options: HostOptions, now_ms: f64) -> bool {
        self.files = files;
        self.options = options;
        if !self.start_rust() {
            self.state = EngineState::Unavailable;
            self.reason = format!("the Rust engine could not start: {}", self.failure);
            runtime_log(&format!("engine host: {}; no detection in this game start", self.reason));
            return false;
        }
        self.state = EngineState::Running;
        runtime_log(&format!(
            "engine host: the Rust engine runs ({})",
            String::from_utf8_lossy(self.rust.build_info())
        ));
        self.call(Op::Reset, None, now_ms);
        self.running()
    }

    pub fn engine_generation(&self) -> u64 {
        self.generation
    }

    pub fn state(&self) -> EngineState {
        self.state
    }

    pub fn running(&self) -> bool {
        !self.closed && matches!(self.state, EngineState::Running | EngineState::Restarted)
    }

    pub fn rust(&mut self) -> &mut RustEngine {
        &mut self.rust
    }

    fn start_rust(&mut self) -> bool {
        self.config_pushed = false;
        let why = if self.declaration != "rust" {
            Some(if self.declaration.is_empty() {
                "the host was not initialized".to_string()
            } else {
                self.declaration.clone()
            })
        } else if !self.rust.create() || !self.rust.check_schema(&self.schema) {
            Some(self.rust.failure().to_string())
        } else if !self.push_config() {
            Some(self.failure.clone())
        } else if !self.rust.set_paths(&self.files.history, &self.files.marks, &self.files.journal) {
            Some(self.rust.failure().to_string())
        } else {
            None
        };
        match why {
            Some(why) => {
                self.failure = why;
                self.rust.destroy();
                false
            }
            None => true,
        }
    }

    pub fn world_changed(&mut self) {
        self.call(Op::World, None, 0.0);
    }

    pub fn frame(&mut self, f: &WorldFrame) {
        self.call(Op::Frame, Some(f), f.time_ms);
    }

    pub fn reset_session(&mut self, now_ms: f64) {
        self.call(Op::Reset, None, now_ms);
    }

    fn call(&mut self, op: Op, f: Option<&WorldFrame>, now_ms: f64) {
        if !self.running() {
            return;
        }
        self.revision += 1; // whatever happens, the queries read afresh
        let t0 = steady_now();
        if !self.push_config() {
            let why = self.failure.clone();
            return self.failed(why, op, f, now_ms);
        }
        let r0 = steady_now();
        let ok = match (op, f) {
            (Op::Frame, Some(f)) => self.rust.bodies(&self.bodies) && self.rust.frame(f),
            (Op::World, _) => self.rust.world_changed(),
            _ => self.rust.reset_session(now_ms),
        };
        let rust_us = micros(r0, steady_now());
        if !ok {
            let why = self.rust.failure().to_string();
            return self.failed(why, op, f, now_ms);
        }
        if let Some(after) = self.after_rust_call.as_mut() {
            after(&mut self.rust);
        }
        if !self.write_log() || !self.verify_config() {
            let why = self.failure.clone();
            return self.failed(why, op, f, now_ms);
        }
        if let (Op::Frame, Some(f)) = (op, f) {
            self.frames += 1;
            self.last_frame_ms = f.time_ms;
            let host_us = (micros(t0, steady_now()) - rust_us).max(0.0);
            self.timed_frames += 1;
            self.host_micros += host_us;
            self.host_peak = self.host_peak.max(host_us);
        }
    }

    fn engine_digest(&mut self) -> Option<u64> {
        let d = self.rust.digest(DIGEST_CONFIG, 0);
        if d.is_none() {
            self.failure = self.rust.failure().to_string();
        }
        d
    }

    fn push_config(&mut self) -> bool {
        let cfg = config_digest(&self.config);
        if self.config_pushed && cfg == self.pushed_config && self.rules == self.pushed_rules {
            return true;
        }
        if !self.rust.set_config(&self.config, &self.schema, self.rules, self.careful) {
            self.failure = self.rust.failure().to_string();
            return false;
        }
        let Some(theirs) = self.engine_digest() else { return false };
        if theirs != cfg {
            self.failure = "the Rust engine runs another configuration than the one it was given".into();
            return false;
        }
        self.pushed_config = cfg;
        self.pushed_rules = self.rules;
        self.config_pushed = true;
        true
    }

    fn verify_config(&mut self) -> bool {
        let Some(theirs) = self.engine_digest() else { return false };
        if theirs != self.pushed_config {
            self.failure = "the Rust engine runs another configuration than the one it was given".into();
            return false;
        }
        true
    }

    fn write_log(&mut self) -> bool {
        let Some((lines, dropped)) = self.rust.take_log() else {
            self.failure = self.rust.failure().to_string();
            return false;
        };
        for LogLine { channel, message } in &lines {
            match self.options.log.as_mut() {
                Some(sink) => sink(channel, message),
                // coreLog: the message as a C string (up to its first NUL).
                None => log::write(channel, message.split(|b| *b == 0).next().unwrap_or_default()),
            }
        }
        if dropped != 0 {
            runtime_log(&format!("engine host: {dropped} log lines of the Rust engine were dropped"));
        }
        true
    }

    fn failed(&mut self, reason: String, op: Op, f: Option<&WorldFrame>, now_ms: f64) {
        self.rust.destroy();
        self.revision += 1;
        if self.restarts as i32 >= self.options.restarts {
            return self.stop(reason);
        }
        self.restarts += 1;
        runtime_log(&format!(
            "engine host: the Rust engine failed ({reason}); a fresh Rust engine takes over with a new session"
        ));
        let at = match f {
            Some(f) => f.time_ms,
            None if op == Op::Reset => now_ms,
            None => self.last_frame_ms,
        };
        if !self.start_rust() {
            return self.stop(format!("the restart failed: {} (after: {reason})", self.failure));
        }
        self.state = EngineState::Restarted;
        self.reason = format!("restarted after: {reason}");
        self.generation += 1; // the fresh engine's session: the interface and the alerts follow it
        self.call(Op::Reset, None, at);
        if let (Op::Frame, Some(f)) = (op, f)
            && self.running()
        {
            self.call(Op::Frame, Some(f), f.time_ms);
        }
    }

    fn stop(&mut self, reason: String) {
        self.rust.destroy();
        self.revision += 1; // no engine: the queries answer none
        self.state = EngineState::Stopped;
        runtime_log(&format!(
            "engine host: the Rust engine stopped ({reason}); no detection for the rest of this game start"
        ));
        self.reason = reason;
    }

    /// The history up to now, before its minute is over.
    pub fn save_history(&mut self) {
        if self.running() && !(self.push_config() && self.rust.flush_history()) {
            let why = if self.failure.is_empty() { self.rust.failure().to_string() } else { self.failure.clone() };
            runtime_log(&format!("engine host: the history could not be saved ({why})"));
        }
    }

    pub fn shutdown(&mut self) {
        if !self.running() {
            self.closed = true;
            return;
        }
        if !self.push_config() || !self.rust.flush_history() {
            let why = if self.failure.is_empty() { self.rust.failure().to_string() } else { self.failure.clone() };
            self.stop(format!("it could not stop cleanly: {why}"));
            self.closed = true;
            return;
        }
        self.write_log();
        runtime_log(&format!(
            "engine host: the Rust engine stopped with the game ({} frames, {} runtime queries, {} restarts)",
            self.frames, self.queries, self.restarts
        ));
        self.rust.destroy();
        self.closed = true;
        self.revision += 1;
    }

    fn rust_query(&mut self, kind: u32, arg: u64) -> Option<Vec<u8>> {
        let out = self.rust.query(kind, arg);
        match out {
            Some(_) => self.queries += 1,
            None => self.failure = self.rust.failure().to_string(),
        }
        out
    }

    pub fn query_state(&mut self) -> &RuntimeState {
        if self.state_rev != self.revision {
            self.state_rev = self.revision;
            self.state_cache = RuntimeState::default();
            if self.running()
                && let Some(bytes) = self.rust_query(QUERY_STATE, 0)
            {
                match decode_state(&bytes) {
                    Some(s) => self.state_cache = s,
                    None => runtime_log("engine host: a malformed state record from the Rust engine"),
                }
            }
        }
        &self.state_cache
    }

    pub fn query_alerts(&mut self, after: u64) -> Vec<RuntimeAlert> {
        if !self.running() {
            return Vec::new();
        }
        let Some(bytes) = self.rust_query(QUERY_ALERTS, after) else { return Vec::new() };
        decode_alerts(&bytes).unwrap_or_else(|| {
            runtime_log("engine host: a malformed alerts record from the Rust engine");
            Vec::new()
        })
    }

    pub fn query_players(&mut self) -> &[RuntimePlayer] {
        if self.players_rev != self.revision {
            self.players_rev = self.revision;
            self.players_cache.clear();
            if self.running()
                && let Some(bytes) = self.rust_query(QUERY_PLAYERS, 0)
            {
                match decode_players(&bytes) {
                    Some(p) => self.players_cache = p,
                    None => runtime_log("engine host: a malformed players record from the Rust engine"),
                }
            }
        }
        &self.players_cache
    }

    pub fn note_external_change(&mut self) {
        self.revision += 1;
    }

    pub fn status(&self) -> HostStatus {
        HostStatus {
            state: self.state,
            reason: self.reason.clone(),
            restarts: self.restarts,
            rust_build: self.rust.build_info().to_vec(),
            abi: self.rust.abi(),
            frames: self.frames,
            queries: self.queries,
            avg_micros: if self.timed_frames != 0 { self.host_micros / self.timed_frames as f64 } else { 0.0 },
            peak_micros: self.host_peak,
            declaration: self.declaration.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_runs_the_engine_and_reads_its_records() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("vigil-host-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut h = EngineHost::new();
        h.initialize();
        assert_eq!(h.status().declaration, "rust");
        let files = HostFiles {
            history: dir.join("players.json"),
            marks: dir.join("marks.json"),
            journal: dir.join("sessions"),
        };
        assert!(h.start(files, HostOptions { restarts: 1, log: Some(Box::new(|_, _| {})) }, 1000.0));
        h.frame(&WorldFrame { time_ms: 1050.0, ..WorldFrame::default() });
        assert_eq!(h.query_state().last_time_ms, 1050.0);
        assert!(h.query_players().is_empty());
        assert!(h.query_alerts(0).is_empty());
        assert_eq!(h.status().frames, 1);
        h.shutdown();
        assert!(!h.running());
        assert!(decode_state(&[0; 38]).is_some() && decode_state(&[0; 39]).is_none());
        assert!(decode_alerts(&[1, 0, 0, 0]).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ten frames through a host; after the Rust call of each frame in `at` the engine meets `fault`, once.
    fn ten_frames(at: &[usize], fault: fn(&mut RustEngine, &Schema, &EngineConfig)) -> EngineHost {
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut h = EngineHost::new();
        h.initialize();
        let armed = std::sync::Arc::new(AtomicBool::new(false));
        let (now, schema, config) = (armed.clone(), h.schema().clone(), h.config().clone());
        h.after_rust_call = Some(Box::new(move |r| {
            if now.swap(false, Ordering::SeqCst) {
                fault(r, &schema, &config);
            }
        }));
        assert!(h.start(HostFiles::default(), HostOptions::default(), 0.0));
        for i in 0..10 {
            armed.store(at.contains(&i), Ordering::SeqCst);
            h.frame(&WorldFrame { time_ms: 50.0 * i as f64, ..WorldFrame::default() });
        }
        h
    }

    // The C++ host suite's failure policy: "a failed engine restarts", "a second failure stops the
    // engine", "a foreign configuration restarts the engine", "an engine that cannot start".
    #[test]
    fn a_failed_engine_restarts_once_then_stops() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let panic = |r: &mut RustEngine, _: &Schema, _: &EngineConfig| {
            r.selftest_panic();
        };
        let mut h = ten_frames(&[3], panic);
        let st = h.status();
        assert!(st.state == EngineState::Restarted && st.reason.contains("panicked"), "{}", st.reason);
        assert_eq!((st.restarts, h.engine_generation(), st.frames, h.query_state().last_time_ms), (1, 1, 10, 450.0));
        let mut h = ten_frames(&[3, 6], panic);
        let st = h.status();
        assert!(st.state == EngineState::Stopped && st.reason.contains("panicked"), "{}", st.reason);
        assert_eq!((st.restarts, st.frames, h.running()), (1, 6, false), "no frame after the stop");
        assert!(h.query_players().is_empty() && !h.rust().exists());
        // A configuration changed behind the host's back: found after the call, and the engine replaced.
        let st = ten_frames(&[3], |r, schema, config| {
            let mut c = config.clone();
            c.values[schema.find(b"general.monitoring").unwrap()] = 0.0;
            assert!(r.set_config(&c, schema, Rules::default(), true));
        })
        .status();
        assert!(st.state == EngineState::Restarted && st.reason.contains("another configuration"), "{}", st.reason);
        assert_eq!(st.frames, 10);
    }

    #[test]
    fn an_engine_that_cannot_start() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut h = EngineHost::new(); // no declaration, as with a library of another ABI
        assert!(!h.start(HostFiles::default(), HostOptions::default(), 0.0));
        h.frame(&WorldFrame::default());
        let st = h.status();
        assert!(st.state == EngineState::Unavailable && st.reason.contains("could not start"), "{}", st.reason);
        assert!(st.frames == 0 && h.query_players().is_empty() && h.query_state().alert_seq == 0);
    }
}
