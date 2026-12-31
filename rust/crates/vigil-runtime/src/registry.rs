//! The settings registry: declarations, clamping and snapping, revisions, unknown keys kept and written back, a `config.json` that is
//! the same to the byte for the same settings (through `vigil-formats`), the debounced save and the legacy import. Strings are bytes.

use crate::{log, sys};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use vigil_formats::json::{self, Value};
use vigil_jni::record;
use vigil_jni::tape::{Value as TapeValue, tag};
use vigil_jni::taps::file as file_ops;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingType {
    Bool,
    Int,
    Float,
    Choice,
    Key,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettingRange {
    pub min: f64,
    pub max: f64,
    /// 0 = continuous.
    pub step: f64,
    pub decimals: i32,
    pub unit: &'static str,
}

impl Default for SettingRange {
    fn default() -> Self {
        SettingRange { min: 0.0, max: 1.0, step: 0.0, decimals: 2, unit: "" }
    }
}

#[derive(Clone, Debug)]
pub struct Setting {
    pub key: String,
    pub label: String,
    pub tooltip: String,
    pub warning: String,
    pub group: String,
    pub kind: SettingType,
    pub range: SettingRange,
    pub choices: Vec<String>,
    pub advanced: bool,
    pub deferred: bool,
    /// When set, `warning` is shown while this returns true.
    pub warn_when: Option<Warn>,
    pub value: f64,
    pub def: f64,
    pub text: Vec<u8>,
    pub text_def: Vec<u8>,
}

impl Setting {
    fn new(key: &str, label: &str, tooltip: &str, kind: SettingType) -> Setting {
        Setting {
            key: key.into(),
            label: label.into(),
            tooltip: tooltip.into(),
            warning: String::new(),
            group: String::new(),
            kind,
            range: SettingRange::default(),
            choices: Vec::new(),
            advanced: false,
            deferred: false,
            warn_when: None,
            value: 0.0,
            def: 0.0,
            text: Vec::new(),
            text_def: Vec::new(),
        }
    }
    pub fn b(&self) -> bool {
        self.value != 0.0
    }
    pub fn i(&self) -> i32 {
        self.value as i32
    }
    pub fn f(&self) -> f32 {
        self.value as f32
    }
    pub fn is_default(&self) -> bool {
        if self.kind == SettingType::Text {
            return self.text == self.text_def;
        }
        // Some defaults were declared as f32 (0.8 is 0.80000001192 then); no setting has steps this small.
        (self.value - self.def).abs() < 1e-6
    }

    /// `Setting::set` without the registry's touch: the value `v` becomes, or None when unchanged.
    fn settled(&self, mut v: f64) -> Option<f64> {
        match self.kind {
            SettingType::Bool => v = if v != 0.0 { 1.0 } else { 0.0 },
            SettingType::Int | SettingType::Choice | SettingType::Key => v = v.round(),
            _ => {}
        }
        if matches!(self.kind, SettingType::Int | SettingType::Float) {
            if self.range.step > 0.0 {
                v = self.range.min + ((v - self.range.min) / self.range.step).round() * self.range.step;
            }
            v = clamp(v, self.range.min, self.range.max);
        }
        if self.kind == SettingType::Choice && !self.choices.is_empty() {
            v = clamp(v, 0.0, (self.choices.len() - 1) as f64);
        }
        if (v - self.value).abs() < 1e-12 { None } else { Some(v) }
    }
}

/// `std::clamp(v, lo, hi)`: `v < lo ? lo : hi < v ? hi : v`.
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

/// A warning predicate (`Setting::warnWhen`): the registry and the setting's index (a predicate may read
/// another setting, as the sound volume's reads the sound mode).
#[derive(Clone)]
pub struct Warn(pub std::sync::Arc<WarnFn>);

/// The predicate behind a [`Warn`].
pub type WarnFn = dyn Fn(&Settings, usize) -> bool + Send + Sync;

impl std::fmt::Debug for Warn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Warn")
    }
}

impl Warn {
    pub fn new(f: impl Fn(&Settings, usize) -> bool + Send + Sync + 'static) -> Warn {
        Warn(std::sync::Arc::new(f))
    }
}

