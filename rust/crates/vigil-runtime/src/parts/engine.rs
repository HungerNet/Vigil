//! The engine: it judges the players, and owns the history, the marks and the journal.

mod held;

pub use held::{
    EDIT_ADD_BY_NAME, EDIT_CONFIRM, EDIT_EXEMPT, EDIT_NOTE, EDIT_REASONS, EDIT_REMOVE, EDIT_UNCONFIRM, EDIT_WATCH,
    Handle, MAX_QUEUED_LOG_LINES, PARITY_ENGINE, PARITY_RECORDS, PARITY_SUMMARY, QUERY_ALERTS, QUERY_PLAYERS,
    QUERY_STATE, Record, decode_edit,
};

use super::{Failed, Given, Part, View, at_most, library, once};
use crate::sys::wide;
use std::path::Path;
use std::sync::OnceLock;
use vigil_detection::body::{self, Body};
use vigil_detection::config::{ParamView, WarnFn};
use vigil_detection::engine::Engine;
use vigil_detection::rules::Rules;
use vigil_formats::config::{EngineConfig, Schema};
use vigil_formats::json::Value as Json;
use vigil_formats::trace::WorldFrame;
use vigil_jni::tape::Value;
use vigil_jni::taps::abi as ops;

/// More players or lines of chat in one frame are refused: no server has that many.
const MANY: usize = 4096;
const DOCUMENT: usize = 64 << 20;
const RECORD: usize = 1 << 20;
/// How much of the engine's message is asked for.
const ROOM: usize = 512;

/// What the engine declares: its document, and when each parameter's warning shows.
fn declaration() -> &'static (Vec<u8>, Vec<Option<WarnFn>>) {
    static DECLARATION: OnceLock<(Vec<u8>, Vec<Option<WarnFn>>)> = OnceLock::new();
    DECLARATION.get_or_init(|| {
        let e = Engine::here();
        (e.schema().to_json(), e.warn_predicates().to_vec())
    })
}

/// The engine's declaration document.
pub fn rust_declaration() -> Result<Vec<u8>, String> {
    library();
    once(ops::SCHEMA_DOCUMENT, Vec::new, || Ok(declaration().0.clone()))
        .map_err(|_| "the Rust library did not give its declaration".into())
}

/// Whether the warning of parameter `index` shows at `value`.
pub fn rust_warns(index: usize, value: f64) -> bool {
    let Ok(i) = u32::try_from(index) else { return false };
    let shows = || {
        let warns = declaration().1.get(index).copied().flatten().ok_or("a parameter without a warning")?;
        Ok(u64::from(warns(ParamView { value })))
    };
    once(ops::SCHEMA_WARNS, || vec![Value::U64(u64::from(i)), Value::f64(value)], shows) == Ok(1)
}

/// One change of the user's marks.
#[derive(Clone, Debug, Default)]
pub struct MarkEdit {
    pub op: u32,
    pub key: Vec<u8>,
    pub name: Vec<u8>,
    pub on: bool,
    pub reasons: Vec<Vec<u8>>,
    pub confidence: f32,
    pub note: Vec<u8>,
    pub kind: u32,
    pub known_key: Vec<u8>,
}

/// A line for the log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogLine {
    pub channel: Vec<u8>,
    pub message: Vec<u8>,
}

/// The lines and how many were dropped, from `Handle::take_log`'s bytes.
fn log_lines(bytes: &[u8]) -> Option<(Vec<LogLine>, u64)> {
    let mut at = 0usize;
    let mut get = |n: usize| -> Option<&[u8]> {
        let r = bytes.get(at..at.checked_add(n)?)?;
        at += n;
        Some(r)
    };
    let dropped = u64::from_le_bytes(get(8)?.try_into().ok()?);
    let count = u32::from_le_bytes(get(4)?.try_into().ok()?);
    let mut lines = Vec::new();
    for _ in 0..count {
        let n = u32::from_le_bytes(get(4)?.try_into().ok()?) as usize;
        let channel = get(n)?.to_vec();
        let n = u32::from_le_bytes(get(4)?.try_into().ok()?) as usize;
        lines.push(LogLine { channel, message: get(n)?.to_vec() });
    }
    Some((lines, dropped))
}

/// The engine that Vigil runs.
#[derive(Debug, Default)]
pub struct RustEngine {
    part: Part<Handle>,
    abi: u32,
    build_info: Vec<u8>,
    failure: String,
    panicked: bool,
}

