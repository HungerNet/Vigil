//! `src/detection/replay.cpp`: an engine's state reduced to an outcome, and replaying frames.

use std::collections::BTreeMap;

use vigil_formats::outcome::{Outcome, PlayerOutcome};
use vigil_formats::trace::Trace;

use crate::engine::Engine;
use crate::evidence::Text;
use crate::rules::{Combat, Game, Rules};
use crate::types::WorldFrame;

/// `summarize`: per player, keyed by name. Of several records with one name the last keeps it; the others get their record's key beside it.
pub fn summarize(engine: &Engine, frames: i32) -> Outcome {
    let mut o = Outcome { frames, ..Outcome::default() };
    let checks = engine.checks();
    let mut named: BTreeMap<Text, Text> = BTreeMap::new();
    for r in engine.session().players() {
        let mut p = PlayerOutcome {
            name: r.name.clone(),
            suspicion: r.suspicion,
            peak: r.peak_suspicion,
            ..Default::default()
        };
        for (i, cr) in r.checks.iter().enumerate().take(checks.len()) {
            let id = checks[i].base.id.as_bytes().to_vec();
            if cr.evidence != 0 {
                p.evidence.insert(id.clone(), cr.evidence);
            }
            if cr.detections != 0 {
                p.detections.insert(id, cr.detections);
            }
        }
        if let (Some(key), Some(mut other)) = (named.insert(r.name.clone(), r.key.clone()), o.players.remove(&r.name)) {
            other.name = [r.name.as_slice(), b" (", &key, b")"].concat();
            o.players.insert(other.name.clone(), other);
        }
        o.players.insert(r.name.clone(), p);
    }
    o
}

/// `replayFrames`: a fresh session from the first frame's time, every frame, the outcome.
pub fn replay_frames(engine: &mut Engine, frames: &[WorldFrame]) -> Outcome {
    if let Some(first) = frames.first() {
        engine.reset_session(first.time_ms);
    }
    for f in frames {
        engine.on_frame(f);
    }
    summarize(engine, frames.len() as i32)
}

/// A trace file, in the version of Minecraft that it was recorded in.
pub fn replay_trace(engine: &mut Engine, trace: &Trace, trial_alerts: bool) -> Result<Outcome, String> {
    let game = match trace.header.game.as_slice() {
        [] => Game::default(),
        version => {
            Game::of_version(version).ok_or("recorded in a version of Minecraft that this Vigil does not know")?
        }
    };
    let combat = if trace.header.modern_combat { Combat::Modern } else { Combat::OneEight };
    engine.set_rules(Rules { game, trial_alerts, combat });
    if let Some(first) = trace.frames.first() {
        engine.reset_session(first.time_ms);
    }
    for (i, f) in trace.frames.iter().enumerate() {
        engine.set_bodies(trace.bodies_of(i).to_vec());
        engine.on_frame(f);
    }
    Ok(summarize(engine, trace.frames.len() as i32))
}
