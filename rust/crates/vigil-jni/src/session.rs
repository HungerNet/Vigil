//! Strict replay of a tape (P9_PLAN.md §4.2): the runtime under test runs against the tape instead of the
//! game, and every one of its boundary calls is checked against what the recording runtime did.
//!
//! A tape is a sequence of BEGIN/END records per thread. On an **outward** channel (`jni`, `vm`, `abi`,
//! `clock`, `win`, `platform`, `file`, `log`) the BEGIN values are the runtime's outputs (compared) and the
//! END values its inputs (replayed). On an **inward** channel (`entry`, `callback`: the game or a
//! component calling the runtime) it is the reverse: the BEGIN values are inputs given to the runtime, and
//! the END values its answer (compared).
//!
//! [`Session::run`] walks the tape's top-level records in file order. Each is an inward call: it sets the
//! thread and hands the call to the runtime ([`Inward::enter`]), whose outward calls arrive through
//! [`Exchange::call`]. Inside an outward call the tape may hold:
//!
//! * an inward call: a re-entry (a native entered during a JNI call, a host callback during an interface
//!   frame). The runtime is entered again, recursively;
//! * an outward call: work the environment did on its own (a component that logs while it runs). It is not
//!   the runtime's and is skipped, with everything nested in it.
//!
//! The first difference stops the replay: it is kept with the last 200 records of both sides, and the
//! runtime is unwound with a [`Stop`] panic (pure Rust: the replay never crosses an FFI boundary).

use crate::ops;
use crate::tape::{Record, Tape, Value, tag, thread};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

/// Context kept for a difference report.
pub const HISTORY: usize = 200;

/// The runtime under test, entered by the tape's inward calls.
pub trait Inward {
    /// Runs one inward call (`tag`, `op`, the inputs) and returns the runtime's answer.
    fn enter(&self, session: &Session, tag: u8, op: u16, inputs: &[Value]) -> Vec<Value>;

    /// One outward call the environment made on its own (skipped by the replay), for a runtime that keeps
    /// state from it.
    fn environment(&self, _tag: u8, _op: u16, _outs: &[Value]) {}

    /// Both sides' answer to an inward call, before they are compared: what the tape cannot give the
    /// runtime again (a wall clock it does not record) made equal. Everything else stays as it is.
    fn comparable(&self, _tag: u8, _op: u16, _inputs: &[Value], answer: Vec<Value>) -> Vec<Value> {
        answer
    }
}

/// The runtime's outward calls, answered from a tape.
pub trait Exchange {
    fn call(&self, tag: u8, op: u16, outs: Vec<Value>) -> Vec<Value>;

    /// The same for a call during which the environment calls back: `answers` answers what it knows of that.
    fn call_answering(&self, tag: u8, op: u16, outs: Vec<Value>, _answers: Answers<'_>) -> Vec<Value> {
        self.call(tag, op, outs)
    }
}

/// What a caller answers to callbacks (`tag::CALLBACK`) during its call: the operation and its inputs. None: not its own.
pub type Answers<'a> = &'a mut dyn FnMut(u16, &[Value]) -> Option<Vec<Value>>;

/// The panic payload that unwinds the runtime at the first difference.
#[derive(Debug)]
pub struct Stop;

/// The first difference: where, what was expected and what happened, and the context of both sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    pub thread: u8,
    /// Index of the tape record where it was found (the tape's length when the tape ended first).
    pub record: usize,
    pub expected: String,
    pub actual: String,
    pub tape_context: Vec<String>,
    pub runtime_context: Vec<String>,
}

impl Difference {
    /// The report written by the harness.
    pub fn report(&self) -> String {
        let mut s = format!(
            "first difference on thread {} at tape record {}\n  expected: {}\n  actual:   {}\n\nlast {} tape records:\n",
            self.thread,
            self.record,
            self.expected,
            self.actual,
            self.tape_context.len()
        );
        for l in &self.tape_context {
            s.push_str("  ");
            s.push_str(l);
            s.push('\n');
        }
        s.push_str(&format!("\nlast {} runtime calls:\n", self.runtime_context.len()));
        for l in &self.runtime_context {
            s.push_str("  ");
            s.push_str(l);
            s.push('\n');
        }
        s
    }
}