impl Drop for RustEngine {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl RustEngine {
    pub fn exists(&self) -> bool {
        self.part.exists()
    }
    pub fn abi(&self) -> u32 {
        self.abi
    }
    pub fn build_info(&self) -> &[u8] {
        &self.build_info
    }
    pub fn failure(&self) -> &str {
        &self.failure
    }
    pub fn panicked(&self) -> bool {
        self.panicked
    }
    /// The engine as the interface reads it.
    pub fn view(&self) -> View<Handle> {
        self.part.view()
    }

    fn check<R>(&mut self, answer: Result<R, Failed>, what: &str) -> Option<R> {
        let failed = match answer {
            Ok(r) => return Some(r),
            Err(f) => f,
        };
        let why = self.part.message(ops::ENGINE_MESSAGE, ROOM).text();
        self.panicked |= failed.panicked();
        self.failure = if failed.panicked() {
            format!("the Rust engine panicked in {what} (caught; the game is unaffected): {why}")
        } else {
            format!("the Rust engine refused {what}: {why}")
        };
        None
    }

    /// A call that is checked at once: `inputs` for the tape, `f` on the engine.
    fn ask<R: Given>(
        &mut self,
        op: u16,
        what: &str,
        inputs: impl Fn() -> Vec<Value>,
        f: impl FnOnce(&mut Handle) -> Result<R, String>,
    ) -> Option<R> {
        let answer = self.part.call(op, inputs, f);
        self.check(answer, what)
    }

    /// The same, of one that changes nothing.
    fn look<R: Given>(
        &mut self,
        op: u16,
        what: &str,
        inputs: impl Fn() -> Vec<Value>,
        f: impl FnOnce(&Handle) -> Result<R, String>,
    ) -> Option<R> {
        let answer = self.part.look(op, inputs, f);
        self.check(answer, what)
    }

    /// The same, of one that only does something.
    fn tell(&mut self, op: u16, what: &str, inputs: impl Fn() -> Vec<Value>, f: impl FnOnce(&mut Handle)) -> bool {
        self.ask(op, what, inputs, |e| {
            f(e);
            Ok(())
        })
        .is_some()
    }

    pub fn create(&mut self) -> bool {
        self.destroy();
        self.failure.clear();
        self.panicked = false;
        (self.abi, self.build_info) = library();
        let made = self.part.make(ops::ENGINE_NEW, Vec::new, Handle::new);
        self.check(made, "engine creation").is_some()
    }

    pub fn destroy(&mut self) {
        self.part.end(ops::ENGINE_FREE);
    }

    pub fn check_schema(&mut self, schema: &Schema) -> bool {
        let doc = schema.to_json();
        let inputs = || vec![Value::bytes(&doc)];
        self.ask(ops::ENGINE_CHECK_SCHEMA, "the engine schema", inputs, |e| {
            e.check_schema(at_most(&doc, DOCUMENT, "schema document")?)
        })
        .is_some()
    }

    /// `careful`: on but in a comparison with frozen results, which are older than the corrections.
    pub fn set_config(&mut self, config: &EngineConfig, schema: &Schema, rules: Rules, careful: bool) -> bool {
        let doc = match rules.to_value() {
            _ if !careful => config.to_json_with(schema, -1, "careful", Json::Bool(false)),
            None => config.to_json(schema, -1),
            Some(rules) => config.to_json_with(schema, -1, "rules", rules),
        };
        let inputs = || vec![Value::bytes(&doc)];
        self.ask(ops::ENGINE_SET_CONFIG, "a configuration document", inputs, |e| {
            e.set_config(at_most(&doc, DOCUMENT, "configuration document")?)
        })
        .is_some()
    }

    /// The engine writes these files from now on. An empty path: not that one.
    pub fn set_paths(&mut self, history: &Path, marks: &Path, journal: &Path) -> bool {
        let units = |p: &Path| Value::Bytes(wide(p).iter().flat_map(|u| u.to_le_bytes()).collect());
        let inputs = || vec![units(history), units(marks), units(journal)];
        self.tell(ops::ENGINE_SET_PATHS, "the file paths", inputs, |e| e.set_paths(history, marks, journal))
    }

    pub fn edit_marks(&mut self, e: &MarkEdit) -> bool {
        let mut r = Record::default();
        r.u32(e.op);
        r.text(&e.key);
        r.text(&e.name);
        r.flag(e.on);
        r.u32(e.reasons.len() as u32);
        for reason in &e.reasons {
            r.text(reason);
        }
        r.f32(e.confidence);
        r.text(&e.note);
        r.u32(e.kind);
        r.text(&e.known_key);
        self.edit_marks_record(&r.0)
    }

