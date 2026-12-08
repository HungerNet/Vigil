//! The pages (`src/ui/page_*.cpp`).

pub mod checks;
pub mod evidence;
pub mod overview;
pub mod players;
pub mod records;
pub mod settings;
pub mod status;
pub mod utilities;

use crate::state::{Ctx, Overlay};

/// Draws one popover a page asked for this frame (the C++ `ui.addOverlay` closures).
pub fn draw_overlay(ctx: &mut Ctx<'_>, o: Overlay) {
    match o {
        Overlay::Confirm(c) => players::draw_confirm(ctx, c),
        Overlay::More(m) => players::draw_more(ctx, m),
        Overlay::Picker(p) => records::draw_picker(ctx, p),
    }
}