/// What a replay did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Top-level inward calls replayed.
    pub entries: usize,
    /// Outward calls compared.
    pub calls: usize,
    /// Records skipped as the environment's own work.
    pub skipped: usize,
    /// The tape ended at its cap, or with the process: each thread's replay stops where its records end,
    /// which is not a difference.
    pub truncated: bool,
    pub difference: Option<Difference>,
}

impl Outcome {
    pub fn passed(&self) -> bool {
        self.difference.is_none()
    }
}

fn show(r: &Record) -> String {
    r.show(&ops::op_name)
}

fn show_call(thread: u8, tag_: u8, op: u16, values: &[Value], begin: bool) -> String {
    show(&Record { begin, thread, tag: tag_, op, values: values.to_vec() })
}

/// A replay of one tape.
#[derive(Debug)]
pub struct Session {
    tape: Tape,
    /// Each thread's record indices, and the position of its next record.
    streams: HashMap<u8, Vec<usize>>,
    cursor: RefCell<HashMap<u8, usize>>,
    current: Cell<u8>,
    calls: Cell<usize>,
    skipped: Cell<usize>,
    tape_seen: RefCell<VecDeque<String>>,
    runtime_seen: RefCell<VecDeque<String>>,
    difference: RefCell<Option<Difference>>,
    /// The threads whose records of a truncated tape ran out. The bootstrap entry never returns, so its
    /// thread's records end with the tape; only that thread stops there, and the others' entries go on.
    cut: RefCell<Vec<u8>>,
}

impl Session {
    pub fn new(tape: Tape) -> Session {
        let mut streams = HashMap::new();
        for t in [thread::BOOTSTRAP, thread::CLIENT, thread::OTHER] {
            streams.insert(t, tape.thread_indices(t));
        }
        Session {
            tape,
            streams,
            cursor: RefCell::new(HashMap::new()),
            current: Cell::new(thread::BOOTSTRAP),
            calls: Cell::new(0),
            skipped: Cell::new(0),
            tape_seen: RefCell::new(VecDeque::new()),
            runtime_seen: RefCell::new(VecDeque::new()),
            difference: RefCell::new(None),
            cut: RefCell::new(Vec::new()),
        }
    }

    pub fn tape(&self) -> &Tape {
        &self.tape
    }

    /// The thread whose records are being replayed.
    pub fn thread(&self) -> u8 {
        self.current.get()
    }

    fn remember(queue: &RefCell<VecDeque<String>>, line: String) {
        let mut q = queue.borrow_mut();
        if q.len() == HISTORY {
            q.pop_front();
        }
        q.push_back(line);
    }

    /// The next record of the current thread (its tape index), without consuming it.
    fn peek(&self) -> Option<(usize, Record)> {
        let t = self.current.get();
        let pos = self.cursor.borrow().get(&t).copied().unwrap_or(0);
        let index = *self.streams.get(&t)?.get(pos)?;
        Some((index, self.tape.record(index)))
    }

    fn advance(&self) {
        let t = self.current.get();
        *self.cursor.borrow_mut().entry(t).or_insert(0) += 1;
    }

    /// The next record of the current thread, consumed (and remembered). The cap's mark ends the thread.
    fn next(&self) -> Option<(usize, Record)> {
        let r = self.peek()?;
        if r.1.tag == tag::MARK {
            return None;
        }
        self.advance();
        Session::remember(&self.tape_seen, show(&r.1));
        Some(r)
    }

    /// Records the first difference and unwinds the runtime.
    fn differ(&self, record: usize, expected: String, actual: String) -> ! {
        let mut d = self.difference.borrow_mut();
        if d.is_none() {
            *d = Some(Difference {
                thread: self.current.get(),
                record,
                expected,
                actual,
                tape_context: self.tape_seen.borrow().iter().cloned().collect(),
                runtime_context: self.runtime_seen.borrow().iter().cloned().collect(),
            });
        }
        drop(d);
        resume_unwind(Box::new(Stop))
    }