#[derive(Debug)]
pub struct Settings {
    settings: Vec<Setting>,
    /// Where each one is in `settings`, by its key.
    places: HashMap<String, usize>,
    /// Keys this version doesn't know, kept as compact JSON text and written back.
    unknown: Vec<(Vec<u8>, Vec<u8>)>,
    path: PathBuf,
    /// `VIGIL_VERSION_STRING`, written as `writtenBy`.
    written_by: Vec<u8>,
    revision: u64,
    dirty: bool,
    dirty_since_ms: f64,
}

/// Settings that earlier versions had and that say nothing to this one. The next save leaves them out of the file.
const GONE: [&[u8]; 17] = [
    b"alerts.sound",
    b"data.recordMatches",
    b"data.recordMinutes",
    b"data.recordRoom",
    b"data.recordSize",
    b"diagnostics.cppEngine",
    b"diagnostics.cppServices",
    b"diagnostics.cppUi",
    b"diagnostics.engineShadow",
    b"diagnostics.jniShadow",
    b"diagnostics.runtime",
    b"diagnostics.servicesShadow",
    b"diagnostics.viewQueries",
    b"exempt.teammates",
    b"general.analyzeSelf",
    b"utilities.autoGg.delay",
    b"utilities.autoGlhf.delay",
];
/// A setting that a file does not have yet, the one that it begins with, and the value of that one that nobody chose.
const BEGINS_WITH: [(&str, &str, Option<f64>); 3] = [
    ("ui.alertSoundVolume", "ui.soundVolume", None),
    ("utilities.autoGg.wait", "utilities.autoGg.delay", Some(1000.0)),
    ("utilities.autoGlhf.wait", "utilities.autoGlhf.delay", Some(1000.0)),
];

impl Settings {
    pub fn new(written_by: &[u8]) -> Settings {
        Settings {
            settings: Vec::new(),
            places: HashMap::new(),
            unknown: Vec::new(),
            path: PathBuf::new(),
            written_by: written_by.to_vec(),
            revision: 1,
            dirty: false,
            dirty_since_ms: 0.0,
        }
    }

    fn add(&mut self, s: Setting) -> usize {
        if let Some(i) = self.index(&s.key) {
            return i; // idempotent registration
        }
        self.places.insert(s.key.clone(), self.settings.len());
        self.settings.push(s);
        self.settings.len() - 1
    }

    pub fn add_bool(&mut self, key: &str, label: &str, def: bool, tooltip: &str) -> usize {
        let mut s = Setting::new(key, label, tooltip, SettingType::Bool);
        s.def = if def { 1.0 } else { 0.0 };
        s.value = s.def;
        self.add(s)
    }
    pub fn add_int(&mut self, key: &str, label: &str, def: i32, mut range: SettingRange, tooltip: &str) -> usize {
        let mut s = Setting::new(key, label, tooltip, SettingType::Int);
        if range.step <= 0.0 {
            range.step = 1.0;
        }
        range.decimals = 0;
        s.range = range;
        s.def = f64::from(def);
        s.value = s.def;
        self.add(s)
    }
    pub fn add_float(&mut self, key: &str, label: &str, def: f64, range: SettingRange, tooltip: &str) -> usize {
        let mut s = Setting::new(key, label, tooltip, SettingType::Float);
        s.range = range;
        s.def = def;
        s.value = def;
        self.add(s)
    }
    pub fn add_choice(&mut self, key: &str, label: &str, def: i32, choices: Vec<String>, tooltip: &str) -> usize {
        let mut s = Setting::new(key, label, tooltip, SettingType::Choice);
        s.choices = choices;
        s.def = f64::from(def);
        s.value = s.def;
        self.add(s)
    }
    pub fn add_key(&mut self, key: &str, label: &str, def_vk: i32, tooltip: &str) -> usize {
        let mut s = Setting::new(key, label, tooltip, SettingType::Key);
        s.def = f64::from(def_vk);
        s.value = s.def;
        self.add(s)
    }
    pub fn add_text(&mut self, key: &str, label: &str, def: &[u8], tooltip: &str) -> usize {
        let mut s = Setting::new(key, label, tooltip, SettingType::Text);
        s.text_def = def.to_vec();
        s.text = def.to_vec();
        self.add(s)
    }

