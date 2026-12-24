//! The services: the utilities, one script at a time, and the identity tools, which have a thread of their own.

use super::{Failed, Given, Made, Part, at_most, crossing, guarded, message, named};
use crate::sys::engine::check_rust_library;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use vigil_jni::record;
use vigil_jni::tape::{Value, tag};
use vigil_jni::taps::{abi as ops, callback as cb, clock, mask_url};
use vigil_services::script::Services;
use vigil_services::service::{Config, FetchResult, Section, Service};

/// Longer texts are refused: no name, key or line of chat is that long.
const TEXT: usize = 1 << 20;
const DOCUMENT: usize = 64 << 20;
/// How much of a part's message is asked for.
const ROOM: usize = 512;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The utilities.
#[derive(Debug, Default)]
pub struct Utilities {
    part: Part<Services>,
    abi: u32,
    build_info: Vec<u8>,
    failure: String,
    panicked: bool,
}

impl Drop for Utilities {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl Utilities {
    pub fn exists(&self) -> bool {
        self.part.exists()
    }
    pub fn abi(&self) -> u32 {
        self.abi
    }
    pub fn build_info(&self) -> &[u8] {
        &self.build_info
    }
    pub fn failure(&self) -> &str {
        &self.failure
    }
    pub fn panicked(&self) -> bool {
        self.panicked
    }

    pub fn destroy(&mut self) {
        self.part.end(ops::SERVICES_FREE);
    }

    fn check<R>(&mut self, answer: Result<R, Failed>, what: &str) -> Option<R> {
        let failed = match answer {
            Ok(r) => return Some(r),
            Err(f) => f,
        };
        let why = self.part.message(ops::SERVICES_MESSAGE, ROOM);
        self.panicked |= failed.panicked();
        self.failure = if failed.panicked() {
            format!("the Rust services panicked in {what} (caught; the game is unaffected): {why}")
        } else {
            format!("the Rust services refused {what}: {why}")
        };
        None
    }

    pub fn create(&mut self) -> bool {
        self.destroy();
        self.failure.clear();
        self.panicked = false;
        match check_rust_library() {
            Ok((abi, info)) => (self.abi, self.build_info) = (abi, info),
            Err((why, (abi, info))) => {
                (self.failure, self.abi, self.build_info) = (why, abi, info);
                return false;
            }
        }
        let made = self.part.make(ops::SERVICES_NEW, Services::default);
        self.check(made, "their creation").is_some()
    }

    /// Tests: a panic inside the services' guard. True: it did not panic.
    pub fn selftest_panic(&mut self) -> bool {
        let answer: Result<(), _> = self
            .part
            .call(ops::SERVICES_SELFTEST_PANIC, Vec::new, |_| panic!("vigil_rs services self-test panic (expected)"));
        self.check(answer, "a self-test").is_some()
    }

    /// A script's results (`None` with the failure set).
    pub fn run(&mut self, script: &[u8]) -> Option<Vec<u8>> {
        let answer = self.part.call(
            ops::SERVICES_RUN,
            || vec![Value::bytes(script)],
            |s| s.run(at_most(script, DOCUMENT, "services script")?),
        );
        self.check(answer, "a services script")
    }
}

pub type ConfigHook = Arc<dyn Fn() -> Config + Send + Sync>;
pub type FetchHook = Arc<dyn Fn(&[u8]) -> FetchResult + Send + Sync>;
pub type LogHook = Arc<dyn Fn(&[u8]) + Send + Sync>;
pub type ClockHook = Arc<dyn Fn() -> f64 + Send + Sync>;
pub type TapHook = Arc<dyn Fn(&[u8], &[u8], &[u8]) + Send + Sync>;

/// What the identity tools ask Vigil for: from any thread, as long as they are there and until a request on its way has come back.
/// `config`, `clock` and `tap` are called under the service's lock and must not call it.
#[derive(Clone)]
pub struct IdentityHooks {
    pub config: Option<ConfigHook>,
    pub fetch: Option<FetchHook>,
    pub log: Option<LogHook>,
    pub clock: Option<ClockHook>,
    pub tap: Option<TapHook>,
    pub pause_ms: u32,
}

impl Default for IdentityHooks {
    fn default() -> Self {
        IdentityHooks { config: None, fetch: None, log: None, clock: None, tap: None, pause_ms: 150 }
    }
}

impl std::fmt::Debug for IdentityHooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdentityHooks").field("pause_ms", &self.pause_ms).finish_non_exhaustive()
    }
}

/// A hook's panic is its own: the service goes on with `otherwise`.
fn safely<R>(otherwise: impl FnOnce() -> R, hook: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(hook)).unwrap_or_else(|_| otherwise())
}

