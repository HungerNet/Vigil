//! tests/scenarios.h for the mirrored suites: `vigil-testgen`'s golden arena, its frames counted for the
//! test parity matrix as the C++ suites count them.

use vigil_detection::types::WorldFrame;

pub fn golden_arena() -> Vec<WorldFrame> {
    let frames = vigil_testgen::corpus::golden_arena();
    for f in &frames {
        super::feed_frame(&vigil_formats::trace::frame_line(f));
    }
    frames
}
