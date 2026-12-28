//! The engine host and the runtime's decisions, offline. `vigil-testgen host` writes the
//! sessions (the trace, the corpus and the generated sessions with their host events, marks, history and
//! settings), and every session runs through this runtime's engine host (`host.rs`). `host` folds what the
//! engine concluded after every frame, at the end and in its files into the session line of
//! `host-sessions.txt`; `runtime` folds the runtime's decisions on the engine's query answers (chat
//! alerts, the briefing, highlight styles and triggers, `/vigil` lookups) into the line of
//! `runtime-outputs.txt`. Both references are frozen: the lines must be byte-identical.

use crate::clock::epoch_ms;
use crate::game::alerts::{ReportClick, alert_marks, build_alert_json, build_alert_legacy};
use crate::game::chat_language::{
    BriefingClock, HighlightSettings, HighlightStyle, NickInfo, briefing_line, build_briefing, highlight_style,
    highlight_trigger, resolve_player,
};
use crate::host::{EngineHost, EngineState, HostFiles, HostOptions, HostStatus, RuntimePlayer};
use crate::log;
use crate::parts::engine::{MarkEdit, RustEngine};
use std::collections::HashMap;
use std::io::BufRead;
use std::path::Path;
use vigil_formats::config::{EngineConfig, Schema};
use vigil_formats::servers::report_line;
use vigil_formats::trace::{WorldFrame, parse_frame};

const DIGEST_PULSE: u32 = 1;
const DIGEST_SWEEP_SLOTS: u32 = 2;
const DIGEST_SWEEP: u32 = 3;
const DIGEST_MARKS: u32 = 4;
const DIGEST_EXTRAS: u32 = 6;
const EDIT_WATCH: u32 = 1;
const EDIT_CONFIRM: u32 = 2;
const EDIT_UNCONFIRM: u32 = 3;
const EDIT_EXEMPT: u32 = 4;
const EDIT_NOTE: u32 = 5;
const EDIT_REMOVE: u32 = 7;
const EDIT_ADD_BY_NAME: u32 = 8;
const MARK_WATCH: u32 = 0;
const MARK_EXEMPT: u32 = 2;

/// A host event between frames (`EventKind`: 0 a world change, 1 a session reset, 2 the user's marks edit).
#[derive(Clone, Debug)]
pub struct Event {
    pub frame: usize,
    pub kind: u8,
    pub action: i32,
    pub key: Vec<u8>,
    pub name: Vec<u8>,
}

/// One session of the plans (`Session`).
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub name: String,
    pub frames: Vec<WorldFrame>,
    /// (frame, the configuration's JSON); a negative frame: before the start.
    pub configs: Vec<(i64, Vec<u8>)>,
    pub marks: Option<Vec<u8>>,
    pub history: Option<Vec<u8>>,
    pub events: Vec<Event>,
}

pub(crate) fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if s == "=" {
        return Ok(Vec::new());
    }
    if s.len() % 2 != 0 {
        return Err(format!("odd hex length {}", s.len()));
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| format!("bad hex: {e}"))).collect()
}

fn optional(s: &str) -> Result<Option<Vec<u8>>, String> {
    if s == "-" { Ok(None) } else { unhex(s).map(Some) }
}

/// Reads `vigil-testgen host`'s output one session at a time.
pub struct PlanReader<R: BufRead> {
    input: R,
    line: String,
}

impl<R: BufRead> std::fmt::Debug for PlanReader<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanReader").finish_non_exhaustive()
    }
}

impl<R: BufRead> PlanReader<R> {
    pub fn new(input: R) -> Self {
        PlanReader { input, line: String::new() }
    }

    fn next_line(&mut self) -> Result<&str, String> {
        self.line.clear();
        match self.input.read_line(&mut self.line) {
            Ok(0) => Err("the plans end before \"end\"".into()),
            Ok(_) => Ok(self.line.trim_end_matches(['\n', '\r'])),
            Err(e) => Err(format!("cannot read the plans: {e}")),
        }
    }

