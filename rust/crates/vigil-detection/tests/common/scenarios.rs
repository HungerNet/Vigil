//! The golden arena for the mirrored suites: `vigil-testgen`'s, its frames counted for the
//! test parity matrix as the C++ suites counted them.

use vigil_detection::types::WorldFrame;

pub fn golden_arena() -> Vec<WorldFrame> {
    let frames = vigil_testgen::corpus::golden_arena();
    for f in &frames {
        super::feed_frame(&vigil_formats::trace::frame_line(f));
    }
    frames
}
