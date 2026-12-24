//! The parts of Vigil that fail alone: the engine, the services, the interface. Each is called through a guard that catches a panic and never
//! calls that part again, so the rest of Vigil and the game go on; whoever holds the part then makes a new one.
//!
//! Every call is on the tape, too ([`crossing`]). The operations, their numbers and the form of what they hold are those of a C interface that
//! stood here once: the frozen recordings have them.

use crate::ui_host::UiHost;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError, RwLock, TryLockError, TryLockResult};
use vigil_jni::record::{self, Handles};
use vigil_jni::tape::{Value, tag};
use vigil_jni::taps::abi as ops;

pub mod engine;
pub mod interface;
pub mod services;

/// Why a call into a part gave nothing, with the numbers of the tape (0 there: it ended well).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failed {
    /// The part did not take what it was given, and is as before.
    Refused = 1,
    /// The part panicked just now, and is never called again.
    Panicked = 2,
    /// It had panicked before.
    Poisoned = 3,
}

impl Failed {
    pub fn panicked(self) -> bool {
        self != Failed::Refused
    }
    fn from_tape(values: &[Value]) -> Option<Failed> {
        match values.first().map(Value::as_i64) {
            Some(0) => None,
            Some(2) => Some(Failed::Panicked),
            Some(3) => Some(Failed::Poisoned),
            _ => Some(Failed::Refused),
        }
    }
}

/// What a call gives back, as the tape holds it.
trait Answer: Sized {
    fn to_tape(&self, handles: &mut Handles) -> Vec<Value>;
    fn from_tape(values: &[Value]) -> Self;
}

/// One call into a part: `live` runs, on the tape while one is recorded. While a tape is replayed, it answers instead.
fn crossing<R: Answer>(op: u16, inputs: impl Fn(&mut Handles) -> Vec<Value>, live: impl FnOnce() -> R) -> R {
    if let Some(values) = record::replayed(tag::ABI, op, &inputs) {
        return R::from_tape(&values);
    }
    record::begin_with(tag::ABI, op, &inputs);
    let answer = live();
    record::end_with(tag::ABI, |h| answer.to_tape(h));
    answer
}

/// How `host` answers a callback of a replayed tape.
type Replayed = fn(&mut dyn UiHost, u16, &[Value]) -> Option<Vec<Value>>;

/// [`crossing`] into a part that asks `host` back while it runs.
fn crossing_with<R: Answer>(
    op: u16,
    inputs: impl Fn(&mut Handles) -> Vec<Value>,
    host: &mut dyn UiHost,
    replayed: Replayed,
    live: impl FnOnce(&mut dyn UiHost) -> R,
) -> R {
    if let Some(values) = record::replayed_answering(tag::ABI, op, &inputs, &mut |op, i| replayed(host, op, i)) {
        return R::from_tape(&values);
    }
    record::begin_with(tag::ABI, op, &inputs);
    let answer = live(host);
    record::end_with(tag::ABI, |h| answer.to_tape(h));
    answer
}

/// A call that belongs to no part that was made.
fn once<R: Given>(
    op: u16,
    inputs: impl Fn() -> Vec<Value>,
    f: impl FnOnce() -> Result<R, String>,
) -> Result<R, Failed> {
    crossing(
        op,
        |_| inputs(),
        || {
            install_hook();
            guarded(f).map_err(|(failed, _)| failed)
        },
    )
}

/// The number of the C interface that stood here, which the menu and a report show, and what the interface said of itself.
const ABI: u32 = 8;
const BUILD_INFO: &str = "vigil-rs 0.1.0 (Vigil Rust engine, C ABI 8)";
/// A panic can be caught only in a program that is built so.
const _: () = assert!(cfg!(panic = "unwind"));

