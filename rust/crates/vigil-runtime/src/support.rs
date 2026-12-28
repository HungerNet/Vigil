//! The runtime's engine-side helpers from `src/detection`: `SettingsSync` and
//! `TraceWriter`, the diagnostic recording of world frames.

use crate::registry::{SettingType, Settings, file_appended, file_replaced};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use vigil_formats::body::Body;
use vigil_formats::config::{EngineConfig, Schema};
use vigil_formats::trace::{More, Setting, TraceHeader, WorldFrame, frame_line_more, header_line};

/// `configFromSettings`: the schema's defaults, then every non-text setting the schema declares.
pub fn config_from_settings(registry: &Settings, schema: &Schema) -> EngineConfig {
    let mut config = EngineConfig::defaults(schema);
    for s in registry.all() {
        if s.kind == SettingType::Text {
            continue;
        }
        if let Some(id) = schema.find(s.key.as_bytes()) {
            config.values[id] = s.value;
        }
    }
    config
}

/// `SettingsSync`: a fresh configuration when the registry or the schema changed.
#[derive(Debug, Default)]
pub struct SettingsSync {
    revision: u64,
    schema: usize,
}

impl SettingsSync {
    pub fn sync(&mut self, schema: &Schema, registry: &Settings) -> Option<EngineConfig> {
        let id = std::ptr::from_ref(schema) as usize;
        if registry.revision() == self.revision && id == self.schema {
            return None;
        }
        let config = config_from_settings(registry, schema);
        self.revision = registry.revision();
        self.schema = id;
        Some(config)
    }
}

/// What a recording has to say of the engine's settings: those that are not as in `before`, or not the default if there is no before.
pub fn changed_settings(schema: &Schema, before: Option<&EngineConfig>, now: &EngineConfig) -> Vec<Setting> {
    let was = |i: usize| before.map_or(schema.params[i].default, |c| c.values[i]);
    let changed = |(i, v): (usize, &f64)| (was(i) != *v).then(|| (schema.params[i].key.clone(), *v));
    now.values.iter().enumerate().filter_map(changed).collect()
}

/// `TraceWriter`.
#[derive(Debug, Default)]
pub struct TraceWriter {
    out: Option<File>,
    path: String,
    stop_reason: String,
    bytes: u64,
    max_bytes: u64,
    frames: i32,
    max_frames: i32,
}

impl TraceWriter {
    pub const DEFAULT_MAX_BYTES: u64 = 128 * 1024 * 1024;
    /// 45 minutes of client ticks.
    pub const DEFAULT_MAX_FRAMES: i32 = 20 * 60 * 45;

    pub fn start(&mut self, path: &str, header: &TraceHeader) -> bool {
        self.start_with(path, header, Self::DEFAULT_MAX_FRAMES, Self::DEFAULT_MAX_BYTES)
    }

    /// With limits of its own.
    pub fn start_with(&mut self, path: &str, header: &TraceHeader, max_frames: i32, max_bytes: u64) -> bool {
        self.stop("stopped");
        if let Some(parent) = Path::new(path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let Ok(mut out) = File::create(path) else { return false };
        self.path = path.to_owned();
        self.max_bytes = max_bytes;
        self.max_frames = max_frames;
        self.bytes = 0;
        self.frames = 0;
        self.stop_reason.clear();
        let mut h = header_line(header);
        h.push(b'\n');
        let _ = out.write_all(&h);
        file_replaced(path.as_bytes(), &h);
        self.bytes += h.len() as u64;
        self.out = Some(out);
        true
    }

    /// `bodies` by the entities' numbers; none in 1.8.9, and nothing `more`.
    pub fn write(&mut self, f: &WorldFrame, bodies: &[(i32, Body)], more: &More) {
        let Some(out) = self.out.as_mut() else { return };
        let mut line = frame_line_more(f, bodies, more);
        line.push(b'\n');
        if out.write_all(&line).is_err() {
            self.stop("the file could not be written: is the disk full?");
            return;
        }
        file_appended(self.path.as_bytes(), &line);
        self.bytes += line.len() as u64;
        self.frames += 1;
        if self.bytes >= self.max_bytes {
            self.stop("size limit reached");
        } else if self.frames >= self.max_frames {
            self.stop("time limit reached");
        }
    }

    pub fn stop(&mut self, reason: &str) {
        let Some(mut out) = self.out.take() else { return };
        let _ = out.flush();
        self.stop_reason = reason.to_owned();
    }

    pub fn active(&self) -> bool {
        self.out.is_some()
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn frames(&self) -> i32 {
        self.frames
    }
    pub fn stop_reason(&self) -> &str {
        &self.stop_reason
    }
}
