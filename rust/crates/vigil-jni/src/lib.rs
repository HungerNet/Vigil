//! Vigil's JNI bindings and the runtime tape.
//!
//!   jni      the JNI functions Vigil uses, as a trait (`Jni`), and helpers (`jni_failed`, `jstring_to_utf8`)
//!   sys      the JVM's C interfaces (the crate's only `unsafe` code): the function table by slot
//!            (checked against `jni.h`), `RawJni`, the invoke interface, and the recording proxy
//!   tape     the tape format (`vigil-tape` 1): typed values, records, files
//!   record   the process's recorder, shared by every channel
//!   ops      operation codes of the `jni` and `vm` channels
//!   plant    the probe's planted JNI failures (tests only)
//!   replay   a `Jni` answered from a tape by a replay session
//!   session  strict replay of a tape: outward calls compared and answered, re-entries replayed
//!   hygiene  a tape's JNI invariants by itself: exceptions cleared before the next call, no use of a
//!            deleted reference
//!   summary  what one tape holds, without names or chat (for tapes of a real game)

pub mod hygiene;
pub mod jni;
pub mod ops;
pub mod plant;
pub mod record;
pub mod replay;
pub mod session;
pub mod summary;
pub mod sys;
pub mod tape;
pub mod taps;

pub use jni::{Arg, Fid, Jni, Mid, Native, Obj, Utf, jni_failed, jstring_to_utf8};

#[cfg(test)]
mod tests {
    /// tests/jni/jni_slots.inc (checked against jni.h by a C++ test) equals this table.
    #[test]
    fn slots_match_include() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/jni/jni_slots.inc");
        let text = std::fs::read_to_string(path).expect("tests/jni/jni_slots.inc");
        let rows: Vec<(String, usize)> = text
            .lines()
            .filter_map(|l| l.strip_prefix("SLOT(")?.strip_suffix(')').map(str::to_string))
            .map(|l| {
                let (n, i) = l.split_once(", ").expect("SLOT(name, index)");
                (n.to_string(), i.parse().expect("index"))
            })
            .collect();
        assert_eq!(rows.len(), crate::sys::slots::SLOT_COUNT);
        for (i, (name, index)) in rows.iter().enumerate() {
            assert_eq!(*index, i, "{name}");
            assert_eq!(name, crate::sys::slots::SLOT_NAMES[i], "slot {i}");
        }
    }

    /// The slots the proxy records are exactly the 43 functions (with both call variants).
    #[test]
    fn proxy_records_the_used_functions() {
        let names: Vec<&str> =
            crate::sys::proxy::recorded_slots().iter().map(|&i| crate::sys::slots::SLOT_NAMES[i]).collect();
        assert_eq!(names.len(), 53, "{names:?}");
        for n in ["CallObjectMethodV", "CallObjectMethodA", "NewObjectV", "NewObjectA", "ExceptionCheck", "DefineClass"]
        {
            assert!(names.contains(&n), "{n}");
        }
    }
}
