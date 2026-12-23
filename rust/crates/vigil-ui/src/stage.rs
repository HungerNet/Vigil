//! Where the test programs draw (docs/plans/DRAWING.md): in memory, on the graphics card, or both at once, to compare the two.
//!
//! What is drawn in memory is the same on every computer, so the references hold it. The graphics card's picture must
//! come close to it.

use crate::draw::{Backend, Frame, TextureOp};
use crate::gl::Gl;
use crate::gl1;
use crate::soft::Soft;
use crate::sys;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Card,
    /// `--soft`: needs no graphics card, window or OpenGL.
    Memory,
    /// `--both`.
    Both,
}

impl Place {
    pub fn of(option: &str) -> Option<Place> {
        match option {
            "--soft" => Some(Place::Memory),
            "--both" => Some(Place::Both),
            _ => None,
        }
    }
    pub fn card(self) -> bool {
        self != Place::Memory
    }
    pub fn memory(self) -> bool {
        self != Place::Card
    }
}

/// Draws every frame twice.
#[derive(Debug)]
struct Both(Gl, Soft);

impl Backend for Both {
    fn draw(&mut self, frame: &Frame<'_>) {
        self.0.draw(frame);
        self.1.draw(frame);
    }
    fn release(&mut self, textures: &[TextureOp]) {
        self.0.release(textures);
        self.1.release(textures);
    }
}

#[derive(Debug)]
pub struct Stage {
    place: Place,
    w: i32,
    h: i32,
    soft: Soft,
    /// The framebuffer and its texture.
    target: (u32, u32),
    textures: u32,
}

impl Stage {
    /// On the graphics card: a framebuffer in the OpenGL context that is current. None: it knows no framebuffers.
    pub fn new(place: Place, w: i32, h: i32) -> Option<Stage> {
        let mut stage = Stage { place, w, h, soft: Soft::new(w, h), target: (0, 0), textures: 0 };
        stage.resize(w, h).then_some(stage)
    }

    pub fn resize(&mut self, w: i32, h: i32) -> bool {
        (self.w, self.h) = (w, h);
        self.soft.canvas().resize(w, h);
        if self.place.card() {
            self.close();
            self.target = gl1::create_framebuffer(w, h);
        }
        !self.place.card() || self.target.0 != 0
    }

    /// For `Renderer::with_backend` or `gfx::set_backend`.
    pub fn backend(place: Place, soft: &Soft) -> Box<dyn Backend> {
        match place {
            Place::Card => Box::new(Gl::default()),
            Place::Memory => Box::new(soft.clone()),
            Place::Both => Box::new(Both(Gl::default(), soft.clone())),
        }
    }

    pub fn soft(&self) -> &Soft {
        &self.soft
    }

    /// A texture as the game would have it, for `Texture::Host`.
    pub fn texture(&mut self, w: i32, h: i32, rgba: &[u8]) -> u32 {
        self.textures = if self.place.card() { gl1::create_texture_rgba(w, h, rgba) } else { self.textures + 1 };
        self.soft.canvas().host_texture(self.textures, w, h, rgba);
        self.textures
    }

    /// Black.
    pub fn clear(&self) {
        if self.place.memory() {
            self.soft.canvas().clear([0, 0, 0, 255]);
        }
        if self.place.card() {
            sys::glClearColor(0.0, 0.0, 0.0, 1.0);
            sys::glClear(sys::COLOR_BUFFER_BIT);
        }
    }

    pub fn picture(&self) -> Picture {
        let card = self.place.card().then(|| {
            sys::glFinish();
            sys::read_pixels_rgba(self.w, self.h)
        });
        match (self.place, card) {
            (Place::Card, Some(rgba)) => Picture { rgba, card: None },
            (_, card) => Picture { rgba: self.soft.canvas().read(), card },
        }
    }

    /// Gives the framebuffer back.
    pub fn close(&mut self) {
        let (fbo, texture) = std::mem::take(&mut self.target);
        gl1::delete_framebuffer_and_texture(fbo, texture);
    }
}

/// Rows from the bottom, 4 bytes a pixel.
#[derive(Debug)]
pub struct Picture {
    /// What was drawn in memory; on `Place::Card` the graphics card's.
    pub rgba: Vec<u8>,
    /// The graphics card's beside it (`Place::Both`).
    pub card: Option<Vec<u8>>,
}

impl Picture {
    /// Graphics cards round colours differently (up to 2 of 255 was measured), and a pixel whose middle lies exactly on an edge
    /// may belong to either side: a few values in a hundred thousand may be further apart.
    const CLOSE: u8 = 8;

    /// Whether the graphics card's picture is close to the one drawn in memory, and how close.
    pub fn verdict(&self) -> Option<(bool, String)> {
        let card = self.card.as_ref()?;
        let apart = || self.rgba.iter().zip(card).map(|(a, b)| a.abs_diff(*b));
        let (most, far) = (apart().max().unwrap_or(0), apart().filter(|d| *d > Picture::CLOSE).count());
        let ok = card.len() == self.rgba.len() && far <= self.rgba.len() / 20_000;
        let word = if ok { "close" } else { "FAR" };
        Some((ok, format!("card {word}: at most {most} apart, {far} values more than {}", Picture::CLOSE)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_icon_is_far_a_rounding_is_close() {
        let a = vec![100u8; 1600 * 1000 * 4];
        let mut b: Vec<u8> = a.iter().map(|v| v + 2).collect();
        let picture = |card: &[u8]| Picture { rgba: a.clone(), card: Some(card.to_vec()) }.verdict().expect("verdict");
        assert_eq!(picture(&b), (true, "card close: at most 2 apart, 0 values more than 8".into()));
        b[4000..4000 + 14 * 14 * 4].fill(200);
        assert!(!picture(&b).0, "an icon of 14 pixels");
        assert!(!picture(&b[4..]).0, "another size");
        assert!(Picture { rgba: a.clone(), card: None }.verdict().is_none());
    }
}
