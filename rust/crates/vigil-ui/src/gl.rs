//! Draws recorded frames with the OpenGL of the context that is current: old (`gl1.rs`) or modern (`gl3.rs`).

use crate::draw::{Backend, Frame, TextureOp};
use crate::gl1::Gl1;
#[cfg(windows)]
use crate::{gl3::Gl3, sys};

/// Chosen at the first frame, and anew after `release`.
#[derive(Debug, Default)]
pub struct Gl(Option<Box<dyn Backend>>);

impl Backend for Gl {
    fn draw(&mut self, frame: &Frame<'_>) {
        // (Elsewhere only Minecraft 1.8.9 is drawn into with OpenGL: the newer ones draw Vigil's picture themselves.)
        #[cfg(not(windows))]
        let choose = || -> Box<dyn Backend> { Box::new(Gl1::default()) };
        #[cfg(windows)]
        let choose = || -> Box<dyn Backend> {
            if sys::modern::core_profile() { Box::new(Gl3::default()) } else { Box::new(Gl1::default()) }
        };
        self.0.get_or_insert_with(choose).draw(frame);
    }

    fn release(&mut self, textures: &[TextureOp]) {
        if let Some(mut b) = self.0.take() {
            b.release(textures);
        }
    }
}
