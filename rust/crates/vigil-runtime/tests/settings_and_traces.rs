//! The settings registry with the engine's declaration, the settings reaching the engine through the host, the diagnostics
//! settings, and the trace recorder. The expectations come from the C++ suite `host`; vigil-detection's tests of the same names
//! use a stand-in of the registry.

mod common;

use common::{Dir, golden, repo, serial};
use std::path::Path;
use vigil_detection::config::ParamView;
use vigil_detection::engine::Engine;
use vigil_detection::rules::Game;
use vigil_formats::config::{EngineConfig, ParamType, Schema};
use vigil_formats::json;
use vigil_formats::trace::{More, TraceHeader, WorldFrame, frame_line};
use vigil_runtime::declarations::{register_engine_settings, register_runtime_settings};
use vigil_runtime::host::{EngineHost, EngineState, HostFiles, HostOptions, config_digest};
use vigil_runtime::registry::Settings;
use vigil_runtime::support::{SettingsSync, TraceWriter, changed_settings, config_from_settings};

const DIGEST_CONFIG: u32 = 5;

/// A check's Sensitivity presets (tests/fixtures/formats/checks.json, which vigil-detection's
/// tests/declaration.rs holds to the engine's checks).
struct Presets {
    id: String,
    choice: String,
    /// Each controlled parameter: relaxed, balanced, strict.
    entries: Vec<(String, [f64; 3])>,
}

fn check_presets() -> Vec<Presets> {
    let root = json::parse(&std::fs::read(repo("tests/fixtures/formats/checks.json")).unwrap()).unwrap();
    let text = |v: &json::Value| String::from_utf8(v.as_text()).unwrap();
    let entry =
        |e: &json::Value| (text(e.get("key")), ["relaxed", "balanced", "strict"].map(|level| e.get(level).as_number()));
    let check = |c: &json::Value| Presets {
        id: text(c.get("id")),
        choice: text(c.get("preset")),
        entries: c.get("entries").items().iter().map(entry).collect(),
    };
    root.get("checks").items().iter().map(check).collect()
}

/// A preset applied through the registry as the interface applies it: each controlled parameter, then the
/// choice.
fn apply_preset(s: &mut Settings, c: &Presets, level: usize) {
    for (key, values) in &c.entries {
        s.set(s.index(key).unwrap(), values[level]);
    }
    s.set(s.index(&c.choice).unwrap(), level as f64);
}

/// Every preset-controlled parameter at its Strict value, built without the registry.
fn strict_config(schema: &Schema) -> EngineConfig {
    let mut c = EngineConfig::defaults(schema);
    for (key, values) in check_presets().iter().flat_map(|p| &p.entries) {
        c.values[schema.find(key.as_bytes()).unwrap()] = values[2];
    }
    c
}

/// A host with the engine's declaration and a registry that holds it, as the runtime starts.
fn host_and_registry() -> (EngineHost, Settings) {
    let mut host = EngineHost::new();
    host.initialize();
    let mut s = Settings::new(b"test");
    register_engine_settings(&mut s, host.schema());
    (host, s)
}

/// Starts the host without files; a failure stops it at once.
fn start(host: &mut EngineHost, now_ms: f64) {
    let quiet = HostOptions { restarts: 0, log: Some(Box::new(|_, _| {})) };
    assert!(host.start(HostFiles::default(), quiet, now_ms), "{}", host.status().reason);
}

/// The engine runs the host's configuration, bit for bit.
fn runs_the_hosts_config(host: &mut EngineHost) -> bool {
    host.rust().digest(DIGEST_CONFIG, 0) == Some(config_digest(host.config()))
}

/// The golden trace through a host of its own with `config`: the engine's whole state after it.
fn run_golden(frames: &[WorldFrame], config: Option<&EngineConfig>) -> Vec<u8> {
    let mut host = EngineHost::new();
    host.initialize();
    if let Some(c) = config {
        host.set_config(c);
    }
    start(&mut host, frames[0].time_ms);
    frames.iter().for_each(|f| host.frame(f));
    host.rust().dump()
}

// ── The declaration in the registry ──────────────────────────────────────────────────────────

/// The registry's defaults are the engine's, and its warnings ask the engine's predicates.
#[test]
fn the_registry_declares_the_engines_defaults() {
    let played = Engine::of(Game::V1_8_9);
    let warns = |n: usize, value: f64| played.warn_predicates()[n].is_some_and(|f| f(ParamView { value }));
    let (host, s) = host_and_registry();
    declares_the_defaults(&host, s, &warns);
}

