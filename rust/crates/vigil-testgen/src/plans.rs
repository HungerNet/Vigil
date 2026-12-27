//! The plans vigil-parity replays. Every plan is a folder with `plan.jsonl` — a header line, then one run per line — and the files
//! its runs name:
//!
//! * [`corpus`]: every corpus scenario under every configuration — the defaults, the Sensitivity presets, changes made while a
//!   session runs, and every engine parameter moved up and down on its own;
//! * [`generated`]: generated scenarios, with a history file and journal or history switches for the persistence sinks;
//! * [`marks`]: random action scripts over every operation of the user's marks.
//!
//! A configuration snapshot is written as its differences from the schema's defaults, with the frame
//! before which it reaches the engine (-1 = before the session starts).

use std::path::Path;

use vigil_detection::engine::Engine;
use vigil_detection::rules::Game;
use vigil_formats::config::{EngineConfig, ParamType, Schema};
use vigil_formats::json::{self, Text, Value};
use vigil_formats::trace::{self, TraceHeader, WorldFrame};

use crate::corpus::scenario_corpus;
use crate::generator::{generated_scenario, toggled};
use crate::host::keys_of;
use crate::registry::Registry;
use crate::rng::Mt19937_64;

type Result<T> = std::result::Result<T, String>;

fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let p = dir.join(name);
    let folder = p.parent().expect("a file in a folder");
    std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    std::fs::write(&p, bytes).map_err(|e| format!("cannot write {}: {e}", p.display()))
}

/// `traceText`.
fn trace_text(note: &str, frames: &[WorldFrame]) -> Vec<u8> {
    let header = TraceHeader {
        vigil: b"parity".to_vec(),
        build: b"synthetic".to_vec(),
        note: note.as_bytes().to_vec(),
        ..TraceHeader::default()
    };
    let mut text = trace::header_line(&header);
    text.push(b'\n');
    for f in frames {
        text.extend(trace::frame_line(f));
        text.push(b'\n');
    }
    text
}

fn object<const N: usize>(members: [(&str, Value); N]) -> Value {
    let mut o = Value::object();
    for (k, v) in members {
        o.set(k, v);
    }
    o
}

/// One plan: its lines so far.
struct Plan(Vec<u8>);

impl Plan {
    fn new(kind: &str) -> (Plan, Value) {
        (Plan(Vec::new()), object([("kind", Value::from(kind)), ("format", Value::from(1))]))
    }
    fn line(&mut self, v: &Value) {
        self.0.extend(json::write(v, -1));
        self.0.push(b'\n');
    }
}

/// `configDiff`, with the frame it belongs to.
fn snapshot(frame: i64, c: &EngineConfig, schema: &Schema) -> Value {
    let mut values = Value::object();
    for (p, &v) in schema.params.iter().zip(&c.values) {
        if v.to_bits() != p.default.to_bits() {
            values.set(&p.key, if p.ty == ParamType::Bool { Value::Bool(v != 0.0) } else { Value::Number(v) });
        }
    }
    object([("frame", Value::Number(frame as f64)), ("values", values)])
}

// ── The corpus under every configuration ─────────────────────────────────────────────────────

/// What a variant does to the registry before frame `i` of `n` (`before` a run: `None`).
enum Change {
    Nothing,
    Preset(i32),
    Paused,
    StrictLater,
    DebugOn,
    ChecksToggled,
    Sampling,
    WeightsAndIndicators,
    Roles,
    Moved { param: usize, up: bool },
}

fn preset_all(r: &mut Registry, e: &Engine, preset: i32) {
    for c in e.checks() {
        r.apply_preset(&c.base, preset);
    }
}

/// `setAll`: every check's setting with this suffix.
fn set_all(r: &mut Registry, suffix: &str, v: f64) {
    for i in 0..r.specs.len() {
        let k = &r.specs[i].key;
        if k.starts_with(b"checks.") && k.len() > suffix.len() && k.ends_with(suffix.as_bytes()) {
            r.set(i, v);
        }
    }
}

