//! Draws recorded frames in memory, without a graphics card (docs/DESIGN.md): for tests on computers that have none.
//!
//! The rules are OpenGL's: a pixel belongs to the triangle that covers its middle, a shared edge to one of the two; colours are
//! blended in floating point and stored in 8 bits. Only additions, multiplications and divisions are used, which give the
//! same result on every computer.

use crate::draw::{Backend, Clip, Command, Format, Frame, Texture, TextureId, TextureOp, Vertex, wider};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Clone)]
struct Image {
    w: usize,
    h: usize,
    format: Format,
    pixels: Vec<u8>,
}

impl Image {
    /// The nearest pixel, as the factors for the colour.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = ((u * self.w as f32).floor().max(0.0) as usize).min(self.w - 1);
        let y = ((v * self.h as f32).floor().max(0.0) as usize).min(self.h - 1);
        let i = (y * self.w + x) * self.format.bytes();
        match self.format {
            Format::Alpha => [1.0, 1.0, 1.0, f32::from(self.pixels[i]) / 255.0],
            Format::Rgba => std::array::from_fn(|k| f32::from(self.pixels[i + k]) / 255.0),
        }
    }
}

#[derive(Debug)]
pub struct Canvas {
    w: usize,
    h: usize,
    /// Rows from the top, 4 bytes a pixel.
    pixels: Vec<u8>,
    own: HashMap<TextureId, Image>,
    host: HashMap<u32, Image>,
    /// Off: frames only change the textures. A test that looks at the last frame alone need not draw the others.
    pub drawing: bool,
    /// How many corners the last frame had.
    pub corners: usize,
}

/// The canvas, shared by the test (which clears and reads it) and the renderer (which draws on it).
#[derive(Debug, Clone)]
pub struct Soft(Arc<Mutex<Canvas>>);

impl Soft {
    pub fn new(w: i32, h: i32) -> Soft {
        let (w, h) = (w.max(1) as usize, h.max(1) as usize);
        let c = Canvas {
            w,
            h,
            pixels: vec![0; w * h * 4],
            own: HashMap::new(),
            host: HashMap::new(),
            drawing: true,
            corners: 0,
        };
        Soft(Arc::new(Mutex::new(c)))
    }

    pub fn canvas(&self) -> MutexGuard<'_, Canvas> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Backend for Soft {
    fn draw(&mut self, frame: &Frame<'_>) {
        self.canvas().draw(frame);
    }
    fn release(&mut self, _: &[TextureOp]) {
        self.canvas().own.clear();
    }
}

impl Canvas {
    /// Another size, black; the textures stay.
    pub fn resize(&mut self, w: i32, h: i32) {
        (self.w, self.h) = (w.max(1) as usize, h.max(1) as usize);
        self.pixels = vec![0; self.w * self.h * 4];
    }

    pub fn clear(&mut self, rgba: [u8; 4]) {
        for p in self.pixels.chunks_exact_mut(4) {
            p.copy_from_slice(&rgba);
        }
    }

    /// The pixels as `glReadPixels` gives them: rows from the bottom.
    pub fn read(&self) -> Vec<u8> {
        self.pixels.chunks_exact(self.w * 4).rev().flatten().copied().collect()
    }

    /// A texture for `Texture::Host`.
    pub fn host_texture(&mut self, name: u32, w: i32, h: i32, rgba: &[u8]) {
        let (w, h) = (w.max(1) as usize, h.max(1) as usize);
        assert!(rgba.len() == w * h * 4, "texture data of the wrong size");
        self.host.insert(name, Image { w, h, format: Format::Rgba, pixels: rgba.to_vec() });
    }