fn no_answer(why: &str) -> FetchResult {
    FetchResult { error: why.into(), ..FetchResult::default() }
}

/// The system's clock in milliseconds, on the tape.
fn system_clock() -> f64 {
    let now =
        || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
    let ins = record::exchange(tag::CLOCK, clock::EPOCH_MS, vec![], || vec![Value::f64(now())]);
    ins.first().map_or(0.0, Value::as_f64)
}

/// The settings on the tape: the key's length only.
fn config_values(c: &Config) -> Vec<Value> {
    vec![
        Value::Bool(c.skin_denick),
        Value::Bool(c.auto_lookup),
        Value::Bool(c.number_denick),
        Value::U64(c.bordic_key.len() as u64),
        Value::Bool(c.announce),
    ]
}

fn fetch_values(r: &FetchResult) -> Vec<Value> {
    vec![Value::Bool(r.ok), Value::Int(r.status), Value::bytes(&r.body), Value::bytes(&r.error)]
}

impl IdentityHooks {
    fn config(&self) -> Config {
        safely(Config::default, || self.config.as_ref().map(|f| f()).unwrap_or_default())
    }
    fn clock(&self) -> f64 {
        self.clock.as_ref().map_or_else(system_clock, |f| safely(|| 0.0, || f()))
    }
    fn log(&self, line: &[u8]) {
        if let Some(f) = &self.log {
            safely(|| (), || f(line));
        }
    }
    fn fetch(&self, url: &[u8]) -> FetchResult {
        match &self.fetch {
            Some(f) => safely(|| no_answer("the transport failed"), || f(url)),
            None => no_answer("no transport"),
        }
    }
    fn tap(&self, event: &[u8], result: &[u8], view: &[u8]) {
        if let Some(f) = &self.tap {
            safely(|| (), || f(event, result, view));
        }
    }

    /// The service with these hooks, each question to them on the tape.
    fn service(self: Arc<Self>) -> Service {
        let (config, clock, log, fetch, tap) = (self.clone(), self.clone(), self.clone(), self.clone(), self.clone());
        let service = Service::new(
            move || {
                record::begin(tag::CALLBACK, cb::IDENTITY_CONFIG, vec![]);
                let c = config.config();
                record::end_with(tag::CALLBACK, |_| config_values(&c));
                c
            },
            move || {
                record::begin(tag::CALLBACK, cb::IDENTITY_CLOCK, vec![]);
                let t = clock.clock();
                record::end(tag::CALLBACK, vec![Value::f64(t)]);
                t
            },
            move |line: &[u8]| {
                record::begin_with(tag::CALLBACK, cb::IDENTITY_LOG, |_| vec![Value::bytes(line)]);
                log.log(line);
                record::end(tag::CALLBACK, vec![]);
            },
            Duration::from_millis(u64::from(self.pause_ms)),
        );
        service.set_fetcher(Arc::new(move |url: &[u8]| {
            record::begin_with(tag::CALLBACK, cb::IDENTITY_FETCH, |_| vec![Value::Bytes(mask_url(url))]);
            let r = fetch.fetch(url);
            record::end_with(tag::CALLBACK, |_| fetch_values(&r));
            r
        }));
        if self.tap.is_some() {
            service.set_tap(Some(Box::new(move |x: &Section| {
                let (e, r, v) = (x.event.as_bytes(), x.result.as_bytes(), x.view.as_bytes());
                record::begin_with(tag::CALLBACK, cb::IDENTITY_TAP, |_| {
                    vec![Value::bytes(e), Value::bytes(r), Value::bytes(v)]
                });
                tap.tap(e, r, v);
                record::end(tag::CALLBACK, vec![]);
            })));
        }
        service
    }

    /// Which hooks there are, and the pause: what the tape has of them. (The first three always counted as there.)
    fn value(&self) -> Value {
        let hooks = 7 | u64::from(self.tap.is_some()) << 3 | u64::from(self.clock.is_some()) << 4;
        Value::U64(hooks | u64::from(self.pause_ms) << 8)
    }
}

/// The hooks of the identity tools that run, for a replayed tape: there the service itself does not run.
static LIVE: Mutex<Option<Arc<IdentityHooks>>> = Mutex::new(None);