fn declares_the_defaults(host: &EngineHost, mut s: Settings, warns: &dyn Fn(usize, f64) -> bool) {
    let schema = host.schema();
    assert!((0..schema.params.len()).all(|i| schema.find(&schema.params[i].key) == Some(i)), "each key once");
    assert_eq!(s.all().len(), schema.params.len());
    assert_eq!(&config_from_settings(&s, schema), host.config());
    let mut warned = 0;
    let mut shown = 0;
    for (n, p) in schema.params.iter().enumerate().filter(|(_, p)| p.warns) {
        warned += 1;
        let i = s.index(std::str::from_utf8(&p.key).unwrap()).unwrap();
        for v in [s.get(i).value, p.min, p.max, 0.0, 1.0] {
            s.set(i, v);
            let value = s.get(i).value;
            assert_eq!(s.warning_active(i), warns(n, value), "{} at {value}", s.get(i).key);
            shown += usize::from(s.warning_active(i));
        }
    }
    assert!(warned > 0 && shown > 0, "{warned} predicates declared, {shown} warnings shown");
}

/// Balanced is every controlled parameter's default after the registry's snapping, and every preset's value
/// lies in its parameter's range.
#[test]
fn presets_keep_the_registrys_defaults() {
    let (host, mut s) = host_and_registry();
    let checks = check_presets();
    assert!(checks.len() >= 10, "the catalog lists every check ({})", checks.len());
    for c in &checks {
        assert_eq!(s.find(&c.choice).unwrap().i(), 1, "{}: the default is Balanced", c.id);
        apply_preset(&mut s, c, 1);
        for (key, [relaxed, balanced, strict]) in &c.entries {
            assert!(s.find(key).unwrap().is_default(), "{key}: Balanced differs from the default");
            let p = &host.schema().params[host.schema().find(key.as_bytes()).unwrap()];
            assert_eq!(balanced.to_bits(), p.default.to_bits(), "{key}: Balanced is the declared default");
            let range = p.min..=p.max;
            assert!(range.contains(relaxed) && range.contains(strict), "{key}: presets in range");
        }
    }
}

// ── The settings reaching the engine ─────────────────────────────────────────────────────────

/// Registry changes reach the engine only through a sync between frames, bit for bit; a preset applied in
/// the registry reaches it; a configuration of another declaration is not taken as it is.
#[test]
fn settings_reach_the_engine_between_frames() {
    let _serial = serial();
    let frames = golden();
    let (mut host, mut s) = host_and_registry();
    let mut sync = SettingsSync::default();
    let first = sync.sync(host.schema(), &s).expect("the first sync hands over a snapshot");
    host.set_config(&first);
    assert!(sync.sync(host.schema(), &s).is_none(), "nothing changed, nothing handed over");
    start(&mut host, frames[0].time_ms);
    let index = |host: &EngineHost, key: &str| host.schema().find(key.as_bytes()).unwrap();
    let monitoring = index(&host, "general.monitoring");
    assert_eq!(host.config().values[monitoring], 1.0, "monitoring is on by default");

    s.set(s.index("general.monitoring").unwrap(), 0.0);
    assert_eq!(host.config().values[monitoring], 1.0, "a registry change does not reach the engine by itself");
    assert_eq!(config_from_settings(&s, host.schema()).values[monitoring], 0.0, "the registry's own view changes");
    let c = sync.sync(host.schema(), &s).expect("the next sync hands it over");
    host.set_config(&c);
    host.frame(&frames[0]);
    assert!(runs_the_hosts_config(&mut host) && host.config().values[monitoring] == 0.0);

    let reach = s.index("checks.reach.threshold").unwrap();
    s.set(reach, 3.35); // snapped to the 0.05 step by the registry
    let c = sync.sync(host.schema(), &s).unwrap();
    host.set_config(&c);
    host.frame(&frames[1]);
    let arrived = host.config().values[index(&host, "checks.reach.threshold")];
    assert_eq!(arrived.to_bits(), s.get(reach).value.to_bits(), "values arrive bit for bit");
    assert!((arrived - 3.35).abs() < 1e-9 && runs_the_hosts_config(&mut host));

    let presets = check_presets();
    apply_preset(&mut s, presets.iter().find(|c| c.id == "bhop").unwrap(), 2);
    let c = sync.sync(host.schema(), &s).unwrap();
    host.set_config(&c);
    host.frame(&frames[2]);
    assert_eq!(host.config().values[index(&host, "checks.bhop.maxAirTicks")], 9.0);
    assert!(s.find("checks.bhop.preset").unwrap().i() == 2 && runs_the_hosts_config(&mut host));

    host.set_config(&EngineConfig { values: vec![1.0] });
    assert_eq!(host.config(), &EngineConfig::defaults(host.schema()), "another declaration's: the defaults");
    let mut twin = EngineHost::new();
    twin.initialize();
    let mut theirs = twin.config().clone();
    theirs.values[index(&twin, "checks.reach.threshold")] = 3.5;
    host.set_config(&theirs);
    assert_eq!(host.config(), &theirs, "a twin host's snapshot of the same declaration is adopted");
    host.frame(&frames[3]);
    assert!(runs_the_hosts_config(&mut host));
    assert_eq!(host.status().state, EngineState::Running, "{}", host.status().reason);
    host.shutdown();
}

