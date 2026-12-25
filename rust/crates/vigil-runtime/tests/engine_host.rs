//! The engine host as the runtime drives it, over the golden trace: the user's files, one writer per file,
//! the failure policy, the host's events and configuration, and the runtime's queries. The expectations are
//! those of the C++ host's suite, `shadow`; tests/test-parity.json ("removed") names the
//! tests that stand for each of its tests.

mod common;

use common::{Dir, golden, serial};
use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering};
use vigil_detection::engine::Engine;
use vigil_detection::rules::{Game, Rules};
use vigil_formats::config::Schema;
use vigil_formats::json;
use vigil_rs::handle::{EDIT_ADD_BY_NAME, EDIT_CONFIRM, EDIT_EXEMPT, EDIT_WATCH};
use vigil_runtime::declarations::engine_declaration;
use vigil_runtime::host::{EngineHost, EngineState, HostFiles, HostOptions, HostStatus, config_digest};
use vigil_runtime::log;
use vigil_runtime::sys::engine::{MarkEdit, RustEngine, rust_declaration, rust_warns};

const DIGEST_MARKS: u32 = 4;
const DIGEST_CONFIG: u32 = 5;
const PARITY_SUMMARY: u32 = 1;

fn files_in(dir: &Path) -> HostFiles {
    HostFiles {
        history: dir.join("history").join("players.json"),
        marks: dir.join("history").join("marks.json"),
        journal: dir.join("sessions"),
    }
}

fn edit(op: u32, key: &str, name: &str) -> MarkEdit {
    MarkEdit { op, key: key.into(), name: name.into(), on: true, confidence: -1.0, ..MarkEdit::default() }
}

/// A marks store on the marks file in `dir`: what the interface's standby store is when no engine runs.
fn marks_store(dir: &Path) -> RustEngine {
    let mut store = RustEngine::default();
    assert!(store.create() && store.set_paths(Path::new(""), &files_in(dir).marks, Path::new("")), "a marks store");
    store
}

/// The user's marks before Vigil starts: Alpha confirmed, Friend exempt, Later watched by name.
fn write_users_marks(dir: &Path) {
    std::fs::create_dir_all(dir.join("history")).unwrap();
    let mut store = marks_store(dir);
    let mut confirm = edit(EDIT_CONFIRM, "00000000-0000-4000-8000-0000000000aa", "Alpha");
    confirm.reasons = vec![b"Reach".to_vec()];
    confirm.confidence = 72.5;
    let edits = [confirm, edit(EDIT_EXEMPT, "name:Friend", "Friend"), edit(EDIT_ADD_BY_NAME, "", "Later")];
    assert!(edits.iter().all(|e| store.edit_marks(e)), "the user's marks are written");
}

fn file_marks_digest(dir: &Path) -> u64 {
    marks_store(dir).digest(DIGEST_MARKS, 0).expect("the file's marks")
}

/// A session through the host, as it ended.
struct Run {
    status: HostStatus,
    /// The engine's whole state after the last frame (empty when none ran).
    dump: Vec<u8>,
    generation: u64,
    last_time_ms: f64,
    detections: usize,
}

fn detections_of(rust: &mut RustEngine) -> usize {
    let summary = String::from_utf8(rust.parity(PARITY_SUMMARY, b"t").expect("the summary")).unwrap();
    let after = summary.split(" detections=").nth(1).expect("the detections' count");
    after.split_whitespace().next().unwrap().parse().unwrap()
}

/// The golden trace through an engine host with the files and logs in `dir`; `before(host, i)` runs before
/// frame `i`. Without `declared` the host never read the declaration, as with a library of another ABI.
fn run_with(dir: &Path, declared: bool, mut before: impl FnMut(&mut EngineHost, usize)) -> Run {
    let frames = golden();
    log::init(&dir.join("logs"));
    let mut host = EngineHost::new();
    if declared {
        host.initialize();
    }
    host.start(files_in(dir), HostOptions::default(), frames[0].time_ms);
    for (i, f) in frames.iter().enumerate() {
        before(&mut host, i);
        host.frame(f);
    }
    let (mut dump, mut last_time_ms, mut detections) = (Vec::new(), 0.0, 0);
    if host.running() {
        dump = host.rust().dump();
        last_time_ms = host.query_state().last_time_ms;
        detections = detections_of(host.rust());
    }
    let generation = host.engine_generation();
    host.shutdown();
    let status = host.status();
    log::init(Path::new(""));
    Run { status, dump, generation, last_time_ms, detections }
}

