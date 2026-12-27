//! What the engine declares is what is committed: its parameters, default configuration, check catalog and
//! check metadata (names, texts, requirements, presets). A changed key loses what a user has set, a changed
//! default changes what is reported, so neither may happen by accident. After an intended change, look at
//! the difference that `VIGIL_RECORD=1 cargo test -p vigil-detection --test declaration` writes.

use std::path::{Path, PathBuf};

use vigil_detection::check::category_name;
use vigil_detection::engine::Engine;
use vigil_detection::rules::Game;
use vigil_formats::config::{EngineConfig, Schema};
use vigil_formats::json::{self, Value};

fn tests_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests")
}

/// Both sets of checks, and what the names of their files end with.
const GAMES: [(Game, &str); 2] = [(Game::V1_8_9, ""), (Game::V1_21_11, "-modern")];

/// The document is the committed one, or becomes it when asked to record.
#[track_caller]
fn same(rel: &str, mut mine: Vec<u8>) {
    mine.push(b'\n');
    if std::env::var_os("VIGIL_RECORD").is_some() {
        std::fs::write(tests_dir().join(rel), &mine).unwrap();
    }
    assert_eq!(String::from_utf8_lossy(&mine), String::from_utf8_lossy(&committed(rel)), "{rel}");
}

/// A committed text file without `\r`.
fn committed(rel: &str) -> Vec<u8> {
    let bytes = std::fs::read(tests_dir().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    bytes.into_iter().filter(|&b| b != b'\r').collect()
}

#[test]
fn the_schema_is_the_committed_declaration() {
    let e = Engine::new();
    same("fixtures/engine-schema.json", e.schema().to_json());
    assert_eq!(&Schema::from_json(&committed("fixtures/engine-schema.json")).unwrap(), e.schema());
    // Every parameter with a warning text declares a predicate and vice versa.
    for (game, _) in GAMES {
        let e = Engine::of(game);
        for (p, w) in e.schema().params.iter().zip(e.warn_predicates()) {
            assert_eq!(p.warns, w.is_some(), "{}", String::from_utf8_lossy(&p.key));
        }
    }
}

#[test]
fn the_defaults_are_the_committed_configuration() {
    for (game, name) in GAMES {
        let e = Engine::of(game);
        let defaults = EngineConfig::defaults(e.schema());
        assert_eq!(&defaults, e.config());
        same(&format!("fixtures/engine-config.default{name}.json"), defaults.to_json(e.schema(), 2));
    }
}

#[test]
fn the_check_catalog_is_the_committed_one() {
    let e = Engine::new();
    let mut root = Value::object();
    root.set("kind", Value::from("vigil-check-catalog"));
    let checks = e
        .checks()
        .iter()
        .map(|c| {
            let mut j = Value::object();
            j.set("id", Value::from(c.base.id));
            j.set("indicators", Value::Array(c.base.indicators.iter().map(|i| Value::from(i.id)).collect()));
            j
        })
        .collect();
    root.set("checks", Value::Array(checks));
    same("fixtures/formats/check-catalog.json", json::write(&root, 2));
}

#[test]
fn check_metadata_and_presets_are_the_committed_ones() {
    for (game, name) in GAMES {
        metadata(&Engine::of(game), &format!("fixtures/formats/checks{name}.json"));
    }
}

fn metadata(e: &Engine, file: &str) {
    let mut root = Value::object();
    root.set("kind", Value::from("vigil-checks"));
    let mut checks = Vec::new();
    for c in e.checks() {
        let b = &c.base;
        let mut j = Value::object();
        j.set("id", Value::from(b.id));
        j.set("name", Value::from(b.name));
        j.set("category", Value::from(category_name(b.category)));
        j.set("summary", Value::from(b.summary));
        j.set("about", Value::from(b.about));
        j.set("requirements", Value::Array(c.imp.requirements().into_iter().map(Value::from).collect()));
        j.set("tickSampling", Value::Bool(c.imp.supports_tick_sampling()));
        j.set("preset", Value::from(&e.schema().params[b.preset_param() as usize].key));
        let entries = b
            .presets
            .iter()
            .map(|p| {
                let mut pj = Value::object();
                pj.set("key", Value::from(&e.schema().params[p.param as usize].key));
                pj.set("relaxed", Value::Number(p.relaxed));
                pj.set("balanced", Value::Number(p.balanced));
                pj.set("strict", Value::Number(p.strict));
                pj
            })
            .collect();
        j.set("entries", Value::Array(entries));
        checks.push(j);
    }
    root.set("checks", Value::Array(checks));
    same(file, json::write(&root, 2));
    // Every preset's Balanced value is the parameter's default.
    for c in e.checks() {
        for p in &c.base.presets {
            assert_eq!(p.balanced, e.schema().params[p.param as usize].default, "{}", c.base.id);
        }
    }
}
