//! Recordings of what the game shows: the ones asked for, and the matches that are recorded by themselves.

use super::{Core, logf};
use crate::clock;
use crate::match_recorder::{self, Order};
use crate::ui_host::{build_id, version};
use vigil_detection::rules::{Combat, Game};
use vigil_formats::trace::TraceHeader;

impl Core {
    /// Records the match that is going on, if that is wanted.
    pub(super) fn record_matches(&mut self, now: f64) {
        if !crate::names::is_modern() {
            return;
        }
        let in_match = self.host.query_state().in_match;
        match self.recorder.follow(self.on(match_recorder::SETTING), in_match, self.trace.active(), now) {
            Some(Order::Start) => {
                let room = self.settings.get_number(match_recorder::ROOM, match_recorder::USUAL_ROOM);
                match_recorder::make_room(&self.data_dir.join("traces"), (room as u64) << 20);
                self.record_to(&match_recorder::name(&stamp()));
            }
            Some(Order::Stop) => self.stop_recording("the match is over"),
            None => {}
        }
    }

    pub(super) fn stop_recording(&mut self, why: &str) {
        if self.trace.active() {
            self.trace.stop(why);
            let (f, b) = (self.trace.frames(), self.trace.bytes());
            logf(b"runtime", format!("trace recording stopped: {f} frames, {b} bytes"));
        }
    }

    pub(super) fn record_to(&mut self, name: &str) -> bool {
        let minutes = self.settings.get_number(match_recorder::MINUTES, match_recorder::USUAL_MINUTES);
        let size = self.settings.get_number(match_recorder::SIZE, match_recorder::USUAL_SIZE);
        let (most_frames, most_bytes) = ((minutes * 60.0 * 20.0) as i32, (size as u64) << 20);
        let path = self.data_dir.join("traces").join(name);
        let path = path.to_string_lossy().into_owned();
        let header = TraceHeader {
            vigil: version().as_bytes().to_vec(),
            build: build_id().as_bytes().to_vec(),
            started_epoch_ms: clock::epoch_ms(),
            note: self.server_host.clone(),
            game: match crate::names::game() {
                Game::V1_8_9 => Vec::new(),
                other => other.version().into(),
            },
            modern_combat: self.combat.rules() == Combat::Modern,
            ..TraceHeader::default()
        };
        if !self.trace.start_with(&path, &header, most_frames, most_bytes) {
            logf(b"runtime", format!("trace recording could not start: {path}"));
            return false;
        }
        logf(b"runtime", format!("trace recording started: {path}"));
        self.last_trace_path = path;
        self.trace_settings = None;
        self.extras.begin();
        self.extras_1_8_9.begin();
        true
    }
}

/// The time now, as it stands in the name of a file.
pub(super) fn stamp() -> String {
    let t = clock::local_time(clock::time_now());
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.year + 1900, t.mon + 1, t.mday, t.hour, t.min, t.sec)
}