fn run(dir: &Path, before: impl FnMut(&mut EngineHost, usize)) -> Run {
    run_with(dir, true, before)
}

/// The engine meets a panic inside its guard after the host's next call.
fn panic_after_the_next_call(host: &mut EngineHost) {
    let armed = AtomicI32::new(1);
    host.after_rust_call = Some(Box::new(move |rust| {
        if armed.swap(0, Ordering::SeqCst) == 1 {
            rust.selftest_panic();
        }
    }));
}

fn journals(dir: &Path) -> Vec<String> {
    let read = |e: std::io::Result<std::fs::DirEntry>| std::fs::read_to_string(e.unwrap().path()).unwrap();
    std::fs::read_dir(dir.join("sessions")).map(|d| d.map(read).collect()).unwrap_or_default()
}

#[test]
fn the_host_runs_the_rust_engine() {
    let _serial = serial();
    let dir = Dir::new("host-run");
    let r = run(&dir.0, |_, _| {});
    assert!(r.status.state == EngineState::Running && r.status.reason.is_empty(), "{:?}", r.status);
    assert_eq!((r.status.frames, r.last_time_ms), (600, golden().last().unwrap().time_ms), "every frame ran");
    assert!(r.dump.starts_with(b"engine tick="), "its full state reads through the C ABI");
    assert!(r.detections > 0, "the golden arena's hopper is detected");
    let build = String::from_utf8(r.status.rust_build).unwrap();
    assert!(r.status.abi == 8 && build.contains("C ABI 8"), "the status carries the build: {build}");
    let line =
        format!("the Rust engine stopped with the game (600 frames, {} runtime queries, 0 restarts)", r.status.queries);
    assert!(dir.text("logs/runtime.log").contains(&line), "the game-close line");
}

#[test]
fn the_host_keeps_the_users_files() {
    let _serial = serial();
    let (dir, other) = (Dir::new("host-marks"), Dir::new("host-marks-standby"));
    write_users_marks(&dir.0);
    let before = dir.text("history/marks.json");
    assert!(!before.is_empty());
    let loaded = file_marks_digest(&dir.0);
    let edited = edit(EDIT_WATCH, "name:Edited", "Edited");
    let r = run(&dir.0, |host, i| {
        if i == 0 {
            assert_eq!(dir.text("history/marks.json"), before, "starting the engine leaves the marks file as it was");
            assert_eq!(host.rust().digest(DIGEST_MARKS, 0), Some(loaded), "the engine holds the marks of the file");
        }
        if i == 100 {
            assert!(host.rust().edit_marks(&edited), "an edit in the interface: on the engine itself");
            host.note_external_change();
        }
    });
    assert_eq!(r.status.state, EngineState::Running, "{}", r.status.reason);
    let end = dir.text("history/marks.json");
    for key in ["\"name:Edited\"", "\"name:Friend\"", "\"user:later\""] {
        assert!(end.contains(key), "{key} in {end}");
    }
    // The same edit by the interface's standby store (no engine) on the same file: the same marks.
    std::fs::create_dir_all(other.0.join("history")).unwrap();
    std::fs::write(other.0.join("history/marks.json"), &before).unwrap();
    assert!(marks_store(&other.0).edit_marks(&edited));
    assert_eq!(file_marks_digest(&dir.0), file_marks_digest(&other.0));
    assert_ne!(file_marks_digest(&dir.0), loaded, "the edit is in the digest");
}

#[test]
fn one_writer_per_file() {
    let _serial = serial();
    let dir = Dir::new("host-writer");
    let r = run(&dir.0, |_, _| {});
    let logged = dir.text("logs/detections.log").matches("DETECTION ").count();
    assert!(logged == r.detections && logged > 0, "each detection logged once: {logged} of {}", r.detections);
    let journals = journals(&dir.0);
    assert_eq!(journals.len(), 1, "one journal");
    assert_eq!(journals[0].matches("\"type\":\"detection\"").count(), r.detections, "every detection in it");
    assert!(dir.0.join("history/players.json").exists(), "the history was written by the engine");
}