/// What Vigil asked the library while that was one of its own, before it made a part. A tape begins every part with these four.
fn library() -> (u32, Vec<u8>) {
    /// The digest of the C structs: they are gone, the recordings keep it.
    const STRUCTS: u64 = 11_284_499_926_091_711_282;
    let abi = crossing(ops::ABI_VERSION, |_| vec![], || Plain(u64::from(ABI))).0;
    let build = crossing(ops::BUILD_INFO, |_| vec![], || Plain(BUILD_INFO.as_bytes().to_vec())).0;
    crossing(ops::LAYOUT_DIGEST, |_| vec![], || Plain(STRUCTS));
    crossing(ops::PANIC_UNWINDS, |_| vec![], || Plain(1));
    (abi as u32, build)
}

/// An answer that is always there.
struct Plain<T>(T);

impl<T: Given + Default> Answer for Plain<T> {
    fn to_tape(&self, _: &mut Handles) -> Vec<Value> {
        self.0.values()
    }
    fn from_tape(values: &[Value]) -> Self {
        Plain(T::given(values).unwrap_or_default())
    }
}

impl Answer for () {
    fn to_tape(&self, _: &mut Handles) -> Vec<Value> {
        vec![]
    }
    fn from_tape(_: &[Value]) {}
}

/// What a call that ended well gives, as values of the tape. One that failed has as many empty ones.
pub trait Given: Sized {
    const VALUES: usize;
    fn values(&self) -> Vec<Value>;
    fn given(values: &[Value]) -> Option<Self>;
}

impl Given for () {
    const VALUES: usize = 0;
    fn values(&self) -> Vec<Value> {
        vec![]
    }
    fn given(_: &[Value]) -> Option<()> {
        Some(())
    }
}

impl Given for Vec<u8> {
    const VALUES: usize = 1;
    fn values(&self) -> Vec<Value> {
        vec![Value::bytes(self)]
    }
    fn given(values: &[Value]) -> Option<Self> {
        if let Some(Value::Bytes(b)) = values.first() { Some(b.clone()) } else { None }
    }
}

impl Given for u64 {
    const VALUES: usize = 1;
    fn values(&self) -> Vec<Value> {
        vec![Value::U64(*self)]
    }
    fn given(values: &[Value]) -> Option<Self> {
        if let Some(Value::U64(v)) = values.first() { Some(*v) } else { None }
    }
}

impl Given for (u32, u32) {
    const VALUES: usize = 2;
    fn values(&self) -> Vec<Value> {
        vec![Value::U64(u64::from(self.0)), Value::U64(u64::from(self.1))]
    }
    fn given(values: &[Value]) -> Option<Self> {
        if let [Value::U64(a), Value::U64(b), ..] = values { Some((*a as u32, *b as u32)) } else { None }
    }
}

impl<T: Given> Answer for Result<T, Failed> {
    fn to_tape(&self, _: &mut Handles) -> Vec<Value> {
        let (code, more) = match self {
            Ok(v) => (0, v.values()),
            Err(f) => (*f as i32, vec![Value::Void; T::VALUES]),
        };
        let mut values = vec![Value::Int(code)];
        values.extend(more);
        values
    }
    fn from_tape(values: &[Value]) -> Self {
        match Failed::from_tape(values) {
            None => T::given(&values[1..]).ok_or(Failed::Refused),
            Some(f) => Err(f),
        }
    }
}

/// A part that was made: its name on the tape.
struct Made(Result<usize, Failed>);

impl Answer for Made {
    fn to_tape(&self, handles: &mut Handles) -> Vec<Value> {
        let (code, name) = self.0.map_or_else(|f| (f as i32, 0), |name| (0, name));
        vec![Value::Int(code), handles.obj_ret(name)]
    }
    fn from_tape(values: &[Value]) -> Made {
        Made(match (Failed::from_tape(values), values.get(1)) {
            (None, Some(Value::Obj(id))) if *id != 0 => Ok(vigil_jni::replay::obj_of(*id).0),
            (failed, _) => Err(failed.unwrap_or(Failed::Refused)),
        })
    }
}

/// Why a part refused or panicked: at most `room` bytes of it (the tape has the whole length, too).
#[derive(Clone, Debug)]
struct Message(usize, Vec<u8>);