    fn field<'a>(line: &'a str, word: &str) -> Result<&'a str, String> {
        line.strip_prefix(word)
            .and_then(|r| r.strip_prefix(' '))
            .ok_or_else(|| format!("expected \"{word} ...\", got {:?}", line.chars().take(60).collect::<String>()))
    }

    /// The next session, or None after "end".
    pub fn next_session(&mut self) -> Result<Option<Session>, String> {
        let first = self.next_line()?.to_owned();
        if first == "end" {
            return Ok(None);
        }
        let mut s = Session { name: Self::field(&first, "session")?.to_owned(), ..Session::default() };
        let marks = self.next_line()?.to_owned();
        s.marks = optional(Self::field(&marks, "marks")?)?;
        let history = self.next_line()?.to_owned();
        s.history = optional(Self::field(&history, "history")?)?;
        loop {
            let line = self.next_line()?.to_owned();
            let words: Vec<&str> = line.split(' ').collect();
            let num = |i: usize| -> Result<i64, String> {
                words.get(i).and_then(|w| w.parse().ok()).ok_or_else(|| format!("bad line {line:?}"))
            };
            match words[0] {
                "config" if words.len() == 3 => s.configs.push((num(1)?, unhex(words[2])?)),
                "event" if words.len() == 6 => s.events.push(Event {
                    frame: num(1)? as usize,
                    kind: num(2)? as u8,
                    action: num(3)? as i32,
                    key: unhex(words[4])?,
                    name: unhex(words[5])?,
                }),
                "frames" if words.len() == 2 => {
                    let n = num(1)? as usize;
                    s.frames.reserve(n);
                    for _ in 0..n {
                        let l = self.next_line()?;
                        s.frames.push(parse_frame(l.as_bytes()).map_err(|e| format!("{}: a frame: {e}", s.name))?);
                    }
                    return Ok(Some(s));
                }
                _ => return Err(format!("{}: unexpected line {line:?}", s.name)),
            }
        }
    }
}

/// `editOf`: the user's marks action as the interface makes it (ABI 8).
fn edit_of(e: &Event) -> MarkEdit {
    let mut m = MarkEdit { key: e.key.clone(), name: e.name.clone(), confidence: -1.0, ..MarkEdit::default() };
    match e.action % 9 {
        0 => (m.op, m.on) = (EDIT_WATCH, true),
        1 => (m.op, m.on) = (EDIT_WATCH, false),
        2 => {
            m.op = EDIT_CONFIRM;
            m.reasons = vec![b"Reach".to_vec(), b"KillAura".to_vec()];
            m.confidence = 55.5;
        }
        3 => m.op = EDIT_UNCONFIRM,
        4 => (m.op, m.on) = (EDIT_EXEMPT, true),
        5 => (m.op, m.on) = (EDIT_EXEMPT, false),
        6 => {
            m.op = EDIT_NOTE;
            m.note = [b"seen in ".as_slice(), &e.name, b"'s party"].concat();
        }
        7 => m.op = EDIT_REMOVE,
        _ => {
            m.op = EDIT_ADD_BY_NAME;
            m.kind = if e.action % 2 != 0 { MARK_WATCH } else { MARK_EXEMPT };
            m.key.clear();
        }
    }
    m
}

/// The fold of the references (`Fold`).
#[derive(Clone, Copy, Debug)]
pub struct Fold(pub u64);

impl Default for Fold {
    fn default() -> Self {
        Fold(1469598103934665603)
    }
}

impl Fold {
    pub fn add(&mut self, v: u64) {
        self.0 = (self.0 ^ v).wrapping_mul(1099511628211);
        self.0 ^= self.0 >> 32;
    }
}

pub fn fnv(s: &[u8]) -> u64 {
    s.iter().fold(1469598103934665603u64, |h, &c| (h ^ c as u64).wrapping_mul(1099511628211))
}

/// `strtod` on a run of digits, dots, exponents and signs: the longest prefix that reads as a number.
fn strtod_prefix(s: &[u8]) -> f64 {
    (1..=s.len()).rev().find_map(|n| std::str::from_utf8(&s[..n]).ok()?.parse::<f64>().ok()).unwrap_or(0.0)
}

