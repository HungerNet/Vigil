//! The settings registry as the interface sees it (P7C_PLAN.md D7). The registry stays C++
//! (`core/settings`); this is its mirror behind the host: the declarations once, the values again
//! whenever the registry's revision changes, and every write through the registry itself
//! (`Setting::set` — clamping, snapping, the revision and the save stay C++), after which the values
//! are read back, so the rest of the frame sees what C++ stored, as in C++.

use std::collections::HashMap;

use vigil_detection::engine::Engine;
use vigil_formats::config::EngineConfig;

use crate::host::{Action, Host, Query};
use crate::wire::{Bad, Reader, Writer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingType {
    #[default]
    Bool,
    Int,
    Float,
    Choice,
    Key,
    Text,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingRange {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub decimals: i32,
    pub unit: String,
}

/// `Setting`: the declaration and the current value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setting {
    pub key: String,
    pub label: String,
    pub tooltip: String,
    pub warning: String,
    pub group: String,
    pub ty: SettingType,
    pub range: SettingRange,
    pub choices: Vec<String>,
    pub advanced: bool,
    pub deferred: bool,
    pub value: f64,
    pub def: f64,
    pub text: String,
    pub text_def: String,
    /// `warningActive()` as C++ evaluated it for the current value.
    pub warning_active: bool,
}

impl Setting {
    pub fn b(&self) -> bool {
        self.value != 0.0
    }
    /// `static_cast<int>(value)`.
    pub fn i(&self) -> i32 {
        trunc_d(self.value)
    }
    pub fn f(&self) -> f32 {
        self.value as f32
    }
    /// `isDefault`.
    pub fn is_default(&self) -> bool {
        if self.ty == SettingType::Text {
            return self.text == self.text_def;
        }
        // As in the registry: some defaults were declared as f32.
        (self.value - self.def).abs() < 1e-6
    }
}

/// `static_cast<int>(double)` on MSVC x64 (`cvttsd2si`): truncation; NaN and values outside `int`
/// give `INT_MIN`.
pub fn trunc_d(v: f64) -> i32 {
    if v.is_nan() || v >= 2_147_483_648.0 || v <= -2_147_483_649.0 { i32::MIN } else { v as i32 }
}

/// The registry's mirror.
#[derive(Debug, Default)]
pub struct Settings {
    list: Vec<Setting>,
    index: HashMap<String, usize>,
    revision: u64,
    declared: bool,
}

fn read_decls(r: &mut Reader<'_>) -> Result<Vec<Setting>, Bad> {
    let mut v = Vec::new();
    for _ in 0..r.count()? {
        let mut s = Setting {
            key: r.string()?,
            label: r.string()?,
            tooltip: r.string()?,
            warning: r.string()?,
            group: r.string()?,
            ty: match r.i32()? {
                1 => SettingType::Int,
                2 => SettingType::Float,
                3 => SettingType::Choice,
                4 => SettingType::Key,
                5 => SettingType::Text,
                _ => SettingType::Bool,
            },
            range: SettingRange { min: r.f64()?, max: r.f64()?, step: r.f64()?, decimals: r.i32()?, unit: r.string()? },
            ..Setting::default()
        };
        for _ in 0..r.count()? {
            s.choices.push(r.string()?);
        }
        s.advanced = r.bool()?;
        s.deferred = r.bool()?;
        s.def = r.f64()?;
        s.text_def = r.string()?;
        v.push(s);
    }
    Ok(v)
}

impl Settings {
    pub fn new() -> Settings {
        Settings::default()
    }

    /// A registry built from declarations (tests and offline tools).
    pub fn from_list(list: Vec<Setting>) -> Settings {
        let mut s = Settings { list, ..Settings::default() };
        s.reindex();
        s.declared = true;
        s
    }

    fn reindex(&mut self) {
        self.index = self.list.iter().enumerate().map(|(i, s)| (s.key.clone(), i)).collect();
    }

    /// Once per frame: the declarations the first time, the values whenever the registry changed.
    pub fn sync(&mut self, h: &mut dyn Host) {
        if !self.declared {
            let rec = h.query(Query::SettingsDecls, &[]);
            if let Ok(list) = read_decls(&mut Reader::new(&rec)) {
                if !list.is_empty() {
                    self.list = list;
                    self.reindex();
                    self.declared = true;
                    self.revision = u64::MAX;
                }
            }
        }
        let rev = h.query(Query::SettingsRevision, &[]);
        let rev = Reader::new(&rev).u64().unwrap_or(0);
        if rev != self.revision {
            self.refresh(h);
        }
    }

    /// Reads every value back (after a write, or when the revision changed).
    pub fn refresh(&mut self, h: &mut dyn Host) {
        let rec = h.query(Query::SettingsValues, &[]);
        let mut r = Reader::new(&rec);
        let read = (|| -> Result<(), Bad> {
            let rev = r.u64()?;
            let n = r.count()?;
            if n != self.list.len() {
                return Err(Bad);
            }
            for s in &mut self.list {
                s.value = r.f64()?;
                s.text = r.string()?;
                s.warning_active = r.bool()?;
            }
            self.revision = rev;
            Ok(())
        })();
        let _ = read;
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn all(&self) -> &[Setting] {
        &self.list
    }
    pub fn index_of(&self, key: &str) -> Option<usize> {
        self.index.get(key).copied()
    }
    pub fn find(&self, key: &str) -> Option<&Setting> {
        self.index_of(key).map(|i| &self.list[i])
    }
    pub fn get(&self, i: usize) -> &Setting {
        &self.list[i]
    }
    /// `Settings::getBool`.
    pub fn get_bool(&self, key: &str, fallback: bool) -> bool {
        self.find(key).map_or(fallback, Setting::b)
    }
    /// The setting's value, or `fallback` when it is not registered.
    pub fn number(&self, key: &str, fallback: f64) -> f64 {
        self.find(key).map_or(fallback, |s| s.value)
    }
    /// All settings whose key starts with `prefix`, in declaration order (`withPrefix`), as indices.
    pub fn with_prefix(&self, prefix: &str) -> Vec<usize> {
        (0..self.list.len()).filter(|&i| self.list[i].key.starts_with(prefix)).collect()
    }

    fn written(&mut self, h: &mut dyn Host) {
        self.refresh(h);
    }

    /// `Setting::set` (C++ clamps and snaps; the stored value is read back).
    pub fn set(&mut self, h: &mut dyn Host, i: usize, v: f64) {
        if i >= self.list.len() {
            return;
        }
        let arg = Writer::new().u64(i as u64).bytes(self.list[i].key.as_bytes()).finish();
        h.action(Action::SetValue, &arg, v);
        self.written(h);
    }

    /// `Setting::setText`.
    pub fn set_text(&mut self, h: &mut dyn Host, i: usize, text: &str) {
        if i >= self.list.len() {
            return;
        }
        let arg = Writer::new().u64(i as u64).bytes(self.list[i].key.as_bytes()).bytes(text.as_bytes()).finish();
        h.action(Action::SetText, &arg, 0.0);
        self.written(h);
    }

    /// `Setting::reset`.
    pub fn reset(&mut self, h: &mut dyn Host, i: usize) {
        if i >= self.list.len() {
            return;
        }
        let arg = Writer::new().u64(i as u64).bytes(self.list[i].key.as_bytes()).finish();
        h.action(Action::Reset, &arg, 0.0);
        self.written(h);
    }

    /// Sets a setting by key (nothing when it is not registered).
    pub fn set_key(&mut self, h: &mut dyn Host, key: &str, v: f64) {
        if let Some(i) = self.index_of(key) {
            self.set(h, i, v);
        }
    }
}

/// `configFromSettings`: the registry's values as a configuration of `e`'s schema (the declared
/// defaults for what the registry does not hold).
pub fn config_from_settings(s: &Settings, e: &Engine) -> EngineConfig {
    let schema = e.schema();
    let mut c = EngineConfig::defaults(schema);
    for st in s.all() {
        if st.ty == SettingType::Text {
            continue;
        }
        if let Some(id) = schema.find(st.key.as_bytes()) {
            if id < c.values.len() {
                c.values[id] = st.value;
            }
        }
    }
    c
}

/// `liveConfig` (`ConfigCache`): rebuilt only when the registry's revision changed.
#[derive(Debug, Default)]
pub struct ConfigCache {
    revision: Option<u64>,
    config: Option<EngineConfig>,
}

impl ConfigCache {
    pub fn get(&mut self, s: &Settings, e: &Engine) -> &EngineConfig {
        let stale = self.revision != Some(s.revision())
            || self.config.as_ref().is_none_or(|c| c.values.len() != e.schema().params.len());
        if stale {
            self.config = Some(config_from_settings(s, e));
            self.revision = Some(s.revision());
        }
        self.config.as_ref().expect("built above")
    }
}
