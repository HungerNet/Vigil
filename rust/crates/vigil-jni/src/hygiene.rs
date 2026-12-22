//! The tape's JNI hygiene invariants (P9_PLAN.md §4.2, V9), checked on one tape by itself:
//!
//! * no call is made with an exception pending, except the calls JNI allows then (`ExceptionCheck`,
//!   `ExceptionClear`, the deletes, ...), and every exception is cleared before the next such call;
//! * no reference is used after it was deleted.
//!
//! A tape sees an exception only when the runtime looks: an `ExceptionCheck` answered true or an
//! `ExceptionOccurred` answered non-null. A returned reference always has a new tape identity
//! (`record::Handles::obj_ret`), so a deleted identity seen again is a use after delete. The objects
//! a native entry receives from Java are fresh whatever their identity (a reused address maps to an
//! old identity), and a native entry starts with no exception pending.

use crate::ops::jni as op;
use crate::tape::{Record, Tape, Value, tag};
use std::collections::HashSet;

/// The invariants' verdict: the number of JNI calls checked, and the first violations (at most 20).
#[derive(Debug, Default)]
pub struct Report {
    pub calls: usize,
    pub exceptions: usize,
    pub violations: Vec<String>,
}

const MAX_VIOLATIONS: usize = 20;

#[derive(Default)]
struct ThreadState {
    pending: Option<usize>,
    deleted: HashSet<u64>,
    /// The open call on this thread: its record index and operation.
    open: Vec<(usize, u8, u16)>,
}

fn objects(r: &Record) -> impl Iterator<Item = u64> + '_ {
    r.values.iter().filter_map(|v| match v {
        Value::Obj(id) if *id != 0 => Some(*id),
        _ => None,
    })
}

pub fn check(tape: &Tape) -> Report {
    let mut report = Report::default();
    let mut threads: [ThreadState; 3] = Default::default();
    let violation = |report: &mut Report, text: String| {
        if report.violations.len() < MAX_VIOLATIONS {
            report.violations.push(text);
        }
    };
    for i in 0..tape.len() {
        let r = tape.record(i);
        let Some(t) = threads.get_mut(r.thread as usize) else { continue };
        if r.tag == tag::MARK {
            continue;
        }
        if !r.begin {
            let Some((at, ctag, cop)) = t.open.pop() else { continue };
            if ctag == tag::JNI {
                let threw = match cop {
                    op::EXCEPTION_CHECK => matches!(r.values.first(), Some(Value::Bool(true))),
                    op::EXCEPTION_OCCURRED => matches!(r.values.first(), Some(Value::Obj(id)) if *id != 0),
                    _ => false,
                };
                if threw && t.pending.is_none() {
                    t.pending = Some(at);
                    report.exceptions += 1;
                }
            }
            continue;
        }
        t.open.push((i, r.tag, r.op));
        match r.tag {
            tag::ENTRY => {
                t.pending = None;
                for id in objects(&r) {
                    t.deleted.remove(&id);
                }
            }
            tag::JNI => {
                report.calls += 1;
                if let Some(at) = t.pending
                    && !op::allowed_with_exception(r.op)
                {
                    violation(
                        &mut report,
                        format!(
                            "record {i} (T{}): {} with the exception seen at record {at} pending",
                            r.thread,
                            op::name(r.op)
                        ),
                    );
                }
                if r.op == op::EXCEPTION_CLEAR {
                    t.pending = None;
                }
                let deletes = matches!(r.op, op::DELETE_LOCAL_REF | op::DELETE_GLOBAL_REF | op::DELETE_WEAK_GLOBAL_REF);
                for id in objects(&r) {
                    if t.deleted.contains(&id) {
                        violation(
                            &mut report,
                            format!("record {i} (T{}): {} uses @{id} after it was deleted", r.thread, op::name(r.op)),
                        );
                    }
                }
                if deletes {
                    t.deleted.extend(objects(&r));
                }
            }
            _ => {}
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tape::{Tape, encode_header, thread};

    fn tape(records: &[Record]) -> Tape {
        let mut data = encode_header("{}");
        for r in records {
            r.encode(&mut data);
        }
        Tape::parse(data).unwrap()
    }

    fn call(op: u16, values: Vec<Value>) -> Record {
        Record { begin: true, thread: thread::CLIENT, tag: tag::JNI, op, values }
    }

    fn ret(values: Vec<Value>) -> Record {
        Record { begin: false, thread: thread::CLIENT, tag: tag::JNI, op: 0, values }
    }

    #[test]
    fn a_call_with_an_exception_pending_and_a_use_after_delete_are_violations() {
        let clean = tape(&[
            call(op::GET_OBJECT_CLASS, vec![Value::Obj(1)]),
            ret(vec![Value::Obj(2)]),
            call(op::EXCEPTION_CHECK, vec![]),
            ret(vec![Value::Bool(true)]),
            call(op::EXCEPTION_CLEAR, vec![]),
            ret(vec![]),
            call(op::DELETE_LOCAL_REF, vec![Value::Obj(2)]),
            ret(vec![]),
        ]);
        let r = check(&clean);
        assert_eq!((r.calls, r.exceptions), (4, 1));
        assert!(r.violations.is_empty(), "{:?}", r.violations);

        let dirty = tape(&[
            call(op::EXCEPTION_CHECK, vec![]),
            ret(vec![Value::Bool(true)]),
            call(op::GET_OBJECT_CLASS, vec![Value::Obj(1)]),
            ret(vec![Value::Obj(2)]),
            call(op::DELETE_LOCAL_REF, vec![Value::Obj(2)]),
            ret(vec![]),
            call(op::EXCEPTION_CLEAR, vec![]),
            ret(vec![]),
            call(op::GET_OBJECT_CLASS, vec![Value::Obj(2)]),
            ret(vec![Value::Obj(3)]),
        ]);
        let r = check(&dirty);
        assert_eq!(r.violations.len(), 2, "{:?}", r.violations);
        assert!(r.violations[0].contains("GetObjectClass with the exception seen at record 0 pending"));
        assert!(r.violations[1].contains("uses @2 after it was deleted"));
    }
}
