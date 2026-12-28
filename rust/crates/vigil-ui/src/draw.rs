//! A recorded frame (docs/DESIGN.md): what `gfx::Renderer` and `font::Fonts` write and a `Backend` draws. No graphics
//! library is known here.
//!
//! Positions are pixels from the upper left corner. Colours stay `f32`: rounding them to 8 bits here would change what the
//! blending rounds to.

use std::fmt::Debug;

/// A corner of a triangle. `repr(C)`: back ends hand the vertices to the graphics library as they are.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// A texture of the toolkit's own. Numbers are never used twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(pub u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Texture {
    /// The colour alone.
    #[default]
    None,
    Own(TextureId),
    /// A texture of the program drawn into (a player's face), by its own number.
    Host(u32),
}

/// What a texture's bytes mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// One byte a pixel: how much of the colour is seen (glyphs).
    Alpha,
    Rgba,
}

impl Format {
    pub fn bytes(self) -> usize {
        match self {
            Format::Alpha => 1,
            Format::Rgba => 4,
        }
    }
}

/// A change of the toolkit's textures. Creations and updates happen before the frame's commands, deletions after them.
/// Every texture is read without smoothing and does not repeat.
#[derive(Clone, Debug, PartialEq)]
pub enum TextureOp {
    Create { id: TextureId, w: i32, h: i32, format: Format, pixels: Vec<u8> },
    Update { id: TextureId, x: i32, y: i32, w: i32, h: i32, pixels: Vec<u8> },
    Delete { id: TextureId },
}

/// Where drawing is allowed, in pixels from the upper left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The strongest blur.
pub const MOST_BLUR: f32 = 3.0;

/// How far apart the four pictures lie, in pixels of the smallest one, each time that a blur beyond 1 draws it over itself.
pub fn wider(strength: f32) -> Vec<f32> {
    let more = strength.min(MOST_BLUR) - 1.0;
    if more > 0.0 { (1..=4).map(|i| i as f32 * more).collect() } else { Vec::new() }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// `indices[first..first + count]`: triangles.
    Draw { texture: Texture, clip: Option<Clip>, first: usize, count: usize },
    /// Blurs what is on the screen so far, all of it; `strength` from 0 to 1, and up to [`MOST_BLUR`] over a wider area.
    Blur { strength: f32 },
}

/// How the corners added since `DrawList::open` make triangles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Triangles,
    Strip,
    Fan,
    /// Rows of this many corners, each row joined to the next.
    Rows(u32),
    Quads,
}

#[derive(Debug, Default)]
pub struct DrawList {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub commands: Vec<Command>,
    first: usize,
}

impl DrawList {
    /// Whether both draw the same.
    pub fn is_like(&self, other: &DrawList) -> bool {
        self.commands == other.commands && self.indices == other.indices && self.vertices == other.vertices
    }

    /// Becomes a copy, in the memory it has.
    pub fn copy_from(&mut self, other: &DrawList) {
        self.vertices.clone_from(&other.vertices);
        self.indices.clone_from(&other.indices);
        self.commands.clone_from(&other.commands);
        self.first = other.first;
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.commands.clear();
        self.first = 0;
    }

    /// Starts a shape: the corners pushed from now on are its corners.
    pub fn open(&mut self) {
        self.first = self.vertices.len();
    }