/// `maskClock`: numbers inside the run's wall-clock window become NOW.
pub fn mask_clock(text: &[u8], lo: f64, hi: f64) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if c.is_ascii_digit() && (i == 0 || !(text[i - 1].is_ascii_alphanumeric() || text[i - 1] == b'.')) {
            let mut j = i;
            while j < text.len()
                && (text[j].is_ascii_digit()
                    || matches!(text[j], b'.' | b'e' | b'E')
                    || (matches!(text[j], b'+' | b'-') && j > i && matches!(text[j - 1], b'e' | b'E')))
            {
                j += 1;
            }
            let v = strtod_prefix(&text[i..j]);
            if v >= lo && v <= hi {
                out.extend_from_slice(b"NOW");
            } else {
                out.extend_from_slice(&text[i..j]);
            }
            i = j;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// `engineFiles`: every file the engine wrote, masked.
pub fn engine_files(dir: &Path, lo: f64, hi: f64) -> Vec<u8> {
    let mut out = Vec::new();
    if let Ok(t) = std::fs::read(dir.join("history").join("marks.json")) {
        out.extend_from_slice(b"== marks\n");
        out.extend(mask_clock(&t, lo, hi));
    }
    if let Ok(t) = std::fs::read(dir.join("history").join("players.json")) {
        out.extend_from_slice(b"== history\n");
        out.extend(mask_clock(&t, lo, hi));
    }
    let mut journals: Vec<_> = std::fs::read_dir(dir.join("sessions"))
        .map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    journals.sort();
    out.extend_from_slice(format!("== journal files {}\n", journals.len()).as_bytes());
    for j in &journals {
        if let Ok(t) = std::fs::read(j) {
            out.extend(mask_clock(&t, lo, hi));
        }
    }
    if let Ok(t) = std::fs::read(dir.join("logs").join("detections.log")) {
        out.extend_from_slice(b"== detections log\n");
        let mut pos = 0;
        while pos < t.len() {
            let nl = t[pos..].iter().position(|&c| c == b'\n').map_or(t.len(), |p| pos + p);
            let line = &t[pos..nl];
            // "YYYY-MM-DD HH:MM:SS  message": the local-time prefix (21 characters) is the clock.
            if line.len() >= 21 && line[4] == b'-' && line[10] == b' ' && line[19] == b' ' {
                out.extend_from_slice(&line[21..]);
            } else {
                out.extend_from_slice(b"MALFORMED ");
                out.extend_from_slice(line);
            }
            out.push(b'\n');
            pos = nl + 1;
        }
    }
    out
}

/// `SessionTrace`: what the engine concluded after every frame and at the end, folded.
#[derive(Clone, Debug, Default)]
pub struct SessionTrace {
    pub pulse: Fold,
    pub extras: Fold,
    pub marks: Fold,
    pub sweep: Fold,
    pub frames: usize,
    pub slots: u64,
    pub from_rust: usize,
    pub unread: usize,
    pub problem: String,
}

impl SessionTrace {
    fn read(&mut self, host: &mut EngineHost, kind: u32, slot: u64, what: &str) -> u64 {
        match host.rust().digest(kind, slot) {
            Some(v) => {
                self.from_rust += 1;
                v
            }
            None => {
                if self.problem.is_empty() {
                    self.problem =
                        format!("the Rust engine's {what} digest could not be read: {}", host.rust().failure());
                }
                0
            }
        }
    }

    fn after_frame(&mut self, host: &mut EngineHost) {
        self.frames += 1;
        if !host.running() || !host.rust().exists() {
            self.unread += 1;
            return;
        }
        let v = self.read(host, DIGEST_PULSE, 0, "pulse");
        self.pulse.add(v);
        let v = self.read(host, DIGEST_EXTRAS, 0, "extras");
        self.extras.add(v);
        let v = self.read(host, DIGEST_MARKS, 0, "marks");
        self.marks.add(v);
    }

    fn at_end(&mut self, host: &mut EngineHost) {
        if !host.running() || !host.rust().exists() {
            return;
        }
        self.slots = self.read(host, DIGEST_SWEEP_SLOTS, 0, "sweep slot count");
        for s in 0..self.slots {
            let v = self.read(host, DIGEST_SWEEP, s, "sweep");
            self.sweep.add(v);
        }
    }
}

/// `HostRun`: one session through the engine host.
#[derive(Debug)]
pub struct HostRun {
    pub status: Option<HostStatus>,
    pub frames: usize,
    pub marks_actions: usize,
    pub world_changes: usize,
    pub resets: usize,
    pub problem: String,
    pub final_dump: Vec<u8>,
    pub trace: SessionTrace,
    pub files: Vec<u8>,
}

/// Per-frame observation (`HostSetup::beforeFrame`, `afterFrame`).
pub trait Observer {
    fn before_frame(&mut self, _host: &mut EngineHost, _f: usize) {}
    fn after_frame(&mut self, _host: &mut EngineHost, _f: usize) {}
}

impl Observer for () {}

fn parse_config(json: &[u8], schema: &Schema, problem: &mut String) -> EngineConfig {
    match EngineConfig::from_json(json, schema) {
        Ok((c, _)) => c,
        Err(e) => {
            if problem.is_empty() {
                *problem = format!("a configuration does not read: {e}");
            }
            EngineConfig::defaults(schema)
        }
    }
}

/// `runHost`: the session through the engine host, as `Runtime::initialize` / `pump` do it.
pub fn run_host(s: &Session, dir: &Path, schema: &Schema, obs: &mut dyn Observer) -> HostRun {
    let mut res = HostRun {
        status: None,
        frames: 0,
        marks_actions: 0,
        world_changes: 0,
        resets: 0,
        problem: String::new(),
        final_dump: Vec::new(),
        trace: SessionTrace::default(),
        files: Vec::new(),
    };
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::create_dir_all(dir.join("history"));
    if let Some(m) = &s.marks {
        let _ = std::fs::write(dir.join("history").join("marks.json"), m);
    }
    if let Some(h) = &s.history {
        let _ = std::fs::write(dir.join("history").join("players.json"), h);
    }
    log::init(&dir.join("logs"));
    let lo = epoch_ms() - 1.0;

    let mut host = EngineHost::new();
    host.initialize();
    let mut next = 0;
    let mut initial = Vec::new();
    while next < s.configs.len() && s.configs[next].0 < 0 {
        initial.push(parse_config(&s.configs[next].1, schema, &mut res.problem));
        next += 1;
    }
    let Some(first) = s.frames.first() else {
        res.problem = "the session has no frames".into();
        return res;
    };
    for c in &initial {
        host.set_config(c);
    }
    let files = HostFiles {
        history: dir.join("history").join("players.json"),
        marks: dir.join("history").join("marks.json"),
        journal: dir.join("sessions"),
    };
    host.start(files, HostOptions { restarts: 0, log: None }, first.time_ms);

    // The marks the user sees (the engine's, or the interface's standby store once none runs), read in the order of the frozen
    // sessions, so the engine sees the same calls.
    let mut standby = RustEngine::default();
    let note_marks = |host: &mut EngineHost| {
        if host.running() {
            let _ = host.rust().digest(DIGEST_MARKS, 0);
            let _ = host.query_state();
        }
    };
    note_marks(&mut host);
    let mut ev = 0;
    for f in 0..s.frames.len() {
        let mut frame = s.frames[f].clone();
        while next < s.configs.len() && s.configs[next].0 == f as i64 {
            let c = parse_config(&s.configs[next].1, schema, &mut res.problem);
            host.set_config(&c);
            next += 1;
        }
        while ev < s.events.len() && s.events[ev].frame == f {
            let x = &s.events[ev];
            match x.kind {
                0 => {
                    host.world_changed();
                    frame.world_changed = true; // the runtime also carries it on the next frame
                    res.world_changes += 1;
                }
                1 => {
                    host.reset_session(frame.time_ms);
                    res.resets += 1;
                }
                _ => {
                    let edit = edit_of(x);
                    if host.running() {
                        if !host.rust().edit_marks(&edit) && res.problem.is_empty() {
                            res.problem = format!("a marks edit was refused: {}", host.rust().failure());
                        }
                        host.note_external_change();
                        note_marks(&mut host);
                    } else {
                        let marks = dir.join("history").join("marks.json");
                        if !standby.exists()
                            && !(standby.create() && standby.set_paths(Path::new(""), &marks, Path::new("")))
                            && res.problem.is_empty()
                        {
                            res.problem = format!("the standby marks store could not be made: {}", standby.failure());
                        }
                        if standby.exists() && standby.edit_marks(&edit) {
                            let _ = standby.digest(DIGEST_MARKS, 0);
                        }
                    }
                    res.marks_actions += 1;
                }
            }
            ev += 1;
        }
        obs.before_frame(&mut host, f);
        host.frame(&frame);
        res.frames += 1;
        res.trace.after_frame(&mut host);
        note_marks(&mut host);
        obs.after_frame(&mut host, f);
    }
    if host.running() && host.rust().exists() {
        res.final_dump = host.rust().dump();
        if res.final_dump.is_empty() && res.problem.is_empty() {
            res.problem = "the Rust engine's full state could not be read at the end".into();
        }
    }
    res.trace.at_end(&mut host);
    if res.problem.is_empty() && !res.trace.problem.is_empty() {
        res.problem = res.trace.problem.clone();
    }
    host.shutdown();
    standby.destroy();
    res.status = Some(host.status());
    res.files = engine_files(dir, lo, epoch_ms() + 1.0);
    res
}

/// `hostVerdict`: empty when the Rust engine ran throughout and the harness found nothing either.
pub fn host_verdict(r: &HostRun) -> String {
    if !r.problem.is_empty() {
        return format!("PROBLEM: {}", r.problem);
    }
    match &r.status {
        Some(st) if st.state != EngineState::Running => return format!("ENGINE NOT RUNNING: {}", st.reason),
        None => return "ENGINE NOT RUNNING".into(),
        _ => {}
    }
    if r.files.windows(9).any(|w| w == b"MALFORMED") {
        return "a malformed log line".into();
    }
    String::new()
}

/// `sessionLine`: the session's line of `host-sessions.txt`.
pub fn session_line(name: &str, r: &HostRun) -> String {
    let t = &r.trace;
    format!(
        "host {name} frames={} pulse={:016x} extras={:016x} marks={:016x} sweep={:016x}:{} dump={:016x} files={:016x}:{}",
        t.frames,
        t.pulse.0,
        t.extras.0,
        t.marks.0,
        t.sweep.0,
        t.slots,
        fnv(&r.final_dump),
        fnv(&r.files),
        r.files.len()
    )
}

// ── The runtime's decisions (`RuntimeCheck`) ──────────────────────────────────────────────────

/// `fakeNicks`: the identity tools, offline.
fn fake_nicks(key: &[u8]) -> Option<NickInfo> {
    let h = fnv(key);
    if h % 3 != 0 {
        return None;
    }
    let mut out = NickInfo { nicked: true, ..NickInfo::default() };
    match (h / 3) % 4 {
        0 => out.real_name = format!("Real{}", h % 97).into_bytes(),
        1 => out.candidates = vec![format!("Cand{}", h % 89).into_bytes()],
        2 => out.candidates = vec![b"CandA".to_vec(), b"CandB".to_vec()],
        _ => {}
    }
    Some(out)
}

/// `fakeColors`: the theme's colours, offline (the severity colour, the verdict colour).
fn fake_colors(confidence: f32) -> (i32, i32) {
    let b = confidence.to_bits();
    ((b & 0xFF_FFFF) as i32, (((b >> 8) ^ 0x5A_5A5A) & 0xFF_FFFF) as i32)
}

fn style_text(s: Option<&HighlightStyle>) -> Vec<u8> {
    let Some(s) = s else { return b"none".to_vec() };
    format!(
        "rgb={:06x} ring={:06x} fill={:08x} marker={} tier={} conf={:08x} confirmed={} verdict={:06x}",
        s.rgb,
        s.ring_rgb,
        s.fill_alpha.to_bits(),
        s.marker as i32,
        s.tier,
        s.confidence.to_bits(),
        s.confirmed as i32,
        s.verdict_rgb
    )
    .into_bytes()
}

/// An alert that reports, as it was written when the reference was recorded: the game sent the command by itself.
fn report_as_recorded(json: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(json);
    assert_eq!((text.matches(r#""action":"suggest_command""#).count(), text.matches(r#"   "}}"#).count()), (1, 1));
    text.replace(r#""action":"suggest_command""#, r#""action":"run_command""#)
        .replace(r#"   "}}"#, r#""}}"#)
        .into_bytes()
}

/// An alert that opens Vigil, as it was written when the reference was recorded: its click went to the server instead (fixed in
/// 1.0-dev.37), and its last line named the command. Nothing else may differ.
fn as_recorded(json: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(json);
    let once = |text: &str, now: &str, then: &str| {
        assert_eq!(text.matches(now).count(), 1, "{now:?} in {text}");
        text.replacen(now, then, 1)
    };
    let text = once(&text, r#""action":"suggest_command""#, r#""action":"run_command""#);
    let text = once(&text, r#"  "}}"#, r#""}}"#);
    once(&text, "Click to see the full evidence in Vigil", "Open /vigil for the full evidence").into_bytes()
}

/// `RuntimeCheck`: after every frame, the runtime's decisions on the engine's answers, folded.
#[derive(Debug, Default)]
pub struct RuntimeCheck {
    seq: u64,
    clock: BriefingClock,
    pub fold: Fold,
    pub frames: usize,
    pub alerts: usize,
    pub briefings: usize,
    pub styles: usize,
    pub triggers: usize,
    pub lookups: usize,
    pub outputs: u64,
}

impl RuntimeCheck {
    fn out(&mut self, now: &[u8]) {
        self.fold.add(fnv(now));
        self.outputs += 1;
    }
}

const VARIANTS: [HighlightSettings; 5] = [
    HighlightSettings { threshold: 50.0, fill: true, confirmed_too: true, markers: true },
    HighlightSettings { threshold: 10.0, fill: false, confirmed_too: false, markers: true },
    HighlightSettings { threshold: 100.0, fill: true, confirmed_too: true, markers: false },
    HighlightSettings { threshold: 85.0, fill: true, confirmed_too: false, markers: true },
    HighlightSettings { threshold: 64.5, fill: false, confirmed_too: true, markers: false },
];

impl Observer for RuntimeCheck {
    // Top of the pump: a fresh session's sequence may start again (Runtime::followEngine's rule).
    fn before_frame(&mut self, host: &mut EngineHost, _f: usize) {
        if !host.running() {
            return;
        }
        self.seq = self.seq.min(host.query_state().alert_seq);
    }

    fn after_frame(&mut self, host: &mut EngineHost, f: usize) {
        if !host.running() {
            return;
        }
        let state = host.query_state().clone();
        self.frames += 1;
        if f == 0 {
            let head: &[u8] = if state.marks_read_only { b"read-only: " } else { b"writable: " };
            self.out(&[head, &state.marks_load_note].concat());
        }
        // Chat alerts: Runtime::dispatchAlerts.
        let mut now = Vec::new();
        if state.alert_seq > self.seq {
            for a in host.query_alerts(self.seq) {
                if a.seq <= self.seq {
                    continue;
                }
                self.seq = a.seq;
                let cm = alert_marks(&a);
                let line = report_line("/wdr <player>", &a.name, b"");
                let click = ReportClick { line: &line, text: &[&line[..], b"   "].concat() };
                now.push(
                    [
                        report_as_recorded(&build_alert_json(&a, Some(click), &cm)),
                        b"\n".to_vec(),
                        as_recorded(&build_alert_json(&a, None, &cm)),
                        b"\n".to_vec(),
                        build_alert_legacy(&a, &cm),
                    ]
                    .concat(),
                );
            }
        }
        self.out(now.len().to_string().as_bytes());
        for a in &now {
            self.out(a);
        }
        self.alerts += now.len();
        // The match briefing: its clock every frame; its line when due, and every fifth frame.
        let players: Vec<RuntimePlayer> = host.query_players().to_vec();
        let due = self.clock.due(&state);
        self.out(if due { b"due" } else { b"-" });
        if due || f % 5 == 0 {
            let line = briefing_line(&build_briefing(&players, Some(&fake_nicks)));
            self.out(&line);
            self.briefings += 1;
        }
        // The world highlight: every entity (and one no player has) under several settings.
        let mut ids: Vec<i32> = players.iter().map(|p| p.entity_id).collect();
        ids.push(-77777);
        for hs in &VARIANTS {
            for &id in &ids {
                let style = highlight_style(&players, id, hs, &fake_colors);
                self.out(&style_text(style.as_ref()));
                self.styles += 1;
            }
            let t = highlight_trigger(&players, hs.threshold, hs.confirmed_too);
            let text = t.map(|t| [t.key.as_slice(), b" ", &t.name].concat()).unwrap_or_default();
            self.out(&text);
            self.triggers += 1;
        }
        // /vigil <player>: every player's name, and one no one has, every seventh frame.
        if f % 7 == 0 {
            let mut names: Vec<Vec<u8>> = players.iter().map(|p| p.name.to_ascii_lowercase()).collect();
            names.push(b"nobody-by-this-name".to_vec());
            for n in &names {
                let key = resolve_player(&players, n);
                self.out(&key);
                self.lookups += 1;
            }
        }
    }
}

/// `runtimeLine`: the session's line of `runtime-outputs.txt`.
pub fn runtime_line(name: &str, c: &RuntimeCheck) -> String {
    format!(
        "runtime {name} frames={} alerts={} briefings={} styles={} outputs={} fold={:016x}",
        c.frames, c.alerts, c.briefings, c.styles, c.outputs, c.fold.0
    )
}

/// A frozen reference: session name -> line, from the lines that start with `prefix` ("host " or "runtime ").
pub fn load_reference(text: &str, prefix: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let rest = l.strip_prefix(prefix)?;
            Some((rest.split(' ').next()?.to_owned(), l.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_and_folds_as_the_cpp_harness() {
        assert_eq!(mask_clock(b"t=1700000000500.25,x1700000000500 1e3", 1.7e12, 1.8e12), b"t=NOW,x1700000000500 1e3");
        assert_eq!(strtod_prefix(b"1.2.3"), 1.2);
        assert_eq!(strtod_prefix(b"5e"), 5.0);
        assert_eq!(fnv(b""), 1469598103934665603);
        let mut f = Fold::default();
        f.add(7);
        assert_ne!(f.0, Fold::default().0);
        let text = "# x\nhost a frames=1 pulse=0\nruntime b frames=2\n";
        assert_eq!(load_reference(text, "host ")["a"], "host a frames=1 pulse=0");
        assert_eq!(load_reference(text, "runtime ").len(), 1);
    }

    #[test]
    fn reads_a_plan() {
        let plan = "session s1\nmarks -\nhistory =\nconfig -1 7b7d\nevent 2 2 8 6b 4e\nframes 0\nend\n";
        let mut r = PlanReader::new(plan.as_bytes());
        let s = r.next_session().unwrap().unwrap();
        assert_eq!(s.name, "s1");
        assert!(s.marks.is_none());
        assert_eq!(s.history.as_deref(), Some(&b""[..]));
        assert_eq!(s.configs, vec![(-1, b"{}".to_vec())]);
        assert_eq!((s.events[0].frame, s.events[0].kind, s.events[0].action), (2, 2, 8));
        let e = edit_of(&s.events[0]);
        assert_eq!((e.op, e.kind, e.key.len(), e.confidence), (EDIT_ADD_BY_NAME, MARK_EXEMPT, 0, -1.0));
        assert!(r.next_session().unwrap().is_none());
    }
}
