#pragma once
// The C++ runtime's clock reads (RUST_PLAN.md P9, P9_PLAN.md §4.2): each one is recorded on the tape's
// `clock` channel while a recording runs (an input: replay answers it), and is otherwise the plain call.
// The platform layer's own timers (src/platform/hooks.cpp: the hook retries and the chain probe) are P10's
// and are not part of the runtime's boundary.

#include "vigil_tape.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <chrono>
#include <ctime>

namespace vigil::taps {

inline ULONGLONG tickCount64() {
    tape::Call call(tape::kClock, tape::clock::kTickCount);
    const ULONGLONG v = GetTickCount64();
    call.end({tape::U64(v)});
    return v;
}

inline LONGLONG perfCounter() {
    tape::Call call(tape::kClock, tape::clock::kPerfCounter);
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    call.end({tape::I64(t.QuadPart)});
    return t.QuadPart;
}

inline LONGLONG perfFrequency() {
    tape::Call call(tape::kClock, tape::clock::kPerfFrequency);
    LARGE_INTEGER f;
    QueryPerformanceFrequency(&f);
    call.end({tape::I64(f.QuadPart)});
    return f.QuadPart;
}

// std::time(nullptr).
inline std::time_t timeNow() {
    tape::Call call(tape::kClock, tape::clock::kTime);
    const std::time_t v = std::time(nullptr);
    call.end({tape::I64(static_cast<int64_t>(v))});
    return v;
}

// localtime_s of `t`: the fields strftime reads.
inline std::tm localTime(std::time_t t) {
    tape::Call call(tape::kClock, tape::clock::kLocalTime, {tape::I64(static_cast<int64_t>(t))});
    std::tm v{};
    localtime_s(&v, &t);
    call.end({tape::I32(v.tm_year), tape::I32(v.tm_mon), tape::I32(v.tm_mday), tape::I32(v.tm_hour), tape::I32(v.tm_min),
              tape::I32(v.tm_sec), tape::I32(v.tm_wday), tape::I32(v.tm_yday), tape::I32(v.tm_isdst)});
    return v;
}

// The wall clock, read through `read` (core/clock.h's systemEpochMs): Vigil.dll installs
// `[] { return taps::epochMs(clock::systemEpochMs); }` as core/clock's reader.
template <class Read>
double epochMs(Read read) {
    tape::Call call(tape::kClock, tape::clock::kEpochMs);
    const double v = read();
    call.end({tape::F64(v)});
    return v;
}

// std::chrono::steady_clock::now() (the drivers' cost measurements).
inline std::chrono::steady_clock::time_point steadyNow() {
    tape::Call call(tape::kClock, tape::clock::kSteady);
    const auto v = std::chrono::steady_clock::now();
    call.end({tape::I64(static_cast<int64_t>(v.time_since_epoch().count()))});
    return v;
}

}  // namespace vigil::taps