/// Two hosts with different configurations, fed the same frames alternately, each reach exactly the state
/// they reach alone.
#[test]
fn two_hosts_share_nothing() {
    let _serial = serial();
    let frames = golden();
    let (mut a, mut b) = (EngineHost::new(), EngineHost::new());
    a.initialize();
    b.initialize();
    let strict = strict_config(b.schema());
    b.set_config(&strict);
    start(&mut a, frames[0].time_ms);
    start(&mut b, frames[0].time_ms);
    for f in &frames {
        a.frame(f);
        b.frame(f);
    }
    let (da, db) = (a.rust().dump(), b.rust().dump());
    assert!(!da.is_empty() && da == run_golden(&frames, None), "the default engine is unaffected by its neighbour");
    assert!(!db.is_empty() && db == run_golden(&frames, Some(&strict)), "and so is the strict one");
    assert_ne!(da, db, "the two configurations really differ");
}

/// The document the host hands the engine is the one it runs, with every parameter moved off its default to
/// digits that need 17 significant places.
#[test]
fn every_parameter_moved_reaches_the_engine() {
    let _serial = serial();
    let mut host = EngineHost::new();
    host.initialize();
    let moved = |p: &vigil_formats::config::ParamSpec| match p.ty {
        ParamType::Bool => 1.0 - p.default,
        ParamType::Float => p.default + 0.1 + 1.0 / 3.0,
        _ => p.default + 1.0,
    };
    let odd = EngineConfig { values: host.schema().params.iter().map(moved).collect() };
    host.set_config(&odd);
    start(&mut host, 0.0);
    assert_eq!(host.rust().digest(DIGEST_CONFIG, 0), Some(config_digest(&odd)));
    assert_ne!(config_digest(&odd), config_digest(&EngineConfig::defaults(host.schema())));
}

// ── The diagnostics settings ─────────────────────────────────────────────────────────────────

