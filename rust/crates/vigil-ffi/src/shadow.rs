//! The engine behind one ABI handle (safe code only; `abi.rs` turns C arguments into these calls).
//!
//! A shadow engine has no file of its own (P4_PLAN.md §1.2 A4): its marks come from documents and
//! are never saved, its history comes from bytes and is never flushed, it has no journal directory
//! and no log sink. It cannot write any of the user's files.

use vigil_detection::digest;
use vigil_detection::engine::Engine;
use vigil_detection::marks::Marks;
use vigil_detection::parity::{Out, dump_engine};
use vigil_formats::config::EngineConfig;
use vigil_formats::marks::MarksFile;
use vigil_formats::trace::WorldFrame;

#[derive(Debug, Default)]
pub struct Shadow {
    engine: Engine,
}

impl Shadow {
    pub fn new() -> Shadow {
        Shadow { engine: Engine::new() }
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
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

    /// The user's marks as a format-2 marks document (what `Marks::save` writes). They are loaded
    /// without a path, so nothing is ever written back.
    pub fn set_marks(&mut self, document: &[u8]) -> Result<(), String> {
        let file = MarksFile::parse(document);
        if file.read_only {
            return Err(format!("marks document refused: {}", file.load_note.unwrap_or("read-only")));
        }
        self.engine.set_marks(Marks::load(&file));
        Ok(())
    }

    /// The history file's bytes as the C++ engine read them (`None`: there was no file).
    pub fn load_history(&mut self, bytes: Option<&[u8]>) {
        self.engine.load_history(bytes);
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
}
