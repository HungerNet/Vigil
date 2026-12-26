//! Strict replay (`vigil-runtime-harness replay <tape>`): this runtime runs against a tape
//! instead of the game. Each top-level inward record (an entry from the game or Windows, a component's
//! callback) enters the runtime here, and every outward call the runtime makes is compared with the tape
//! and answered from it ([`vigil_jni::session`]).
//!
//! What the platform does in the bootstrap entry (the claim, the window search, the hooks) is on the tape
//! as `platform` calls with their own work nested; the replay answers them as the platform's stand-in and
//! runs the runtime's part (`game/bootstrap.rs`, `Runtime::initialize`, the scheduling loop) itself. The
//! data folder is a work folder holding the tape's initial `config.json`; file paths on the tape are
//! relative to it (`record::data_relative`).
//!
//! A tape of 1.0-dev.34 or before was recorded with two settings that are gone since
//! (`diagnostics.runtime`, `diagnostics.jniShadow`). They are in its counts, its saved settings and what the
//! interface was told, so its replay declares them ([`old_switches`]); nothing reads them. Vigil itself never
//! does: there they are unknown keys, kept and written back (`tests/settings_and_traces.rs`).
//!
//! A tape whose header does not say `contextEndsWithWorld` (up to 1.0-dev.36) holds what the engine was told then: after
//! a world change the old world's context, until the next sidebar was read. Its replay does the same
//! ([`context_ends_with_world`]).
//!
//! A tape of 1.0-dev.36 or before was recorded with a skin denicker that was on from the start, and says so where the interface was told
//! of the settings. Its replay declares it so ([`skin_denicker_from_the_start`]).
//!
//! The list of settings changes; a tape says which one it was recorded with ([`SETTINGS`]). The replay of an older one leaves out what came
//! later, so that indices and saved files are the tape's, and does not compare the words the interface shows ([`settings_answer`]).
//!
//! The game's end is not replayed: Vigil saves then on a thread of its own (`sys::entries`), and only the bootstrap's
//! and the client's threads are.

use crate::env::Platform;
use crate::game::{bootstrap, runtime, world_render};
use crate::names::Named;
use crate::{log, paths};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use vigil_app::wire::{Bad, Reader, Writer};
use vigil_jni::jni::Jni;
use vigil_jni::record;
use vigil_jni::replay::ReplayJni;
use vigil_jni::session::{Answers, Exchange, Inward, Outcome, Session, Stop};
use vigil_jni::tape::{Tape, Value, tag};
use vigil_jni::taps::{callback as cb, entry, platform as pop};

/// The list of settings that this runtime declares. One more with every setting that is added; a tape without a number has the first.
///
/// 2: `ui.toastSize`, `ui.hintsSeen`
///
/// 3: `general.compatibility`
///
/// 4: `alerts.trial` in 1.8.9 as well
///
/// 5: the mod's own; and Vigil's key opens the menu over some screens of the game
///
/// 6: `servers.smp`, `servers.pvp`, `servers.own`; and what kind of server it is decides where checks run
pub(crate) const SETTINGS: u32 = 6;

/// What the build that recorded a tape did differently from this one.
#[derive(Clone, Copy, Debug)]
struct Build {
    /// It declared the two switches that are gone since 1.0-dev.35 (module docs).
    old_switches: bool,
    /// It saves when the game's window closes. Not up to 1.0-dev.36.
    saves_at_close: bool,
    /// A world change ends the context the engine is told. Up to 1.0-dev.36 the old one stayed until the new world's sidebar was read.
    context_ends_with_world: bool,
    /// It looks for the game under other names than Vigil's too (`names.rs`). Not up to 1.0-dev.38.
    knows_other_names: bool,
    /// Who has no team colour is in no team. Up to 1.0-dev.40 they were in a black one.
    knows_no_team: bool,
    /// Its engine for 1.8.9 has checks and indicators that the C++ engine did not have, and it reads who breaks which block. Not up to
    /// 1.0-dev.53.
    newer_checks: bool,
    /// It reads who throws which potion. Not up to 1.0-dev.59.
    sees_throws: bool,
    /// The skin denicker was on until the user turned it off. Up to 1.0-dev.36.
    skin_denicker_on: bool,
    settings: u32,
}

