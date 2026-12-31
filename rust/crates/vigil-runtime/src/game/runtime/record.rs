//! What the checks saw goes into the film of the match, as lines beside its picture.

use super::{Core, changed_settings};
use crate::clock;
use crate::match_recorder::FILM_CHAT;
use crate::names;
use crate::ui_host::{build_id, version};
use vigil_detection::rules::{Combat, Game};
use vigil_formats::body::Body;
use vigil_formats::trace::{TraceHeader, WorldFrame, frame_line_more, header_line};
use vigil_jni::jni::{Jni, Obj};

impl Core {
    /// A film has begun: the first line says what the others are.
    pub(super) fn begin_check_lines(&mut self) {
        let header = TraceHeader {
            vigil: version().as_bytes().to_vec(),
            build: build_id().as_bytes().to_vec(),
            started_epoch_ms: clock::epoch_ms(),
            note: self.server_host.clone(),
            game: match names::game() {
                Game::V1_8_9 => Vec::new(),
                other => other.version().into(),
            },
            modern_combat: self.combat.rules() == Combat::Modern,
            ..TraceHeader::default()
        };
        self.films.recorder.line(header_line(&header));
        self.trace_settings = None;
        self.extras.begin();
        self.extras_1_8_9.begin();
    }

    /// What the checks are given in this tick, while a film is written: without the chat, unless the user wants it kept.
    pub(super) fn check_line(&mut self, env: &dyn Jni, mc: Obj, frame: &mut WorldFrame, bodies: &[(i32, Body)]) {
        if !self.films.recorder.active() {
            return;
        }
        let mut more =
            if names::is_modern() { self.extras.read(env, mc, frame) } else { self.extras_1_8_9.read(env, mc, frame) };
        let (schema, config) = (self.host.schema(), self.host.config());
        more.settings = changed_settings(schema, self.trace_settings.as_ref(), config);
        if !more.settings.is_empty() || self.trace_settings.is_none() {
            self.trace_settings = Some(config.clone());
        }
        let keeps = self.on(FILM_CHAT);
        let said = if keeps { Vec::new() } else { std::mem::take(&mut frame.chat) };
        self.films.recorder.line(frame_line_more(frame, bodies, &more));
        if !keeps {
            frame.chat = said;
        }
    }
}

/// The time now, as it stands in the name of a file.
pub(super) fn stamp() -> String {
    let t = clock::local_time(clock::time_now());
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.year + 1900, t.mon + 1, t.mday, t.hour, t.min, t.sec)
}