    /// The tape ended (or reached its cap) where the runtime made a call.
    fn ended(&self, actual: String) -> ! {
        if self.tape.truncated {
            let t = self.current.get();
            if !self.cut.borrow().contains(&t) {
                self.cut.borrow_mut().push(t);
            }
            resume_unwind(Box::new(Stop))
        }
        self.differ(self.tape.len(), "(the tape's end on this thread)".into(), actual)
    }

    /// Skips one outward call the environment made on its own (its BEGIN is consumed), with everything
    /// nested in it.
    fn skip_nested(&self, runtime: &dyn Inward, begin: &Record) {
        runtime.environment(begin.tag, begin.op, &begin.values);
        let mut depth = 1usize;
        while depth > 0 {
            let Some((_, r)) = self.next() else { return };
            self.skipped.set(self.skipped.get() + 1);
            if r.begin {
                runtime.environment(r.tag, r.op, &r.values);
                depth += 1;
            } else {
                depth -= 1;
            }
        }
    }

    /// Runs an inward call whose BEGIN was consumed: enters the runtime, then checks its END.
    fn inward(&self, runtime: &dyn Inward, index: usize, begin: &Record) {
        Session::remember(&self.runtime_seen, show(begin));
        let answer = crate::record::answer_values(begin.tag, runtime.enter(self, begin.tag, begin.op, &begin.values));
        let actual = show_call(self.current.get(), begin.tag, 0, &answer, false);
        Session::remember(&self.runtime_seen, actual.clone());
        let same = |tape: &[Value]| {
            let comparable = |v: &[Value]| runtime.comparable(begin.tag, begin.op, &begin.values, v.to_vec());
            *tape == answer[..] || comparable(tape) == comparable(&answer)
        };
        match self.next() {
            Some((_, end)) if !end.begin && end.tag == begin.tag && same(&end.values) => {}
            Some((i, end)) => self.differ(i, show(&end), actual),
            None => self.ended(format!("{actual} (after the inward call at record {index})")),
        }
    }

    /// One outward call of the runtime: compared with the tape, answered from it.
    pub fn outward(&self, runtime: &dyn Inward, tag_: u8, op: u16, outs: Vec<Value>) -> Vec<Value> {
        if self.stopped() {
            resume_unwind(Box::new(Stop))
        }
        let actual = show_call(self.current.get(), tag_, op, &outs, true);
        Session::remember(&self.runtime_seen, actual.clone());
        self.calls.set(self.calls.get() + 1);
        let (index, begin) = match self.next() {
            Some(r) => r,
            None => self.ended(actual),
        };
        if !begin.begin || begin.tag != tag_ || begin.op != op || begin.values != outs || tag::inward(begin.tag) {
            self.differ(index, show(&begin), actual);
        }
        loop {
            let (i, r) = match self.next() {
                Some(r) => r,
                None => self.ended(format!("(the answer to {actual})")),
            };
            if !r.begin {
                if r.tag != tag_ {
                    self.differ(i, show(&r), format!("(the end of {actual})"));
                }
                Session::remember(&self.runtime_seen, show(&r));
                return r.values;
            }
            if tag::inward(r.tag) {
                self.inward(runtime, i, &r);
            } else {
                self.skipped.set(self.skipped.get() + 1);
                self.skip_nested(runtime, &r);
            }
        }
    }

    /// Replays the whole tape through `runtime`.
    /// A difference was found (every later call stops), or the current thread's records of a truncated
    /// tape ran out (that thread's later calls stop).
    fn stopped(&self) -> bool {
        self.difference.borrow().is_some() || self.cut.borrow().contains(&self.current.get())
    }