impl Answer for Message {
    fn to_tape(&self, _: &mut Handles) -> Vec<Value> {
        vec![Value::U64(self.0 as u64), Value::bytes(&self.1)]
    }
    fn from_tape(values: &[Value]) -> Message {
        let text = values.get(1..).and_then(Vec::given).unwrap_or_default();
        Message(values.first().map_or(0, Value::as_u64) as usize, text)
    }
}

/// Asks a part named `name` on the tape for its message, which `text` reads.
fn message(op: u16, name: usize, room: usize, text: impl FnOnce() -> Vec<u8>) -> Message {
    crossing(op, named(name, || vec![Value::U64(room as u64)]), || {
        let mut text = text();
        let whole = text.len();
        text.truncate(room);
        Message(whole, text)
    })
}

impl Message {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.1).into_owned()
    }
}

/// The last panic's words.
static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

/// From now on a panic is written down here, not into the game's error output.
fn install_hook() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| std::panic::set_hook(Box::new(|info| *lock(&LAST_PANIC) = info.to_string())));
}

fn panic_text() -> Vec<u8> {
    let last = lock(&LAST_PANIC);
    if last.is_empty() { b"panic (no message)".to_vec() } else { last.as_bytes().to_vec() }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `f`; its panic, or its refusal, becomes a message.
fn guarded<R>(f: impl FnOnce() -> Result<R, String>) -> Result<R, (Failed, Vec<u8>)> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(r)) => Ok(r),
        Ok(Err(m)) => Err((Failed::Refused, m.into_bytes())),
        Err(_) => Err((Failed::Panicked, panic_text())),
    }
}

/// `text`, or that it is too long to be real.
fn at_most<'a>(text: &'a [u8], most: usize, what: &str) -> Result<&'a [u8], String> {
    if text.len() <= most { Ok(text) } else { Err(format!("{what}: {} bytes (at most {most})", text.len())) }
}

/// A call's inputs on the tape: the part's name, then `more`.
fn named(name: usize, more: impl Fn() -> Vec<Value>) -> impl Fn(&mut Handles) -> Vec<Value> {
    named_with(name, move |_| more())
}

/// The same when `more` names other parts.
fn named_with(name: usize, more: impl Fn(&mut Handles) -> Vec<Value>) -> impl Fn(&mut Handles) -> Vec<Value> {
    move |h| {
        let mut values = vec![h.obj_arg(name)];
        values.extend(more(h));
        values
    }
}

/// A part that one thread at a time calls. Any number may look at it at once: while the interface draws from the engine
/// ([`View::read`]), what it asks for may ask the engine something too ([`Part::look`]). Nobody ever waits: a call that would change it
/// while somebody looks is refused.
#[derive(Debug)]
pub struct Part<T> {
    held: Option<Arc<Held<T>>>,
    /// Its name on the tape: where it is in memory, or what the replayed tape says.
    name: usize,
}

#[derive(Debug)]
struct Held<T> {
    part: RwLock<T>,
    /// A call panicked. The part may be half-way through something: it is never called again.
    poisoned: AtomicBool,
    /// Why the last call that failed did.
    message: Mutex<Vec<u8>>,
}

impl<T> Held<T> {
    fn works(&self) -> bool {
        !self.poisoned.load(Ordering::SeqCst)
    }

    /// Runs `f` with the part as `taken` gives it.
    fn run<G, R>(&self, taken: TryLockResult<G>, f: impl FnOnce(G) -> Result<R, String>) -> Result<R, Failed> {
        if !self.works() {
            return Err(Failed::Poisoned);
        }
        let answer = match taken {
            Ok(part) => guarded(|| f(part)),
            Err(TryLockError::Poisoned(part)) => guarded(|| f(part.into_inner())),
            Err(TryLockError::WouldBlock) => Err((Failed::Refused, b"it is in use at this moment".to_vec())),
        };
        answer.map_err(|(failed, message)| {
            if failed.panicked() {
                self.poisoned.store(true, Ordering::SeqCst);
            }
            *lock(&self.message) = message;
            failed
        })
    }

    fn enter<R>(&self, f: impl FnOnce(&mut T) -> Result<R, String>) -> Result<R, Failed> {
        self.run(self.part.try_write(), |mut part| f(&mut part))
    }