/// What a config.json gives the diagnostics setting, which no page shows.
#[test]
fn the_diagnostics_settings_load() {
    let _serial = serial();
    let dir = Dir::new("diagnostics");
    let path = dir.0.join("config.json");
    let mut s = Settings::new(b"test");
    register_runtime_settings(&mut s);
    let i = s.index("diagnostics.recordTape").unwrap();
    assert!(s.get(i).group.is_empty(), "not shown in Settings");
    s.set_path(&path);
    let with = |settings: &str| format!(r#"{{"format":1,"settings":{settings}}}"#);
    for (text, want) in [
        (with("{}"), false),
        (with(r#"{"diagnostics.recordTape":true}"#), true),
        (with(r#"{"diagnostics.recordTape":3}"#), true),
        (with(r#"{"diagnostics.recordTape":null}"#), false),
        (with(r#"{"diagnostics.recordTape":"yes"}"#), false),
        (r#"{"settings":[1,2]}"#.into(), false),
        ("not json".into(), false),
    ] {
        s.reset(i);
        std::fs::write(&path, &text).unwrap();
        s.load();
        assert_eq!(s.get(i).b(), want, "{text}");
    }
    s.reset(i);
    s.set_path(&dir.0.join("no-such-config.json"));
    assert!(!s.load(), "no file");
    assert!(!s.get(i).b(), "the default");
}

/// Settings of earlier versions that are gone leave the file when it is saved; one that this version only does not know stays.
#[test]
fn settings_that_are_gone_leave_the_file() {
    let _serial = serial();
    let dir = Dir::new("old-switches");
    let path = dir.0.join("config.json");
    let mut s = Settings::new(b"test");
    register_runtime_settings(&mut s);
    assert!(s.index("diagnostics.runtime").is_none() && s.index("diagnostics.jniShadow").is_none());
    s.set_path(&path);
    std::fs::write(
        &path,
        r#"{"format":1,"settings":{"diagnostics.jniShadow":false,"diagnostics.runtime":1,"later.setting":7}}"#,
    )
    .unwrap();
    assert!(s.load());
    s.set(s.index("diagnostics.recordTape").unwrap(), 1.0);
    assert!(s.save());
    let saved = vigil_formats::json::parse(&std::fs::read(&path).unwrap()).unwrap();
    let settings = saved.get("settings");
    assert!(settings.find("diagnostics.runtime").is_none() && settings.find("diagnostics.jniShadow").is_none());
    assert_eq!(settings.get("later.setting").as_number(), 7.0);
    assert!(settings.get("diagnostics.recordTape").as_bool());
}

// ── The trace recorder ───────────────────────────────────────────────────────────────────────

/// Status, Diagnostics, Record this session: the file reads back as what was recorded, frame for frame.
#[test]
fn the_trace_recorder_writes_what_it_was_given() {
    let dir = Dir::new("trace-writer");
    let frames = golden();
    let header = TraceHeader { vigil: b"test".to_vec(), build: b"runtime tests".to_vec(), ..TraceHeader::default() };
    let path = dir.0.join("traces").join("t.vtrace"); // the folder is made
    let mut w = TraceWriter::default();
    assert!(!w.active() && w.start(path.to_str().unwrap(), &header) && w.active());
    frames[..50].iter().for_each(|f| w.write(f, &[], &More::default()));
    w.stop("stopped");
    w.write(&frames[50], &[], &More::default()); // after the stop: nothing
    assert!(!w.active() && w.frames() == 50 && w.stop_reason() == "stopped");
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(w.bytes(), bytes.len() as u64);
    let back = vigil_formats::trace::read(&bytes).expect("it reads back");
    assert_eq!((&back.header.vigil[..], &back.header.build[..]), (&b"test"[..], &b"runtime tests"[..]));
    let lines = |f: &[WorldFrame]| f.iter().map(frame_line).collect::<Vec<_>>();
    assert_eq!(lines(&back.frames), lines(&frames[..50]));
}

/// The first frame says which settings are not the default, a later one what has changed.
#[test]
fn a_recording_holds_the_settings_that_were_changed() {
    let (host, _) = host_and_registry();
    let (schema, defaults) = (host.schema(), EngineConfig::defaults(host.schema()));
    let k = schema.find(b"checks.reach.threshold").unwrap();
    let mut other = defaults.clone();
    other.values[k] += 0.25;
    let changed = vec![(b"checks.reach.threshold".to_vec(), other.values[k])];
    assert_eq!(changed_settings(schema, None, &defaults), []);
    assert_eq!(changed_settings(schema, None, &other), changed);
    assert_eq!(changed_settings(schema, Some(&other), &other), []);
    let back = vec![(b"checks.reach.threshold".to_vec(), defaults.values[k])];
    assert_eq!(changed_settings(schema, Some(&other), &defaults), back);
}

/// The user's data folder is found when `VIGIL_DATA_DIR` names none (paths::tests covers the choice).
#[test]
fn the_local_app_data_folder_is_found() {
    let folder = vigil_runtime::sys::local_app_data().expect("a folder");
    // (Elsewhere than on Windows nobody may have made it yet; Vigil does.)
    assert!(folder.is_absolute() && (Path::new(&folder).is_dir() || cfg!(not(windows))));
}

/// "Reset" leaves nothing marked as changed, also where the default is an f32 that its step does not meet exactly.
#[test]
fn a_reset_setting_counts_as_unchanged() {
    let (_, mut s) = host_and_registry();
    for i in 0..s.all().len() {
        s.reset(i);
        assert!(s.get(i).is_default(), "{}", s.get(i).key);
    }
}