#[test]
fn a_failed_engine_starts_a_new_session() {
    let _serial = serial();
    let (clean, failed) = (Dir::new("host-restart-clean"), Dir::new("host-restart"));
    write_users_marks(&failed.0);
    let marks = failed.text("history/marks.json");
    let c = run(&clean.0, |_, _| {});
    let r = run(&failed.0, |host, i| {
        if i == 300 {
            panic_after_the_next_call(host);
        }
    });
    assert!(r.status.state == EngineState::Restarted && r.status.reason.contains("panicked"), "{:?}", r.status);
    assert_eq!((r.status.restarts, r.generation), (1, 1), "the interface is told to follow it");
    assert_eq!((r.status.frames, r.last_time_ms), (600, golden().last().unwrap().time_ms), "it ran every later frame");
    assert!(!r.dump.is_empty() && r.dump != c.dump, "with a new session (frames 301-600)");
    assert_eq!((journals(&clean.0).len(), journals(&failed.0).len()), (1, 2), "which has its own journal");
    assert_eq!(failed.text("history/marks.json"), marks, "the marks file is untouched");
}

#[test]
fn after_a_second_failure_the_records_still_save_edits() {
    let _serial = serial();
    let dir = Dir::new("host-stop");
    write_users_marks(&dir.0);
    let mut frames_at_stop = 0;
    let r = run(&dir.0, |host, i| {
        if i == 200 || i == 400 {
            panic_after_the_next_call(host);
        }
        if i == 401 {
            frames_at_stop = host.status().frames;
            assert!(host.query_players().is_empty(), "the runtime reads no players once no engine runs");
        }
        if i == 450 {
            assert!(!host.running() && !host.rust().exists(), "no engine to edit");
            assert!(marks_store(&dir.0).edit_marks(&edit(EDIT_WATCH, "name:AfterStop", "AfterStop")));
        }
    });
    assert!(r.status.state == EngineState::Stopped && r.status.restarts == 1, "{:?}", r.status);
    assert!(r.status.frames == frames_at_stop && frames_at_stop < 600, "no frame ran after the stop");
    let end = dir.text("history/marks.json");
    assert!(end.contains("\"name:AfterStop\"") && end.contains("\"name:Friend\""), "saved, nothing lost: {end}");
    assert!(dir.text("logs/runtime.log").contains("the Rust engine stopped ("), "the stop is logged");
}

#[test]
fn without_an_engine_the_records_still_save_edits() {
    let _serial = serial();
    let dir = Dir::new("host-unavailable");
    write_users_marks(&dir.0);
    let r = run_with(&dir.0, false, |host, i| {
        if i == 10 {
            assert!(!host.running() && host.query_players().is_empty() && host.query_state().alert_seq == 0);
            assert!(marks_store(&dir.0).edit_marks(&edit(EDIT_WATCH, "name:Edited", "Edited")));
        }
    });
    assert!(
        r.status.state == EngineState::Unavailable && r.status.reason.contains("could not start"),
        "{:?}",
        r.status
    );
    assert_eq!((r.status.frames, r.detections), (0, 0), "no detection in this game start");
    let end = dir.text("history/marks.json");
    assert!(end.contains("\"name:Edited\"") && end.contains("\"user:later\""), "{end}");
}

/// A configuration changed behind the host's back in every engine it starts: the fresh engine meets the
/// same fault, so the host stops.
#[test]
fn a_foreign_configuration_in_every_engine_stops_the_host() {
    let _serial = serial();
    let dir = Dir::new("host-foreign-config");
    let r = run(&dir.0, |host, i| {
        if i == 200 {
            let (schema, mut config) = (host.schema().clone(), host.config().clone());
            config.values[schema.find(b"general.monitoring").unwrap()] = 0.0;
            host.after_rust_call = Some(Box::new(move |rust| {
                rust.set_config(&config, &schema, Rules::default(), true);
            }));
        }
    });
    assert!(
        r.status.state == EngineState::Stopped
            && r.status.restarts == 1
            && r.status.reason.contains("another configuration"),
        "{:?}",
        r.status
    );
}

