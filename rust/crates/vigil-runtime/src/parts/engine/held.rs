//! The engine as the runtime holds it, with what goes with it: its message, its lines for the log, its files.
//!
//! The host ([`Handle::set_paths`]) makes the engine the only writer of the marks file, the
//! cross-session history and the session journal, and takes its "detections" log messages from a
//! queue ([`Handle::take_log`]) to write them with its own `core/log`. The runtime reads the engine
//! through the queries ([`Handle::query`], ABI 7) and the Rust interface reads it directly (ABI 5).
//!
//! ABI 8 (RUST_PLAN.md P7D completion, P7D_COMPLETION_PLAN.md §3.1): the C++ view and its feed
//! (`vigil_detection::view`), the marks the C++ UI used to push whole, and the P4 shadow role (marks and
//! history given as documents) were removed. Two functions for the offline host harness were added: one
//! marks edit applied by the interface's own code ([`Handle::edit_marks`]) and the parity readouts the
//! harness used to take from the C++ engine model ([`Handle::parity`]).

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

use vigil_app::state::{MarkEdit, apply_edits};
use vigil_detection::digest;
use vigil_detection::engine::Engine;
use vigil_detection::evidence::Text;
use vigil_detection::marks::MarkKind;
use vigil_detection::parity::{Out, RecordsText, dump_engine, engine_line, records_text, summary_line};
use vigil_detection::rules::Rules;
use vigil_detection::sinks::LogSink;
use vigil_formats::config::EngineConfig;
use vigil_formats::json::Value;
use vigil_formats::trace::WorldFrame;

/// At most this many log messages wait for the host; older ones are dropped (and counted) — a host
/// that stops taking them must not make the engine grow without bound.
pub const MAX_QUEUED_LOG_LINES: usize = 10_000;

#[derive(Debug, Default)]
struct Queued {
    lines: VecDeque<(String, Text)>,
    dropped: u64,
}

/// The log sink of a primary engine: messages wait here until the host takes them.
#[derive(Clone, Debug, Default)]
pub struct LogQueue(Arc<Mutex<Queued>>);

impl LogSink for LogQueue {
    fn write(&mut self, channel: &str, message: &[u8]) {
        let mut q = self.0.lock().unwrap_or_else(|e| e.into_inner());
        q.lines.push_back((channel.to_string(), message.to_vec()));
        while q.lines.len() > MAX_QUEUED_LOG_LINES {
            q.lines.pop_front();
            q.dropped += 1;
        }
    }
}

impl LogQueue {
    /// The queued messages and how many were dropped since the last call, emptied.
    pub fn take(&self) -> (Vec<(String, Text)>, u64) {
        let mut q = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let dropped = std::mem::take(&mut q.dropped);
        (q.lines.drain(..).collect(), dropped)
    }
}

/// ABI 7 query kinds (P7D_PLAN.md §3.1).
///
/// `QUERY_STATE` (the argument is ignored): `u64` alert sequence, `u64` match count, `f64` match start,
/// `f64` last frame time, `u8` in match, `u8` marks read-only, text marks load note.
pub const QUERY_STATE: u32 = 1;
/// `QUERY_ALERTS` (argument: a sequence): the alerts after it, oldest first — `u32` count, then each:
/// `u64` seq, text player key, text name, `i32` check, text check name ("Check" out of range), `f32`
/// confidence, `u32` n + n texts reasons, `u8` confirmed, `u8` watched (the player's marks now).
pub const QUERY_ALERTS: u32 = 2;
/// `QUERY_PLAYERS` (the argument is ignored): every session record in session order — `u32` count, then
/// each: text key, text name, `i32` entity id, `u8` present, `u8` local, `u8` participant, `u8` in this
/// game, `f32` suspicion, `f32` peak suspicion, `i32` scenes seen, `i32` prior detections, `u8` watched,
/// `u8` confirmed, `u8` exempt, text the mark's first reason.
pub const QUERY_PLAYERS: u32 = 3;

/// A little-endian record being written (the query encoding).
#[derive(Debug, Default)]
pub struct Record(pub Vec<u8>);

impl Record {
    pub fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    pub fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    pub fn flag(&mut self, v: bool) {
        self.0.push(u8::from(v));
    }
    pub fn text(&mut self, s: &[u8]) {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s);
    }
}

