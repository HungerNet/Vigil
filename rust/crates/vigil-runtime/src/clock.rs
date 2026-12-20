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

/// `taps::tickCount64()`.
pub fn tick_count64() -> u64 {
    record::begin(tag::CLOCK, op::TICK_COUNT, vec![]);
    let v = sys::tick_count64();
    record::end(tag::CLOCK, vec![Value::U64(v)]);
    v
}

/// `taps::perfCounter()`.
pub fn perf_counter() -> i64 {
    record::begin(tag::CLOCK, op::PERF_COUNTER, vec![]);
    let v = sys::perf_counter();
    record::end(tag::CLOCK, vec![Value::Long(v)]);
    v
}

/// `taps::perfFrequency()`.
pub fn perf_frequency() -> i64 {
    record::begin(tag::CLOCK, op::PERF_FREQUENCY, vec![]);
    let v = sys::perf_frequency();
    record::end(tag::CLOCK, vec![Value::Long(v)]);
    v
}

/// `taps::timeNow()`.
pub fn time_now() -> i64 {
    record::begin(tag::CLOCK, op::TIME, vec![]);
    let v = sys::time_now();
    record::end(tag::CLOCK, vec![Value::Long(v)]);
    v
}

/// `taps::localTime(t)`.
pub fn local_time(t: i64) -> sys::Tm {
    record::begin(tag::CLOCK, op::LOCAL_TIME, vec![Value::Long(t)]);
    let v = sys::local_tm(t);
    let i = Value::Int;
    record::end(
        tag::CLOCK,
        vec![i(v.year), i(v.mon), i(v.mday), i(v.hour), i(v.min), i(v.sec), i(v.wday), i(v.yday), i(v.isdst)],
    );
    v
}

/// `clock::epochNowMs()` in Vigil.dll (`taps::epochMs(clock::systemEpochMs)`).
pub fn epoch_ms() -> f64 {
    record::begin(tag::CLOCK, op::EPOCH_MS, vec![]);
    let v = sys::system_epoch_ms();
    record::end(tag::CLOCK, vec![Value::Double(v.to_bits())]);
    v
}