impl Build {
    const THIS: Build = Build {
        old_switches: false,
        saves_at_close: true,
        context_ends_with_world: true,
        knows_other_names: true,
        knows_no_team: true,
        newer_checks: true,
        sees_throws: true,
        skin_denicker_on: false,
        settings: SETTINGS,
    };
}

thread_local! {
    /// Set by [`run`] only, for the thread that replays: everywhere else it is this build.
    static BUILD: Cell<Build> = const { Cell::new(Build::THIS) };
}

pub(crate) fn old_switches() -> bool {
    BUILD.get().old_switches
}

pub(crate) fn saves_at_close() -> bool {
    BUILD.get().saves_at_close
}

pub(crate) fn context_ends_with_world() -> bool {
    BUILD.get().context_ends_with_world
}

pub(crate) fn knows_other_names() -> bool {
    BUILD.get().knows_other_names
}

pub(crate) fn knows_no_team() -> bool {
    BUILD.get().knows_no_team
}

/// Whether 1.8.9 has the newer checks: always, but for the replay of an older tape.
pub(crate) fn newer_checks() -> bool {
    BUILD.get().newer_checks
}

pub(crate) fn sees_throws() -> bool {
    BUILD.get().sees_throws
}

/// Whether the skin denicker is on until the user turns it off: never outside the replay of an older tape.
pub(crate) fn skin_denicker_from_the_start() -> bool {
    BUILD.get().skin_denicker_on
}

/// Whether the settings that came with list `n` are declared: always, but for the replay of an older tape.
pub(crate) fn has_settings_of(n: u32) -> bool {
    BUILD.get().settings >= n
}

/// The builds up to 1.0-dev.`last`.
fn up_to(last: u32, vigil: Option<&str>) -> bool {
    vigil.and_then(|v| v.strip_prefix("1.0-dev.")?.parse::<u32>().ok()).is_some_and(|n| n <= last)
}

/// The tape's exchange on this thread (set for the whole replay).
fn exchange() -> Rc<dyn Exchange> {
    record::replay_exchange().expect("strict replay: the tape's exchange is set")
}

fn with_jni<R>(f: impl FnOnce(&dyn Jni) -> R) -> R {
    let ex = exchange();
    let jni = Named(ReplayJni::new(&*ex));
    f(&jni)
}

/// One `platform` call of the bootstrap (the tape answers it).
fn platform_call(op: u16) -> Vec<Value> {
    record::exchange(tag::PLATFORM, op, vec![], Vec::new)
}

/// The platform while replaying: what the runtime tapes ([`crate::env::Env`]) is answered by the tape
/// before it reaches these functions.
struct ReplayPlatform;

impl Platform for ReplayPlatform {
    fn signal_launcher(&self) -> bool {
        false
    }
    fn present_hook_slots(&self) -> i32 {
        0
    }
    fn window_hook_active(&self) -> bool {
        false
    }
    fn jvm_attached(&self) -> bool {
        true
    }
    fn with_current_env(&self, f: &mut dyn FnMut(&dyn Jni)) {
        if bootstrap::current_env().is_some() {
            with_jni(|jni| f(jni));
        }
    }
}

/// The runtime as the tape enters it.
struct Harness {
    dll_dir: PathBuf,
    /// The tape was recorded with the Rust runtime driving: the platform entered it through the exports
    /// (`sys::entries`), which add their own steps (the exception check after each `with_env`).
    rust_tape: bool,
}

