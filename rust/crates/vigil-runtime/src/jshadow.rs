//! The live JNI shadow (P9_PLAN.md §4.3). While the C++ runtime drives, the Rust adapter reads the real
//! JVM at each C++ read point, with the same `now`, through a read-only [`ShadowJni`], and compares its
//! readout with the C++ one (tolerance 0). The C++ runtime hands over its readout as tape values
//! (`vigil_rs_jshadow_step`, `src/shadow/jni_shadow.h`); the inputs a step needs (whether the host was
//! read, the screen a menu put up, the highlight's answers) lead its readout and are echoed.
//!
//! | Step | After C++ … | Readout |
//! |---|---|---|
//! | S1 server | the whitelist and host read | host read?, host, Hypixel |
//! | S2 context | `context_.poll` | context, detail, mode |
//! | S3 chat | `readChat` | availability, count, new lines |
//! | S4 sample | `sampler_.sample` | sampled, world changed, frame, spawns, observations, faces, signals, bindings |
//! | S5 screen | the screen reads of `handleMenu` and `onWindowMessage` | present, chat, chat input, menu current |
//! | S6 Fast Buy | `resolveShop`, `quickBuyVisible` | resolved, screen, first slot name |
//! | S7 world pass | the highlight's reads | partial ticks, viewer; per entity id, position, yaw, box, view angles |
//!
//! On the first difference comparing stops and `shadow/jni-difference-<time>.txt` is written (the step,
//! both readouts, the last 50 pumps' readouts). A caught panic, a refused write, or a Rust cost above
//! 2 ms in a pump stops it too. Its log lines are muted while it reads: the C++ runtime writes them.

use crate::game::chat::ChatReader;
use crate::game::chat_language::HighlightStyle;
use crate::game::context::ContextDetector;
use crate::game::mc::{chat_input_text, current_screen, is_chat_screen};
use crate::game::minecraft_util::{
    is_hypixel_server_active, read_minecraft_server_host, update_hypixel_server_whitelist,
};
use crate::game::sampler::Sampler;
use crate::game::utilities_runtime::UtilitiesRuntime;
use crate::game::world_render::render_suspect_highlights;
use crate::{log, sys};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use vigil_formats::trace::WorldFrame;
use vigil_jni::jni::{Jni, Obj, jni_failed};
use vigil_jni::shadow::ShadowJni;
use vigil_jni::tape::Value;

/// Above this mean Rust cost per pump, over the last `COST_PUMPS` pumps, the shadow suspends. A mean
/// and not one pump: one-time work (the bindings, a world change) and the thread being preempted
/// during a read are not the shadow's overhead.
pub const MAX_PUMP_NS: u64 = 2_000_000;
/// The pumps the cost is averaged over.
pub const COST_PUMPS: usize = 50;
/// Pumps kept for the difference file.
pub const HISTORY_PUMPS: usize = 50;
/// The pump at which the cost is logged once (V15: the last `COST_PUMPS` pumps, past the start's one-time
/// work), before the line every `LOG_EVERY_MS`.
pub const COST_LOG_PUMP: u64 = 100;
/// A `runtime.log` line this often.
pub const LOG_EVERY_MS: f64 = 300_000.0;

/// A step (`vigil_rs_jshadow_step`'s `step`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Server = 1,
    Context = 2,
    Chat = 3,
    Sample = 4,
    Screen = 5,
    FastBuy = 6,
    World = 7,
}

