//! The operation codes of the tape's channels other than `jni` and `vm` (P9_PLAN.md §4.2): one code per
//! boundary call of the runtime. The C++ taps use the same numbers (`src/shadow/vigil_rs.h`,
//! `VIGIL_TAP_*`); the Rust runtime records and replays through them.

/// `(tag, op, name)` for every operation.
pub const OPS: &[(u8, u16, &str)] = &[];

pub fn name(tag: u8, op: u16) -> Option<&'static str> {
    OPS.iter().find(|(t, o, _)| *t == tag && *o == op).map(|(_, _, n)| *n)
}