    fn look<R>(&self, f: impl FnOnce(&T) -> Result<R, String>) -> Result<R, Failed> {
        self.run(self.part.try_read(), |part| f(&part))
    }
}

/// A part as another part sees it.
#[derive(Debug)]
pub struct View<T> {
    held: Option<Arc<Held<T>>>,
    name: usize,
}

impl<T> Default for View<T> {
    fn default() -> Self {
        View { held: None, name: 0 }
    }
}

impl<T> View<T> {
    pub fn exists(&self) -> bool {
        self.name != 0
    }

    /// Runs `f` with the part, or with none when there is none that works.
    fn read<R>(&self, f: impl FnOnce(Option<&T>) -> R) -> R {
        let held = self.held.as_deref().filter(|h| h.works());
        let part = held.and_then(|h| match h.part.try_read() {
            Ok(part) => Some(part),
            Err(TryLockError::Poisoned(part)) => Some(part.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        });
        f(part.as_deref())
    }

    /// Changes the part, if it works. A panic is that part's own.
    fn change(&self, f: impl FnOnce(&mut T)) {
        if let Some(held) = self.held.as_deref() {
            // What went wrong is with the part: whoever holds it hears of it at the next call.
            let _ = held.enter(|part| {
                f(part);
                Ok(())
            });
        }
    }
}

impl<T> Default for Part<T> {
    fn default() -> Self {
        Part { held: None, name: 0 }
    }
}

impl<T> Part<T> {
    pub fn exists(&self) -> bool {
        self.name != 0
    }

    pub fn view(&self) -> View<T> {
        View { held: self.held.clone(), name: self.name }
    }

    /// Makes the part with `make`. One that is there already must be [`Part::end`]ed first.
    pub fn make(&mut self, op: u16, inputs: impl Fn() -> Vec<Value>, make: impl FnOnce() -> T) -> Result<(), Failed> {
        let held = &mut self.held;
        let made = crossing(
            op,
            |_| inputs(),
            || {
                install_hook();
                Made(guarded(|| Ok(make())).map_err(|(failed, _)| failed).map(|part| {
                    let new =
                        Held { part: RwLock::new(part), poisoned: AtomicBool::new(false), message: Mutex::default() };
                    Arc::as_ptr(held.insert(Arc::new(new))).addr()
                }))
            },
        );
        self.name = made.0?;
        Ok(())
    }

    pub fn end(&mut self, op: u16) {
        let (name, held) = (std::mem::take(&mut self.name), self.held.take());
        if name != 0 {
            crossing(op, named(name, Vec::new), || {
                let _ = catch_unwind(AssertUnwindSafe(|| drop(held)));
            });
        }
    }

    /// One call: `more` is what goes onto the tape after the part's name.
    pub fn call<R: Given>(
        &mut self,
        op: u16,
        more: impl Fn() -> Vec<Value>,
        f: impl FnOnce(&mut T) -> Result<R, String>,
    ) -> Result<R, Failed> {
        crossing(op, named(self.name, more), || self.enter(f))
    }

    /// The same for a call that changes nothing: it is answered while somebody else looks, too.
    pub fn look<R: Given>(
        &self,
        op: u16,
        more: impl Fn() -> Vec<Value>,
        f: impl FnOnce(&T) -> Result<R, String>,
    ) -> Result<R, Failed> {
        crossing(op, named(self.name, more), || self.held.as_deref().ok_or(Failed::Refused)?.look(f))
    }

    /// The call itself, without the tape.
    fn enter<R>(&self, f: impl FnOnce(&mut T) -> Result<R, String>) -> Result<R, Failed> {
        self.held.as_deref().ok_or(Failed::Refused)?.enter(f)
    }

    /// Why the last call failed, in at most `room` bytes.
    fn message(&self, op: u16, room: usize) -> Message {
        if self.name == 0 {
            return Message(0, Vec::new());
        }
        message(op, self.name, room, || self.held.as_deref().map(|h| lock(&h.message).clone()).unwrap_or_default())
    }
}