impl Harness {
    /// `mainThread` from the claim on (the bootstrap entry never returns while the game runs: the tape's
    /// end stops it).
    fn bootstrap(&self) {
        if !platform_call(pop::CLAIM_RUNTIME).first().is_some_and(Value::as_bool) {
            return;
        }
        let ex = exchange();
        let Ok(jni) = bootstrap::attach(|_| Named(ReplayJni::new(&*ex)), 0) else { return };
        let hwnd = platform_call(pop::FIND_GAME_WINDOW).first().map_or(0, Value::as_u64) as usize;
        if hwnd == 0 {
            bootstrap::detach();
            log::write(b"vigil", b"startup failed: game window was not found after retries");
            return;
        }
        let initialized = runtime::lock().as_mut().is_some_and(|rt| {
            rt.initialize(&self.dll_dir, hwnd);
            rt.initialized()
        });
        assert!(initialized, "the Rust runtime did not initialize (the C++ runtime would take over)");
        platform_call(pop::INSTALL_HOOKS);
        if saves_at_close() {
            platform_call(pop::ADD_SHUTDOWN_HOOK);
        }
        loop {
            platform_call(pop::ENSURE_HOOKS);
            bootstrap::schedule_pump(&jni);
        }
    }
}

impl Harness {
    /// The end of an export the platform calls with its `JNIEnv` (`sys::entries::with_env`): the pending exception cleared. On
    /// tapes up to 1.0-dev.34 the entries have no such step.
    fn export_exit(&self, jni: &dyn Jni) {
        if self.rust_tape && jni.exception_check() {
            jni.exception_clear();
        }
    }
}

/// The interface's query for the newest log lines (`ui_host::Impl::answer`).
const QUERY_LOG_LINES: u64 = 18;

/// The interface's query for the declared settings (`ui_host::Impl::answer`).
const QUERY_SETTINGS: u64 = 1;

/// The declared settings without the interface's words (name, description, warning, group, unit, the choices' names, whether it is
/// under "Advanced"): these may change. Key, type, limits, number of choices and defaults stay.
fn settings_answer(answer: &[u8]) -> Result<Vec<u8>, Bad> {
    let (mut r, mut w) = (Reader::new(answer), Writer::new());
    let n = r.count()?;
    w.count(n);
    for _ in 0..n {
        w.bytes(r.bytes()?);
        for _words in 0..4 {
            r.bytes()?;
        }
        w.i32(r.i32()?).f64(r.f64()?).f64(r.f64()?).f64(r.f64()?).i32(r.i32()?);
        r.bytes()?;
        let choices = r.count()?;
        w.count(choices);
        for _ in 0..choices {
            r.bytes()?;
        }
        r.bool()?;
        w.bool(r.bool()?).f64(r.f64()?).bytes(r.bytes()?);
    }
    if r.done() { Ok(w.finish()) } else { Err(Bad) }
}

/// A log query's answer (length-prefixed fields) with what differs between two processes made equal: each
/// line's `HH:MM:SS` made [`log::REPLAY_STAMP`], and the addresses (`%p`: 16 upper-case hex digits) zeroed.
/// The lines themselves are compared whole where they are written (the tape names their references).
fn log_answer(answer: &[u8]) -> Vec<u8> {
    let mut out = answer.to_vec();
    let mut i = 0;
    while let Some(n) = out.get(i..i + 4).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize) {
        let Some(field) = out.get_mut(i + 4..i + 4 + n) else { break };
        if n >= 8
            && field[..8].iter().enumerate().all(|(k, c)| if k % 3 == 2 { *c == b':' } else { c.is_ascii_digit() })
        {
            field[..8].copy_from_slice(log::REPLAY_STAMP);
        }
        for run in field.split_mut(|c| !c.is_ascii_digit() && !(b'A'..=b'F').contains(c)).filter(|r| r.len() == 16) {
            run.fill(b'0');
        }
        i += 4 + n;
    }
    out
}

impl Inward for Harness {
    fn environment(&self, t: u8, op: u16, outs: &[Value]) {
        // A component's own line: in the live runtime the same memory keeps it.
        if let (tag::LOG, vigil_jni::taps::log::WRITE, [channel, message]) = (t, op, outs) {
            log::replayed(channel.as_bytes(), message.as_bytes());
        }
    }

