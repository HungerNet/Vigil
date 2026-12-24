//! A recorded frame for somebody else's renderer (docs/plans/MC_26.md, "Drawing without OpenGL"): the same picture out of quads alone,
//! without areas to draw in, all turned the same way.
//!
//! The renderer of Minecraft's own interface draws quads, leaves out the ones that show their back, and cuts only in whole units of the
//! interface, which are several pixels. So what a clip cuts off is cut off here.

use crate::draw::{Backend, Clip, Command, DrawList, Frame, Texture, TextureOp, Vertex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// `corners[first..first + count]`: four corners each, which make the triangles 0 1 2 and 2 3 0. Seen from the front they go down, to
    /// the right and up, as the game's own do.
    Quads { texture: Texture, first: usize, count: usize },
    /// As in [`Command`].
    Blur { strength: f32 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat {
    pub corners: Vec<Vertex>,
    pub parts: Vec<Part>,
}

impl Flat {
    pub fn of(list: &DrawList) -> Flat {
        let mut flat = Flat::default();
        flat.fill(list);
        flat
    }

    /// As [`Flat::of`], in the memory that the last picture took.
    pub fn fill(&mut self, list: &DrawList) {
        let flat = self;
        flat.corners.clear();
        flat.corners.reserve(list.vertices.len());
        flat.parts.clear();
        for command in &list.commands {
            match *command {
                Command::Blur { strength } => flat.parts.push(Part::Blur { strength }),
                Command::Draw { texture, clip, first, count } => {
                    let start = flat.corners.len();
                    flat.triangles(list, &list.indices[first..first + count], clip);
                    let added = flat.corners.len() - start;
                    match flat.parts.last_mut() {
                        _ if added == 0 => {}
                        Some(Part::Quads { texture: t, count, .. }) if *t == texture => *count += added,
                        _ => flat.parts.push(Part::Quads { texture, first: start, count: added }),
                    }
                }
            }
        }
    }

    fn triangles(&mut self, list: &DrawList, indices: &[u32], clip: Option<Clip>) {
        let at = |i: u32| list.vertices[i as usize];
        let mut triangles = indices.chunks_exact(3).peekable();
        while let Some(t) = triangles.next() {
            let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
            let turn = area(&[a, b, c]);
            // What `Shape::Quads` and `Shape::Fan` make: two triangles that share the side from the first corner to the third.
            let fourth = triangles
                .peek()
                .filter(|next| next[0] == t[0] && next[1] == t[2])
                .map(|next| at(next[2]))
                .filter(|d| area(&[a, c, *d]) * turn > 0.0)
                // Cut in two: colours need not change evenly over all four corners.
                .filter(|d| clip.is_none_or(|clip| [a, b, c, *d].iter().all(|v| inside(v, clip))));
            match fourth {
                Some(d) => {
                    triangles.next();
                    self.shape(&[a, b, c, d], turn, clip);
                }
                None if turn != 0.0 => self.shape(&[a, b, c], turn, clip),
                None => {}
            }
        }
    }

    /// A shape without dents, as quads. `turn`: which way round its corners go.
    fn shape(&mut self, corners: &[Vertex], turn: f32, clip: Option<Clip>) {
        if clip.is_some_and(|clip| clip.w <= 0 || clip.h <= 0) {
            return;
        }
        // Nearly every shape lies inside, whole: thousands in a picture, and nothing to keep for them.
        let within = |clip: Clip| {
            let (from, to) = ([clip.x, clip.y], [clip.x + clip.w, clip.y + clip.h]);
            corners.iter().all(|v| (0..2).all(|k| v.pos[k] - from[k] as f32 >= 0.0 && to[k] as f32 - v.pos[k] >= 0.0))
        };
        if clip.is_none_or(within)
            && let [a, b, c, rest @ ..] = corners
            && rest.len() < 2
        {
            let d = rest.first();
            self.corners.extend(match (turn > 0.0, d) {
                (false, d) => [*a, *b, *c, *d.unwrap_or(c)],
                (true, Some(d)) => [*a, *d, *c, *b],
                (true, None) => [*a, *c, *b, *b],
            });
            return;
        }
        let mut corners = clip.map_or_else(|| corners.to_vec(), |clip| cut(corners, clip));
        if corners.len() < 3 {
            return;
        }
        if turn > 0.0 {
            corners[1..].reverse(); // the first one stays: the shape is divided the same way
        }
        for i in (1..corners.len() - 1).step_by(2) {
            let last = corners.get(i + 2).unwrap_or(&corners[i + 1]);
            self.corners.extend([corners[0], corners[i], corners[i + 1], *last]);
        }
    }
}

/// Twice the shape's area; which side is seen is in the sign (below 0: down, right, up).
fn area(corners: &[Vertex; 3]) -> f32 {
    let [a, b, c] = corners.map(|v| v.pos);
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn inside(v: &Vertex, clip: Clip) -> bool {
    let within = |at: f32, from: i32, size: i32| (from as f32..=(from + size) as f32).contains(&at);
    within(v.pos[0], clip.x, clip.w) && within(v.pos[1], clip.y, clip.h)
}

/// The part of the shape inside the clip. A clip ends between two pixels, whose middles lie on either side of it: the same pixels are drawn.
fn cut(corners: &[Vertex], clip: Clip) -> Vec<Vertex> {
    let (x0, y0) = (clip.x as f32, clip.y as f32);
    let (x1, y1) = ((clip.x + clip.w) as f32, (clip.y + clip.h) as f32);
    let within: [&dyn Fn(&Vertex) -> f32; 4] =
        [&|v| v.pos[0] - x0, &|v| x1 - v.pos[0], &|v| v.pos[1] - y0, &|v| y1 - v.pos[1]];
    let mut shape = corners.to_vec();
    for side in within {
        if shape.iter().all(|v| side(v) >= 0.0) {
            continue;
        }
        let mut left = Vec::with_capacity(shape.len() + 1);
        for (i, a) in shape.iter().enumerate() {
            let b = &shape[(i + 1) % shape.len()];
            let (p, q) = (side(a), side(b));
            if p >= 0.0 {
                left.push(*a);
            }
            if (p > 0.0 && q < 0.0) || (p < 0.0 && q > 0.0) {
                left.push(between(a, b, p / (p - q)));
            }
        }
        shape = left;
    }
    shape
}

fn between(a: &Vertex, b: &Vertex, t: f32) -> Vertex {
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Vertex {
        pos: std::array::from_fn(|k| mix(a.pos[k], b.pos[k])),
        uv: std::array::from_fn(|k| mix(a.uv[k], b.uv[k])),
        color: std::array::from_fn(|k| mix(a.color[k], b.color[k])),
    }
}

/// Lets another back end draw what is flattened: to look at, and to compare with the frame as it was.
#[derive(Debug)]
pub struct Flattened<B>(pub B);

impl<B: Backend> Backend for Flattened<B> {
    fn draw(&mut self, frame: &Frame<'_>) {
        let flat = Flat::of(frame.list);
        let mut list = DrawList::default();
        for part in &flat.parts {
            match *part {
                Part::Blur { strength } => list.commands.push(Command::Blur { strength }),
                Part::Quads { texture, first, count } => {
                    let start = list.indices.len();
                    let quads = (first as u32..(first + count) as u32).step_by(4);
                    list.indices.extend(quads.flat_map(|q| [0, 1, 2, 2, 3, 0].map(|k| q + k)));
                    let count = list.indices.len() - start;
                    list.commands.push(Command::Draw { texture, clip: None, first: start, count });
                }
            }
        }
        list.vertices = flat.corners;
        self.0.draw(&Frame { list: &list, ..*frame });
    }

    fn release(&mut self, textures: &[TextureOp]) {
        self.0.release(textures);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::Format;
    use crate::gfx::{Color, Rect, Renderer, pt};
    use crate::soft::Soft;

    fn corner(x: f32, y: f32) -> Vertex {
        Vertex { pos: [x, y], uv: [x / 10.0, y / 10.0], color: [1.0, x / 10.0, y / 10.0, 1.0] }
    }

    fn list(corners: &[Vertex], indices: &[u32], clip: Option<Clip>) -> DrawList {
        let command = Command::Draw { texture: Texture::None, clip, first: 0, count: indices.len() };
        let mut list = DrawList::default();
        (list.vertices, list.indices, list.commands) = (corners.to_vec(), indices.to_vec(), vec![command]);
        list
    }

    fn places(flat: &Flat) -> Vec<[f32; 2]> {
        flat.corners.iter().map(|v| v.pos).collect()
    }

    #[test]
    fn two_triangles_of_a_rectangle_are_one_quad_turned_the_games_way() {
        let square = [corner(0.0, 0.0), corner(4.0, 0.0), corner(4.0, 4.0), corner(0.0, 4.0)];
        let game = [[0.0, 0.0], [0.0, 4.0], [4.0, 4.0], [4.0, 0.0]];
        assert_eq!(places(&Flat::of(&list(&square, &[0, 1, 2, 0, 2, 3], None))), game);
        let turned = [square[0], square[3], square[2], square[1]];
        assert_eq!(places(&Flat::of(&list(&turned, &[0, 1, 2, 0, 2, 3], None))), game);
        // A triangle alone: its last corner twice. One without an area: nothing.
        let flat = Flat::of(&list(&square, &[0, 1, 2, 0, 0, 3], None));
        assert_eq!(places(&flat), [[0.0, 0.0], [4.0, 4.0], [4.0, 0.0], [4.0, 0.0]]);
        // A clip around it changes nothing.
        let around = Some(Clip { x: 0, y: 0, w: 4, h: 4 });
        for (corners, indices) in
            [(square, [0, 1, 2, 0, 2, 3]), (turned, [0, 1, 2, 0, 2, 3]), (turned, [0, 1, 2, 0, 0, 3])]
        {
            let [with, without] = [around, None].map(|clip| Flat::of(&list(&corners, &indices, clip)));
            assert_eq!(places(&with), places(&without));
        }
        // Two that are folded over each other are no quad.
        assert_eq!(Flat::of(&list(&square, &[0, 1, 2, 0, 2, 1], None)).corners.len(), 8);
    }

    #[test]
    fn nothing_is_left_of_a_clip_outside_of_the_one_around_it() {
        // At a size at which their edges lie between two pixels.
        for inner in [Rect::new(10.0, 60.0, 20.0, 8.0), Rect::new(60.0, 10.0, 8.0, 20.0)] {
            let soft = Soft::new(200, 200);
            soft.canvas().clear([20, 30, 40, 255]);
            let mut r = Renderer::with_backend(Box::new(soft.clone()));
            r.begin(200, 200, 1.37, true);
            r.push_clip(Rect::new(0.0, 0.0, 50.5, 50.5));
            r.push_clip(inner);
            r.rect(inner, Color::new(1.0, 0.0, 0.0, 1.0));
            r.pop_clip();
            r.pop_clip();
            r.end();
            let drawn = soft.canvas().read().chunks_exact(4).filter(|p| p[..3] != [20, 30, 40]).count();
            assert_eq!(drawn, 0, "{inner:?}");
        }
    }

    #[test]
    fn a_clip_cuts_places_colors_and_textures() {
        let square = [corner(0.0, 0.0), corner(10.0, 0.0), corner(10.0, 10.0), corner(0.0, 10.0)];
        let clip = |x, y, w, h| Some(Clip { x, y, w, h });
        let flat = Flat::of(&list(&square, &[0, 1, 2, 0, 2, 3], clip(2, 3, 4, 5)));
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        for v in &flat.corners {
            let there = corner(v.pos[0], v.pos[1]);
            assert!(near(&v.uv, &there.uv) && near(&v.color, &there.color), "{v:?}, not {there:?}");
        }
        let size: f32 =
            flat.corners.chunks_exact(4).map(|q| -area(&[q[0], q[1], q[2]]) - area(&[q[2], q[3], q[0]])).sum();
        assert!(
            (size / 2.0 - 20.0).abs() < 0.001
                && places(&flat).iter().all(|[x, y]| (2.0..=6.0).contains(x) && (3.0..=8.0).contains(y))
        );
        // A triangle that every side cuts has up to seven corners.
        let triangle = [corner(-4.0, 4.0), corner(5.0, -3.0), corner(12.0, 12.0)];
        let flat = Flat::of(&list(&triangle, &[0, 1, 2], clip(0, 0, 9, 9)));
        assert_eq!(flat.corners.len(), 12);
        assert!(places(&flat).iter().flatten().all(|v| (-0.001..=9.001).contains(v)), "{flat:?}");
        assert!(Flat::of(&list(&square, &[0, 1, 2, 0, 2, 3], clip(20, 0, 5, 5))).parts.is_empty(), "all of it outside");
        assert!(
            Flat::of(&list(&square, &[0, 1, 2, 0, 2, 3], clip(2, 2, 0, 5))).parts.is_empty(),
            "a clip without width"
        );
    }

    #[test]
    fn what_has_the_same_texture_is_one_part() {
        let mut l = list(&[corner(0.0, 0.0), corner(4.0, 0.0), corner(4.0, 4.0)], &[0, 1, 2, 0, 1, 2, 0, 1, 2], None);
        let draw = |texture, clip, first| Command::Draw { texture, clip, first, count: 3 };
        l.commands = vec![
            draw(Texture::None, None, 0),
            draw(Texture::None, Some(Clip { x: 0, y: 0, w: 9, h: 9 }), 3),
            Command::Blur { strength: 1.0 },
            draw(Texture::Host(3), None, 6),
        ];
        let quads = |texture, first, count| Part::Quads { texture, first, count };
        let parts = [quads(Texture::None, 0, 8), Part::Blur { strength: 1.0 }, quads(Texture::Host(3), 8, 4)];
        assert_eq!(Flat::of(&l).parts, parts);
    }

    /// Everything the toolkit draws with, in and across clips: the same picture as from the frame itself.
    #[test]
    fn the_picture_stays_the_same() {
        let (w, h) = (160, 120);
        let drawn = |flat: bool| {
            let soft = Soft::new(w, h);
            soft.canvas().clear([20, 30, 40, 255]);
            let mut r =
                Renderer::with_backend(if flat { Box::new(Flattened(soft.clone())) } else { Box::new(soft.clone()) });
            r.begin(w, h, 1.0, true);
            let letters = r.create_texture(8, 8, Format::Alpha, (0..64).map(|i| (i * 4) as u8).collect());
            let (red, blue) = (Color::new(0.9, 0.2, 0.1, 0.8), Color::new(0.1, 0.3, 0.9, 0.6));
            for (clip, by) in [(None, 0.0), (Some(Rect::new(31.0, 17.0, 70.0, 61.0)), 13.0)] {
                if let Some(clip) = clip {
                    r.push_clip(clip);
                }
                r.rect(Rect::new(5.0 + by, 5.0, 60.0, 40.0), red);
                r.round_rect(Rect::new(40.3 + by, 20.7, 80.0, 60.0), 9.0, blue);
                r.circle(70.0 + by, 70.0, 25.0, red);
                r.polyline(&[pt(10.0, 100.0), pt(60.0 + by, 30.0), pt(150.0, 90.0)], 3.0, blue, false);
                r.begin_glyphs(letters, red);
                r.glyph(20.0 + by, 40.0, 64.0, 32.0, 0.0, 0.0, 1.0, 1.0);
                r.end_glyphs();
                if clip.is_some() {
                    r.pop_clip();
                }
            }
            r.end();
            soft.canvas().read()
        };
        let (whole, flat) = (drawn(false), drawn(true));
        let far = |(a, b): (&[u8], &[u8])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 2);
        let other = whole.chunks_exact(4).zip(flat.chunks_exact(4)).filter(|p| far(*p)).count();
        assert!(whole.chunks_exact(4).filter(|p| p[..3] != [20, 30, 40]).count() > 5000, "something was drawn");
        // Where a cut lies between two steps of 1/256 pixel, a pixel at a slanted edge may fall on its other side.
        assert!(other <= 12, "{other} pixels differ");
    }
}