/// Strict replay: the identity tools' question `op` (`taps::callback`) with the tape's inputs, answered by the hooks.
pub fn replay_identity(op: u16, inputs: &[Value]) -> Vec<Value> {
    let hooks = lock(&LIVE).clone().unwrap_or_default();
    let arg = |k: usize| inputs.get(k).map_or(&[][..], Value::as_bytes);
    match op {
        cb::IDENTITY_CONFIG => return config_values(&hooks.config()),
        cb::IDENTITY_CLOCK => return vec![Value::f64(hooks.clock())],
        cb::IDENTITY_FETCH => return fetch_values(&hooks.fetch(arg(0))),
        cb::IDENTITY_LOG => hooks.log(arg(0)),
        cb::IDENTITY_TAP => hooks.tap(arg(0), arg(1), arg(2)),
        _ => panic!("no identity callback {op}"),
    }
    vec![]
}

#[derive(Debug)]
struct Shared {
    service: Service,
    poisoned: AtomicBool,
    message: Mutex<Vec<u8>>,
}

/// The identity tools. Several threads may call them at once.
#[derive(Debug, Default)]
pub struct Identity {
    held: Option<Box<Shared>>,
    /// Its name on the tape ([`Part`]).
    name: usize,
    hooks: Option<Arc<IdentityHooks>>,
    failure: Mutex<String>,
}

impl Drop for Identity {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl Identity {
    pub fn failure(&self) -> String {
        lock(&self.failure).clone()
    }

    fn call<R: Given>(
        &self,
        op: u16,
        more: impl Fn() -> Vec<Value>,
        f: impl FnOnce(&Service) -> Result<R, (Failed, Vec<u8>)>,
    ) -> Result<R, Failed> {
        crossing(op, named(self.name, more), || {
            let held = self.held.as_ref().ok_or(Failed::Refused)?;
            if held.poisoned.load(Ordering::SeqCst) {
                return Err(Failed::Poisoned);
            }
            guarded(|| Ok(f(&held.service))).and_then(|r| r).map_err(|(failed, message)| {
                if failed == Failed::Panicked {
                    held.poisoned.store(true, Ordering::SeqCst); // it may be half-way through something
                }
                *lock(&held.message) = message;
                failed
            })
        })
    }

    /// A call that takes texts, each of which must not be too long.
    fn tell(&self, op: u16, texts: &[(&[u8], &str)], what: &str, f: impl FnOnce(&Service)) -> Result<(), Failed> {
        let answer = self.call(
            op,
            || texts.iter().map(|t| Value::bytes(t.0)).collect(),
            |s| {
                for (text, name) in texts {
                    at_most(text, TEXT, name).map_err(|m| (Failed::Refused, m.into_bytes()))?;
                }
                f(s);
                Ok(())
            },
        );
        self.check(answer, what)
    }

    fn check<R>(&self, answer: Result<R, Failed>, what: &str) -> Result<R, Failed> {
        answer.inspect_err(|failed| {
            let mut why = String::new();
            if self.name != 0 {
                let text = || self.held.as_ref().map(|h| lock(&h.message).clone()).unwrap_or_default();
                why = message(ops::IDENTITY_MESSAGE, self.name, ROOM, text);
            }
            *lock(&self.failure) = if failed.panicked() {
                format!("the Rust identity service panicked in {what} (caught; the game is unaffected): {why}")
            } else {
                format!("the Rust identity service refused {what}: {why}")
            };
        })
    }

    pub fn create(&mut self, hooks: IdentityHooks) -> bool {
        self.destroy();
        lock(&self.failure).clear();
        let hooks = Arc::new(hooks);
        let held = &mut self.held;
        let made = crossing(
            ops::IDENTITY_NEW,
            |_| vec![hooks.value()],
            || {
                vigil_rs::abi::install_hook();
                Made(guarded(|| Ok(hooks.clone().service())).map_err(|(failed, _)| failed).map(|service| {
                    let new = Shared { service, poisoned: AtomicBool::new(false), message: Mutex::default() };
                    std::ptr::from_ref::<Shared>(held.insert(Box::new(new))).addr()
                }))
            },
        );
        self.name = *made.0.as_ref().unwrap_or(&0);
        if self.check(made.0, "its creation").is_err() {
            return false;
        }
        *lock(&LIVE) = Some(hooks.clone());
        self.hooks = Some(hooks);
        true
    }