    fn comparable(&self, t: u8, op: u16, inputs: &[Value], answer: Vec<Value>) -> Vec<Value> {
        let query = if (t, op) == (tag::CALLBACK, cb::UI_QUERY) { inputs.first().map(Value::as_u64) } else { None };
        let same = |f: &dyn Fn(&[u8]) -> Vec<u8>| answer.iter().map(|v| Value::Bytes(f(v.as_bytes()))).collect();
        match query {
            Some(QUERY_LOG_LINES) => same(&log_answer),
            Some(QUERY_SETTINGS) if !has_settings_of(SETTINGS) => {
                same(&|a| settings_answer(a).unwrap_or_else(|_| a.to_vec()))
            }
            _ => answer,
        }
    }

    fn enter(&self, _session: &Session, t: u8, op: u16, inputs: &[Value]) -> Vec<Value> {
        let u = |k: usize| inputs.get(k).map_or(0, Value::as_u64);
        match (t, op) {
            (tag::ENTRY, entry::BOOTSTRAP) => {
                self.bootstrap();
                vec![]
            }
            (tag::ENTRY, entry::CLIENT_PUMP) => {
                with_jni(bootstrap::client_pump);
                vec![]
            }
            (tag::ENTRY, entry::AFTER_RENDER_ENTITIES) => {
                with_jni(|jni| {
                    world_render::after_render_entities(jni, &mut |jni: &dyn Jni, mc, mc_class| {
                        runtime::with_runtime(|rt| rt.on_render_entities(jni, mc, mc_class));
                    });
                    self.export_exit(jni);
                });
                vec![]
            }
            (tag::ENTRY, entry::INSTALL_RENDER_GLOBAL) => {
                with_jni(|jni| {
                    world_render::install_render_global(jni);
                    self.export_exit(jni);
                });
                vec![]
            }
            (tag::ENTRY, entry::WINDOW_MESSAGE) => {
                let lparam = inputs.get(2).map_or(0, Value::as_i64) as isize;
                let (handled, result) =
                    runtime::with_runtime(|rt| rt.on_window_message(u(0) as u32, u(1) as usize, lparam))
                        .unwrap_or((false, 0));
                vec![Value::Bool(handled), Value::Long(result as i64)]
            }
            (tag::ENTRY, entry::SWAP_BUFFERS) => {
                // sys::entries::swap inside the entry: the pump on the game's thread, then the frame.
                if bootstrap::current_env().is_some() {
                    with_jni(|jni| {
                        bootstrap::frame_pump(jni, |jni, mc| {
                            runtime::with_runtime(|rt| {
                                rt.pump(jni, mc);
                                rt.mark_suspects(jni, mc);
                            });
                            self.export_exit(jni);
                        });
                    });
                }
                // The game's DC is not on the tape (handles are not comparable; WindowFromDC is taped
                // without it): any non-zero DC enters the frame, and the tape answers WindowFromDC.
                runtime::with_runtime(|rt| rt.on_swap_buffers(1));
                vec![]
            }
            (tag::CALLBACK, _) => crate::parts::services::replay_identity(op, inputs),
            _ => panic!("strict replay: no inward call {t}/{op}"),
        }
    }
}

/// The session as the runtime's outward calls reach it (owned, for the thread's replay slot).
struct Owned {
    session: Rc<Session>,
    harness: Rc<Harness>,
}

impl Exchange for Owned {
    fn call(&self, t: u8, op: u16, outs: Vec<Value>) -> Vec<Value> {
        self.session.outward(&*self.harness, t, op, outs)
    }
    fn call_answering(&self, t: u8, op: u16, outs: Vec<Value>, answers: Answers<'_>) -> Vec<Value> {
        self.session.outward(&Answering(&self.harness, RefCell::new(answers)), t, op, outs)
    }
}

/// The runtime while it waits for a call that asks it back.
struct Answering<'a>(&'a Harness, RefCell<Answers<'a>>);

