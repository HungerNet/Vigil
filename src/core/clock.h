#pragma once
// Vigil — the wall clock (milliseconds since the Unix epoch), for what the runtime and the validation
// tools stamp: the session's start (Status), the time windows of the files a tool run may write.
//
// It was detection::epochNowMs (src/detection/marks.cpp) until the P7D completion removed the C++ marks
// store; the marks' own times are the Rust engine's (vigil-detection clock.rs).

namespace vigil::clock {

double epochNowMs();

}  // namespace vigil::clock