    pub fn index(&self, key: &str) -> Option<usize> {
        self.places.get(key).copied()
    }
    pub fn find(&self, key: &str) -> Option<&Setting> {
        self.index(key).map(|i| &self.settings[i])
    }
    pub fn get(&self, i: usize) -> &Setting {
        &self.settings[i]
    }
    /// For declaration metadata (group, warning, …); values change through [`Settings::set`].
    pub fn meta(&mut self, i: usize) -> &mut Setting {
        &mut self.settings[i]
    }
    pub fn all(&self) -> &[Setting] {
        &self.settings
    }
    pub fn get_bool(&self, key: &str, fallback: bool) -> bool {
        self.find(key).map_or(fallback, Setting::b)
    }
    pub fn get_number(&self, key: &str, fallback: f64) -> f64 {
        self.find(key).map_or(fallback, |s| s.value)
    }
    /// Indices of the settings whose key starts with `prefix`, in declaration order.
    pub fn with_prefix(&self, prefix: &str) -> Vec<usize> {
        (0..self.settings.len()).filter(|&i| self.settings[i].key.starts_with(prefix)).collect()
    }

    /// `Setting::warningActive`.
    pub fn warning_active(&self, i: usize) -> bool {
        let s = &self.settings[i];
        !s.warning.is_empty() && s.warn_when.as_ref().is_some_and(|w| (w.0)(self, i))
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn touch(&mut self) {
        self.revision += 1;
        self.dirty = true;
    }

    /// `Setting::set`: clamps and snaps; a change bumps the revision.
    pub fn set(&mut self, i: usize, v: f64) {
        if let Some(v) = self.settings[i].settled(v) {
            self.settings[i].value = v;
            self.touch();
        }
    }
    pub fn set_text(&mut self, i: usize, v: &[u8]) {
        if self.settings[i].text == v {
            return;
        }
        self.settings[i].text = v.to_vec();
        self.touch();
    }
    pub fn reset(&mut self, i: usize) {
        if self.settings[i].kind == SettingType::Text {
            let d = self.settings[i].text_def.clone();
            self.set_text(i, &d);
        } else {
            let d = self.settings[i].def;
            self.set(i, d);
        }
    }

    pub fn set_path(&mut self, path: &Path) {
        self.path = path.to_path_buf();
    }
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&mut self) -> bool {
        if self.path.as_os_str().is_empty() {
            return false;
        }
        let Ok(text) = std::fs::read(&self.path) else { return false };
        let root = match json::parse(&text) {
            Ok(v) if v.is_object() => v,
            Ok(_) => return self.parse_failed(""),
            Err(e) => return self.parse_failed(e.0),
        };
        let mut applied = 0;
        self.unknown.clear();
        for (key, v) in root.get("settings").members() {
            let Some(i) = std::str::from_utf8(key).ok().and_then(|k| self.index(k)) else {
                if GONE.contains(&key.as_slice()) {
                    // (What another setting begins with is taken over below.)
                    applied += i32::from(BEGINS_WITH.iter().any(|(_, old, _)| old.as_bytes() == key.as_slice()));
                    continue;
                }
                // Another version's key: kept and written back unchanged.
                if self.unknown.len() < 512 {
                    self.unknown.push((key.clone(), json::write(v, -1)));
                }
                continue;
            };
            if self.settings[i].kind == SettingType::Text {
                if v.is_string() {
                    self.settings[i].text = v.as_text();
                    applied += 1;
                }
            } else if v.is_bool() {
                let v = if v.as_bool() { 1.0 } else { 0.0 };
                if self.settings[i].kind == SettingType::Bool {
                    self.settings[i].value = v;
                } else {
                    self.set(i, v); // written by hand: into the setting's range
                }
                applied += 1;
            } else if v.is_number() && v.as_number().is_finite() {
                self.set(i, v.as_number());
                applied += 1;
            }
        }
        for (new, old, usual) in BEGINS_WITH {
            let saved = root.get("settings");
            let before = saved.get(old);
            if let Some(i) = self.index(new)
                && !saved.get(new).is_number()
                && before.is_number()
                && before.as_number().is_finite()
                && Some(before.as_number()) != usual
            {
                self.set(i, before.as_number());
            }
        }
        // (There were two switches for what is one file now: whoever had either on has it on.)
        if root.get("settings").get("data.recordMatches").as_bool()
            && let Some(i) = self.index("data.films")
        {
            self.set(i, 1.0);
        }
        // (A detection had two sounds with a switch each. Whoever has not chosen yet hears what they heard.)
        let saved = root.get("settings");
        let (note, own) = (saved.get("alerts.sound"), saved.get("ui.sounds"));
        if !saved.get("alerts.tone").is_number()
            && (note.is_bool() || own.is_number())
            && let Some(i) = self.index("alerts.tone")
        {
            let note = !note.is_bool() || note.as_bool();
            let own = own.is_number() && own.as_number() != 0.0;
            self.set(i, f64::from(u8::from(note) + 2 * u8::from(own)));
        }
        self.dirty = false;
        self.revision += 1;
        let mut line = format!("config: loaded {applied} values from ").into_bytes();
        line.extend_from_slice(&sys::ansi(&self.path));
        log::write(b"vigil", &line);
        true
    }

