//! The runtime's clock reads, each recorded on the tape as `src/shadow/clock_taps.h` records the C++ ones.

use crate::sys;
use vigil_jni::record;
use vigil_jni::tape::{Value, tag};
use vigil_jni::taps::clock as op;

/// `taps::steadyNow()`: the steady clock in nanoseconds (the drivers' cost measurements).
pub fn steady_now() -> i64 {
    record::begin(tag::CLOCK, op::STEADY, vec![]);
    let v = sys::steady_ns();
    record::end(tag::CLOCK, vec![Value::Long(v)]);
    v
}

/// Microseconds from `a` to `b`, as `std::chrono::duration<double, std::micro>(b - a).count()`.
pub fn micros(a: i64, b: i64) -> f64 {
    (b - a) as f64 / 1000.0
}
