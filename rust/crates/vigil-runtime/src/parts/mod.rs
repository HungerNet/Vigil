//! The parts of Vigil that fail alone: the engine, the services, the interface. Each is called through a guard that catches a panic and never
//! calls that part again, so the rest of Vigil and the game go on; whoever holds the part then makes a new one.
//!
//! Every call is on the tape, too ([`crossing`]). The operations, their numbers and the form of what they hold are those of the C interface that
//! stood here while Vigil was C++ on one side: the frozen recordings have them.

use std::panic::{AssertUnwindSafe, catch_unwind};
use vigil_jni::record::{self, Handles};
use vigil_jni::tape::{Value, tag};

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
fn message(op: u16, name: usize, room: usize, text: impl FnOnce() -> Vec<u8>) -> String {
    let m = crossing(op, named(name, || vec![Value::U64(room as u64)]), || {
        let mut text = text();
        let whole = text.len();
        text.truncate(room);
        Message(whole, text)
    });
    String::from_utf8_lossy(&m.1).into_owned()
}

/// Runs `f`; its panic, or its refusal, becomes a message.
fn guarded<R>(f: impl FnOnce() -> Result<R, String>) -> Result<R, (Failed, Vec<u8>)> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(r)) => Ok(r),
        Ok(Err(m)) => Err((Failed::Refused, m.into_bytes())),
        Err(_) => Err((Failed::Panicked, vigil_rs::abi::panic_text())),
    }
}

/// `text`, or that it is too long to be real.
fn at_most<'a>(text: &'a [u8], most: usize, what: &str) -> Result<&'a [u8], String> {
    if text.len() <= most { Ok(text) } else { Err(format!("{what}: {} bytes (at most {most})", text.len())) }
}

/// A call's inputs on the tape: the part's name, then `more`.
fn named(name: usize, more: impl Fn() -> Vec<Value>) -> impl Fn(&mut Handles) -> Vec<Value> {
    move |h| {
        let mut values = vec![h.obj_arg(name)];
        values.extend(more());
        values
    }
}

/// A part that one thread at a time calls.
#[derive(Debug)]
pub struct Part<T> {
    held: Option<Box<Held<T>>>,
    /// Its name on the tape: where it is in memory, or what the replayed tape says.
    name: usize,
}

#[derive(Debug)]
struct Held<T> {
    part: T,
    poisoned: bool,
    message: Vec<u8>,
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

    /// Makes the part with `make`. One that is there already must be [`Part::end`]ed first.
    pub fn make(&mut self, op: u16, make: impl FnOnce() -> T) -> Result<(), Failed> {
        let held = &mut self.held;
        let made = crossing(
            op,
            |_| vec![],
            || {
                vigil_rs::abi::install_hook();
                Made(guarded(|| Ok(make())).map_err(|(failed, _)| failed).map(|part| {
                    let new = held.insert(Box::new(Held { part, poisoned: false, message: Vec::new() }));
                    std::ptr::from_ref::<Held<T>>(new).addr()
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
        let held = self.held.as_mut();
        crossing(op, named(self.name, more), || {
            let held = held.ok_or(Failed::Refused)?;
            if held.poisoned {
                return Err(Failed::Poisoned);
            }
            let answer = guarded(|| f(&mut held.part));
            // After a panic it may be half-way through something.
            held.poisoned = matches!(answer, Err((Failed::Panicked, _)));
            answer.map_err(|(failed, message)| {
                held.message = message;
                failed
            })
        })
    }

    pub fn message(&self, op: u16, room: usize) -> String {
        if self.name == 0 {
            return String::new();
        }
        message(op, self.name, room, || self.held.as_ref().map(|h| h.message.clone()).unwrap_or_default())
    }
}