    fn parse_failed(&self, err: &str) -> bool {
        log::write(b"vigil", format!("config: parse failed ({err}); using defaults").as_bytes());
        false
    }

    pub fn save(&mut self) -> bool {
        if self.path.as_os_str().is_empty() {
            return false;
        }
        let mut values = Value::object();
        for s in &self.settings {
            let v = match s.kind {
                SettingType::Text => Value::str(&s.text),
                SettingType::Bool => Value::Bool(s.b()),
                _ => Value::Number(s.value),
            };
            values.set(&s.key, v);
        }
        for (k, text) in &self.unknown {
            if let Ok(v) = json::parse(text) {
                values.set(k, v);
            }
        }
        let mut root = Value::object();
        root.set("format", Value::num(1));
        root.set("product", Value::str("Vigil"));
        root.set("writtenBy", Value::str(&self.written_by));
        root.set("settings", values);
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        let text = json::write(&root, 2);
        if std::fs::write(&tmp, &text).is_err() {
            return false;
        }
        let mut ok = std::fs::rename(&tmp, &self.path).is_ok();
        if !ok {
            let _ = std::fs::remove_file(&self.path);
            ok = std::fs::rename(&tmp, &self.path).is_ok();
        }
        self.dirty = false;
        if ok {
            file_replaced(&sys::ansi(&self.path), &crate::secrets::config(&text));
        }
        ok
    }

    /// Writes the file if a setting changed since it was written.
    pub fn save_changes(&mut self) {
        if self.dirty {
            self.save();
        }
    }

    /// An undeclared key of the file that is true or false.
    /// A text that an older version kept.
    pub fn unknown_text(&self, key: &str) -> Option<Vec<u8>> {
        let (_, text) = self.unknown.iter().find(|(k, _)| k == key.as_bytes())?;
        json::parse(text).ok().filter(Value::is_string).map(|v| v.as_text())
    }

    pub fn unknown_bool(&self, key: &str) -> Option<bool> {
        let (_, text) = self.unknown.iter().find(|(k, _)| k == key.as_bytes())?;
        json::parse(text).ok().filter(Value::is_bool).map(|v| v.as_bool())
    }

    /// Call periodically; persists at most once per second after a change.
    pub fn tick(&mut self, now_ms: f64) {
        if !self.dirty {
            self.dirty_since_ms = 0.0;
            return;
        }
        if self.dirty_since_ms == 0.0 {
            self.dirty_since_ms = now_ms;
        }
        if now_ms - self.dirty_since_ms >= 1000.0 {
            self.save();
            self.dirty_since_ms = 0.0;
        }
    }

