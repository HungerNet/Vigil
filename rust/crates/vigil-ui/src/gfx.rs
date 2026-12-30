//! The 2D renderer: shapes, clipping and images as anti-aliased triangles, written into a list (`draw`) that a back end draws
//! when the frame ends (`gl1`; docs/DESIGN.md).
//!
//! Coordinates are in density-independent units ("dp"); the renderer converts to device pixels with a
//! global scale so every edge can be anti-aliased with an exact 1 px feather.

use crate::cpp::{clampf, clampi, maxf, minf};
use std::sync::Arc;
use std::sync::Mutex;

use crate::dither::Dither;
use crate::draw::{Backend, Clip, Command, DrawList, Format, Frame, Shape, Texture, TextureId, TextureOp, Vertex};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Color {
        Color { r, g, b, a }
    }
    /// `Color()`: opaque black.
    pub const fn black() -> Color {
        Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }
    }
    pub fn hex(rgb: u32, alpha: f32) -> Color {
        Color {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a: alpha,
        }
    }
    pub fn rgb(rgb: u32) -> Color {
        Color::hex(rgb, 1.0)
    }
    pub fn alpha(&self, a2: f32) -> Color {
        Color { a: self.a * a2, ..*self }
    }
    pub fn with_alpha(&self, a2: f32) -> Color {
        Color { a: a2, ..*self }
    }
    pub fn mix(&self, o: &Color, t: f32) -> Color {
        Color {
            r: self.r + (o.r - self.r) * t,
            g: self.g + (o.g - self.g) * t,
            b: self.b + (o.b - self.b) * t,
            a: self.a + (o.a - self.a) * t,
        }
    }
    pub fn lighter(&self, t: f32) -> Color {
        self.mix(&Color::new(1.0, 1.0, 1.0, self.a), t)
    }
    pub fn darker(&self, t: f32) -> Color {
        self.mix(&Color::new(0.0, 0.0, 0.0, self.a), t)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn r(&self) -> f32 {
        self.x + self.w
    }
    pub fn b(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> Rect {
        Rect::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn inset2(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w - 2.0 * dx, self.h - 2.0 * dy)
    }
    pub fn offset(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    /// `takeTop`: the top `hh` of this rectangle, which loses it.
    pub fn take_top(&mut self, hh: f32) -> Rect {
        let t = Rect::new(self.x, self.y, self.w, hh);
        self.y += hh;
        self.h -= hh;
        t
    }
    pub fn take_bottom(&mut self, hh: f32) -> Rect {
        let t = Rect::new(self.x, self.y + self.h - hh, self.w, hh);
        self.h -= hh;
        t
    }
    pub fn take_left(&mut self, ww: f32) -> Rect {
        let t = Rect::new(self.x, self.y, ww, self.h);
        self.x += ww;
        self.w -= ww;
        t
    }
    pub fn take_right(&mut self, ww: f32) -> Rect {
        let t = Rect::new(self.x + self.w - ww, self.y, ww, self.h);
        self.w -= ww;
        t
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let nx = maxf(self.x, o.x);
        let ny = maxf(self.y, o.y);
        let nr = minf(self.r(), o.r());
        let nb = minf(self.b(), o.b());
        Rect::new(nx, ny, maxf(0.0, nr - nx), maxf(0.0, nb - ny))
    }
}

const PI: f32 = std::f32::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// The sines and cosines of the points on arcs, kept by the number of points: a page asks for the same few thousands of times.
#[derive(Debug, Default)]
struct Arcs {
    corners: Vec<Option<Arc<[[f32; 2]]>>>,
    circles: Vec<Option<Arc<[[f32; 2]]>>>,
}

impl Arcs {
    fn get(kept: &mut Vec<Option<Arc<[[f32; 2]]>>>, seg: i32, make: impl FnOnce() -> Vec<[f32; 2]>) -> Arc<[[f32; 2]]> {
        let i = seg as usize;
        if kept.len() <= i {
            kept.resize(i + 1, None);
        }
        Arc::clone(kept[i].get_or_insert_with(|| make().into()))
    }

    /// The four corners of a rounded rectangle, `seg + 1` points each: cosine and sine.
    fn corners(&mut self, seg: i32) -> Arc<[[f32; 2]]> {
        Arcs::get(&mut self.corners, seg, || {
            let starts = [3.141_592_65_f32, 4.712_388_98, 0.0, 1.570_796_33];
            let angle = |c: usize, i: i32| starts[c] + 1.570_796_33_f32 * i as f32 / seg as f32;
            (0..4).flat_map(|c| (0..=seg).map(move |i| angle(c, i))).map(|a| [a.cos(), a.sin()]).collect()
        })
    }

    /// A circle, `seg + 1` points, the last on the first.
    fn circle(&mut self, seg: i32) -> Arc<[[f32; 2]]> {
        Arcs::get(&mut self.circles, seg, || {
            (0..=seg).map(|i| 6.283_185_3_f32 * i as f32 / seg as f32).map(|a| [a.cos(), a.sin()]).collect()
        })
    }
}

type MakeBackend = Box<dyn Fn() -> Box<dyn Backend> + Send>;
static MAKE_BACKEND: Mutex<Option<MakeBackend>> = Mutex::new(None);

/// What every renderer made from now on draws with.
pub fn set_backend(make: impl Fn() -> Box<dyn Backend> + Send + 'static) {
    *MAKE_BACKEND.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(make));
}

/// The renderer (`Renderer`).
#[derive(Debug)]
pub struct Renderer {
    pixel_w: i32,
    pixel_h: i32,
    scale: f32,
    ox: f32,
    oy: f32,
    clips: Vec<Rect>,
    alphas: Vec<f32>,
    offsets: Vec<Point>,
    alpha: f32,
    active: bool,
    to_window: bool,
    list: DrawList,
    /// The colour of the corners to come, `alpha` applied.
    current: [f32; 4],
    /// The clip of the shapes to come.
    clip_px: Option<Clip>,
    glyphs: Texture,
    textures: Vec<TextureOp>,
    texture_ids: u32,
    arcs: Arcs,
    dither: Dither,
    backend: Box<dyn Backend>,
}

/// OpenGL. Without a context of it nobody draws.
pub fn usual_backend() -> Box<dyn Backend> {
    Box::new(crate::gl::Gl::default())
}

impl Default for Renderer {
    fn default() -> Renderer {
        Renderer::new()
    }
}

impl Renderer {
    /// Draws with what `set_backend` chose, or with the usual one.
    pub fn new() -> Renderer {
        let make = MAKE_BACKEND.lock().unwrap_or_else(|e| e.into_inner());
        Renderer::with_backend(match make.as_ref() {
            Some(make) => make(),
            None => usual_backend(),
        })
    }

    pub fn with_backend(backend: Box<dyn Backend>) -> Renderer {
        Renderer {
            pixel_w: 0,
            pixel_h: 0,
            scale: 1.0,
            ox: 0.0,
            oy: 0.0,
            clips: Vec::new(),
            alphas: Vec::new(),
            offsets: Vec::new(),
            alpha: 1.0,
            active: false,
            to_window: false,
            list: DrawList::default(),
            current: [0.0; 4],
            clip_px: None,
            glyphs: Texture::None,
            textures: Vec::new(),
            texture_ids: 0,
            arcs: Arcs::default(),
            dither: Dither::default(),
            backend,
        }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }
    pub fn width(&self) -> f32 {
        self.pixel_w as f32 / self.scale
    }
    pub fn height(&self) -> f32 {
        self.pixel_h as f32 / self.scale
    }
    pub fn pixel_width(&self) -> i32 {
        self.pixel_w
    }
    pub fn pixel_height(&self) -> i32 {
        self.pixel_h
    }
    pub fn px(&self) -> f32 {
        1.0 / self.scale
    }
    pub fn clip(&self) -> Rect {
        match self.clips.last() {
            Some(c) => *c,
            None => Rect::new(0.0, 0.0, self.width(), self.height()),
        }
    }
    pub fn offset_x(&self) -> f32 {
        self.ox
    }
    pub fn offset_y(&self) -> f32 {
        self.oy
    }

    // ── Frame lifecycle ──────────────────────────────────────────────────────────────────────

    /// Starts a frame. Nothing is drawn, and nothing of the graphics state read or changed, before `end`.
    pub fn begin(&mut self, pixel_width: i32, pixel_height: i32, scale: f32, force_default_framebuffer: bool) {
        self.pixel_w = pixel_width.max(1);
        self.pixel_h = pixel_height.max(1);
        self.scale = maxf(0.25, scale);
        self.to_window = force_default_framebuffer;
        self.reset();
        self.active = true;
    }

    fn reset(&mut self) {
        self.clips.clear();
        self.alphas.clear();
        self.offsets.clear();
        self.alpha = 1.0;
        self.ox = 0.0;
        self.oy = 0.0;
        self.clip_px = None;
        self.list.clear();
    }

    /// Draws the frame.
    pub fn end(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        self.backend.draw(&Frame {
            width: self.pixel_w,
            height: self.pixel_h,
            to_window: self.to_window,
            list: &self.list,
            textures: &self.textures,
        });
        self.textures.clear();
    }

    /// Whether a frame is open (`begin` ran, `end` has not).
    pub fn in_frame(&self) -> bool {
        self.active
    }

    /// The frame was abandoned part-way (a panic the runtime caught): nothing of it is drawn. Its texture changes wait for the
    /// next frame. Outside a frame it does nothing.
    pub fn abort_frame(&mut self) {
        if self.active {
            self.active = false;
            self.reset();
        }
    }

    /// Gives back what the back end holds (the graphics context is about to go).
    pub fn release_resources(&mut self) {
        self.backend.release(&self.textures);
        self.textures.clear();
        self.dither = Dither::default();
    }

    // ── Textures ─────────────────────────────────────────────────────────────────────────────

    /// A texture of the toolkit's own, there from the next `end` on. `pixels` holds all of it.
    pub fn create_texture(&mut self, w: i32, h: i32, format: Format, pixels: Vec<u8>) -> TextureId {
        assert!(
            pixels.len() == (w.max(0) as usize) * (h.max(0) as usize) * format.bytes(),
            "texture data of the wrong size"
        );
        self.texture_ids += 1;
        let id = TextureId(self.texture_ids);
        self.textures.push(TextureOp::Create { id, w, h, format, pixels });
        id
    }

    /// New contents for a part of a texture of `Format::Alpha`.
    pub fn update_texture(&mut self, id: TextureId, x: i32, y: i32, w: i32, h: i32, pixels: Vec<u8>) {
        assert!(pixels.len() == (w.max(0) as usize) * (h.max(0) as usize), "texture data of the wrong size");
        self.textures.push(TextureOp::Update { id, x, y, w, h, pixels });
    }

    pub fn delete_texture(&mut self, id: TextureId) {
        self.textures.push(TextureOp::Delete { id });
    }

    // ── State stacks ─────────────────────────────────────────────────────────────────────────

    fn apply_clip(&mut self) {
        self.clip_px = self.clips.last().map(|c| {
            // One that lies outside of the one around it: no line between two pixels is left of it.
            if c.w <= 0.0 || c.h <= 0.0 {
                return Clip { x: 0, y: 0, w: 0, h: 0 };
            }
            let x0 = (c.x * self.scale).floor() as i32;
            let y0 = (c.y * self.scale).floor() as i32;
            let x1 = (c.r() * self.scale).ceil() as i32;
            let y1 = (c.b() * self.scale).ceil() as i32;
            Clip { x: x0, y: y0, w: (x1 - x0).max(0), h: (y1 - y0).max(0) }
        });
    }

    pub fn push_clip(&mut self, r: Rect) {
        let mut abs = r.offset(self.ox, self.oy);
        if let Some(last) = self.clips.last() {
            abs = abs.intersect(last);
        }
        self.clips.push(abs);
        self.apply_clip();
    }

    pub fn pop_clip(&mut self) {
        self.clips.pop();
        self.apply_clip();
    }

    pub fn push_alpha(&mut self, a: f32) {
        self.alphas.push(self.alpha);
        self.alpha *= clampf(a, 0.0, 1.0);
    }

    pub fn pop_alpha(&mut self) {
        if let Some(a) = self.alphas.pop() {
            self.alpha = a;
        }
    }

    pub fn push_offset(&mut self, dx: f32, dy: f32) {
        self.offsets.push(pt(self.ox, self.oy));
        self.ox += dx;
        self.oy += dy;
    }

    pub fn pop_offset(&mut self) {
        if let Some(p) = self.offsets.pop() {
            self.ox = p.x;
            self.oy = p.y;
        }
    }

    // ── Primitives ───────────────────────────────────────────────────────────────────────────

    fn open(&mut self) {
        self.list.open();
    }

    fn close(&mut self, shape: Shape) {
        self.list.close(shape, Texture::None, self.clip_px);
    }

    fn vertex(&mut self, x: f32, y: f32) {
        self.vertex_uv(x, y, 0.0, 0.0);
    }

    fn vertex_uv(&mut self, x: f32, y: f32, u: f32, v: f32) {
        let pos = [(x + self.ox) * self.scale, (y + self.oy) * self.scale];
        self.list.vertices.push(Vertex { pos, uv: [u, v], color: self.current });
    }

    fn color(&mut self, c: &Color) {
        self.current = [c.r, c.g, c.b, c.a * self.alpha];
    }

    fn contour(&mut self, r: &Rect, radius: f32, delta: f32, out: &mut Vec<Point>) {
        out.clear();
        let rad = maxf(0.0, minf(radius, minf(r.w, r.h) * 0.5));
        let seg = clampi((rad * self.scale * 0.45) as i32 + 3, 3, 24);
        let rr = maxf(0.0, rad + delta);
        let (x0, x1, y0, y1) = (r.x + rad, r.r() - rad, r.y + rad, r.b() - rad);
        let centers = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let arcs = self.arcs.corners(seg);
        for (c, points) in arcs.chunks_exact(seg as usize + 1).enumerate() {
            out.extend(points.iter().map(|[cos, sin]| pt(centers[c][0] + cos * rr, centers[c][1] + sin * rr)));
        }
    }

    fn fill_contour_aa(
        &mut self,
        inner: &[Point],
        outer: &[Point],
        r: &Rect,
        top: Color,
        bottom: Color,
        horizontal: bool,
    ) {
        let color_at = |to: &mut Renderer, p: &Point, a: f32| {
            let mut t = if horizontal { (p.x - r.x) / maxf(1e-3, r.w) } else { (p.y - r.y) / maxf(1e-3, r.h) };
            t = clampf(t, 0.0, 1.0);
            let mut c = top.mix(&bottom, t);
            c.a *= a;
            to.color(&c);
        };
        self.open();
        color_at(self, &pt(r.cx(), r.cy()), 1.0);
        self.vertex(r.cx(), r.cy());
        for p in inner {
            color_at(self, p, 1.0);
            self.vertex(p.x, p.y);
        }
        color_at(self, &inner[0], 1.0);
        self.vertex(inner[0].x, inner[0].y);
        self.close(Shape::Fan);
        self.open();
        for i in 0..=inner.len() {
            let a = inner[i % inner.len()];
            let b = outer[i % outer.len()];
            color_at(self, &a, 1.0);
            self.vertex(a.x, a.y);
            color_at(self, &b, 0.0);
            self.vertex(b.x, b.y);
        }
        self.close(Shape::Strip);
    }

    pub fn rect(&mut self, r: Rect, c: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        self.color(&c);
        self.open();
        self.vertex(r.x, r.y);
        self.vertex(r.r(), r.y);
        self.vertex(r.r(), r.b());
        self.vertex(r.x, r.b());
        self.close(Shape::Quads);
    }

    pub fn round_rect(&mut self, r: Rect, radius: f32, c: Color) {
        self.round_rect_gradient(r, radius, c, c);
    }

    pub fn round_rect_gradient(&mut self, r: Rect, radius: f32, top: Color, bottom: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let (mut inner, mut outer) = (Vec::new(), Vec::new());
        let f = 0.5 / self.scale;
        self.contour(&r, radius, -f, &mut inner);
        self.contour(&r, radius, f, &mut outer);
        self.fill_contour_aa(&inner, &outer, &r, top, bottom, false);
    }

    /// `round_rect_gradient` for a large area of opaque colours that are close to each other: without bands (`dither.rs`).
    pub fn round_rect_smooth(&mut self, r: Rect, radius: f32, top: Color, bottom: Color) {
        self.round_rect_gradient(r, radius, top, bottom);
        // (While the theme changes, each frame has a picture of its own: they are small, and without them the bands come back.)
        if self.alpha < 1.0 || top.a < 1.0 || bottom.a < 1.0 {
            return;
        }
        let px = |v: f32, o: f32| (v + o) * self.scale;
        // Whole pixels inside the edge, which stays as it is.
        let (x0, x1) = (px(r.x, self.ox).ceil() as i32 + 1, px(r.r(), self.ox).floor() as i32 - 1);
        let (y0, y1) = (px(r.y, self.oy).ceil() as i32 + 1, px(r.b(), self.oy).floor() as i32 - 1);
        let corner = (radius * self.scale).ceil() as i32;
        let (w, h) = (x1 - x0, y1 - y0);
        if w <= corner * 2 || h <= corner * 2 || h > 8192 {
            return;
        }
        let bits = |c: &Color| [c.r, c.g, c.b].map(f32::to_bits);
        let ([a, b, c], [d, e, f]) = (bits(&top), bits(&bottom));
        let of = [h as u32, a, b, c, d, e, f];
        let id = match self.dither.sheet {
            Some((same, id)) if same == of => id,
            old => {
                if let Some((_, id)) = old {
                    self.delete_texture(id);
                }
                let pixels = crate::dither::sheet(h as usize, &top, &bottom);
                let id = self.create_texture(crate::dither::TILE as i32, h, Format::Rgba, pixels);
                self.dither.sheet = Some((of, id));
                id
            }
        };
        for (from, to, inset) in [(0, corner, corner), (corner, h - corner, 0), (h - corner, h, corner)] {
            let area = [x0 + inset, y0 + from, x1 - inset, y0 + to];
            self.tiles(id, area, [crate::dither::TILE as i32, h], [0, from]);
        }
    }

    /// Fills whole pixels (left, top, right, bottom) with a picture, as large as it is, side by side. `at`: where in it the first one begins.
    fn tiles(&mut self, id: TextureId, [x0, y0, x1, y1]: [i32; 4], [w, h]: [i32; 2], [u0, v0]: [i32; 2]) {
        let dp = |v: i32, o: f32| v as f32 / self.scale - o;
        let (ox, oy) = (self.ox, self.oy);
        let white = Color::new(1.0, 1.0, 1.0, 1.0);
        let mut quads = Vec::new();
        let (mut y, mut v) = (y0, v0);
        while y < y1 {
            let high = (h - v).min(y1 - y);
            let (mut x, mut u) = (x0, u0);
            while x < x1 {
                let wide = (w - u).min(x1 - x);
                let rc = Rect::new(dp(x, ox), dp(y, oy), wide as f32 / self.scale, high as f32 / self.scale);
                let part = |a: i32, of: i32| a as f32 / of as f32;
                quads.push((rc, part(u, w), part(v, h), part(u + wide, w), part(v + high, h)));
                (x, u) = (x + wide, 0);
            }
            (y, v) = (y + high, 0);
        }
        for (rc, u0, v0, u1, v1) in quads {
            self.image(Texture::Own(id), rc, u0, v0, u1, v1, white);
        }
    }

    /// A grain over the whole screen that nobody sees, and that hides the bands of what is blurred or darkened below it.
    pub fn grain(&mut self) {
        let side = crate::dither::GRAIN as i32;
        let id = match self.dither.grain {
            Some(id) => id,
            None => self.create_texture(side, side, Format::Rgba, crate::dither::grain()),
        };
        self.dither.grain = Some(id);
        self.tiles(id, [0, 0, self.pixel_width(), self.pixel_height()], [side, side], [0, 0]);
    }

    pub fn round_rect_hgradient(&mut self, r: Rect, radius: f32, left: Color, right: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let (mut inner, mut outer) = (Vec::new(), Vec::new());
        let f = 0.5 / self.scale;
        self.contour(&r, radius, -f, &mut inner);
        self.contour(&r, radius, f, &mut outer);
        self.fill_contour_aa(&inner, &outer, &r, left, right, true);
    }

    pub fn round_rect_stroke(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let (hw, _, _, c) = self.stroke(width, c);
        let f = 0.5 / self.scale;
        self.rings(&r, radius, [(-2.0 * hw - f, 0.0), (-2.0 * hw + f, 1.0), (-f, 1.0), (f, 0.0)], c);
    }

    /// Outlines around a rounded rectangle, one outside the other, the colour blending from each to the next: how far
    /// each is from its edge, and how much of the colour it has.
    fn rings<const N: usize>(&mut self, r: &Rect, radius: f32, rings: [(f32, f32); N], c: Color) {
        let outlines = rings.map(|(delta, _)| {
            let mut points = Vec::new();
            self.contour(r, radius, delta, &mut points);
            points
        });
        let n = outlines[0].len();
        self.open();
        for k in 0..=n {
            for (outline, (_, a)) in outlines.iter().zip(rings) {
                self.color(&c.alpha(a));
                self.vertex(outline[k % n].x, outline[k % n].y);
            }
        }
        self.close(Shape::Rows(N as u32));
    }

    pub fn shadow(&mut self, r0: Rect, radius: f32, blur: f32, c: Color, offset_y: f32, spread: f32) {
        let r = Rect::new(r0.x - spread, r0.y - spread + offset_y, r0.w + 2.0 * spread, r0.h + 2.0 * spread);
        if blur <= 0.0 {
            self.round_rect(r, radius, c);
            return;
        }
        let mut core = Vec::new();
        self.contour(&r, radius + blur * 0.5, -blur * 0.5, &mut core);
        self.open();
        self.color(&c);
        for p in &core {
            self.vertex(p.x, p.y);
        }
        self.close(Shape::Fan);
        let ring = |i: usize| {
            let t = i as f32 / 7.0;
            (-blur * 0.5 + t * blur, 1.0 - t * t * (3.0 - 2.0 * t))
        };
        self.rings(&r, radius + blur * 0.5, [0, 1, 2, 3, 4, 5, 6, 7].map(ring), c);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        if radius <= 0.0 {
            return;
        }
        // Eight corners are round enough for a dot of up to four pixels.
        let rpx = radius * self.scale;
        let seg = if rpx <= 2.0 { 8 } else { clampi((rpx * 0.9) as i32 + 12, 12, 128) };
        let f = 0.5 / self.scale;
        let ri = maxf(0.0, radius - f);
        let ro = radius + f;
        self.open();
        self.color(&c);
        self.vertex(cx, cy);
        let arc = self.arcs.circle(seg);
        for [ca, sa] in arc.iter() {
            self.vertex(cx + ca * ri, cy + sa * ri);
        }
        self.close(Shape::Fan);
        self.open();
        for [ca, sa] in arc.iter() {
            self.color(&c);
            self.vertex(cx + ca * ri, cy + sa * ri);
            self.color(&c.alpha(0.0));
            self.vertex(cx + ca * ro, cy + sa * ro);
        }
        self.close(Shape::Strip);
    }

    pub fn ring(&mut self, cx: f32, cy: f32, radius: f32, width: f32, c: Color) {
        self.arc(cx, cy, radius, width, 0.0, 6.283_185_3, c, false);
    }

    /// Arc from `a0` to `a1` (radians, 0 = up, clockwise).
    pub fn arc(&mut self, cx: f32, cy: f32, radius: f32, width: f32, a0: f32, a1: f32, c: Color, round_caps: bool) {
        let (a0, a1) = if a1 < a0 { (a1, a0) } else { (a0, a1) };
        let span = a1 - a0;
        if span <= 1e-4 || width <= 0.0 {
            return;
        }
        let seg = clampi((radius * self.scale * span * 0.35) as i32 + 6, 6, 256);
        let f = 0.5 / self.scale;
        let hw = width * 0.5;
        // Thinner than a pixel: the full colour only on the middle line.
        let full = maxf(0.0, hw - f);
        let radii = [radius - hw - f, radius - full, radius + full, radius + hw + f];
        let p = |rr: f32, a: f32| pt(cx + a.sin() * rr, cy - a.cos() * rr);
        self.open();
        for i in 0..=seg {
            let a = a0 + span * i as f32 / seg as f32;
            self.row(radii.map(|r| p(maxf(0.0, r), a)), c);
        }
        self.close(Shape::Rows(4));
        if round_caps && span < 6.28 {
            let inward = pt(-a0.sin(), a0.cos());
            self.sector(p(radius, a0), inward, PI, full, hw + f, c);
            let outward = pt(a1.sin(), -a1.cos());
            self.sector(p(radius, a1), outward, PI, full, hw + f, c);
        }
    }

    /// A round end or joint of a line: from its middle `at` in the direction `from`, turned by `turn` (radians, clockwise
    /// on the screen).
    fn sector(&mut self, at: Point, from: Point, turn: f32, inn: f32, o: f32, c: Color) {
        let around = if o * self.scale <= 2.5 { 8.0 } else { minf(o * self.scale * 0.9 + 12.0, 128.0) };
        let steps = maxf(1.0, (around * turn.abs() / (2.0 * PI)).ceil()) as i32;
        self.open();
        for i in 0..=steps {
            let a = turn * i as f32 / steps as f32;
            let d = pt(from.x * a.cos() - from.y * a.sin(), from.x * a.sin() + from.y * a.cos());
            self.color(&c);
            self.vertex(at.x, at.y);
            self.vertex(at.x + d.x * inn, at.y + d.y * inn);
            self.color(&c.alpha(0.0));
            self.vertex(at.x + d.x * o, at.y + d.y * o);
        }
        self.close(Shape::Rows(3));
    }

    /// Four corners across a line: nothing, the full colour, the full colour, nothing.
    fn row(&mut self, p: [Point; 4], c: Color) {
        for (p, a) in p.iter().zip([0.0, 1.0, 1.0, 0.0]) {
            self.color(&c.alpha(a));
            self.vertex(p.x, p.y);
        }
    }

    /// How a line of this width is drawn: half its width, where the full colour ends and where nothing is left (from
    /// its middle, dp), and its colour. A line thinner than a pixel is a paler one of a pixel.
    fn stroke(&self, width: f32, mut c: Color) -> (f32, f32, f32, Color) {
        let mut wpx = width * self.scale;
        if wpx < 1.0 {
            c.a *= wpx;
            wpx = 1.0;
        }
        let hw = wpx * 0.5 / self.scale;
        let f = 0.5 / self.scale;
        (hw, maxf(0.0, hw - f), hw + f, c)
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Color, round_caps: bool) {
        if round_caps {
            return self.polyline(&[pt(x0, y0), pt(x1, y1)], width, c, false);
        }
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-5 {
            return;
        }
        let (_, inn, o, c) = self.stroke(width, c);
        let (ux, uy) = (dx / len, dy / len);
        let ex = 0.5 / self.scale;
        self.open();
        for (x, y) in [(x0 - ux * ex, y0 - uy * ex), (x1 + ux * ex, y1 + uy * ex)] {
            self.row([-o, -inn, inn, o].map(|d| pt(x - uy * d, y + ux * d)), c);
        }
        self.close(Shape::Rows(4));
    }

    /// Lines from point to point, with round ends. One band as long as it turns gently; a round joint at a sharp turn.
    pub fn polyline(&mut self, pts: &[Point], width: f32, c: Color, closed: bool) {
        let near = |a: &Point, b: &Point, d: f32| {
            let (x, y) = (a.x - b.x, a.y - b.y);
            (x * x + y * y).sqrt() * self.scale <= d
        };
        let mut p: Vec<Point> = Vec::with_capacity(pts.len());
        for q in pts {
            if p.last().is_none_or(|l| !near(l, q, 0.1)) {
                p.push(*q);
            }
        }
        while closed && p.len() > 2 && near(&p[0], &p[p.len() - 1], 0.1) {
            p.pop();
        }
        let n = p.len();
        if n < 2 {
            return;
        }
        let closed = closed && n > 2;
        let (_, inn, o, c) = self.stroke(width, c);
        let parts = if closed { n } else { n - 1 };
        let direction = |i: usize| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let (x, y) = (b.x - a.x, b.y - a.y);
            let len = (x * x + y * y).sqrt();
            pt(x / len, y / len)
        };
        let d: Vec<Point> = (0..parts).map(direction).collect();
        // Across the joint of two parts: the side both edges meet on. None: the turn is sharp (more than 37 degrees).
        let joint = |a: Point, b: Point| {
            let cos = a.x * b.x + a.y * b.y;
            (cos > 0.8).then(|| pt(-(a.y + b.y) / (1.0 + cos), (a.x + b.x) / (1.0 + cos)))
        };
        let across = |at: Point, side: Point| [-o, -inn, inn, o].map(|k| pt(at.x + side.x * k, at.y + side.y * k));
        let square = |i: usize| pt(-d[i].y, d[i].x);
        let start = if closed { joint(d[parts - 1], d[0]) } else { None };
        if !closed {
            self.sector(p[0], square(0), PI, inn, o, c);
        }
        self.open();
        self.row(across(p[0], start.unwrap_or(square(0))), c);
        for i in 0..parts {
            let end = p[(i + 1) % n];
            let gentle = if closed || i + 1 < parts { joint(d[i], d[(i + 1) % parts]) } else { None };
            self.row(across(end, gentle.unwrap_or(square(i))), c);
            if gentle.is_none() {
                self.close(Shape::Rows(4));
                // The end of the line, or the outer side of the turn.
                let (a, b) = (d[i], d[(i + 1) % parts]);
                let last = !closed && i + 1 == parts;
                let turn = if last { PI } else { (a.x * b.y - a.y * b.x).atan2(a.x * b.x + a.y * b.y) };
                let outer = if turn >= 0.0 { pt(a.y, -a.x) } else { square(i) };
                self.sector(end, outer, turn, inn, o, c);
                self.open();
                if i + 1 < parts {
                    self.row(across(end, square(i + 1)), c);
                }
            }
        }
        self.close(Shape::Rows(4));
    }

    /// A simple polygon, any winding.
    pub fn polygon(&mut self, pts: &[Point], c: Color) {
        self.polygon_inset(pts, 0.0, c);
    }

    /// `polygon` with its edges so many pixels further in. The soft edge lies outside a polygon: by half its width, a small shape is as thin
    /// as it should be.
    pub fn polygon_inset(&mut self, pts: &[Point], inset: f32, c: Color) {
        let n = pts.len();
        if n < 3 {
            return;
        }
        let mut area = 0f32;
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            area += a.x * b.y - b.x * a.y;
        }
        let ccw = area > 0.0;
        // The soft edge, along the miter of each corner.
        let f = 0.75 / self.scale;
        let mut outer = vec![Point::default(); n];
        let mut inner = pts.to_vec();
        let normal = |a: &Point, b: &Point| {
            let mut ex = b.x - a.x;
            let mut ey = b.y - a.y;
            let l = (ex * ex + ey * ey).sqrt() + 1e-6;
            ex /= l;
            ey /= l;
            if ccw { pt(ey, -ex) } else { pt(-ey, ex) }
        };
        for i in 0..n {
            let p0 = pts[(i + n - 1) % n];
            let p1 = pts[i];
            let p2 = pts[(i + 1) % n];
            let n0 = normal(&p0, &p1);
            let n1 = normal(&p1, &p2);
            let mut m = pt(n0.x + n1.x, n0.y + n1.y);
            let ml = (m.x * m.x + m.y * m.y).sqrt() + 1e-6;
            m.x /= ml;
            m.y /= ml;
            let d = maxf(0.35, m.x * n1.x + m.y * n1.y);
            let len = minf(f / d, f * 3.0);
            let back = inset / 0.75;
            inner[i] = pt(p1.x - m.x * len * back, p1.y - m.y * len * back);
            outer[i] = pt(inner[i].x + m.x * len, inner[i].y + m.y * len);
        }
        let pts = &inner[..];

        // Ear clipping.
        let mut idx: Vec<usize> = (0..n).collect();
        self.color(&c);
        self.open();
        let mut guard = 0;
        while idx.len() > 3 && {
            let g = guard;
            guard += 1;
            g < 10000
        } {
            let mut clipped = false;
            let m = idx.len();
            for i in 0..m {
                let (ia, ib, id) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
                let (a, b, d) = (pts[ia], pts[ib], pts[id]);
                let cr = cross(&a, &b, &d);
                if if ccw { cr <= 0.0 } else { cr >= 0.0 } {
                    continue; // reflex
                }
                let mut ear = true;
                for &j in &idx {
                    if j == ia || j == ib || j == id {
                        continue;
                    }
                    if inside_triangle(&pts[j], &a, &b, &d) {
                        ear = false;
                        break;
                    }
                }
                if !ear {
                    continue;
                }
                self.vertex(a.x, a.y);
                self.vertex(b.x, b.y);
                self.vertex(d.x, d.y);
                idx.remove(i);
                clipped = true;
                break;
            }
            if !clipped {
                break;
            }
        }
        if idx.len() == 3 {
            for &k in &idx {
                self.vertex(pts[k].x, pts[k].y);
            }
        }
        self.close(Shape::Triangles);

        self.open();
        for i in 0..=n {
            self.color(&c);
            self.vertex(pts[i % n].x, pts[i % n].y);
            self.color(&c.alpha(0.0));
            self.vertex(outer[i % n].x, outer[i % n].y);
        }
        self.close(Shape::Strip);
    }

    pub fn area_under(&mut self, pts: &[Point], baseline: f32, top: Color, bottom: Color) {
        if pts.len() < 2 {
            return;
        }
        self.open();
        for p in pts {
            self.color(&top);
            self.vertex(p.x, p.y);
            self.color(&bottom);
            self.vertex(p.x, baseline);
        }
        self.close(Shape::Strip);
    }

    pub fn diamond(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        self.polygon(&[pt(cx, cy - radius), pt(cx + radius, cy), pt(cx, cy + radius), pt(cx - radius, cy)], c);
    }

    /// A texture region drawn into `r` (dp).
    pub fn image(&mut self, texture: Texture, r: Rect, u0: f32, v0: f32, u1: f32, v1: f32, tint: Color) {
        if texture == Texture::Host(0) {
            return;
        }
        self.color(&tint);
        self.open();
        self.vertex_uv(r.x, r.y, u0, v0);
        self.vertex_uv(r.r(), r.y, u1, v0);
        self.vertex_uv(r.r(), r.b(), u1, v1);
        self.vertex_uv(r.x, r.b(), u0, v1);
        self.list.close(Shape::Quads, texture, self.clip_px);
    }

    /// The texture region mapped onto a disc.
    pub fn image_disc(
        &mut self,
        texture: Texture,
        cx: f32,
        cy: f32,
        radius: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        tint: Color,
    ) {
        if texture == Texture::Host(0) || radius <= 0.0 {
            return;
        }
        let seg = clampi((radius * self.scale * 0.9) as i32 + 16, 16, 96);
        let (um, vm) = ((u0 + u1) * 0.5, (v0 + v1) * 0.5);
        let (uh, vh) = ((u1 - u0) * 0.5, (v1 - v0) * 0.5);
        self.color(&tint);
        self.open();
        self.vertex_uv(cx, cy, um, vm);
        for i in 0..=seg {
            let a = 6.283_185_3_f32 * i as f32 / seg as f32;
            let (ca, sa) = (a.cos(), a.sin());
            self.vertex_uv(cx + ca * radius, cy + sa * radius, um + ca * uh, vm + sa * vh);
        }
        self.list.close(Shape::Fan, texture, self.clip_px);
    }

    pub fn begin_glyphs(&mut self, texture: TextureId, c: Color) {
        self.glyphs = Texture::Own(texture);
        self.color(&c);
        self.open();
    }

    pub fn glyph(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, u0: f32, v0: f32, u1: f32, v1: f32) {
        let (ox, oy) = (self.ox * self.scale, self.oy * self.scale);
        let (x0, y0, x1, y1) = (x0 + ox, y0 + oy, x1 + ox, y1 + oy);
        let color = self.current;
        self.list.vertices.extend([
            Vertex { pos: [x0, y0], uv: [u0, v0], color },
            Vertex { pos: [x1, y0], uv: [u1, v0], color },
            Vertex { pos: [x1, y1], uv: [u1, v1], color },
            Vertex { pos: [x0, y1], uv: [u0, v1], color },
        ]);
    }

    pub fn end_glyphs(&mut self) {
        self.list.close(Shape::Quads, self.glyphs, self.clip_px);
    }

    // ── Backdrop blur ────────────────────────────────────────────────────────────────────────

    /// Frosted backdrop: blurs what is already on screen, then tints it.
    pub fn backdrop(&mut self, amount: f32, blur_strength: f32, tint: Color) {
        let amount = clampf(amount, 0.0, 1.0);
        if amount <= 0.001 {
            return;
        }
        if blur_strength > 0.01 {
            self.list
                .commands
                .push(Command::Blur { strength: clampf(blur_strength, 0.0, crate::draw::MOST_BLUR) * amount });
        }
        let full = Rect::new(0.0, 0.0, self.width(), self.height());
        self.rect(full, tint.alpha(amount));
    }
}

fn cross(o: &Point, a: &Point, b: &Point) -> f32 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

fn inside_triangle(p: &Point, a: &Point, b: &Point, c: &Point) -> bool {
    let (d1, d2, d3) = (cross(p, a, b), cross(p, b, c), cross(p, c, a));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}