/// ABI 8 marks edit operations (`vigil_rs_engine_edit_marks`; P7D_COMPLETION_PLAN.md §3.1): the
/// interface's [`MarkEdit`]s, one per record.
pub const EDIT_WATCH: u32 = 1;
pub const EDIT_CONFIRM: u32 = 2;
pub const EDIT_UNCONFIRM: u32 = 3;
pub const EDIT_EXEMPT: u32 = 4;
pub const EDIT_NOTE: u32 = 5;
pub const EDIT_REASONS: u32 = 6;
pub const EDIT_REMOVE: u32 = 7;
pub const EDIT_ADD_BY_NAME: u32 = 8;

/// Parity readouts: `PARITY_SUMMARY` — `summary_line(engine, arg)`, the
/// generated runs' summary line; `PARITY_RECORDS` — `i32` captured, `i32` round-trip failures, text
/// profiles, `i32` with history, text prior (`parity::records_text`); `PARITY_ENGINE` — the dump's first
/// line (`parity::engine_line`: the engine's flags, `recording` among them), cheap enough for every frame.
pub const PARITY_SUMMARY: u32 = 1;
pub const PARITY_RECORDS: u32 = 2;
pub const PARITY_ENGINE: u32 = 3;

/// Reads a little-endian record (the encoding of [`Record`]); every read refuses a short record.
#[derive(Debug)]
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.b.len()).ok_or("marks edit: the record is too short")?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, String> {
        let mut a = [0u8; 4];
        a.copy_from_slice(self.take(4)?);
        Ok(u32::from_le_bytes(a))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn text(&mut self) -> Result<Text, String> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }
}

/// A marks edit record: `u32` op, text key, text name, `u8` on, `u32` n + n texts reasons, `f32`
/// confidence, text note, `u32` kind (0 watch, 1 confirm, 2 exempt), text known key. Every field is
/// present whatever the op; trailing bytes are refused.
pub fn decode_edit(record: &[u8]) -> Result<MarkEdit, String> {
    let mut r = Reader { b: record, at: 0 };
    let op = r.u32()?;
    let key = r.text()?;
    let name = r.text()?;
    let on = r.u8()? != 0;
    let n = r.u32()? as usize;
    if n > 1024 {
        return Err(format!("marks edit: {n} reasons"));
    }
    let mut reasons = Vec::with_capacity(n);
    for _ in 0..n {
        reasons.push(r.text()?);
    }
    let confidence = r.f32()?;
    let note = r.text()?;
    let kind = match r.u32()? {
        0 => MarkKind::Watch,
        1 => MarkKind::Confirm,
        2 => MarkKind::Exempt,
        k => return Err(format!("marks edit: unknown kind {k}")),
    };
    let known_key = r.text()?;
    if r.at != record.len() {
        return Err("marks edit: trailing bytes".into());
    }
    Ok(match op {
        EDIT_WATCH => MarkEdit::Watch { key, name, on },
        EDIT_CONFIRM => MarkEdit::Confirm { key, name, reasons, confidence },
        EDIT_UNCONFIRM => MarkEdit::Unconfirm { key },
        EDIT_EXEMPT => MarkEdit::Exempt { key, name, on },
        EDIT_NOTE => MarkEdit::Note { key, note },
        EDIT_REASONS => MarkEdit::Reasons { key, reasons },
        EDIT_REMOVE => MarkEdit::Remove { key },
        EDIT_ADD_BY_NAME => MarkEdit::AddByName { name, kind, known_key },
        _ => return Err(format!("marks edit: unknown op {op}")),
    })
}

#[derive(Debug, Default)]
pub struct Handle {
    engine: Engine,
    log: Option<LogQueue>,
}

