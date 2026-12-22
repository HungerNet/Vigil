//! The runtime's clock reads, each recorded on the tape as `src/shadow/clock_taps.h` records the C++ ones.

use crate::sys;
use vigil_jni::record;
use vigil_jni::tape::{Value, tag};
use vigil_jni::taps::clock as op;

/// `taps::steadyNow()`: the steady clock in nanoseconds (the drivers' cost measurements).
pub fn steady_now() -> i64 {
    let ins = record::exchange(tag::CLOCK, op::STEADY, vec![], || vec![Value::Long(sys::steady_ns())]);
    ins.first().map_or(Default::default(), Value::as_i64)
}

/// Microseconds from `a` to `b`, as `std::chrono::duration<double, std::micro>(b - a).count()`.
pub fn micros(a: i64, b: i64) -> f64 {
    (b - a) as f64 / 1000.0
}

/// `taps::tickCount64()`.
pub fn tick_count64() -> u64 {
    let ins = record::exchange(tag::CLOCK, op::TICK_COUNT, vec![], || vec![Value::U64(sys::tick_count64())]);
    ins.first().map_or(Default::default(), Value::as_u64)
}

/// `taps::perfCounter()`.
pub fn perf_counter() -> i64 {
    let ins = record::exchange(tag::CLOCK, op::PERF_COUNTER, vec![], || vec![Value::Long(sys::perf_counter())]);
    ins.first().map_or(Default::default(), Value::as_i64)
}

/// `taps::perfFrequency()`.
pub fn perf_frequency() -> i64 {
    let ins = record::exchange(tag::CLOCK, op::PERF_FREQUENCY, vec![], || vec![Value::Long(sys::perf_frequency())]);
    ins.first().map_or(Default::default(), Value::as_i64)
}

/// `taps::timeNow()`.
pub fn time_now() -> i64 {
    let ins = record::exchange(tag::CLOCK, op::TIME, vec![], || vec![Value::Long(sys::time_now())]);
    ins.first().map_or(Default::default(), Value::as_i64)
}

/// `taps::localTime(t)`.
pub fn local_time(t: i64) -> sys::Tm {
    let i = Value::Int;
    let ins = record::exchange(tag::CLOCK, op::LOCAL_TIME, vec![Value::Long(t)], || {
        let v = sys::local_tm(t);
        vec![i(v.year), i(v.mon), i(v.mday), i(v.hour), i(v.min), i(v.sec), i(v.wday), i(v.yday), i(v.isdst)]
    });
    let at = |k: usize| ins.get(k).map_or(0, |v| v.as_i64() as i32);
    sys::Tm {
        year: at(0),
        mon: at(1),
        mday: at(2),
        hour: at(3),
        min: at(4),
        sec: at(5),
        wday: at(6),
        yday: at(7),
        isdst: at(8),
    }
}

/// `clock::epochNowMs()` in Vigil.dll (`taps::epochMs(clock::systemEpochMs)`).
pub fn epoch_ms() -> f64 {
    let ins =
        record::exchange(tag::CLOCK, op::EPOCH_MS, vec![], || vec![Value::Double(sys::system_epoch_ms().to_bits())]);
    ins.first().map_or(Default::default(), Value::as_f64)
}
