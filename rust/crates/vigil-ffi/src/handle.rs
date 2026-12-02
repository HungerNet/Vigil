//! The engine behind one ABI handle (safe code only; `abi.rs` turns C arguments into these calls).
//!
//! A handle plays one of two roles (P5_PLAN.md §3.1), decided by the host:
//!
//! * **shadow** (P4, and the C++ fallback mode of P5; unused by the host since the C++ engine was
//!   removed, kept in ABI 2): the engine has no file of its own — its marks come from documents and
//!   are never saved, its history comes from bytes and is never flushed, it has no journal
//!   directory and no log sink. It cannot write any of the user's files.
//! * **primary** (P5; what the host uses): [`Handle::set_paths`] makes it the only writer of the marks
//!   file, the cross-session history and the session journal, and queues its "detections" log
//!   messages for the host, which writes them with its own `core/log` ([`Handle::take_log`]). The
//!   host reads its state through the view ([`Handle::view`], `vigil_detection::view`) and pushes the
//!   marks the user edits in the C++ UI ([`Handle::set_user_marks`]).

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

use vigil_detection::digest;
use vigil_detection::engine::Engine;
use vigil_detection::evidence::Text;
use vigil_detection::marks::Marks;
use vigil_detection::parity::{Out, dump_engine};
use vigil_detection::sinks::LogSink;
use vigil_detection::view::{ViewSender, ViewStats, decode_marks};
use vigil_formats::config::EngineConfig;
use vigil_formats::marks::MarksFile;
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

#[derive(Debug, Default)]
pub struct Handle {
    engine: Engine,
    view: ViewSender,
    log: Option<LogQueue>,
}

impl Handle {
    pub fn new() -> Handle {
        Handle { engine: Engine::new(), view: ViewSender::new(), log: None }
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
        if !self.engine.set_config(&config) {
            return Err("configuration does not fit the engine's schema".into());
        }
        Ok(())
    }

    /// Shadow role: the user's marks as a format-2 marks document (what `Marks::save` writes). They
    /// are loaded without a path, so nothing is ever written back.
    pub fn set_marks(&mut self, document: &[u8]) -> Result<(), String> {
        let file = MarksFile::parse(document);
        if file.read_only {
            return Err(format!("marks document refused: {}", file.load_note.unwrap_or("read-only")));
        }
        self.engine.set_marks(Marks::load(&file));
        Ok(())
    }

    /// Shadow role: the history file's bytes as the C++ engine read them (`None`: there was no file).
    pub fn load_history(&mut self, bytes: Option<&[u8]>) {
        self.engine.load_history(bytes);
    }

    /// Primary role: this engine becomes the writer of the user's files. Loads the history and the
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

    /// Primary role: the marks after an edit in the C++ UI (`view::decode_marks`); saved as any
    /// change is.
    pub fn set_user_marks(&mut self, bytes: &[u8]) -> Result<(), String> {
        let marks = decode_marks(bytes)?;
        self.engine.marks_mut().replace_from_user(marks);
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

    /// The view update since the last one (`full`: everything).
    pub fn view(&mut self, full: bool) -> Vec<u8> {
        self.view.update(&self.engine, full)
    }

    pub fn view_stats(&self) -> ViewStats {
        self.view.stats()
    }

    /// The queued log messages: `u64` dropped count, `u32` count, then each as channel and message
    /// (`u32` length + bytes). Empty (dropped 0, count 0) for a shadow engine.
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