impl Inward for Answering<'_> {
    fn environment(&self, t: u8, op: u16, outs: &[Value]) {
        self.0.environment(t, op, outs);
    }
    fn comparable(&self, t: u8, op: u16, inputs: &[Value], answer: Vec<Value>) -> Vec<Value> {
        self.0.comparable(t, op, inputs, answer)
    }
    fn enter(&self, session: &Session, t: u8, op: u16, inputs: &[Value]) -> Vec<Value> {
        let answer = if t == tag::CALLBACK { (self.1.borrow_mut())(op, inputs) } else { None };
        answer.unwrap_or_else(|| self.0.enter(session, t, op, inputs))
    }
}

/// The interface's fonts (Vigil.dll's resources 201-204), for a replay outside Vigil.dll.
pub fn set_fonts(fonts: [&'static [u8]; 4]) {
    crate::parts::interface::set_fonts(fonts);
}

/// Replays `tape` through this runtime, in `work` (its data folder `work\data`, with the tape's initial
/// `config.json`). Once per process: the runtime is installed for the replay.
pub fn run(tape: Tape, work: &Path) -> std::io::Result<Outcome> {
    let data = work.join("data");
    std::fs::create_dir_all(&data)?;
    if let Some(config) = tape.header_field("config") {
        std::fs::write(data.join("config.json"), config)?;
    }
    if let (Some(v), Some(b)) = (tape.header_field("vigil"), tape.header_field("build")) {
        crate::ui_host::set_identity(&v, &b);
    }
    let vigil = tape.header_field("vigil");
    BUILD.set(Build {
        old_switches: up_to(34, vigil.as_deref()),
        skin_denicker_on: up_to(36, vigil.as_deref()),
        saves_at_close: tape.header_field("savesAtClose").is_some(),
        context_ends_with_world: tape.header_field("contextEndsWithWorld").is_some(),
        knows_other_names: tape.header_field("knowsOtherNames").is_some(),
        knows_no_team: tape.header_field("knowsNoTeam").is_some(),
        newer_checks: tape.header_field("newerChecks").is_some(),
        sees_throws: tape.header_field("seesThrows").is_some(),
        settings: tape.header_field("settings").and_then(|n| n.parse().ok()).unwrap_or(1),
    });
    paths::set_override(Some(data.clone()));
    record::set_data_root(&data);
    // The replay's own stops unwind quietly; any other panic is reported as the runtime's.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if info.payload().downcast_ref::<Stop>().is_none() {
            previous(info);
        }
    }));
    world_render::set_hook_natives(world_render::HookNatives { after_render_entities: 1, install_render_global: 2 });
    runtime::install(Box::new(ReplayPlatform));
    let rust_tape = tape.header_field("runtime").as_deref() == Some("rust");
    let session = Rc::new(Session::new(tape));
    let harness = Rc::new(Harness { dll_dir: work.join("dll"), rust_tape });
    record::set_replay(Some(Rc::new(Owned { session: Rc::clone(&session), harness: Rc::clone(&harness) })));
    let outcome = session.run(&*harness);
    record::set_replay(None);
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vigil_jni::ops::vm as vop;
    use vigil_jni::tape::{Record, encode_header, thread};
    use vigil_jni::taps::log as lop;

    #[test]
    fn only_stamps_and_addresses_of_log_lines_are_ignored() {
        let field = |b: &[u8]| [&(b.len() as u32).to_le_bytes()[..], b].concat();
        let answer = |line: &[u8]| [field(&1u64.to_le_bytes()), field(line)].concat();
        let kept = log_answer(&answer(b"00:00:00  runtime  a"));
        assert_eq!(log_answer(&answer(b"18:32:29  runtime  a")), kept);
        assert_ne!(log_answer(&answer(b"18:32:29  runtime  b")), kept);
        assert_ne!(log_answer(&answer(b"18-32-29  runtime  a")), kept);
        let zero = log_answer(&answer(b"00:00:00  runtime  loader=0000000000000000"));
        assert_eq!(log_answer(&answer(b"18:32:29  runtime  loader=000002A27973964A")), zero);
        assert_ne!(log_answer(&answer(b"18:32:29  runtime  loader=2A27973964A")), zero);
    }

    #[test]
    fn only_the_words_of_a_setting_may_change() {
        use crate::registry::Settings;
        let answer = |label: &str, def: f64, most: f64| {
            let mut s = Settings::new(b"test");
            let i = s.add_choice("a.choice", label, 0, vec!["One".into(), "Two".into()], label);
            s.meta(i).advanced = def > 5.0;
            s.add_float("a.number", "Number", def, crate::declarations::range(0.0, most, 1.0, 0, "px"), label);
            settings_answer(&crate::ui_host::settings_list(&s)).unwrap()
        };
        let one = answer("A label", 5.0, 9.0);
        assert_eq!(answer("Other words", 5.0, 9.0), one);
        assert_ne!(answer("A label", 4.0, 9.0), one);
        assert_ne!(answer("A label", 5.0, 8.0), one);
        assert!(settings_answer(&one).is_err());
        assert!(has_settings_of(SETTINGS));
    }

    #[test]
    fn only_tapes_of_older_builds_have_their_old_settings() {
        for (v, old) in [("1.0-dev.33", true), ("1.0-dev.34", true), ("1.0-dev.35", false), ("1.0", false), ("", false)]
        {
            assert_eq!(up_to(34, Some(v)), old, "{v}");
        }
        assert!(up_to(36, Some("1.0-dev.36")) && !up_to(36, Some("1.0-dev.37")) && !up_to(36, None));
        assert!(!old_switches() && !skin_denicker_from_the_start());
    }

    fn rec(begin: bool, tag_: u8, op: u16, values: Vec<Value>) -> Record {
        Record { begin, thread: thread::BOOTSTRAP, tag: tag_, op, values }
    }

    /// The bootstrap entry when the JVM never appears: the claim, 225 attempts, the failure's log line.
    fn no_jvm_tape(log_line: &str) -> Tape {
        let mut r = vec![
            rec(true, tag::ENTRY, entry::BOOTSTRAP, vec![]),
            rec(true, tag::PLATFORM, pop::CLAIM_RUNTIME, vec![]),
            rec(false, tag::PLATFORM, 0, vec![Value::Bool(true)]),
        ];
        for _ in 0..225 {
            r.push(rec(true, tag::VM, vop::GET_CREATED_JAVA_VMS, vec![Value::Int(1)]));
            r.push(rec(false, tag::VM, 0, vec![Value::Int(-2), Value::Int(0), Value::Bool(false)]));
        }
        r.push(rec(true, tag::LOG, lop::WRITE, vec![Value::str("vigil"), Value::str(log_line)]));
        r.push(rec(false, tag::LOG, 0, vec![]));
        r.push(rec(false, tag::ENTRY, 0, vec![]));
        let mut b = encode_header(r#"{"runtime":"cpp","config":"{\"a\":\"x\\ny\"}"}"#);
        for x in &r {
            x.encode(&mut b);
        }
        Tape::parse(b).expect("tape")
    }

    #[test]
    fn bootstrap_without_a_jvm_replays() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let work = std::env::temp_dir().join(format!("vigil-replay-test-{}", std::process::id()));
        let out = run(no_jvm_tape("startup failed: could not attach to the JVM"), &work).expect("replay");
        assert!(out.passed(), "{}", out.difference.map(|d| d.report()).unwrap_or_default());
        assert_eq!((out.entries, out.calls), (1, 227));
        let config = std::fs::read_to_string(work.join("data").join("config.json")).expect("config");
        assert_eq!(config, r#"{"a":"x\ny"}"#);
        // That tape's build is this thread's only: another test, or the game, is not told of it.
        assert!(!has_settings_of(SETTINGS));
        assert!(std::thread::spawn(|| has_settings_of(SETTINGS) && saves_at_close()).join().unwrap());

        // A different log line is the first difference.
        let out = run(no_jvm_tape("startup failed: something else"), &work).expect("replay");
        let d = out.difference.expect("a difference");
        assert!(d.report().contains("something else"), "{}", d.report());
        let _ = std::fs::remove_dir_all(&work);
    }
}
