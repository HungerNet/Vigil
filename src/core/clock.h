#pragma once
// Vigil — the wall clock (milliseconds since the Unix epoch), for what the runtime and the validation
// tools stamp: the session's start (Status), the time windows of the files a tool run may write.
//
// It was detection::epochNowMs (src/detection/marks.cpp) until the P7D completion removed the C++ marks
// store; the marks' own times are the Rust engine's (vigil-detection clock.rs).

namespace vigil::clock {

double epochNowMs();

// The system wall clock, the default reader. Vigil.dll installs a reader that records each read on the
// runtime tape (P9_PLAN.md §4.2; src/shadow/clock_taps.h) and calls this.
double systemEpochMs();
void setReader(double (*reader)());

}  // namespace vigil::clock