/// A twin engine given the same calls directly: the host forwards a world change and a session reset as
/// they are, and the reset starts a new session at once.
#[test]
fn host_events_reach_the_engine_as_given() {
    let _serial = serial();
    let (dir, plain) = (Dir::new("host-events"), Dir::new("host-events-plain"));
    let frames = golden();
    let mut probe = EngineHost::new();
    probe.initialize();
    let mut twin = RustEngine::default();
    assert!(
        twin.create()
            && twin.check_schema(probe.schema())
            && twin.set_config(probe.config(), probe.schema(), Rules::default(), true)
            && twin.reset_session(frames[0].time_ms),
        "a twin engine: {}",
        twin.failure()
    );
    let r = run(&dir.0, |host, i| {
        if i == 200 {
            host.world_changed();
            twin.world_changed();
        }
        if i == 450 {
            assert!(!host.query_players().is_empty());
            host.reset_session(frames[i].time_ms);
            twin.reset_session(frames[i].time_ms);
            assert!(host.query_players().is_empty() && host.query_alerts(0).is_empty(), "a new session at once");
        }
        twin.frame(&frames[i]);
    });
    let p = run(&plain.0, |_, _| {});
    assert_eq!((r.status.state, r.status.frames), (EngineState::Running, 600), "{}", r.status.reason);
    assert!(!r.dump.is_empty() && r.dump == twin.dump(), "the host's engine is the twin given the same calls");
    assert_ne!(r.dump, p.dump, "the events changed the session");
}

#[test]
fn configuration_changes_reach_the_engine_mid_session() {
    let _serial = serial();
    let dir = Dir::new("host-config");
    let mut engines_config = None;
    let r = run(&dir.0, |host, i| {
        if i == 100 || i == 400 {
            let mut c = host.config().clone();
            let monitoring = host.schema().find(b"general.monitoring").unwrap();
            c.values[monitoring] = 1.0 - c.values[monitoring];
            c.values[host.schema().find(b"checks.speed.ind.sustained.weight").unwrap()] *= 1.5;
            host.set_config(&c); // what the runtime's settings sync does at the top of a pump
        }
        if i == 101 {
            engines_config = host.rust().digest(DIGEST_CONFIG, 0);
            assert_eq!(engines_config, Some(config_digest(host.config())), "the engine runs the host's configuration");
        }
    });
    assert!(engines_config.is_some());
    assert_eq!(r.status.state, EngineState::Running, "{}", r.status.reason);
}

// ── The runtime's queries ────────────────────────────────────────────────────────────────────

/// What the runtime reads through the host after every frame, against an engine of its own fed the same
/// calls and marks edits: every field, bit for bit. The host decodes the records; the engine is read
/// directly, so a field read in the wrong place cannot agree with itself.
#[test]
fn the_runtimes_reads_are_the_engines() {
    let _serial = serial();
    let dir = Dir::new("host-queries");
    let frames = golden();
    let mut direct = Engine::of(Game::V1_8_9);
    direct.reset_session(frames[0].time_ms);
    let (mut compared, mut with_alerts, mut marked) = (0, 0, 0);
    let r = run(&dir.0, |host, i| {
        if i > 0 {
            check_reads(host, &direct, i);
            compared += 1;
            with_alerts += usize::from(!direct.alerts().is_empty());
            marked += usize::from(host.query_players().iter().any(|p| p.watched && p.confirmed && !p.exempt));
        }
        if i == 300 {
            // The user's edits in the interface, on both.
            let keys: Vec<_> = direct.session().players().iter().filter(|p| !p.local).map(|p| &p.key).collect();
            let mut edits = Vec::new();
            for (op, key) in [(EDIT_CONFIRM, keys[0]), (EDIT_WATCH, keys[1]), (EDIT_EXEMPT, keys[2])] {
                let mut e = edit(op, std::str::from_utf8(key).unwrap(), "Someone");
                e.reasons = vec![b"KillAura".to_vec(), b"Reach".to_vec()];
                edits.push(e);
            }
            use vigil_app::state::MarkEdit as Direct;
            let direct_edits = vec![
                Direct::Confirm {
                    key: keys[0].clone(),
                    name: b"Someone".to_vec(),
                    reasons: edits[0].reasons.clone(),
                    confidence: -1.0,
                },
                Direct::Watch { key: keys[1].clone(), name: b"Someone".to_vec(), on: true },
                Direct::Exempt { key: keys[2].clone(), name: b"Someone".to_vec(), on: true },
            ];
            assert!(edits.iter().all(|e| host.rust().edit_marks(e)));
            host.note_external_change();
            vigil_app::state::apply_edits(&mut direct, direct_edits);
        }
        direct.on_frame(&frames[i]);
    });
    assert_eq!(compared, 599, "read after every frame");
    assert!(with_alerts > 0 && marked > 0, "alerts and marked players among them ({with_alerts}, {marked})");
    assert!(r.status.queries >= 3 * 599 && r.status.declaration == "rust", "{:?}", r.status);
}