    pub fn observe(&self, key: &[u8], name: &[u8], uuid: &[u8], textures: &[u8]) -> Result<(), Failed> {
        let texts = [(key, "key"), (name, "name"), (uuid, "uuid"), (textures, "textures")];
        self.tell(ops::IDENTITY_OBSERVE, &texts, "a player", |s| s.observe(key, name, uuid, textures))
    }
    pub fn request(&self, key: &[u8]) -> Result<(), Failed> {
        self.tell(ops::IDENTITY_REQUEST, &[(key, "key")], "a lookup request", |s| s.request_skin_lookup(key))
    }
    pub fn chat(&self, line: &[u8]) -> Result<(), Failed> {
        self.tell(ops::IDENTITY_CHAT, &[(line, "chat line")], "a chat line", |s| s.on_chat_line(line))
    }
    pub fn reset(&self) -> Result<(), Failed> {
        self.tell(ops::IDENTITY_RESET, &[], "a new game", Service::reset_game)
    }
    /// Waits for the worker's end.
    pub fn stop(&self) -> Result<(), Failed> {
        self.tell(ops::IDENTITY_STOP, &[], "a stop", Service::stop)
    }

    /// The announcements since the last time. (On the tape a list is its length, then each text with its own.)
    pub fn take(&self) -> Result<Vec<Vec<u8>>, Failed> {
        let answer = self.call(ops::IDENTITY_TAKE, Vec::new, |s| Ok(List(s.take_announcements())));
        self.check(answer, "taking announcements").map(|l| l.0)
    }
    pub fn view(&self) -> Result<Vec<u8>, Failed> {
        let answer = self.call(ops::IDENTITY_VIEW, Vec::new, |s| Ok(s.view_full().into_bytes()));
        self.check(answer, "its view")
    }
    pub fn digest(&self) -> Result<u64, Failed> {
        let answer = self.call(ops::IDENTITY_DIGEST, Vec::new, |s| Ok(s.digest_full()));
        self.check(answer, "its digest")
    }
    /// Whether its thread still works.
    pub fn status(&self) -> Result<(), Failed> {
        let answer = self.call(ops::IDENTITY_STATUS, Vec::new, |s| {
            s.failure().map_or(Ok(()), |why| Err((Failed::Panicked, why.into_bytes())))
        });
        self.check(answer, "its worker")
    }

    /// Tests: place 1, the worker panics when it takes its next job.
    pub fn selftest_panic(&self, place: u32) -> Result<(), Failed> {
        let answer = self.call(
            ops::IDENTITY_SELFTEST_PANIC,
            || vec![Value::U64(u64::from(place))],
            |s| {
                if place == 0 {
                    panic!("vigil_rs identity self-test panic (expected)");
                }
                s.inject_worker_panic();
                Ok(())
            },
        );
        self.check(answer, "a self-test")
    }

    fn free(&mut self) {
        let (name, held) = (std::mem::take(&mut self.name), self.held.take());
        if name != 0 {
            crossing(ops::IDENTITY_FREE, named(name, Vec::new), || safely(|| (), || drop(held)));
        }
    }

    /// Lets go of it without waiting. A request on its way still has the hooks.
    pub fn abandon(&mut self) {
        self.free();
        self.hooks = None;
    }

    /// Forgets it: the process is ending.
    pub fn leak(&mut self) {
        std::mem::forget(self.held.take());
        std::mem::forget(self.hooks.take());
        self.name = 0;
    }

    /// An orderly end: waits for the worker. One that cannot be stopped is abandoned.
    pub fn destroy(&mut self) {
        if self.name != 0 {
            let stopped = self.call(ops::IDENTITY_STOP, Vec::new, |s| {
                s.stop();
                Ok(())
            });
            if stopped.is_err() {
                return self.abandon();
            }
            self.free();
        }
        if let Some(mine) = self.hooks.take() {
            let mut live = lock(&LIVE);
            if live.as_ref().is_some_and(|l| Arc::ptr_eq(l, &mine)) {
                *live = None;
            }
        }
    }
}

/// Texts as one value of the tape.
struct List(Vec<Vec<u8>>);

impl Given for List {
    const VALUES: usize = 1;
    fn values(&self) -> Vec<Value> {
        let mut b = (self.0.len() as u32).to_le_bytes().to_vec();
        for text in &self.0 {
            b.extend_from_slice(&(text.len() as u32).to_le_bytes());
            b.extend_from_slice(text);
        }
        vec![Value::Bytes(b)]
    }
    fn given(values: &[Value]) -> Option<List> {
        fn cut<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
            let (head, tail) = b.split_at_checked(n)?;
            *b = tail;
            Some(head)
        }
        fn number(b: &mut &[u8]) -> Option<usize> {
            Some(u32::from_le_bytes(cut(b, 4)?.try_into().ok()?) as usize)
        }
        let Some(Value::Bytes(b)) = values.first() else { return None };
        let mut b = b.as_slice();
        let n = number(&mut b)?;
        (0..n).map(|_| number(&mut b).and_then(|n| cut(&mut b, n)).map(<[u8]>::to_vec)).collect::<Option<_>>().map(List)
    }
}