    /// Imports a legacy key/value file once (bool and number fields). Returns the number applied.
    pub fn import_legacy(&mut self, legacy: &Path, mapping: &[(&str, &str)]) -> i32 {
        let Ok(text) = std::fs::read(legacy) else { return 0 };
        let Ok(root) = json::parse(&text) else { return 0 };
        if !root.is_object() {
            return 0;
        }
        let mut applied = 0;
        for (from, to) in mapping {
            let (Some(v), Some(i)) = (root.find(from), self.index(to)) else { continue };
            if v.is_bool() {
                self.set(i, if v.as_bool() { 1.0 } else { 0.0 });
                applied += 1;
            } else if v.is_number() {
                self.set(i, v.as_number());
                applied += 1;
            }
        }
        applied
    }
}

/// FNV-1a 64 (`core/file_events.h` `files::digest`).
pub fn digest(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// `files::replaced`: the tape's `file` channel.
pub fn file_replaced(path: &[u8], data: &[u8]) {
    file_event(file_ops::REPLACE, path, data);
}

/// `files::appended`.
pub fn file_appended(path: &[u8], data: &[u8]) {
    file_event(file_ops::APPEND, path, data);
}

fn file_event(op: u16, path: &[u8], data: &[u8]) {
    let outs = vec![TapeValue::Bytes(path.to_vec()), TapeValue::U64(data.len() as u64), TapeValue::U64(digest(data))];
    record::exchange(tag::FILE, op, outs, Vec::new);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_setting_begins_with_the_one_before_it() {
        let dir = std::env::temp_dir().join(format!("vigil-runtime-begins-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let after = |text: &str| {
            let mut s = Settings::new(b"test");
            let range = |max| SettingRange { max, ..Default::default() };
            s.add_float("ui.soundVolume", "", 0.5, SettingRange { step: 0.05, ..range(1.0) }, "");
            let loud = s.add_float("ui.alertSoundVolume", "", 0.5, SettingRange { step: 0.05, ..range(1.0) }, "");
            let wait = s.add_int("utilities.autoGg.wait", "", 0, range(5000.0), "");
            std::fs::write(&path, text).unwrap();
            s.set_path(&path);
            assert!(s.load());
            (s.get(loud).value, s.get(wait).value)
        };
        let near = |(a, b): (f64, f64), (c, d): (f64, f64)| (a - c).abs() < 1e-6 && (b - d).abs() < 1e-6;
        assert!(near(after(r#"{"settings":{"ui.soundVolume":0.2,"utilities.autoGg.delay":1000}}"#), (0.2, 0.0)));
        assert!(near(after(r#"{"settings":{"utilities.autoGg.delay":2500}}"#), (0.5, 2500.0)), "somebody chose that");
        let both = r#"{"settings":{"ui.soundVolume":0.2,"ui.alertSoundVolume":0.9,"utilities.autoGg.delay":2500,"utilities.autoGg.wait":100}}"#;
        assert!(near(after(both), (0.9, 100.0)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_switch_for_what_were_two() {
        let dir = std::env::temp_dir().join(format!("vigil-runtime-films-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let after = |text: &str| {
            let mut s = Settings::new(b"test");
            s.add_bool("data.films", "", false, "");
            std::fs::write(&path, text).unwrap();
            s.set_path(&path);
            assert!(s.load());
            (s.get_bool("data.films", false), s.unknown_text("storage.traces"))
        };
        assert!(after(r#"{"settings":{"data.films":false,"data.recordMatches":true}}"#).0);
        assert!(after(r#"{"settings":{"data.films":true,"data.recordMatches":false}}"#).0);
        assert!(!after(r#"{"settings":{"data.recordMatches":false}}"#).0);
        let folder = after(r#"{"settings":{"storage.traces":"D:\\x"}}"#).1;
        assert_eq!(folder.as_deref(), Some(&b"D:\\x"[..]), "the older recordings are still found");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `alerts.tone`: 0 off, 1 the note, 2 Vigil's own sounds, 3 both.
    #[test]
    fn the_sound_of_a_detection_stays_as_it_was() {
        let dir = std::env::temp_dir().join(format!("vigil-runtime-tone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let after = |text: &str| {
            let mut s = Settings::new(b"test");
            let of = |max| SettingRange { max, ..Default::default() };
            s.add_int("ui.sounds", "", 0, of(2.0), "");
            let tone = s.add_int("alerts.tone", "", 1, of(3.0), "");
            std::fs::write(&path, text).unwrap();
            s.set_path(&path);
            assert!(s.load());
            s.get(tone).value
        };
        for (note, own, tone) in [("false", 0, 0.0), ("true", 0, 1.0), ("false", 1, 2.0), ("true", 2, 3.0)] {
            assert_eq!(
                after(&format!(r#"{{"settings":{{"alerts.sound":{note},"ui.sounds":{own}}}}}"#)),
                tone,
                "{note} {own}"
            );
        }
        assert_eq!(
            after(r#"{"settings":{"alerts.sound":true,"ui.sounds":2,"alerts.tone":0}}"#),
            0.0,
            "somebody chose that"
        );
        assert_eq!(after(r#"{"settings":{}}"#), 1.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn declarations_values_and_config_json() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = Settings::new(b"1.0-test");
        let f = s.add_float(
            "t.float",
            "F",
            1.5,
            SettingRange { min: 0.0, max: 10.0, step: 0.5, decimals: 1, unit: "" },
            "",
        );
        let i = s.add_int("t.int", "I", 2, SettingRange { min: 1.0, max: 6.0, ..Default::default() }, "");
        let c = s.add_choice("t.choice", "C", 0, vec!["a".into(), "b".into()], "");
        let b = s.add_bool("t.bool", "B", true, "");
        let t = s.add_text("t.text", "T", b"x", "");
        assert_eq!(s.add_bool("t.bool", "again", false, ""), b, "idempotent");
        assert_eq!(s.get(i).range.step, 1.0);
        let r0 = s.revision();
        s.set(f, 3.3);
        assert_eq!(s.get(f).value, 3.5);
        s.set(f, 99.0);
        assert_eq!(s.get(f).value, 10.0);
        s.set(i, 2.5);
        assert_eq!(s.get(i).value, 3.0, "half away from zero");
        s.set(c, 7.0);
        assert_eq!(s.get(c).value, 1.0);
        s.set(c, 1.0);
        assert_eq!(s.revision(), r0 + 4, "an unchanged value does not bump");

        let dir = std::env::temp_dir().join(format!("vigil-runtime-registry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            br#"{"settings":{"t.bool":false,"t.int":9,"t.text":"y","future.key":{"a":[1,true]},"t.float":"no"}}"#,
        )
        .unwrap();
        s.set_path(&path);
        assert!(s.load());
        assert!(!s.get(b).b());
        assert_eq!(s.get(i).value, 6.0);
        assert_eq!(s.get(t).text, b"y");
        assert_eq!(s.get(f).value, 10.0);
        assert!(s.save());
        let expect = "{\n  \"format\": 1,\n  \"product\": \"Vigil\",\n  \"writtenBy\": \"1.0-test\",\n  \"settings\": {\n    \
                      \"t.float\": 10,\n    \"t.int\": 6,\n    \"t.choice\": 1,\n    \"t.bool\": false,\n    \"t.text\": \"y\",\n    \
                      \"future.key\": {\n      \"a\": [\n        1,\n        true\n      ]\n    }\n  }\n}";
        assert_eq!(String::from_utf8(std::fs::read(&path).unwrap()).unwrap(), expect);

        // Written by hand: what no setting can be is left out, and the rest comes into its range.
        for (text, int, float) in [
            ("{\"settings\":{\"t.int\":false,\"t.float\":nan}}", 1.0, 10.0),
            ("{\"settings\":{\"t.int\":inf,\"t.float\":-3}}", 1.0, 0.0),
        ] {
            std::fs::write(&path, text).unwrap();
            assert!(s.load());
            assert_eq!((s.get(i).value, s.get(f).value), (int, float), "{text}");
        }
        s.set(i, 6.0);
        s.set(f, 10.0);
        assert!(s.save());

        s.touch();
        s.tick(5000.0);
        s.set(i, 1.0);
        s.tick(5999.0);
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"t.int\": 6"), "not before a second");
        s.tick(6000.0);
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"t.int\": 1"), "saved after a second");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(digest(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