    /// The same, from the record as [`decode_edit`] reads it.
    pub fn edit_marks_record(&mut self, record: &[u8]) -> bool {
        let inputs = || vec![Value::bytes(record)];
        self.ask(ops::ENGINE_EDIT_MARKS, "a marks edit", inputs, |e| {
            e.edit_marks(at_most(record, RECORD, "marks edit")?)
        })
        .is_some()
    }

    pub fn parity(&mut self, kind: u32, arg: &[u8]) -> Option<Vec<u8>> {
        let inputs = || vec![Value::U64(u64::from(kind)), Value::bytes(arg)];
        self.look(ops::ENGINE_PARITY, "a parity readout", inputs, |e| {
            e.parity(kind, at_most(arg, RECORD, "parity argument")?)
                .ok_or_else(|| format!("unknown parity kind {kind}"))
        })
    }

    pub fn flush_history(&mut self) -> bool {
        self.tell(ops::ENGINE_FLUSH_HISTORY, "a history flush", Vec::new, Handle::flush_history)
    }

    pub fn reset_session(&mut self, now_ms: f64) -> bool {
        let inputs = || vec![Value::f64(now_ms)];
        self.tell(ops::ENGINE_RESET_SESSION, "a session reset", inputs, |e| e.reset_session(now_ms))
    }

    pub fn world_changed(&mut self) -> bool {
        self.tell(ops::ENGINE_WORLD_CHANGED, "a world change", Vec::new, Handle::world_changed)
    }

    /// The bodies of the next frame's players; without any (1.8.9) the engine is not asked.
    pub fn bodies(&mut self, bodies: &[(i32, Body)]) -> bool {
        bodies.is_empty() || self.bodies_record(&body::encode(bodies))
    }

    /// The same, from the record. A bad one is refused: the next frame's players are then as everyone was in 1.8.9.
    pub fn bodies_record(&mut self, record: &[u8]) -> bool {
        let inputs = || vec![Value::bytes(record)];
        self.ask(ops::ENGINE_BODIES, "the players' bodies", inputs, |e| {
            e.set_bodies(at_most(record, RECORD, "bodies")?)
        })
        .is_some()
    }

    pub fn frame(&mut self, f: &WorldFrame) -> bool {
        let inputs = || vec![Value::Bytes(format!("{f:?}").into_bytes())];
        self.ask(ops::ENGINE_FRAME, "a frame", inputs, |e| {
            for (n, what) in [(f.players.len(), "players"), (f.chat.len(), "lines of chat")] {
                if n > MANY {
                    return Err(format!("frame: {n} {what} (at most {MANY})"));
                }
            }
            e.frame(f);
            Ok(())
        })
        .is_some()
    }

    pub fn digest(&mut self, kind: u32, slot: u64) -> Option<u64> {
        let inputs = || vec![Value::U64(u64::from(kind)), Value::U64(slot)];
        self.look(ops::ENGINE_DIGEST, "a digest", inputs, |e| {
            e.digest(kind, slot).ok_or_else(|| format!("unknown digest kind {kind}"))
        })
    }

    /// The queued lines and the number dropped.
    pub fn take_log(&mut self) -> Option<(Vec<LogLine>, u64)> {
        let bytes = self.ask(ops::ENGINE_TAKE_LOG, "the log queue", Vec::new, |e| Ok(e.take_log()))?;
        let lines = log_lines(&bytes);
        if lines.is_none() {
            self.failure = "the Rust engine's log queue was malformed".into();
        }
        lines
    }

    pub fn query(&mut self, kind: u32, arg: u64) -> Option<Vec<u8>> {
        let inputs = || vec![Value::U64(u64::from(kind)), Value::U64(arg)];
        self.look(ops::ENGINE_QUERY, "a runtime query", inputs, |e| {
            e.query(kind, arg).ok_or_else(|| format!("unknown query kind {kind}"))
        })
    }

    /// Everything the engine holds, as text; empty when it cannot say.
    pub fn dump(&mut self) -> Vec<u8> {
        self.part.look(ops::ENGINE_DUMP, Vec::new, |e| Ok(e.dump())).unwrap_or_default()
    }

    /// Tests: a panic inside the engine's guard. True: it did not panic.
    pub fn selftest_panic(&mut self) -> bool {
        let nothing = |_: &mut Handle| -> Result<(), String> { panic!("vigil_rs self-test panic (expected)") };
        self.ask(ops::ENGINE_SELFTEST_PANIC, "a self-test", Vec::new, nothing).is_some()
    }
}