    pub fn run(&self, runtime: &dyn Inward) -> Outcome {
        let mut entries = 0usize;
        let mut order: Vec<usize> = Vec::new();
        // Top-level records of every thread, in file order.
        let mut depth: HashMap<u8, usize> = HashMap::new();
        for i in 0..self.tape.len() {
            let r = self.tape.record(i);
            let d = depth.entry(r.thread).or_insert(0);
            if r.begin {
                if *d == 0 {
                    order.push(i);
                }
                *d += 1;
            } else {
                *d = d.saturating_sub(1);
            }
        }
        for i in order {
            let r = self.tape.record(i);
            if r.tag == tag::MARK {
                break; // the cap: nothing after it is the runtime's
            }
            self.current.set(r.thread);
            match self.peek() {
                Some((j, _)) if j == i => {}
                _ => continue, // already consumed (cannot happen in a well-formed tape)
            }
            let Some((_, begin)) = self.next() else { break };
            if !tag::inward(begin.tag) {
                // Outward work at top level is the environment's own (a component thread's log line).
                self.skipped.set(self.skipped.get() + 1);
                self.skip_nested(runtime, &begin);
                continue;
            }
            entries += 1;
            let result = catch_unwind(AssertUnwindSafe(|| self.inward(runtime, i, &begin)));
            if self.difference.borrow().is_some() {
                break; // includes a difference inside an export that cannot unwind (record::replayed)
            }
            if let Err(payload) = result {
                if payload.downcast_ref::<Stop>().is_some() {
                    continue; // this thread's records ran out: the other threads' entries go on
                }
                let what = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_string()))
                    .unwrap_or_else(|| "a panic".into());
                *self.difference.borrow_mut() = Some(Difference {
                    thread: self.current.get(),
                    record: i,
                    expected: show(&begin),
                    actual: format!("the runtime panicked: {what}"),
                    tape_context: self.tape_seen.borrow().iter().cloned().collect(),
                    runtime_context: self.runtime_seen.borrow().iter().cloned().collect(),
                });
                break;
            }
        }
        Outcome {
            entries,
            calls: self.calls.get(),
            skipped: self.skipped.get(),
            truncated: self.tape.truncated,
            difference: self.difference.borrow().clone(),
        }
    }
}

/// The session as the runtime sees it: its outward calls, with the runtime that re-entries go to.
pub struct Replay<'a> {
    pub session: &'a Session,
    pub runtime: &'a dyn Inward,
}

impl std::fmt::Debug for Replay<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Replay")
    }
}