    pub fn draw(&mut self, frame: &Frame<'_>) {
        self.corners = frame.list.vertices.len();
        for op in frame.textures {
            match op {
                TextureOp::Create { id, w, h, format, pixels } => {
                    let image = Image { w: *w as usize, h: *h as usize, format: *format, pixels: pixels.clone() };
                    self.own.insert(*id, image);
                }
                TextureOp::Update { id, x, y, w, h, pixels } => {
                    if let Some(t) = self.own.get_mut(id) {
                        let (x, y, w) = (*x as usize, *y as usize, *w as usize);
                        for row in 0..*h as usize {
                            let to = (y + row) * t.w + x;
                            t.pixels[to..to + w].copy_from_slice(&pixels[row * w..(row + 1) * w]);
                        }
                    }
                }
                TextureOp::Delete { .. } => {}
            }
        }
        if self.drawing {
            let mut pixels = std::mem::take(&mut self.pixels);
            for c in &frame.list.commands {
                match *c {
                    Command::Draw { texture, clip, first, count } => {
                        let image = match texture {
                            Texture::None => None,
                            Texture::Own(id) => self.own.get(&id),
                            Texture::Host(n) => self.host.get(&n),
                        };
                        let mut target = Target { pixels: &mut pixels, w: self.w, h: self.h, clip };
                        for t in frame.list.indices[first..first + count].chunks_exact(3) {
                            target.triangle([0, 1, 2].map(|k| &frame.list.vertices[t[k] as usize]), image);
                        }
                    }
                    Command::Blur { strength } => blur(&mut pixels, self.w, self.h, strength),
                }
            }
            self.pixels = pixels;
        }
        for op in frame.textures {
            if let TextureOp::Delete { id } = op {
                self.own.remove(id);
            }
        }
    }
}

struct Target<'a> {
    pixels: &'a mut [u8],
    w: usize,
    h: usize,
    clip: Option<Clip>,
}

/// Positions are snapped to 1/256 of a pixel, as graphics cards do.
const SUB: i64 = 256;

impl Target<'_> {
    fn triangle(&mut self, v: [&Vertex; 3], image: Option<&Image>) {
        // Everything invisible, or far outside what is worth computing.
        if v.iter().all(|v| v.color[3] <= 0.0) || v.iter().any(|v| !v.pos.iter().all(|p| p.abs() < 1.0e6)) {
            return;
        }
        let snap = |v: &Vertex| v.pos.map(|p| (p * SUB as f32).round() as i64);
        let mut p = v.map(snap);
        let mut v = v;
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
        if area == 0 {
            return;
        }
        if area < 0 {
            p.swap(1, 2);
            v.swap(1, 2);
        }
        let (mut x0, mut y0, mut x1, mut y1) = (0i64, 0i64, self.w as i64, self.h as i64);
        if let Some(c) = self.clip {
            (x0, y0) = (x0.max(i64::from(c.x)), y0.max(i64::from(c.y)));
            (x1, y1) = (x1.min(i64::from(c.x) + i64::from(c.w)), y1.min(i64::from(c.y) + i64::from(c.h)));
        }
        let (top, bottom) = (p[0][1].min(p[1][1]).min(p[2][1]), p[0][1].max(p[1][1]).max(p[2][1]));
        // The rows whose middle is between top and bottom.
        let half = SUB / 2;
        y0 = y0.max((top - half).div_euclid(SUB));
        y1 = y1.min((bottom - half).div_euclid(SUB) + 1);

        let shade = Shade::new(v, p, image);
        for y in y0..y1 {
            let py = y * SUB + half;
            let (mut from, mut to) = (x0, x1);
            for e in 0..3 {
                let (a, b) = (p[e], p[(e + 1) % 3]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                // Inside: dx * (py - a.y) - dy * (px - a.x) > 0, and = 0 too on a lower or a left edge (OpenGL's rows count
                // from the bottom).
                let own = (dy == 0 && dx < 0) || dy < 0;
                let c = dx * (py - a[1]) - dy * (half - a[0]) - i64::from(!own);
                match dy.signum() {
                    1 => to = to.min(c.div_euclid(dy * SUB) + 1),
                    -1 => from = from.max(-c.div_euclid(-dy * SUB)),
                    _ if c < 0 => to = from,
                    _ => {}
                }
            }
            if from < to {
                let row = y as usize * self.w * 4;
                let span = &mut self.pixels[row + from as usize * 4..row + to as usize * 4];
                shade.row(span, from, py);
            }
        }
    }
}

