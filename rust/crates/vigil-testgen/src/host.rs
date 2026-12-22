//! tools/shadow/shadow.cpp's sessions (`VigilShadow --plans`): the fixed ones (a trace, the corpus) and
//! the generated ones with what the runtime does between frames — a world change, a reset, the user's
//! marks — and a marks and history file. One session is a block of lines; `vigil-runtime-harness host`
//! and `runtime` read them.

use std::io::{self, Write};

use vigil_detection::types::WorldFrame;
use vigil_formats::config::{EngineConfig, Schema};
use vigil_formats::json::{self, Text, Value};
use vigil_formats::trace;

use crate::corpus::scenario_corpus;
use crate::generator::generated_scenario;
use crate::rng::Mt19937_64;

/// `EventKind`, by its number in a plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    WorldChange = 0,
    Reset = 1,
    Marks = 2,
}

/// Something the runtime does before a frame.
#[derive(Clone, Debug)]
pub struct Event {
    pub frame: usize,
    pub kind: EventKind,
    /// Marks: which operation, and whom.
    pub action: i32,
    pub key: Text,
    pub name: Text,
}

#[derive(Clone, Debug, Default)]
pub struct Session {
    pub name: String,
    pub frames: Vec<WorldFrame>,
    pub configs: Vec<(i64, EngineConfig)>,
    /// The marks file (empty = none).
    pub marks: Vec<u8>,
    /// The history file, when there is one.
    pub history: Option<Vec<u8>>,
    pub events: Vec<Event>,
}

/// `keysOf`: every player's key in the order they appear, with the name each had first.
pub fn keys_of(frames: &[WorldFrame]) -> Vec<(Text, Text)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for p in frames.iter().flat_map(|f| &f.players) {
        let key = if p.uuid.is_empty() { [b"name:".as_slice(), &p.name].concat() } else { p.uuid.clone() };
        if seen.insert(key.clone()) {
            out.push((key, p.name.clone()));
        }
    }
    out
}

/// `historyFor`: a history file for these players, or a broken one, or none.
fn history_for(r: &mut Mt19937_64, keys: &[(Text, Text)]) -> Option<Vec<u8>> {
    if r.draw() % 5 == 0 {
        return None;
    }
    if r.draw() % 10 == 0 {
        return Some(b"{ broken".to_vec());
    }
    const COUNTS: [f64; 7] = [0.0, 1.0, 3.0, 17.0, 2_147_483_647.0, -4.0, 2.75];
    let mut players = Value::object();
    for (k, (key, _)) in keys.iter().enumerate() {
        if r.draw() % 3 == 0 {
            continue;
        }
        let mut e = Value::object();
        e.set("name", Value::from(format!("Prior{k}").as_str()));
        e.set("sessions", Value::Number(COUNTS[r.below(7) as usize]));
        e.set("detections", Value::Number(COUNTS[r.below(7) as usize]));
        e.set("peak", Value::Number((r.draw() % 10001) as f64 / 100.0));
        e.set("lastSeen", Value::Number(1_700_000_000_000.0 + (r.draw() % 100_000_000) as f64));
        players.set(key, e);
    }
    let mut root = Value::object();
    root.set("format", Value::from(1));
    root.set("players", players);
    Some(json::write(&root, 1))
}

/// `eventsFor`.
fn events_for(r: &mut Mt19937_64, frames: &[WorldFrame], keys: &[(Text, Text)]) -> Vec<Event> {
    let mut out = Vec::new();
    if frames.len() < 4 {
        return out;
    }
    let last = frames.len() as u64 - 1;
    let at = |r: &mut Mt19937_64| (1 + r.draw() % last) as usize;
    for (odds, kind) in [(3, EventKind::WorldChange), (2, EventKind::Reset)] {
        if r.draw() % 10 < odds {
            out.push(Event { frame: at(r), kind, action: 0, key: Text::new(), name: Text::new() });
        }
    }
    if !keys.is_empty() && r.draw() % 10 < 7 {
        for _ in 0..1 + r.draw() % 5 {
            let (key, name) = &keys[r.below(keys.len() as u64) as usize];
            let frame = at(r);
            let action = (r.draw() % 18) as i32;
            let mut e = Event { frame, kind: EventKind::Marks, action, key: key.clone(), name: name.clone() };
            if action % 9 == 8 && r.draw() % 2 != 0 {
                e.name = format!("Unseen{}", r.draw() % 50).into_bytes(); // added by name, never seen
            }
            out.push(e);
        }
    }
    out.sort_by_key(|e| e.frame); // stable, as std::stable_sort
    out
}

/// `generatedSession`.
pub fn generated_session(seed: u64, i: i32, schema: &Schema) -> Session {
    let sc = generated_scenario(seed, i, schema);
    let mut r = Mt19937_64::new(
        seed.wrapping_mul(0x2545_F491_4F6C_DD1D)
            .wrapping_add((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .wrapping_add(11),
    );
    let keys = keys_of(&sc.frames);
    let history = history_for(&mut r, &keys);
    let events = events_for(&mut r, &sc.frames, &keys);
    Session { name: sc.name, frames: sc.frames, configs: sc.configs, marks: sc.marks, history, events }
}

/// `fixedSessions`: the trace (its name and bytes, when given) and the corpus.
pub fn fixed_sessions(trace_file: Option<(&str, &[u8])>) -> Result<Vec<Session>, String> {
    let mut out = Vec::new();
    if let Some((stem, bytes)) = trace_file {
        let frames = trace::read(bytes)?.frames;
        out.push(Session { name: format!("trace-{stem}"), frames, ..Session::default() });
    }
    for (name, frames) in scenario_corpus() {
        out.push(Session { name: format!("corpus-{name}"), frames, ..Session::default() });
    }
    Ok(out)
}

/// `hexOf`: "=" is an empty text ("-": an absent one).
fn hex(s: &[u8]) -> String {
    if s.is_empty() {
        return "=".into();
    }
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    s.iter().flat_map(|c| [c >> 4, c & 15]).map(|d| DIGITS[usize::from(d)] as char).collect()
}

/// One session as `VigilShadow --plans` writes it.
pub fn write_session(out: &mut impl Write, s: &Session, schema: &Schema) -> io::Result<()> {
    let absent = || "-".to_string();
    writeln!(out, "session {}", s.name)?;
    writeln!(out, "marks {}", if s.marks.is_empty() { absent() } else { hex(&s.marks) })?;
    writeln!(out, "history {}", s.history.as_deref().map_or_else(absent, hex))?;
    for (frame, c) in &s.configs {
        writeln!(out, "config {frame} {}", hex(&c.to_json(schema, -1)))?;
    }
    for e in &s.events {
        writeln!(out, "event {} {} {} {} {}", e.frame, e.kind as i32, e.action, hex(&e.key), hex(&e.name))?;
    }
    writeln!(out, "frames {}", s.frames.len())?;
    for f in &s.frames {
        out.write_all(&trace::frame_line(f))?;
        out.write_all(b"\n")?;
    }
    Ok(())
}