impl Exchange for Replay<'_> {
    fn call(&self, tag_: u8, op: u16, outs: Vec<Value>) -> Vec<Value> {
        self.session.outward(self.runtime, tag_, op, outs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::jni as op;
    use crate::tape::{encode_header, mark};

    fn rec(begin: bool, thread: u8, tag_: u8, op: u16, values: Vec<Value>) -> Record {
        Record { begin, thread, tag: tag_, op, values }
    }

    fn tape(records: &[Record]) -> Tape {
        let mut b = encode_header("{}");
        for r in records {
            r.encode(&mut b);
        }
        Tape::parse(b).expect("tape")
    }

    /// A runtime that, per entry, finds a class, reads the result's identity, and answers it.
    struct Probe {
        name: &'static str,
    }
    impl Inward for Probe {
        fn enter(&self, session: &Session, tag_: u8, op: u16, inputs: &[Value]) -> Vec<Value> {
            let ex = Replay { session, runtime: self };
            match (tag_, op) {
                (tag::ENTRY, 1) => {
                    let cls = ex.call(tag::JNI, op::FIND_CLASS, vec![Value::str(self.name)]);
                    vec![cls.into_iter().next().unwrap_or(Value::Void)]
                }
                // A re-entry: answers its input plus one.
                (tag::ENTRY, 2) => vec![Value::Int(inputs[0].as_i64() as i32 + 1)],
                // Calls a method during which the game re-enters the runtime (op 2).
                (tag::ENTRY, 3) => ex.call(tag::JNI, op::CALL_VOID_METHOD, vec![Value::Obj(1), Value::Mid(1)]),
                _ => vec![],
            }
        }
    }

    fn entry1(thread_: u8, name: &str, answer: u64) -> Vec<Record> {
        vec![
            rec(true, thread_, tag::ENTRY, 1, vec![]),
            rec(true, thread_, tag::JNI, op::FIND_CLASS, vec![Value::str(name)]),
            rec(false, thread_, tag::JNI, 0, vec![Value::Obj(answer)]),
            rec(false, thread_, tag::ENTRY, 0, vec![Value::Obj(answer)]),
        ]
    }

    #[test]
    fn equal_runtime_passes() {
        let mut r = entry1(thread::CLIENT, "A", 7);
        r.extend(entry1(thread::BOOTSTRAP, "A", 8));
        let s = Session::new(tape(&r));
        let out = s.run(&Probe { name: "A" });
        assert!(out.passed(), "{:?}", out.difference);
        assert_eq!((out.entries, out.calls), (2, 2));
    }

    #[test]
    fn different_argument_is_reported() {
        let s = Session::new(tape(&entry1(thread::CLIENT, "A", 7)));
        let out = s.run(&Probe { name: "B" });
        let d = out.difference.expect("a difference");
        assert!(d.expected.contains("\"A\"") && d.actual.contains("\"B\""), "{}", d.report());
        assert_eq!(d.record, 1);
    }

    #[test]
    fn missing_call_is_reported() {
        // The tape has a second JNI call the runtime does not make.
        let mut r = entry1(thread::CLIENT, "A", 7);
        r.insert(3, rec(true, thread::CLIENT, tag::JNI, op::EXCEPTION_CHECK, vec![]));
        r.insert(4, rec(false, thread::CLIENT, tag::JNI, 0, vec![Value::Bool(false)]));
        let out = Session::new(tape(&r)).run(&Probe { name: "A" });
        assert!(out.difference.is_some());
    }

    #[test]
    fn reentry_and_environment_work() {
        let r = vec![
            rec(true, thread::CLIENT, tag::ENTRY, 3, vec![]),
            rec(true, thread::CLIENT, tag::JNI, op::CALL_VOID_METHOD, vec![Value::Obj(1), Value::Mid(1)]),
            // the environment logs on its own: skipped
            rec(true, thread::CLIENT, tag::LOG, 1, vec![Value::str("component line")]),
            rec(false, thread::CLIENT, tag::LOG, 0, vec![]),
            // the game re-enters the runtime
            rec(true, thread::CLIENT, tag::ENTRY, 2, vec![Value::Int(41)]),
            rec(false, thread::CLIENT, tag::ENTRY, 0, vec![Value::Int(42)]),
            rec(false, thread::CLIENT, tag::JNI, 0, vec![Value::Void]),
            rec(false, thread::CLIENT, tag::ENTRY, 0, vec![Value::Void]),
        ];
        let out = Session::new(tape(&r)).run(&Probe { name: "A" });
        assert!(out.passed(), "{}", out.difference.map(|d| d.report()).unwrap_or_default());
        assert_eq!((out.entries, out.calls, out.skipped), (1, 1, 2));

        // A wrong answer to the re-entry is a difference.
        let mut bad = r.clone();
        bad[5] = rec(false, thread::CLIENT, tag::ENTRY, 0, vec![Value::Int(40)]);
        assert!(Session::new(tape(&bad)).run(&Probe { name: "A" }).difference.is_some());
    }

    #[test]
    fn truncated_tape_stops_without_difference() {
        let mut r = entry1(thread::CLIENT, "A", 7);
        r.push(rec(true, thread::CLIENT, tag::ENTRY, 1, vec![]));
        r.push(rec(true, thread::CLIENT, tag::MARK, mark::TRUNCATED, vec![Value::str("cap")]));
        let out = Session::new(tape(&r)).run(&Probe { name: "A" });
        assert!(out.truncated);
        assert!(out.passed(), "{:?}", out.difference);
    }

    #[test]
    fn panic_in_runtime_is_a_difference() {
        struct Panics;
        impl Inward for Panics {
            fn enter(&self, _: &Session, _: u8, _: u16, _: &[Value]) -> Vec<Value> {
                panic!("planted")
            }
        }
        let out = Session::new(tape(&entry1(thread::CLIENT, "A", 7))).run(&Panics);
        assert!(out.difference.expect("difference").actual.contains("planted"));
    }
}
