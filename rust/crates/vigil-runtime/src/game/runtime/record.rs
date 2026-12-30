//! Recordings of what the game shows: the ones asked for, and the matches that are recorded by themselves.

use super::super::film_recorder::wait_for;
use super::{Core, logf};
use crate::clock;
use crate::match_recorder::{self, Order};
use crate::ui_host::{build_id, version};
use std::path::Path;
use std::sync::mpsc::{TryRecvError, channel};
use std::thread::JoinHandle;
use vigil_detection::rules::{Combat, Game};
use vigil_formats::storage;
use vigil_formats::trace::TraceHeader;

impl Core {
    /// Records the match that is going on, if that is wanted.
    pub(super) fn record_matches(&mut self, now: f64) {
        if !crate::names::is_modern() {
            return;
        }
        let state = self.host.query_state();
        let of = state.in_match.then_some(state.match_count);
        match self.recorder.follow(self.on(match_recorder::SETTING), of, self.trace.active(), now) {
            Some(Order::Start) => {
                let room = self.settings.get_number(match_recorder::ROOM, match_recorder::USUAL_ROOM);
                let (own, chosen) = (self.data_dir.join(storage::CHECKS.1), self.chosen(storage::CHECKS));
                if chosen.trim().is_empty() {
                    match_recorder::make_room(&own, (room as u64) << 20);
                } else {
                    let data = self.data_dir.clone();
                    let tidy = move || {
                        let folders = storage::places(&data, &chosen, storage::CHECKS.1);
                        folders.iter().for_each(|f| match_recorder::make_room(f, (room as u64) << 20));
                    };
                    let _ = std::thread::Builder::new().name("vigil-make-room".into()).spawn(tidy);
                }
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

    /// A recording is written in Vigil's own folder, where the disk never sleeps, and goes to the user's when it is whole.
    pub(super) fn move_traces(&mut self) {
        if self.trace_to_move.is_some() && !self.trace.active() {
            self.move_the_trace();
        }
        let last = &mut self.last_trace_path;
        self.trace_moves.retain(|moved| match moved.try_recv() {
            Ok(to) => {
                if Path::new(last).file_name() == to.file_name() {
                    *last = to.to_string_lossy().into_owned();
                }
                false
            }
            Err(e) => e == TryRecvError::Empty,
        });
    }

    fn move_the_trace(&mut self) -> Option<JoinHandle<()>> {
        let file = self.trace_to_move.take()?;
        let (data, chosen) = (self.data_dir.clone(), self.chosen(storage::CHECKS));
        let (tell, moved) = channel();
        self.trace_moves.push(moved);
        let work = move || {
            let (folder, found) = storage::place(&data, &chosen, storage::CHECKS.1);
            match found.then(|| storage::move_to(&file, &folder)) {
                Some(Ok(to)) => {
                    logf(b"runtime", format!("the recording is in {}", to.display()));
                    let _ = tell.send(to);
                }
                Some(Err(why)) => logf(b"runtime", format!("the recording stays in {}: {why}", file.display())),
                None => logf(
                    b"runtime",
                    format!("the chosen folder was not found; the recording stays in {}", file.display()),
                ),
            }
        };
        std::thread::Builder::new().name("vigil-move".into()).spawn(work).ok()
    }

    /// The game closes, and waits for that.
    pub(super) fn finish_traces(&mut self) {
        // (What is only half there when it has to stop is still whole here.)
        if let Some(thread) = self.move_the_trace() {
            wait_for(thread);
        }
    }

    pub(super) fn record_to(&mut self, name: &str) -> bool {
        let minutes = self.settings.get_number(match_recorder::MINUTES, match_recorder::USUAL_MINUTES);
        let size = self.settings.get_number(match_recorder::SIZE, match_recorder::USUAL_SIZE);
        let (most_frames, most_bytes) = ((minutes * 60.0 * 20.0) as i32, (size as u64) << 20);
        let path = self.data_dir.join(storage::CHECKS.1).join(name);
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
        self.trace_to_move = (!self.chosen(storage::CHECKS).trim().is_empty()).then(|| path.clone().into());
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