fn check_reads(host: &mut EngineHost, e: &Engine, i: usize) {
    let s = host.query_state().clone();
    let m = e.match_tracker();
    assert_eq!((s.alert_seq, s.match_count, s.in_match), (e.alert_seq(), m.match_count(), m.in_match()), "frame {i}");
    assert_eq!(s.match_started_ms.to_bits(), m.match_started_ms().to_bits(), "frame {i}");
    assert_eq!(s.last_time_ms.to_bits(), e.last_time_ms().to_bits(), "frame {i}");
    assert!(!s.marks_read_only, "frame {i}");
    let alerts = host.query_alerts(0);
    assert_eq!(alerts.len(), e.alerts().len(), "frame {i}");
    for (a, b) in alerts.iter().zip(e.alerts()) {
        assert_eq!((a.seq, a.check, &a.player_key, &a.name), (b.seq, b.check, &b.player_key, &b.name), "frame {i}");
        assert_eq!(a.check_name, e.checks()[b.check as usize].base.name.as_bytes(), "frame {i}");
        assert_eq!((a.confidence.to_bits(), &a.reasons), (b.confidence.to_bits(), &b.reasons), "frame {i}");
        let marks = (e.marks().confirmed(&b.player_key), e.marks().watched(&b.player_key));
        assert_eq!((a.confirmed, a.watched), marks, "frame {i}");
    }
    let last = e.alert_seq().saturating_sub(1);
    assert!(host.query_alerts(last).iter().all(|a| a.seq > last), "only the alerts after {last}");
    let players = host.query_players();
    assert_eq!(players.len(), e.session().players().len(), "frame {i}");
    for (a, b) in players.iter().zip(e.session().players()) {
        assert_eq!((&a.key, &a.name, a.entity_id), (&b.key, &b.name, b.entity_id), "frame {i}");
        assert_eq!(
            (a.present, a.local, a.participant, a.in_this_game),
            (b.present, b.local, b.participant, e.in_this_game(b)),
            "frame {i}"
        );
        assert_eq!(a.suspicion.to_bits(), b.suspicion.to_bits(), "frame {i}");
        assert_eq!(a.peak_suspicion.to_bits(), b.peak_suspicion.to_bits(), "frame {i}");
        assert_eq!((a.scenes_seen, a.prior_detections), (b.scenes_seen, b.prior_detections), "frame {i}");
        let marks = (e.marks().watched(&b.key), e.marks().confirmed(&b.key), e.marks().exempt(&b.key));
        assert_eq!((a.watched, a.confirmed, a.exempt), marks, "frame {i}");
        let reason = e.marks().find(&b.key).and_then(|m| m.reasons.first()).cloned().unwrap_or_default();
        assert_eq!(a.first_reason, reason, "frame {i}");
    }
}

/// The state and the players are read once per call (or external change).
#[test]
fn queries_are_cached_per_call() {
    let _serial = serial();
    let dir = Dir::new("host-query-cache");
    let mut checked = false;
    run(&dir.0, |host, i| {
        if i != 300 {
            return;
        }
        let q0 = host.status().queries;
        let first = host.query_players().to_vec();
        host.query_state();
        let q1 = host.status().queries;
        assert!(!first.is_empty() && q1 - q0 == 2, "two reads, two queries");
        assert_eq!(host.query_players(), first);
        host.query_state();
        assert_eq!(host.status().queries, q1, "a second read between calls asks nothing");
        host.note_external_change();
        host.query_players();
        assert_eq!(host.status().queries, q1 + 1, "an external change makes the next read ask again");
        checked = true;
    });
    assert!(checked);
}