/// Colour and texture position over a triangle: the value at the first corner and how it changes to the right and down.
struct Shade<'a> {
    origin: [i64; 2],
    color: [[f32; 3]; 4],
    uv: [[f32; 3]; 2],
    flat: bool,
    image: Option<&'a Image>,
}

impl<'a> Shade<'a> {
    fn new(v: [&Vertex; 3], p: [[i64; 2]; 3], image: Option<&'a Image>) -> Shade<'a> {
        let d = |a: [i64; 2]| [(a[0] - p[0][0]) as f32 / SUB as f32, (a[1] - p[0][1]) as f32 / SUB as f32];
        let (d1, d2) = (d(p[1]), d(p[2]));
        let det = d1[0] * d2[1] - d2[0] * d1[1];
        let plane = |a: [f32; 3]| {
            let (a1, a2) = (a[1] - a[0], a[2] - a[0]);
            [a[0], (a1 * d2[1] - a2 * d1[1]) / det, (a2 * d1[0] - a1 * d2[0]) / det]
        };
        let color = std::array::from_fn(|k| plane([0, 1, 2].map(|i| v[i].color[k].clamp(0.0, 1.0))));
        let uv = std::array::from_fn(|k| plane([0, 1, 2].map(|i| v[i].uv[k])));
        Shade { origin: p[0], color, uv, flat: v[0].color == v[1].color && v[0].color == v[2].color, image }
    }

    fn row(&self, span: &mut [u8], from: i64, py: i64) {
        let dy = (py - self.origin[1]) as f32 / SUB as f32;
        let at = |p: &[f32; 3], dx: f32| p[0] + p[1] * dx + p[2] * dy;
        let same = self.color.map(|p| p[0]);
        for (i, pixel) in span.chunks_exact_mut(4).enumerate() {
            let dx = ((from + i as i64) * SUB + SUB / 2 - self.origin[0]) as f32 / SUB as f32;
            let mut c = if self.flat { same } else { std::array::from_fn(|k| at(&self.color[k], dx).clamp(0.0, 1.0)) };
            if let Some(t) = self.image {
                let s = t.sample(at(&self.uv[0], dx), at(&self.uv[1], dx));
                c = std::array::from_fn(|k| c[k] * s[k]);
            }
            blend(pixel, c);
        }
    }
}

fn blend(pixel: &mut [u8], c: [f32; 4]) {
    let a = c[3];
    if a <= 0.0 {
        return;
    }
    for (p, c) in pixel.iter_mut().zip(c) {
        *p = (c * a * 255.0 + f32::from(*p) * (1.0 - a) + 0.5) as u8;
    }
}

/// As `gl1` blurs: the screen drawn smaller twice, and the smallest one laid over it. Rows count from the bottom here, as there.
fn blur(pixels: &mut [u8], w: usize, h: usize, strength: f32) {
    const TAPS: [[f32; 2]; 4] = [[-0.75, -0.75], [0.75, -0.75], [-0.75, 0.75], [0.75, 0.75]];
    let smaller = |from: &[u8], (fw, fh): (usize, usize), (tw, th): (usize, usize), reach: f32| {
        let mut to = vec![0u8; tw * th * 4];
        for (i, t) in TAPS.iter().enumerate() {
            lay(&mut to, (tw, th), from, (fw, fh), 1.0 / (i as f32 + 1.0), [t[0] * reach, t[1] * reach]);
        }
        to
    };
    let (s1, s2) = (((w / 4).max(1), (h / 4).max(1)), ((w / 10).max(1), (h / 10).max(1)));
    let one = smaller(pixels, (w, h), s1, 2.0);
    let mut two = smaller(&one, s1, s2, 1.0);
    for reach in wider(strength) {
        two = smaller(&two, s2, s2, reach);
    }
    let strength = strength.min(1.0);
    // The copy that `gl1` puts back has no opacity of its own.
    for p in pixels.chunks_exact_mut(4) {
        p[3] = 255;
    }
    for (i, t) in TAPS.iter().enumerate() {
        let a = (strength * 0.25) / (1.0 - (3 - i as i32) as f32 * strength * 0.25).max(1e-4);
        lay(pixels, (w, h), &two, s2, a, [t[0] * 0.5, t[1] * 0.5]);
    }
}

/// Stretches `from` over `to`, smoothed, moved by `off` of its own pixels (up counts as positive), with the opacity `alpha`.
fn lay(to: &mut [u8], (tw, th): (usize, usize), from: &[u8], (fw, fh): (usize, usize), alpha: f32, off: [f32; 2]) {
    // The two neighbours and the share of the second, for each column and row.
    let steps = |n: usize, m: usize, off: f32| -> Vec<(usize, usize, f32)> {
        let at = |i: usize| (i as f32 + 0.5) / n as f32 * m as f32 + off - 0.5;
        let near = |p: f32| p.clamp(0.0, (m - 1) as f32) as usize;
        (0..n).map(at).map(|p| (near(p.floor()), near(p.floor() + 1.0), p - p.floor())).collect()
    };
    let columns = steps(tw, fw, off[0]);
    for (y, &(r0, r1, fy)) in steps(th, fh, -off[1]).iter().enumerate() {
        for (x, &(c0, c1, fx)) in columns.iter().enumerate() {
            let part = |r: usize, c: usize, k: usize| f32::from(from[(r * fw + c) * 4 + k]);
            let mix = |k: usize| {
                let (a, b) = (
                    part(r0, c0, k) * (1.0 - fx) + part(r0, c1, k) * fx,
                    part(r1, c0, k) * (1.0 - fx) + part(r1, c1, k) * fx,
                );
                (a * (1.0 - fy) + b * fy) / 255.0
            };
            let i = (y * tw + x) * 4;
            blend(&mut to[i..i + 4], [mix(0), mix(1), mix(2), alpha]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::Format;
    use crate::gfx::{Color, Rect, Renderer};

    const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);

    fn drawn(f: impl FnOnce(&mut Renderer)) -> Vec<u8> {
        let soft = Soft::new(16, 16);
        let mut r = Renderer::with_backend(Box::new(soft.clone()));
        r.begin(16, 16, 1.0, true);
        f(&mut r);
        r.end();
        let c = soft.canvas();
        c.pixels.chunks_exact(4).map(|p| p[0]).collect()
    }

    #[test]
    fn a_rectangle_covers_its_pixels_once() {
        // Half transparent: a pixel on the diagonal drawn by both triangles would be brighter.
        let px = drawn(|r| r.rect(Rect::new(2.0, 3.0, 5.0, 7.0), WHITE.alpha(0.5)));
        for (i, p) in px.iter().enumerate() {
            let inside = (2..7).contains(&(i % 16)) && (3..10).contains(&(i / 16));
            assert_eq!(*p, if inside { 128 } else { 0 }, "pixel {} {}", i % 16, i / 16);
        }
    }

    #[test]
    fn the_clip_cuts() {
        let px = drawn(|r| {
            r.push_clip(Rect::new(4.0, 4.0, 2.0, 2.0));
            r.rect(Rect::new(-100.0, -100.0, 300.0, 300.0), WHITE);
            r.pop_clip();
        });
        assert_eq!(px.iter().filter(|&&p| p == 255).count(), 4);
        assert_eq!(px[4 * 16 + 4], 255);
    }

    #[test]
    fn textures_come_and_change_with_the_frame() {
        let px = drawn(|r| {
            let id = r.create_texture(2, 2, Format::Alpha, vec![0, 0, 0, 255]);
            r.update_texture(id, 0, 0, 1, 1, vec![51]);
            r.begin_glyphs(id, WHITE);
            r.glyph(0.0, 0.0, 2.0, 2.0, 0.0, 0.0, 1.0, 1.0);
            r.end_glyphs();
            r.delete_texture(id);
        });
        assert_eq!([px[0], px[1], px[16], px[17]], [51, 0, 0, 255]);
    }

    /// How far a bright edge reaches into the dark: farther with each step of the setting, without a jump at 1.
    #[test]
    fn a_stronger_blur_reaches_farther() {
        let (w, h) = (640, 40);
        let of = |strength: f32| {
            let mut px: Vec<u8> =
                (0..w * h).flat_map(|i| if i % w < w / 2 { [255; 4] } else { [0, 0, 0, 255] }).collect();
            blur(&mut px, w, h, strength);
            let row = 20 * w;
            (0..w / 2).filter(|x| px[(row + w / 2 + x) * 4] > 12).count()
        };
        let reach = [1.0f32, 1.05, 1.5, 2.0, 3.0].map(of);
        assert!(reach.is_sorted() && reach[4] > reach[0] * 3, "{reach:?}");
        assert!(reach[1] - reach[0] <= 6, "{reach:?}");
    }

    #[test]
    fn a_blur_keeps_an_even_picture() {
        let px = drawn(|r| {
            r.rect(Rect::new(0.0, 0.0, 16.0, 16.0), Color::new(0.4, 0.4, 0.4, 1.0));
            r.backdrop(1.0, 1.0, Color::new(0.0, 0.0, 0.0, 0.0));
        });
        assert!(px.iter().all(|&p| p.abs_diff(102) <= 1), "{px:?}");
    }

    #[test]
    fn an_abandoned_frame_draws_nothing_and_keeps_its_textures() {
        let soft = Soft::new(4, 4);
        let mut r = Renderer::with_backend(Box::new(soft.clone()));
        r.begin(4, 4, 1.0, true);
        let id = r.create_texture(1, 1, Format::Alpha, vec![255]);
        r.rect(Rect::new(0.0, 0.0, 4.0, 4.0), WHITE);
        r.abort_frame();
        assert!(soft.canvas().pixels.iter().all(|&p| p == 0));
        r.begin(4, 4, 1.0, true);
        r.begin_glyphs(id, WHITE);
        r.glyph(0.0, 0.0, 4.0, 4.0, 0.0, 0.0, 1.0, 1.0);
        r.end_glyphs();
        r.end();
        assert!(soft.canvas().pixels.chunks_exact(4).all(|p| p[0] == 255));
    }

    #[test]
    fn a_line_does_not_cover_itself() {
        let at = |x: f32, y: f32| crate::gfx::pt(x, y);
        // Half transparent, through five points: as bright as one stroke, where a gentle turn is too.
        let line = [at(3.0, 8.0), at(5.0, 8.0), at(5.05, 8.0), at(9.0, 8.0), at(13.0, 9.0)];
        let px = drawn(|r| r.polyline(&line, 4.0, WHITE.alpha(0.5), false));
        for x in 5..12 {
            assert_eq!(px[8 * 16 + x], 128, "pixel {x} in the middle of the line");
        }
        assert_eq!(px[4 * 16 + 8], 0, "above the line");
        // A square: closed, its corners sharp turns.
        let square = [at(4.0, 4.0), at(12.0, 4.0), at(12.0, 12.0), at(4.0, 12.0)];
        let px = drawn(|r| r.polyline(&square, 2.0, WHITE, true));
        for (x, y) in [(8, 4), (12, 8), (8, 12), (4, 8)] {
            assert_eq!(px[y * 16 + x], 255, "pixel {x} {y} on a side");
        }
        for (x, y) in [(3, 3), (12, 3), (12, 12), (3, 12)] {
            assert!((190..230).contains(&px[y * 16 + x]), "pixel {x} {y} at a round corner: {}", px[y * 16 + x]);
        }
        assert_eq!(px[8 * 16 + 8], 0, "inside the square");
        assert!(drawn(|r| r.polyline(&[at(4.0, 4.0), at(4.0, 4.0)], 2.0, WHITE, true)).iter().all(|p| *p == 0));
    }
}