    /// Ends the shape started last. Neighbours with the same texture and clip share a command.
    pub fn close(&mut self, shape: Shape, texture: Texture, clip: Option<Clip>) {
        let start = self.indices.len();
        let first = self.first as u32;
        let n = (self.vertices.len() - self.first) as u32;
        match shape {
            Shape::Triangles => self.indices.extend(first..first + n / 3 * 3),
            Shape::Fan => {
                for i in 2..n {
                    self.indices.extend([first, first + i - 1, first + i]);
                }
            }
            Shape::Strip => {
                for i in 2..n {
                    let (a, b, c) = (first + i - 2, first + i - 1, first + i);
                    self.indices.extend(if i % 2 == 0 { [a, b, c] } else { [b, a, c] });
                }
            }
            Shape::Rows(w) => {
                for row in 1..n / w {
                    for a in (first + (row - 1) * w..).take(w as usize - 1) {
                        self.indices.extend([a, a + 1, a + w, a + w, a + 1, a + w + 1]);
                    }
                }
            }
            Shape::Quads => {
                for q in 0..n / 4 {
                    let a = first + q * 4;
                    self.indices.extend([a, a + 1, a + 2, a, a + 2, a + 3]);
                }
            }
        }
        let added = self.indices.len() - start;
        if added == 0 {
            return;
        }
        if let Some(Command::Draw { texture: t, clip: c, first: f, count }) = self.commands.last_mut()
            && *t == texture
            && *c == clip
            && *f + *count == start
        {
            *count += added;
            return;
        }
        self.commands.push(Command::Draw { texture, clip, first: start, count: added });
    }
}

/// A frame as a back end gets it.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub width: i32,
    pub height: i32,
    /// Draw to the window itself, not to the framebuffer that is current.
    pub to_window: bool,
    pub list: &'a DrawList,
    pub textures: &'a [TextureOp],
}

/// Draws frames. Everything of the host's graphics state that `draw` changes is as before when it returns.
pub trait Backend: Debug + Send {
    fn draw(&mut self, frame: &Frame<'_>);
    /// Applies the texture changes left over and gives everything back (the graphics context is about to go).
    fn release(&mut self, textures: &[TextureOp]);
}

/// Draws nothing.
impl Backend for () {
    fn draw(&mut self, _frame: &Frame<'_>) {}
    fn release(&mut self, _textures: &[TextureOp]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(shape: Shape, corners: usize) -> DrawList {
        let mut l = DrawList::default();
        l.open();
        l.vertices.resize(corners, Vertex::default());
        l.close(shape, Texture::None, None);
        l
    }

    #[test]
    fn shapes_become_triangles() {
        assert_eq!(list(Shape::Triangles, 7).indices, [0, 1, 2, 3, 4, 5]);
        assert_eq!(list(Shape::Fan, 5).indices, [0, 1, 2, 0, 2, 3, 0, 3, 4]);
        assert_eq!(list(Shape::Strip, 5).indices, [0, 1, 2, 2, 1, 3, 2, 3, 4]);
        assert_eq!(list(Shape::Quads, 9).indices, [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]);
        assert_eq!(list(Shape::Rows(3), 8).indices, [0, 1, 3, 3, 1, 4, 1, 2, 4, 4, 2, 5]);
        for s in [Shape::Triangles, Shape::Fan, Shape::Strip, Shape::Rows(2), Shape::Quads] {
            assert!(list(s, 2).commands.is_empty(), "{s:?}: two corners draw nothing");
        }
    }

    #[test]
    fn neighbours_share_a_command() {
        let mut l = DrawList::default();
        let clip = Some(Clip { x: 1, y: 2, w: 3, h: 4 });
        let own = Texture::Own(TextureId(1));
        for (t, c) in [(Texture::None, None), (Texture::None, None), (own, None), (own, clip), (Texture::None, clip)] {
            l.open();
            l.vertices.resize(l.vertices.len() + 3, Vertex::default());
            l.close(Shape::Triangles, t, c);
        }
        let draw = |texture, clip, first, count| Command::Draw { texture, clip, first, count };
        assert_eq!(
            l.commands,
            [
                draw(Texture::None, None, 0, 6),
                draw(own, None, 6, 3),
                draw(own, clip, 9, 3),
                draw(Texture::None, clip, 12, 3)
            ]
        );
        l.commands.push(Command::Blur { strength: 1.0 });
        l.open();
        l.vertices.resize(l.vertices.len() + 3, Vertex::default());
        l.close(Shape::Triangles, Texture::None, clip);
        assert_eq!(l.commands.len(), 6, "nothing is drawn across a blur");
    }
}