impl Step {
    pub fn of(v: u32) -> Option<Step> {
        Some(match v {
            1 => Step::Server,
            2 => Step::Context,
            3 => Step::Chat,
            4 => Step::Sample,
            5 => Step::Screen,
            6 => Step::FastBuy,
            7 => Step::World,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Step::Server => "S1 server",
            Step::Context => "S2 context",
            Step::Chat => "S3 chat",
            Step::Sample => "S4 sample",
            Step::Screen => "S5 screen",
            Step::FastBuy => "S6 Fast Buy",
            Step::World => "S7 world pass",
        }
    }
}

/// S5's read points.
pub mod screen {
    /// `handleMenu`: present, chat, chat input, menu current.
    pub const MENU: i32 = 0;
    /// `onWindowMessage`, the menu key: present.
    pub const MENU_KEY: i32 = 1;
    /// `onWindowMessage`, Return: present, chat, chat input.
    pub const RETURN: i32 = 2;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Running,
    /// A difference, a refusal or a panic.
    Stopped(String),
    /// Above the cost limit.
    Suspended(String),
}

/// The step's C++ side, as passed: its readout, and S4's frame / S5's menu screen.
#[derive(Debug)]
pub struct CppSide<'a> {
    pub values: Vec<Value>,
    pub frame: Option<&'a WorldFrame>,
    pub menu_screen: Obj,
}

#[derive(Debug)]
pub struct Shadow {
    dir: PathBuf,
    context: ContextDetector,
    chat: ChatReader,
    sampler: Sampler,
    shop: UtilitiesRuntime,
    pub phase: Phase,
    pub pumps: u64,
    pub steps: u64,
    rust_ns: u64,
    cpp_ns: u64,
    pump_ns: u64,
    pump_cpp_ns: u64,
    /// The last `COST_PUMPS` pumps' cost: the shadow's whole, its reads alone, the C++ reads.
    costs: VecDeque<(u64, u64, u64)>,
    /// This pump's reads alone, and the current step's encoding of what was read (`ns` has both; the C++
    /// side's time stops before its encoding).
    pump_read_ns: u64,
    encode_ns: u64,
    history: VecDeque<Vec<(Step, Vec<Value>)>>,
    last_log_ms: Option<f64>,
    pub difference_file: Option<PathBuf>,
}

static SHADOW: Mutex<Option<Shadow>> = Mutex::new(None);