fn contains(text: &[u8], part: &[u8]) -> bool {
    text.windows(part.len()).any(|w| w == part)
}

impl Change {
    fn before(&self, r: &mut Registry, e: &Engine) {
        match *self {
            Change::Preset(p) => preset_all(r, e, p),
            Change::Moved { param, up } => {
                let (ty, min, max, def) = (r.specs[param].ty, r.specs[param].min, r.specs[param].max, r.defs[param]);
                let v = r.values[param];
                match ty {
                    ParamType::Bool => r.set(param, toggled(v)),
                    ParamType::Choice => {
                        let n = r.specs[param].choices.len() as i32;
                        r.set(param, f64::from((v as i32 + 1) % n));
                    }
                    ParamType::Int | ParamType::Float => {
                        r.set(param, if up { def + (max - def) * 0.5 } else { def - (def - min) * 0.5 });
                        if r.values[param] == def {
                            r.set(param, if up { max } else { min });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Changes made while the session runs, as the interface makes them (between frames).
    fn during(&self, r: &mut Registry, e: &Engine, i: usize, n: usize) {
        match self {
            Change::Paused => {
                if i == n / 4 {
                    r.set_key("general.monitoring", 0.0);
                }
                if i == n / 2 {
                    r.set_key("general.monitoring", 1.0);
                }
            }
            Change::StrictLater if i == n * 3 / 10 => preset_all(r, e, 2),
            Change::DebugOn if i == n / 5 => set_all(r, ".debug", 1.0),
            Change::ChecksToggled if i == n * 2 / 5 || i == n * 7 / 10 => {
                let on = if i == n * 2 / 5 { 0.0 } else { 1.0 };
                for c in e.checks().iter().step_by(2) {
                    r.set_key(&format!("checks.{}.enabled", c.base.id), on);
                }
            }
            Change::Sampling if i == n * 3 / 20 => {
                set_all(r, ".sampling.enabled", 1.0);
                set_all(r, ".sampling.interval", 3.0);
                set_all(r, ".sampling.radius", 24.0);
            }
            Change::WeightsAndIndicators => {
                if i == n * 7 / 20 {
                    set_all(r, ".weight", 2.5);
                }
                if i == n * 3 / 5 {
                    for p in 0..r.specs.len() {
                        let k = &r.specs[p].key;
                        if k.starts_with(b"checks.")
                            && k.len() % 2 == 0
                            && contains(k, b".ind.")
                            && contains(k, b".enabled")
                        {
                            r.set(p, 0.0);
                        }
                    }
                }
            }
            Change::Roles => {
                if i == n / 10 {
                    r.set_key("general.judge.self", 0.0);
                    r.set_key("general.judge.teammates", 0.0);
                }
                if i == n / 3 {
                    r.set_key("general.runIn.lobby", 1.0);
                    r.set_key("general.runIn.pregame", 1.0);
                }
                if i == n * 4 / 5 {
                    r.set_key("general.runIn.replay", 0.0);
                }
            }
            _ => {}
        }
    }
}

/// `variants`: every configuration, in its fixed order.
fn variants(r: &Registry) -> Vec<(String, Change)> {
    let mut v: Vec<(String, Change)> = [
        ("defaults", Change::Nothing),
        ("preset-relaxed", Change::Preset(0)),
        ("preset-strict", Change::Preset(2)),
        ("mid-monitoring-paused", Change::Paused),
        ("mid-preset-strict", Change::StrictLater),
        ("mid-debug-on", Change::DebugOn),
        ("mid-checks-toggled", Change::ChecksToggled),
        ("mid-sampling", Change::Sampling),
        ("mid-weights-and-indicators", Change::WeightsAndIndicators),
        ("mid-roles", Change::Roles),
    ]
    .into_iter()
    .map(|(name, c)| (name.to_string(), c))
    .collect();
    // Every engine parameter on its own, up and down.
    for (param, spec) in r.specs.iter().enumerate() {
        let key = String::from_utf8_lossy(&spec.key);
        let (up, down) = match spec.ty {
            ParamType::Bool | ParamType::Choice => (true, false),
            ParamType::Int | ParamType::Float => (r.defs[param] < spec.max, r.defs[param] > spec.min),
        };
        if up {
            v.push((format!("up:{key}"), Change::Moved { param, up: true }));
        }
        if down {
            v.push((format!("down:{key}"), Change::Moved { param, up: false }));
        }
    }
    v
}

/// The corpus plan for one version of Minecraft. Returns (configurations, scenarios). Every parameter is moved in 1.8.9 only: the scenarios are
/// fights of 1.8.9, in which what only newer versions have does nothing.
pub fn corpus(dir: &Path, game: Game) -> Result<(usize, usize)> {
    let engine = Engine::of(game);
    let schema = engine.schema();
    let fresh = Registry::register(schema);
    let corpus = scenario_corpus();
    let (mut plan, mut header) = Plan::new("vigil-parity-plan");
    let mut scenarios = Value::array();
    let trace_of = |name: &str| format!("corpus/{name}.vtrace");
    for (name, frames) in &corpus {
        write_file(dir, &trace_of(name), &trace_text(name, frames))?;
        scenarios.push(object([("name", Value::from(*name)), ("trace", Value::from(trace_of(name).as_str()))]));
    }
    header.set("mode", Value::from("corpus"));
    header.set("game", Value::from(game.version()));
    header.set("scenarios", scenarios);
    plan.line(&header);
    let mut all = variants(&fresh);
    if game != Game::V1_8_9 {
        all.retain(|(_, change)| !matches!(change, Change::Moved { .. }));
    }
    for (variant, change) in &all {
        for (name, frames) in &corpus {
            let mut r = fresh.clone(); // every run starts from a fresh install
            change.before(&mut r, &engine);
            let mut configs = Value::array();
            configs.push(snapshot(-1, &r.config(), schema));
            for i in 0..frames.len() {
                let revision = r.revision;
                change.during(&mut r, &engine, i, frames.len());
                if r.revision != revision {
                    configs.push(snapshot(i as i64, &r.config(), schema));
                }
            }
            plan.line(&object([
                ("variant", Value::from(variant.as_str())),
                ("scenario", Value::from(*name)),
                ("trace", Value::from(trace_of(name).as_str())),
                ("full", Value::Bool(variant == "defaults")),
                ("configs", configs),
            ]));
        }
    }
    write_file(dir, "plan.jsonl", &plan.0)?;
    Ok((all.len(), corpus.len()))
}

// ── Generated scenarios ──────────────────────────────────────────────────────────────────────

/// `historyInput`: a history file for a generated scenario, drawn from a generator of its own: none,
/// unreadable, the wrong shape, or entries — with hostile values — for some of the scenario's players
/// and for strangers.
fn history_input(r: &mut Mt19937_64, keys: &[(Text, Text)]) -> Vec<u8> {
    match r.draw() % 20 {
        0..6 => return Vec::new(),
        6..8 => return b"{ not json".to_vec(),
        8 => return b"[1,2]".to_vec(),
        9 => return b"{\"format\":1,\"players\":[]}".to_vec(),
        _ => {}
    }
    const COUNTS: [f64; 8] = [0.0, 1.0, 3.0, 17.0, 2_147_483_647.0, -4.0, 1e300, 2.75];
    const PEAKS: [f64; 8] = [0.0, 12.5, 99.25, 100.0, 1e300, -3.0, 1e-45, 0.1];
    const SEEN: [f64; 6] = [1_700_000_000_000.0, 1_650_000_000_123.5, 0.0, -1.0, 1e300, 1_764_201_600_000.0];
    let mut players = Value::object();
    let n = 1 + r.draw() % 6;
    for k in 0..n + 2 {
        let key = if k < n && !keys.is_empty() {
            keys[r.below(keys.len() as u64) as usize].0.clone()
        } else {
            format!("00000000-0000-4000-8000-9999999999{}", 10 + r.draw() % 90).into_bytes()
        };
        let mut e = Value::object();
        e.set("name", if r.draw() % 5 != 0 { Value::from(format!("Prior{k}").as_str()) } else { Value::from(7) });
        e.set(
            "sessions",
            if r.draw() % 6 != 0 { Value::Number(COUNTS[r.below(8) as usize]) } else { Value::from("x") },
        );
        if r.draw() % 6 != 0 {
            e.set("detections", Value::Number(COUNTS[r.below(8) as usize]));
        }
        if r.draw() % 6 != 0 {
            e.set("peak", Value::Number(PEAKS[r.below(8) as usize]));
        }
        if r.draw() % 6 != 0 {
            e.set("lastSeen", Value::Number(SEEN[r.below(6) as usize]));
        }
        players.set(&key, e);
    }
    let root = object([("format", Value::from(1)), ("players", players)]);
    json::write(&root, if r.draw() % 2 != 0 { 1 } else { -1 })
}

/// `withSinkToggles`: data.journal and data.history switched at a random frame in some scenarios (they
/// only decide what the sinks write, never what the engine concludes).
fn sink_toggles(r: &mut Mt19937_64, configs: &mut Vec<(i64, EngineConfig)>, schema: &Schema, frames: usize) {
    let mut toggle = |key: &str, at: i64| {
        let pos = configs.iter().rposition(|c| c.0 <= at).map_or(0, |k| k + 1);
        let mut c = if pos == 0 { EngineConfig::defaults(schema) } else { configs[pos - 1].1.clone() };
        let id = schema.find(key.as_bytes()).expect("a parameter of every engine");
        c.values[id] = toggled(c.values[id]);
        configs.insert(pos, (at, c));
    };
    if frames < 2 {
        return;
    }
    for key in ["data.journal", "data.history"] {
        if r.draw() % 4 == 0 {
            toggle(key, (r.draw() % frames as u64) as i64);
        }
    }
    if r.draw() % 10 == 0 {
        toggle(if r.draw() % 2 != 0 { "data.journal" } else { "data.history" }, -1);
    }
}

/// The generated plan. Returns the frames written.
pub fn generated(dir: &Path, count: i32, seed: u64, game: Game) -> Result<usize> {
    let engine = Engine::of(game);
    let schema = engine.schema();
    let (mut plan, mut header) = Plan::new("vigil-parity-plan");
    header.set("mode", Value::from("generated"));
    header.set("game", Value::from(game.version()));
    header.set("count", Value::from(count));
    header.set("seed", Value::Number(seed as f64));
    plan.line(&header);
    let mut total = 0;
    for i in 0..count {
        let mut sc = generated_scenario(seed, i, schema);
        let trace_name = format!("gen/{}.vtrace", sc.name);
        let text = trace_text(&sc.name, &sc.frames);
        // The engine replays the frames as the trace holds them: one it cannot hold exactly (a number
        // that is not finite is written as 0) is a generator bug.
        let back = trace::read(&text).map_err(|e| format!("{}: the trace does not read back: {e}", sc.name))?;
        if back.frames != sc.frames {
            return Err(format!("{}: the trace does not hold the frames exactly (generator bug)", sc.name));
        }
        write_file(dir, &trace_name, &text)?;
        total += sc.frames.len();
        // A history file and journal and history switches, from a generator of their own.
        let mut r = Mt19937_64::new(
            seed.wrapping_mul(0xA24B_AED4_963E_E407)
                .wrapping_add((i as u64).wrapping_mul(0x9FB2_1C65_1E98_DF25))
                .wrapping_add(7),
        );
        let history = history_input(&mut r, &keys_of(&sc.frames));
        sink_toggles(&mut r, &mut sc.configs, schema, sc.frames.len());
        let mut run = object([
            ("variant", Value::from("generated")),
            ("scenario", Value::from(sc.name.as_str())),
            ("trace", Value::from(trace_name.as_str())),
            ("full", Value::Bool(false)),
        ]);
        for (key, bytes) in [("marks", &sc.marks), ("history", &history)] {
            if !bytes.is_empty() {
                let name = format!("gen/{}.{key}.json", sc.name);
                write_file(dir, &name, bytes)?;
                run.set(key, Value::from(name.as_str()));
            }
        }
        let mut configs = Value::array();
        for (frame, c) in &sc.configs {
            configs.push(snapshot(*frame, c, schema));
        }
        run.set("configs", configs);
        plan.line(&run);
    }
    write_file(dir, "plan.jsonl", &plan.0)?;
    Ok(total)
}

// ── Marks scripts ────────────────────────────────────────────────────────────────────────────

const MARK_KEYS: [&str; 10] = [
    "00000000-0000-4000-8000-000000000001",
    "069a79f4-44e9-4726-a5be-fca90e38aaf5",
    "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b",
    "name:Kestrel",
    "user:kestrel",
    "user:notch",
    "",
    "k1",
    "00000000-0000-4000-8000-000000000002",
    "user:vale",
];
const MARK_NAMES: [&str; 10] =
    ["Kestrel", "kestrel", "KESTREL", "Vale", "Notch", "Quill_9", "not a name!", "", "seventeen_chars_x", "Kessler"];
const REASONS: [&str; 4] = ["KillAura", "Reach", "Speed", "BHop"];
const OPERATIONS: [&str; 11] =
    ["watch", "confirm", "unconfirm", "exempt", "note", "reasons", "remove", "remember", "add", "bind", "reload"];

fn one_of<'a, const N: usize>(r: &mut Mt19937_64, from: &[&'a str; N]) -> &'a str {
    from[r.below(N as u64) as usize]
}

fn reasons(r: &mut Mt19937_64, below: u64) -> Value {
    let n = r.draw() % below;
    let mut out = Value::array();
    for _ in 0..n {
        out.push(Value::from(one_of(r, &REASONS)));
    }
    out
}

/// `marksInitial`: no file, format 1 and 2 files (with equal times and more than 32 marks, so the
/// order `std::sort` gives ties matters), a newer format, an unreadable file and the wrong shape.
fn marks_initial(r: &mut Mt19937_64) -> Vec<u8> {
    let kind = r.draw() % 8;
    match kind {
        0 => return Vec::new(),
        1 => return b"{ not json".to_vec(),
        2 => return b"[1]".to_vec(),
        _ => {}
    }
    const TIMES: [f64; 5] = [1_700_000_000_000.0, 1_700_000_000_000.0, 1_650_000_000_000.0, 0.0, 1_764_201_600_000.0];
    let n = if kind == 5 || kind == 6 { 33 + r.draw() % 90 } else { r.draw() % 12 };
    let mut players = Value::object();
    for k in 0..n {
        let key = if k < MARK_KEYS.len() as u64 && r.draw() % 2 != 0 {
            one_of(r, &MARK_KEYS).to_string()
        } else {
            format!("00000000-0000-4000-8000-5{}", 10_000_000_000 + k)
        };
        let mut m = object([("name", Value::from(one_of(r, &MARK_NAMES)))]);
        if r.draw() % 3 == 0 {
            m.set("uuid", Value::from(key.as_str()));
        }
        m.set("watch", Value::Bool(r.draw() % 2 == 0));
        m.set("confirmed", Value::Bool(r.draw() % 3 == 0));
        m.set("exempt", Value::Bool(r.draw() % 4 == 0));
        if r.draw() % 3 != 0 {
            m.set("added", Value::Number(TIMES[r.below(5) as usize]));
        }
        if r.draw() % 2 != 0 {
            m.set("confirmedAt", Value::Number(TIMES[r.below(5) as usize]));
        }
        if r.draw() % 4 == 0 {
            m.set("exemptAt", Value::Number(TIMES[r.below(5) as usize]));
        }
        m.set("updated", Value::Number(TIMES[r.below(3) as usize]));
        if r.draw() % 3 == 0 {
            m.set("confidenceAtConfirm", Value::Number(if r.draw() % 2 != 0 { 82.5 } else { 0.1 }));
        }
        if r.draw() % 4 == 0 {
            m.set("note", Value::from(if r.draw() % 2 != 0 { "duo partner" } else { "Reach in every fight" }));
        }
        if r.draw() % 3 == 0 {
            m.set("origin", Value::from(if r.draw() % 2 != 0 { "name" } else { "profile" }));
        }
        m.set("reasons", reasons(r, 3));
        players.set(&key, m);
    }
    let format = match kind {
        3 => 3,
        4 => 1,
        _ => 2,
    };
    let root = object([("format", Value::from(format)), ("players", players)]);
    json::write(&root, if r.draw() % 2 != 0 { 1 } else { -1 })
}

/// `marksScript`: the actions of one script.
fn marks_script(r: &mut Mt19937_64) -> Vec<Value> {
    let long_note = "n".repeat(600);
    const NOTES: [&str; 4] = ["", "my duo partner", "Aim snaps every fight", "KES note"];
    let n = 15 + r.draw() % 50;
    (0..n)
        .map(|_| {
            let op = one_of(r, &OPERATIONS);
            let key = one_of(r, &MARK_KEYS);
            let name = one_of(r, &MARK_NAMES);
            let on = r.draw() % 3 != 0;
            let kind = (r.draw() % 3) as i32;
            let confidence = if r.draw() % 2 != 0 { -1.0 } else { f64::from(((r.draw() % 1000) as f64 / 10.0) as f32) };
            let reasons = reasons(r, 4);
            let note = if r.draw() % 7 == 0 { &long_note } else { one_of(r, &NOTES) };
            let uuid = if r.draw() % 4 == 0 { "" } else { one_of(r, &MARK_KEYS) };
            let known = if r.draw() % 4 == 0 { one_of(r, &MARK_KEYS) } else { "" };
            object([
                ("op", Value::from(op)),
                ("key", Value::from(key)),
                ("name", Value::from(name)),
                ("on", Value::Bool(on)),
                ("kind", Value::from(kind)),
                ("confidence", Value::Number(confidence)),
                ("reasons", reasons),
                ("note", Value::from(note)),
                ("uuid", Value::from(uuid)),
                ("knownKey", Value::from(known)),
            ])
        })
        .collect()
}

/// The marks plan. Returns the actions written.
pub fn marks(dir: &Path, count: i32, seed: u64) -> Result<usize> {
    let (mut plan, mut header) = Plan::new("vigil-parity-marks");
    header.set("count", Value::from(count));
    header.set("seed", Value::Number(seed as f64));
    plan.line(&header);
    let mut total = 0;
    for s in 0..count {
        let mut r = Mt19937_64::new(
            seed.wrapping_mul(0xD6E8_FEB8_6659_FD93)
                .wrapping_add((s as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
                .wrapping_add(3),
        );
        let name = format!("marks-{s:04}");
        let initial = marks_initial(&mut r);
        let actions = marks_script(&mut r);
        total += actions.len();
        let mut run = object([("name", Value::from(name.as_str()))]);
        if !initial.is_empty() {
            let file = format!("marks/{name}.initial.json");
            write_file(dir, &file, &initial)?;
            run.set("initial", Value::from(file.as_str()));
        }
        run.set("actions", Value::Array(actions));
        plan.line(&run);
    }
    write_file(dir, "plan.jsonl", &plan.0)?;
    Ok(total)
}