impl Handle {
    pub fn new() -> Handle {
        Handle { engine: Engine::new(), log: None }
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// The engine, for the user's marks edits the Rust interface made in a frame (ABI 5).
    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    /// The C++ engine's schema document (`schemaToJson`, indent 2) must be this engine's, byte for
    /// byte: otherwise the two builds declare different engines and comparing them means nothing.
    pub fn check_schema(&self, document: &[u8]) -> Result<(), String> {
        let ours = self.engine.schema().to_json();
        if ours == document {
            return Ok(());
        }
        let at = ours.iter().zip(document).position(|(a, b)| a != b).unwrap_or(ours.len().min(document.len()));
        Err(format!(
            "the C++ and Rust engines declare different parameters (schema documents differ at byte {at}: {} vs {} bytes)",
            document.len(),
            ours.len()
        ))
    }

    /// A `vigil-engine-config` document (`configToJson`), parsed against this engine's schema. A
    /// document that names a parameter the schema does not declare, or leaves one out, is refused:
    /// the C++ host always writes all of them.
    pub fn set_config(&mut self, document: &[u8]) -> Result<(), String> {
        let (config, report) = EngineConfig::from_json(document, self.engine.schema())?;
        if !report.unknown.is_empty() || !report.missing.is_empty() {
            return Err(format!(
                "configuration document does not match the schema ({} unknown, {} missing parameters)",
                report.unknown.len(),
                report.missing.len()
            ));
        }
        let document = vigil_formats::json::parse(document).map_err(|e| e.0.to_string())?;
        // The version that is played: only another one than 1.8.9 is named.
        let rules = Rules::from_value(document.get("rules"))?;
        // Only a comparison with the C++ engine names it, to switch it off.
        let careful = document.get("careful") != &Value::Bool(false);
        if !self.engine.set_config(&config) {
            return Err("configuration does not fit the engine's schema".into());
        }
        self.engine.set_rules(rules);
        self.engine.set_careful(careful);
        Ok(())
    }

    /// This engine becomes the writer of the user's files. Loads the history and the
    /// marks from their files (as the C++ engine's `setHistoryPath` / `setMarksPath` do), takes the
    /// journal directory, and queues its log messages for the host from now on.
    pub fn set_paths(&mut self, history: &Path, marks: &Path, journal: &Path) {
        self.engine.set_history_path(history);
        self.engine.set_marks_path(marks);
        self.engine.set_journal_directory(journal);
        let queue = LogQueue::default();
        self.engine.set_log(Some(Box::new(queue.clone())));
        self.log = Some(queue);
    }

    /// ABI 8: one of the user's marks edits ([`decode_edit`]), applied exactly as the Rust interface
    /// applies the edits of a frame (`vigil_app::state::apply_edits`) and saved as any change is.
    pub fn edit_marks(&mut self, record: &[u8]) -> Result<(), String> {
        let edit = decode_edit(record)?;
        apply_edits(&mut self.engine, vec![edit]);
        Ok(())
    }

    pub fn flush_history(&mut self) {
        self.engine.flush_history();
    }

    pub fn reset_session(&mut self, now_ms: f64) {
        self.engine.reset_session(now_ms);
    }

    pub fn world_changed(&mut self) {
        self.engine.on_world_changed();
    }

    /// The bodies of the next frame's players (`vigil_detection::body`).
    pub fn set_bodies(&mut self, record: &[u8]) -> Result<(), String> {
        self.engine.set_bodies(vigil_detection::body::decode(record)?);
        Ok(())
    }

    pub fn frame(&mut self, frame: &WorldFrame) {
        self.engine.on_frame(frame);
    }

    pub fn digest(&self, kind: u32, slot: u64) -> Option<u64> {
        digest::of(&self.engine, kind, slot)
    }

    /// The full state in the `VigilParity` format (for a difference report).
    pub fn dump(&self) -> Vec<u8> {
        let mut o = Out::default();
        dump_engine(&self.engine, &mut o);
        o.s
    }

    /// ABI 8: a parity readout ([`PARITY_SUMMARY`], [`PARITY_RECORDS`]); `None` for an unknown kind.
    pub fn parity(&self, kind: u32, arg: &[u8]) -> Option<Vec<u8>> {
        match kind {
            PARITY_SUMMARY => Some(summary_line(&self.engine, arg)),
            PARITY_RECORDS => {
                let RecordsText { profiles, captured, round_trip_failures, prior, with_history } =
                    records_text(&self.engine);
                let mut b = Record::default();
                b.i32(captured);
                b.i32(round_trip_failures);
                b.text(&profiles);
                b.i32(with_history);
                b.text(&prior);
                Some(b.0)
            }
            PARITY_ENGINE => {
                let mut o = Out::default();
                engine_line(&self.engine, &mut o);
                Some(o.s)
            }
            _ => None,
        }
    }

    /// ABI 7 (P7D_PLAN.md §3.1): what the runtime reads of the engine, as a record (little-endian; text
    /// as `u32` length + bytes); `None` for an unknown kind. See [`QUERY_STATE`], [`QUERY_ALERTS`],
    /// [`QUERY_PLAYERS`] for the fields.
    pub fn query(&self, kind: u32, arg: u64) -> Option<Vec<u8>> {
        let e = &self.engine;
        let mut b = Record::default();
        match kind {
            QUERY_STATE => {
                let m = e.match_tracker();
                b.u64(e.alert_seq());
                b.u64(m.match_count());
                b.f64(m.match_started_ms());
                b.f64(e.last_time_ms());
                b.flag(m.in_match());
                b.flag(e.marks().read_only());
                b.text(e.marks().load_note());
            }
            QUERY_ALERTS => {
                let alerts: Vec<_> = e.alerts().iter().filter(|a| a.seq > arg).collect();
                b.u32(alerts.len() as u32);
                for a in alerts {
                    b.u64(a.seq);
                    b.text(&a.player_key);
                    b.text(&a.name);
                    b.i32(a.check);
                    // `checks[a.check]->name()`, or "Check" out of range (Runtime::dispatchAlerts).
                    let name =
                        usize::try_from(a.check).ok().and_then(|i| e.checks().get(i)).map_or("Check", |c| c.base.name);
                    b.text(name.as_bytes());
                    b.f32(a.confidence);
                    b.u32(a.reasons.len() as u32);
                    for r in &a.reasons {
                        b.text(r);
                    }
                    b.flag(e.marks().confirmed(&a.player_key));
                    b.flag(e.marks().watched(&a.player_key));
                }
            }
            QUERY_PLAYERS => {
                let players = e.session().players();
                b.u32(players.len() as u32);
                for r in players {
                    b.text(&r.key);
                    b.text(&r.name);
                    b.i32(r.entity_id);
                    b.flag(r.present);
                    b.flag(r.local);
                    b.flag(r.participant);
                    b.flag(e.in_this_game(r));
                    b.f32(r.suspicion);
                    b.f32(r.peak_suspicion);
                    b.i32(r.scenes_seen);
                    b.i32(r.prior_detections);
                    let marks = e.marks();
                    b.flag(marks.watched(&r.key));
                    b.flag(marks.confirmed(&r.key));
                    b.flag(marks.exempt(&r.key));
                    // The mark's first reason ("" without a mark or reasons): the briefing's
                    // "Confirmed by you · <reason>".
                    b.text(marks.find(&r.key).and_then(|m| m.reasons.first()).map_or(&[][..], |s| s.as_slice()));
                }
            }
            _ => return None,
        }
        Some(b.0)
    }

    /// The queued log messages: `u64` dropped count, `u32` count, then each as channel and message
    /// (`u32` length + bytes). Empty (dropped 0, count 0) before [`Handle::set_paths`].
    pub fn take_log(&mut self) -> Vec<u8> {
        let (lines, dropped) = self.log.as_ref().map(LogQueue::take).unwrap_or_default();
        let mut b = Vec::new();
        b.extend_from_slice(&dropped.to_le_bytes());
        b.extend_from_slice(&(lines.len() as u32).to_le_bytes());
        for (channel, message) in &lines {
            b.extend_from_slice(&(channel.len() as u32).to_le_bytes());
            b.extend_from_slice(channel.as_bytes());
            b.extend_from_slice(&(message.len() as u32).to_le_bytes());
            b.extend_from_slice(message);
        }
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host that stops taking the lines does not make the engine grow.
    #[test]
    fn the_queue_of_lines_is_bounded() {
        let mut q = LogQueue::default();
        for i in 0..MAX_QUEUED_LOG_LINES + 25 {
            q.write("detections", format!("line {i}").as_bytes());
        }
        let (lines, dropped) = q.take();
        assert_eq!((lines.len(), dropped), (MAX_QUEUED_LOG_LINES, 25));
        assert_eq!(lines[0].1, b"line 25", "the oldest are gone");
        assert_eq!(q.take(), (Vec::new(), 0), "taken once");
    }
}