pub fn global() -> MutexGuard<'static, Option<Shadow>> {
    SHADOW.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts the shadow (once per process); `data_dir` receives `shadow\`.
pub fn start(data_dir: PathBuf) {
    let mut g = global();
    if g.is_none() {
        *g = Some(Shadow::new(data_dir));
        log::write(b"runtime", b"JNI shadow: the Rust adapter reads beside the C++ runtime");
    }
}

pub fn active() -> bool {
    global().as_ref().is_some_and(|s| s.phase == Phase::Running)
}

fn bytes(v: &[u8]) -> Value {
    Value::Bytes(v.to_vec())
}

fn int_at(v: &[Value], i: usize) -> i32 {
    match v.get(i) {
        Some(Value::Int(x)) => *x,
        _ => 0,
    }
}

fn bool_at(v: &[Value], i: usize) -> bool {
    matches!(v.get(i), Some(Value::Bool(true)))
}

fn len(n: usize) -> Value {
    Value::Int(i32::try_from(n).unwrap_or(i32::MAX))
}

impl Shadow {
    pub fn new(dir: PathBuf) -> Shadow {
        Shadow {
            dir,
            context: ContextDetector::default(),
            chat: ChatReader::default(),
            sampler: Sampler::new(),
            shop: UtilitiesRuntime::default(),
            phase: Phase::Running,
            pumps: 0,
            steps: 0,
            rust_ns: 0,
            cpp_ns: 0,
            pump_ns: 0,
            pump_cpp_ns: 0,
            costs: VecDeque::new(),
            pump_read_ns: 0,
            encode_ns: 0,
            history: VecDeque::new(),
            last_log_ms: None,
            difference_file: None,
        }
    }

    /// One step: the Rust read on `env` beside the C++ readout. False once the shadow has stopped.
    pub fn step(&mut self, env: &dyn Jni, mc: Obj, step: Step, now: f64, cpp_ns: u64, cpp: CppSide<'_>) -> bool {
        if self.phase != Phase::Running {
            return false;
        }
        if step == Step::Server {
            self.begin_pump(now);
            if self.phase != Phase::Running {
                return false;
            }
        }
        let mut expected = cpp.values.clone();
        if step == Step::Sample && bool_at(&expected, 0) {
            let text = cpp.frame.map(|f| format!("{f:?}")).unwrap_or_default();
            expected.insert(2, bytes(text.as_bytes()));
        }
        let shadow = ShadowJni::new(env);
        self.encode_ns = 0;
        let t = Instant::now();
        let read = catch_unwind(AssertUnwindSafe(|| log::muted(|| self.read(&shadow, mc, step, now, &cpp))));
        if env.exception_check() {
            env.exception_clear();
        }
        let ns = u64::try_from(t.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let read_ns = ns.saturating_sub(self.encode_ns);
        self.rust_ns = self.rust_ns.saturating_add(read_ns);
        self.pump_read_ns = self.pump_read_ns.saturating_add(read_ns);
        self.pump_ns = self.pump_ns.saturating_add(ns);
        self.cpp_ns = self.cpp_ns.saturating_add(cpp_ns);
        self.pump_cpp_ns = self.pump_cpp_ns.saturating_add(cpp_ns);
        self.steps += 1;
        if let Some(h) = self.history.back_mut() {
            h.push((step, expected.clone()));
        }
        let actual = match read {
            Ok(v) => v,
            Err(p) => {
                let what = p
                    .downcast_ref::<&str>()
                    .map(|s| (*s).to_string())
                    .or_else(|| p.downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                self.stop(format!("a panic in {}: {what}", step.name()));
                return false;
            }
        };
        if let Some(r) = shadow.take_refusal() {
            self.stop(format!("{} refused {r}", step.name()));
            return false;
        }
        if actual != expected {
            self.difference(step, &expected, &actual);
            return false;
        }
        true
    }

    fn begin_pump(&mut self, now: f64) {
        if self.pumps > 0 {
            self.costs.push_back((self.pump_ns, self.pump_read_ns, self.pump_cpp_ns));
            while self.costs.len() > COST_PUMPS {
                self.costs.pop_front();
            }
            let whole: u64 = self.costs.iter().map(|c| c.0).sum();
            if self.costs.len() == COST_PUMPS && whole > MAX_PUMP_NS * COST_PUMPS as u64 {
                let cpp: u64 = self.costs.iter().map(|c| c.2).sum();
                let why = format!(
                    "the shadow costs {} ms per pump over the last {COST_PUMPS} pumps (at most 2; the C++ reads {} ms)",
                    fmt_ms(whole / COST_PUMPS as u64),
                    fmt_ms(cpp / COST_PUMPS as u64)
                );
                log::write(b"runtime", format!("JNI shadow suspended: {why}").as_bytes());
                self.phase = Phase::Suspended(why);
                return;
            }
            if self.pumps == COST_LOG_PUMP && self.costs.len() == COST_PUMPS {
                let rust: u64 = self.costs.iter().map(|c| c.1).sum();
                let cpp: u64 = self.costs.iter().map(|c| c.2).sum();
                let ratio = if cpp == 0 { "-".to_string() } else { format!("{:.2}", rust as f64 / cpp as f64) };
                log::write(
                    b"runtime",
                    format!(
                        "JNI shadow cost: the Rust reads {} ms per pump over the last {COST_PUMPS} pumps, the C++ reads {} ms (Rust/C++ {ratio})",
                        fmt_ms(rust / COST_PUMPS as u64),
                        fmt_ms(cpp / COST_PUMPS as u64)
                    )
                    .as_bytes(),
                );
            }
        }
        self.pumps += 1;
        self.pump_ns = 0;
        self.pump_read_ns = 0;
        self.pump_cpp_ns = 0;
        self.history.push_back(Vec::new());
        while self.history.len() > HISTORY_PUMPS {
            self.history.pop_front();
        }
        match self.last_log_ms {
            None => self.last_log_ms = Some(now),
            Some(at) if now - at >= LOG_EVERY_MS => {
                self.last_log_ms = Some(now);
                log::write(b"runtime", format!("JNI shadow: {}", self.value()).as_bytes());
            }
            _ => {}
        }
    }

    fn stop(&mut self, why: String) {
        log::write(b"runtime", format!("JNI shadow stopped: {why}").as_bytes());
        self.phase = Phase::Stopped(why);
    }

    fn read(&mut self, env: &dyn Jni, mc: Obj, step: Step, now: f64, cpp: &CppSide<'_>) -> Vec<Value> {
        // V14: the probe's planted failures of the shadow itself.
        match crate::game::failure::planted() {
            Some("shadow-write") => env.set_object_field(mc, vigil_jni::jni::Fid(0), Obj::NULL),
            Some("shadow-panic") => panic!("planted by the probe"),
            _ => {}
        }
        let c = &cpp.values;
        match step {
            Step::Server => {
                let host_read = bool_at(c, 0);
                let mc_class = env.get_object_class(mc);
                update_hypixel_server_whitelist(env, mc, mc_class);
                let host =
                    if host_read { read_minecraft_server_host(env, mc, mc_class).unwrap_or_default() } else { vec![] };
                env.delete_local_ref(mc_class);
                jni_failed(env);
                vec![Value::Bool(host_read), Value::Bytes(host), Value::Bool(is_hypixel_server_active())]
            }
            Step::Context => {
                self.context.poll(env, mc, now);
                let ctx = &self.context;
                vec![Value::Int(i32::from(ctx.context() as u8)), bytes(ctx.detail()), bytes(ctx.mode())]
            }
            Step::Chat => {
                let lines = self.chat.poll(env, mc);
                let mut v =
                    vec![Value::Bool(self.chat.available()), Value::Int(self.chat.lines_read()), len(lines.len())];
                v.extend(lines.into_iter().map(Value::Bytes));
                v
            }
            Step::Sample => self.sample(env, mc),
            Step::Screen => {
                let kind = int_at(c, 0);
                let mut v = vec![Value::Int(kind)];
                let s = current_screen(env, mc);
                v.push(Value::Bool(!s.is_null()));
                if kind != screen::MENU_KEY {
                    let chat = !s.is_null() && is_chat_screen(env, s);
                    v.push(Value::Bool(chat));
                    v.push(Value::Bytes(if chat { chat_input_text(env, s) } else { vec![] }));
                }
                if kind == screen::MENU {
                    let menu = !s.is_null() && !cpp.menu_screen.is_null() && env.is_same_object(s, cpp.menu_screen);
                    v.push(Value::Bool(menu));
                }
                if !s.is_null() {
                    env.delete_local_ref(s);
                }
                jni_failed(env);
                v
            }
            Step::FastBuy => {
                let resolved = self.shop.resolve_shop(env, mc);
                let mut v = vec![Value::Bool(resolved)];
                if resolved {
                    let s = current_screen(env, mc);
                    v.push(Value::Bool(!s.is_null()));
                    if !s.is_null() {
                        let mut name = None;
                        self.shop.quick_buy_read(env, s, &mut |n| {
                            name = Some(n.to_vec());
                            false
                        });
                        v.push(Value::Bool(name.is_some()));
                        v.push(Value::Bytes(name.unwrap_or_default()));
                        env.delete_local_ref(s);
                    }
                }
                v
            }
            Step::World => {
                // Inputs: the count, then per entity asked: id, drawn, marker.
                let n = usize::try_from(int_at(c, 0)).unwrap_or(0);
                let mut answers = HashMap::new();
                let mut v = vec![Value::Int(int_at(c, 0))];
                for i in 0..n {
                    let (id, draw, marker) = (int_at(c, 1 + i * 3), bool_at(c, 2 + i * 3), bool_at(c, 3 + i * 3));
                    answers.insert(id, (draw, marker));
                    v.extend([Value::Int(id), Value::Bool(draw), Value::Bool(marker)]);
                }
                let mut query = |id: i32, s: &mut HighlightStyle| match answers.get(&id) {
                    Some(&(true, marker)) => {
                        s.marker = marker;
                        s.tier = i32::from(marker);
                        true
                    }
                    _ => false,
                };
                render_suspect_highlights(env, mc, 0.0, &mut query, Some(&mut v));
                v
            }
        }
    }

    fn sample(&mut self, env: &dyn Jni, mc: Obj) -> Vec<Value> {
        let observed = RefCell::new(Vec::new());
        let observe = |key: &[u8], name: &[u8], uuid: &[u8], textures: &[u8]| {
            observed.borrow_mut().extend([bytes(key), bytes(name), bytes(uuid), bytes(textures)]);
        };
        let mut frame = WorldFrame::default();
        let mut world_changed = false;
        let sampled = self.sampler.sample(env, mc, &mut frame, &mut world_changed, &observe);
        let encode = Instant::now();
        let mut v = vec![Value::Bool(sampled), Value::Bool(world_changed)];
        if sampled {
            v.push(bytes(format!("{frame:?}").as_bytes()));
        }
        let spawns = self.sampler.spawns();
        v.push(len(spawns.len()));
        v.extend(spawns.iter().map(|&s| Value::Int(s)));
        if sampled {
            self.sampler.take_spawns();
        }
        let observed = observed.into_inner();
        v.push(len(observed.len() / 4));
        v.extend(observed);
        let faces = self.sampler.faces();
        v.push(len(faces.len()));
        for (k, t) in faces {
            v.extend([Value::Bytes(k), Value::U64(u64::from(t))]);
        }
        let s = self.sampler.signals();
        let bits = [
            s.server_positions,
            s.head_rotation,
            s.move_attribute,
            s.potions,
            s.potion_particles,
            s.blocks,
            s.held_item,
            s.swing,
            s.hurt,
            s.profiles,
            s.skins,
            s.tab_list,
            s.latency,
            s.burning,
        ]
        .iter()
        .enumerate()
        .fold(0u64, |acc, (i, &b)| acc | (u64::from(b) << i));
        v.push(Value::U64(bits));
        let b = self.sampler.bindings();
        v.extend([Value::Int(b.total), Value::Int(b.missing), Value::Int(b.obfuscated), len(b.notes.len())]);
        v.extend(b.notes.iter().map(|n| bytes(n.as_bytes())));
        self.encode_ns = u64::try_from(encode.elapsed().as_nanos()).unwrap_or(u64::MAX);
        v
    }

    fn difference(&mut self, step: Step, cpp: &[Value], rust: &[Value]) {
        let mut text = String::new();
        let _ = writeln!(text, "Vigil JNI shadow: the first difference (P9_PLAN.md §4.3)");
        let _ = writeln!(text, "step: {} · pump {} · {} steps compared", step.name(), self.pumps, self.steps);
        let first = cpp.iter().zip(rust).position(|(a, b)| a != b).unwrap_or(cpp.len().min(rust.len()));
        let _ = writeln!(text, "first different value: #{first} (C++ {} values, Rust {})", cpp.len(), rust.len());
        let _ = writeln!(text, "\n-- C++ --\n{}", values_text(cpp));
        let _ = writeln!(text, "-- Rust --\n{}", values_text(rust));
        let _ = writeln!(text, "-- the last {} pumps (C++ readouts) --", self.history.len());
        let base = self.pumps + 1 - self.history.len() as u64;
        for (i, pump) in self.history.iter().enumerate() {
            let _ = writeln!(text, "pump {}", base + i as u64);
            for (s, v) in pump {
                let _ = writeln!(text, "  {}: {}", s.name(), values_text(v).replace('\n', "\n    "));
            }
        }
        let t = sys::local_time();
        let name = format!(
            "jni-difference-{:04}{:02}{:02}-{:02}{:02}{:02}.txt",
            t.year, t.month, t.day, t.hour, t.minute, t.second
        );
        let dir = self.dir.join("shadow");
        let path = dir.join(name);
        let written = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, text.as_bytes())).is_ok();
        self.difference_file = written.then(|| path.clone());
        self.stop(format!(
            "a difference at {} (pump {}){}",
            step.name(),
            self.pumps,
            if written { format!(", see {}", path.display()) } else { String::new() }
        ));
    }

    /// The Diagnostics row's value.
    pub fn value(&self) -> String {
        match &self.phase {
            Phase::Running => format!(
                "{} pumps \u{b7} {} steps \u{b7} no differences \u{b7} Rust/C++ cost {}",
                self.pumps,
                self.steps,
                if self.cpp_ns == 0 {
                    "-".to_string()
                } else {
                    format!("{:.2}", self.rust_ns as f64 / self.cpp_ns as f64)
                }
            ),
            Phase::Stopped(_) if self.difference_file.is_some() => format!("difference at pump {}", self.pumps),
            Phase::Stopped(_) => "stopped".into(),
            Phase::Suspended(_) => "suspended (cost)".into(),
        }
    }

    /// The row's tooltip.
    pub fn detail(&self) -> String {
        let base = "The Rust adapter reads the game beside the C++ runtime and compares (it never writes).";
        match &self.phase {
            Phase::Running => base.to_string(),
            Phase::Stopped(why) | Phase::Suspended(why) => format!("{base}\n{why}"),
        }
    }
}

fn fmt_ms(ns: u64) -> String {
    format!("{:.3}", ns as f64 / 1e6)
}

/// The readout as text, one value per line (floats with their bits).
pub fn values_text(v: &[Value]) -> String {
    let mut out = String::new();
    for (i, x) in v.iter().enumerate() {
        let line = match x {
            Value::Float(b) => format!("f32 {} ({b:#010x})", f32::from_bits(*b)),
            Value::Double(b) => format!("f64 {} ({b:#018x})", f64::from_bits(*b)),
            Value::Bytes(b) => format!("bytes {:?}", String::from_utf8_lossy(b)),
            other => format!("{other:?}"),
        };
        let _ = writeln!(out, "#{i} {line}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difference_stops_and_writes_the_file() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner()); // it logs
        let dir = std::env::temp_dir().join(format!("vigil-jshadow-test-{}", std::process::id()));
        let mut s = Shadow::new(dir.clone());
        s.pumps = 1;
        s.history.push_back(vec![(Step::Server, vec![Value::Bool(true)])]);
        s.difference(Step::Chat, &[Value::Int(1)], &[Value::Int(2)]);
        assert!(matches!(s.phase, Phase::Stopped(_)));
        let path = s.difference_file.clone().expect("written");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("S3 chat") && text.contains("first different value: #0"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cost_above_the_limit_suspends() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner()); // it logs
        let mut s = Shadow::new(PathBuf::new());
        s.begin_pump(0.0);
        s.pump_ns = 40 * MAX_PUMP_NS; // one costly pump (bindings, preemption) is absorbed
        for i in 1..COST_PUMPS {
            s.begin_pump(15.0 * i as f64);
            assert_eq!(s.phase, Phase::Running);
            s.pump_ns = MAX_PUMP_NS / 2;
        }
        for i in 0..COST_PUMPS {
            s.pump_ns = MAX_PUMP_NS + MAX_PUMP_NS / 10; // sustained: suspends once the mean is above
            s.begin_pump(1000.0 + 15.0 * i as f64);
            if s.phase != Phase::Running {
                break;
            }
        }
        assert!(matches!(s.phase, Phase::Suspended(_)));
        assert_eq!(s.value(), "suspended (cost)");
    }

    #[test]
    fn values_text_shows_bits() {
        let t = values_text(&[Value::Float(1.5f32.to_bits()), Value::Bytes(b"a".to_vec())]);
        assert!(t.contains("0x3fc00000") && t.contains("bytes \"a\""));
    }
}