/// A query on a poisoned engine answers none; the next call restarts it.
#[test]
fn queries_on_a_failed_engine() {
    let _serial = serial();
    let dir = Dir::new("host-query-poisoned");
    let mut seq_after = None;
    let r = run(&dir.0, |host, i| {
        if i == 300 {
            assert!(!host.query_players().is_empty());
            host.rust().selftest_panic();
            host.note_external_change();
            assert!(host.query_players().is_empty(), "a poisoned engine answers none");
        }
        if i == 301 {
            seq_after = Some(host.query_state().alert_seq);
        }
    });
    assert_eq!((r.status.state, r.generation), (EngineState::Restarted, 1), "{}", r.status.reason);
    assert_eq!(seq_after, Some(0), "its alerts start over");
}

// ── The declaration ──────────────────────────────────────────────────────────────────────────

/// In a newer version the host runs an engine with the checks for it, and says nothing of that to another host in the same program.
#[test]
fn each_version_gets_its_own_checks() {
    let _serial = serial();
    let dir = Dir::new("versions");
    let run = |game: Game| {
        let mut host = EngineHost::new();
        host.set_rules(Rules { game, ..Rules::default() });
        host.initialize();
        host.start(files_in(&dir.0.join(game.version())), HostOptions::default(), 0.0);
        assert!(host.running(), "{}: {:?}", game.version(), host.status());
        assert_eq!(host.schema(), Engine::of(game).schema(), "{}", game.version());
        host.schema().params.iter().any(|p| p.key == b"checks.fly.enabled")
    };
    assert_eq!([Game::V26_4_1, Game::V1_8_9, Game::V1_21_11, Game::V1_8_9].map(run), [true, false, true, false]);
}

/// The host declares the Rust engine's parameters exactly, and a document that is none is refused.
/// `Schema::from_json` reads more leniently than the C++ reader did (a missing field has its default); what
/// keeps a bad declaration out is `engine_declaration`, which requires the document to write back exactly.
#[test]
fn the_declaration_comes_from_rust() {
    let document = rust_declaration().expect("the library gives its declaration");
    let mut host = EngineHost::new();
    host.set_careful(false);
    host.initialize();
    assert!(host.status().declaration == "rust" && host.schema().params.len() > 100);
    assert_eq!(host.schema().to_json(), document);
    assert_eq!(engine_declaration(Game::V1_8_9, true).as_ref(), Ok(host.schema()));
    let warned = host.schema().params.iter().filter(|p| p.warns).count();
    assert!(warned > 0 && !rust_warns(1 << 30, 1.0), "an unknown parameter has no warning");

    let parameters = |p: &str| format!(r#"{{"kind":"vigil-engine-schema","format":1,"parameters":[{p}]}}"#);
    let a = r#"{"key":"a","type":"bool","default":true,"label":"","group":"","advanced":false,"tooltip":""}"#;
    assert!(Schema::from_json(parameters(a).as_bytes()).is_ok());
    for refused in [
        String::new(),
        "[]".into(),
        r#"{"kind":"vigil-engine-config","format":1,"parameters":[]}"#.into(),
        r#"{"kind":"vigil-engine-schema","format":2,"parameters":[]}"#.into(),
        parameters(r#"{"key":"a","type":"text","default":true}"#),
        parameters(&format!("{a},{a}")),
    ] {
        assert!(Schema::from_json(refused.as_bytes()).is_err_and(|e| !e.is_empty()), "{refused}");
    }
    // The documents only the C++ reader refused do not write back as they were: engine_declaration refuses them.
    let int = r#""type":"int","default":1,"min":0,"max":1,"step":1"#;
    let rest = r#""label":"","group":"","advanced":false,"tooltip":"""#;
    for changed in [
        r#"{"key":"a","type":"bool","default":1}"#.to_string(),
        format!(r#"{{"key":"a",{int},"decimals":0.5,"unit":"",{rest}}}"#),
        format!(r#"{{"key":"a","type":"choice","default":0,"choices":[1],{rest}}}"#),
    ] {
        let document = json::write(&json::parse(parameters(&changed).as_bytes()).unwrap(), 2);
        if let Ok(s) = Schema::from_json(&document) {
            assert_ne!(s.to_json(), document, "{changed}");
        }
    }
}
