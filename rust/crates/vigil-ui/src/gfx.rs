//! `src/ui/gfx.*` (removed at the P8 completion): the immediate-mode 2D renderer on fixed-function OpenGL, ported expression for
//! expression so that it issues the C++ renderer's GL calls with the same values (P7B_PLAN.md §2.2).
//!
//! Coordinates are in density-independent units ("dp"); the renderer converts to device pixels with a
//! global scale so every edge can be anti-aliased with an exact 1 px feather. It saves and restores all
//! GL state it touches because it draws inside another application's frame.

use crate::cpp::{clampf, clampi, maxf, minf};
use crate::sys::*;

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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// The renderer (`Renderer`).
#[derive(Debug, Default)]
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
    saved_program: i32,
    saved_draw_fbo: i32,
    saved_read_fbo: i32,
    saved_active_tex: i32,
    saved_unpack_pbo: i32,
    saved_array_buf: i32,
    blur_tex: [u32; 3],
    blur_w: i32,
    blur_h: i32,
}

impl Renderer {
    pub fn new() -> Renderer {
        Renderer { scale: 1.0, alpha: 1.0, ..Default::default() }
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

    pub fn begin(&mut self, pixel_width: i32, pixel_height: i32, scale: f32, force_default_framebuffer: bool) {
        ext_load();
        self.pixel_w = pixel_width.max(1);
        self.pixel_h = pixel_height.max(1);
        self.scale = maxf(0.25, scale);
        self.clips.clear();
        self.alphas.clear();
        self.offsets.clear();
        self.alpha = 1.0;
        self.ox = 0.0;
        self.oy = 0.0;

        glPushAttrib(ALL_ATTRIB_BITS);
        glPushClientAttrib(CLIENT_ALL_ATTRIB_BITS);
        self.saved_program = get_integer(CURRENT_PROGRAM);
        self.saved_draw_fbo = get_integer(DRAW_FRAMEBUFFER_BINDING);
        self.saved_read_fbo = get_integer(READ_FRAMEBUFFER_BINDING);
        self.saved_active_tex = get_integer(ACTIVE_TEXTURE);
        self.saved_unpack_pbo = get_integer(PIXEL_UNPACK_BUFFER_BINDING);
        self.saved_array_buf = get_integer(ARRAY_BUFFER_BINDING);
        while glGetError() != NO_ERROR {}

        use_program(0);
        if force_default_framebuffer {
            bind_framebuffer(FRAMEBUFFER, 0);
        }
        bind_buffer(PIXEL_UNPACK_BUFFER, 0);
        bind_buffer(ARRAY_BUFFER, 0);
        for unit in (0..=3u32).rev() {
            active_texture(TEXTURE0 + unit);
            glDisable(TEXTURE_2D);
            glMatrixMode(TEXTURE);
            glPushMatrix();
            glLoadIdentity();
        }
        glMatrixMode(PROJECTION);
        glPushMatrix();
        glLoadIdentity();
        glOrtho(0.0, f64::from(self.pixel_w), f64::from(self.pixel_h), 0.0, -1.0, 1.0);
        glMatrixMode(MODELVIEW);
        glPushMatrix();
        glLoadIdentity();

        glViewport(0, 0, self.pixel_w, self.pixel_h);
        for cap in [
            DEPTH_TEST,
            CULL_FACE,
            LIGHTING,
            FOG,
            ALPHA_TEST,
            STENCIL_TEST,
            SCISSOR_TEST,
            COLOR_LOGIC_OP,
            POLYGON_OFFSET_FILL,
            TEXTURE_GEN_S,
            TEXTURE_GEN_T,
            LINE_SMOOTH,
            POLYGON_SMOOTH,
            COLOR_MATERIAL,
        ] {
            glDisable(cap);
        }
        glDepthMask(FALSE);
        glColorMask(TRUE, TRUE, TRUE, TRUE);
        glShadeModel(SMOOTH);
        glPolygonMode(FRONT_AND_BACK, FILL);
        glEnable(BLEND);
        glBlendFunc(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
        glPixelStorei(UNPACK_ALIGNMENT, 1);
        glPixelStorei(UNPACK_ROW_LENGTH, 0);
        glTexEnvi(TEXTURE_ENV, TEXTURE_ENV_MODE, MODULATE as i32);
        self.active = true;
    }

    pub fn end(&mut self) {
        if !self.active {
            return;
        }
        glMatrixMode(MODELVIEW);
        glPopMatrix();
        glMatrixMode(PROJECTION);
        glPopMatrix();
        for unit in (0..=3u32).rev() {
            active_texture(TEXTURE0 + unit);
            glMatrixMode(TEXTURE);
            glPopMatrix();
        }
        glMatrixMode(MODELVIEW);
        active_texture(if self.saved_active_tex != 0 { self.saved_active_tex as u32 } else { TEXTURE0 });
        bind_buffer(ARRAY_BUFFER, self.saved_array_buf as u32);
        bind_buffer(PIXEL_UNPACK_BUFFER, self.saved_unpack_pbo as u32);
        bind_framebuffer(DRAW_FRAMEBUFFER, self.saved_draw_fbo as u32);
        bind_framebuffer(READ_FRAMEBUFFER, self.saved_read_fbo as u32);
        use_program(self.saved_program);
        glPopClientAttrib();
        glPopAttrib();
        while glGetError() != NO_ERROR {}
        self.active = false;
    }

    /// Whether a frame is open (`begin` ran, `end` has not).
    pub fn in_frame(&self) -> bool {
        self.active
    }

    /// The frame was abandoned part-way (P7C: a panic caught at the C ABI): ends a primitive that may
    /// be open, then restores everything `begin` saved — the host's GL state is what it was before the
    /// frame. Outside a frame it does nothing.
    pub fn abort_frame(&mut self) {
        if !self.active {
            return;
        }
        // Outside glBegin/glEnd this sets GL_INVALID_OPERATION, which `end` clears.
        glEnd();
        self.clips.clear();
        self.alphas.clear();
        self.offsets.clear();
        self.end();
    }

    pub fn release_resources(&mut self) {
        for t in &mut self.blur_tex {
            if *t != 0 {
                delete_texture(*t);
            }
            *t = 0;
        }
        self.blur_w = 0;
        self.blur_h = 0;
    }

    // ── State stacks ─────────────────────────────────────────────────────────────────────────

    fn apply_clip(&self) {
        let Some(c) = self.clips.last() else {
            glDisable(SCISSOR_TEST);
            return;
        };
        glEnable(SCISSOR_TEST);
        let x0 = (c.x * self.scale).floor() as i32;
        let y0 = (c.y * self.scale).floor() as i32;
        let x1 = (c.r() * self.scale).ceil() as i32;
        let y1 = (c.b() * self.scale).ceil() as i32;
        glScissor(x0, self.pixel_h - y1, (x1 - x0).max(0), (y1 - y0).max(0));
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

    fn vertex(&self, x: f32, y: f32) {
        glVertex2f((x + self.ox) * self.scale, (y + self.oy) * self.scale);
    }

    fn color(&self, c: &Color) {
        glColor4f(c.r, c.g, c.b, c.a * self.alpha);
    }

    fn contour(&self, r: &Rect, radius: f32, delta: f32, out: &mut Vec<Point>) {
        out.clear();
        let rad = maxf(0.0, minf(radius, minf(r.w, r.h) * 0.5));
        let seg = clampi((rad * self.scale * 0.45) as i32 + 3, 3, 24);
        let rr = maxf(0.0, rad + delta);
        let (x0, x1, y0, y1) = (r.x + rad, r.r() - rad, r.y + rad, r.b() - rad);
        let centers = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let starts = [3.141_592_65_f32, 4.712_388_98, 0.0, 1.570_796_33];
        for c in 0..4 {
            for i in 0..=seg {
                let a = starts[c] + 1.570_796_33_f32 * i as f32 / seg as f32;
                out.push(pt(centers[c][0] + a.cos() * rr, centers[c][1] + a.sin() * rr));
            }
        }
    }

    fn fill_contour_aa(&self, inner: &[Point], outer: &[Point], r: &Rect, top: Color, bottom: Color, horizontal: bool) {
        let color_at = |p: &Point, a: f32| {
            let mut t = if horizontal { (p.x - r.x) / maxf(1e-3, r.w) } else { (p.y - r.y) / maxf(1e-3, r.h) };
            t = clampf(t, 0.0, 1.0);
            let mut c = top.mix(&bottom, t);
            c.a *= a;
            self.color(&c);
        };
        glBegin(TRIANGLE_FAN);
        color_at(&pt(r.cx(), r.cy()), 1.0);
        self.vertex(r.cx(), r.cy());
        for p in inner {
            color_at(p, 1.0);
            self.vertex(p.x, p.y);
        }
        color_at(&inner[0], 1.0);
        self.vertex(inner[0].x, inner[0].y);
        glEnd();
        glBegin(TRIANGLE_STRIP);
        for i in 0..=inner.len() {
            let a = inner[i % inner.len()];
            let b = outer[i % outer.len()];
            color_at(&a, 1.0);
            self.vertex(a.x, a.y);
            color_at(&b, 0.0);
            self.vertex(b.x, b.y);
        }
        glEnd();
    }

    pub fn rect(&mut self, r: Rect, c: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        self.color(&c);
        glBegin(QUADS);
        self.vertex(r.x, r.y);
        self.vertex(r.r(), r.y);
        self.vertex(r.r(), r.b());
        self.vertex(r.x, r.b());
        glEnd();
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
        let mut c = c;
        let mut wpx = width * self.scale;
        if wpx < 1.0 {
            c.a *= wpx;
            wpx = 1.0;
        }
        let f = 0.5 / self.scale;
        let w = wpx / self.scale;
        let (mut c0, mut c1, mut c2, mut c3) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        self.contour(&r, radius, -w - f, &mut c0);
        self.contour(&r, radius, -w + f, &mut c1);
        self.contour(&r, radius, -f, &mut c2);
        self.contour(&r, radius, f, &mut c3);
        let strip = |a: &[Point], aa: f32, b: &[Point], ab: f32| {
            glBegin(TRIANGLE_STRIP);
            for i in 0..=a.len() {
                self.color(&c.alpha(aa));
                self.vertex(a[i % a.len()].x, a[i % a.len()].y);
                self.color(&c.alpha(ab));
                self.vertex(b[i % b.len()].x, b[i % b.len()].y);
            }
            glEnd();
        };
        strip(&c0, 0.0, &c1, 1.0);
        strip(&c1, 1.0, &c2, 1.0);
        strip(&c2, 1.0, &c3, 0.0);
    }

    pub fn shadow(&mut self, r0: Rect, radius: f32, blur: f32, c: Color, offset_y: f32, spread: f32) {
        let r = Rect::new(r0.x - spread, r0.y - spread + offset_y, r0.w + 2.0 * spread, r0.h + 2.0 * spread);
        if blur <= 0.0 {
            self.round_rect(r, radius, c);
            return;
        }
        const STEPS: usize = 7;
        let mut rings: Vec<Vec<Point>> = vec![Vec::new(); STEPS + 1];
        let mut alphas = [0f32; STEPS + 1];
        for i in 0..=STEPS {
            let t = i as f32 / STEPS as f32;
            self.contour(&r, radius + blur * 0.5, -blur * 0.5 + t * blur, &mut rings[i]);
            let s = t * t * (3.0 - 2.0 * t);
            alphas[i] = 1.0 - s;
        }
        {
            let inn = &rings[0];
            let core = r.inset(blur * 0.5);
            glBegin(TRIANGLE_FAN);
            self.color(&c);
            self.vertex(core.cx(), core.cy());
            for p in inn {
                self.vertex(p.x, p.y);
            }
            self.vertex(inn[0].x, inn[0].y);
            glEnd();
        }
        for i in 0..STEPS {
            let a = &rings[i];
            let b = &rings[i + 1];
            glBegin(TRIANGLE_STRIP);
            for k in 0..=a.len() {
                self.color(&c.alpha(alphas[i]));
                self.vertex(a[k % a.len()].x, a[k % a.len()].y);
                self.color(&c.alpha(alphas[i + 1]));
                self.vertex(b[k % b.len()].x, b[k % b.len()].y);
            }
            glEnd();
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        if radius <= 0.0 {
            return;
        }
        let seg = clampi((radius * self.scale * 0.9) as i32 + 12, 12, 128);
        let f = 0.5 / self.scale;
        let ri = maxf(0.0, radius - f);
        let ro = radius + f;
        glBegin(TRIANGLE_FAN);
        self.color(&c);
        self.vertex(cx, cy);
        for i in 0..=seg {
            let a = 6.283_185_3_f32 * i as f32 / seg as f32;
            self.vertex(cx + a.cos() * ri, cy + a.sin() * ri);
        }
        glEnd();
        glBegin(TRIANGLE_STRIP);
        for i in 0..=seg {
            let a = 6.283_185_3_f32 * i as f32 / seg as f32;
            let (ca, sa) = (a.cos(), a.sin());
            self.color(&c);
            self.vertex(cx + ca * ri, cy + sa * ri);
            self.color(&c.alpha(0.0));
            self.vertex(cx + ca * ro, cy + sa * ro);
        }
        glEnd();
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
        let (r0, r1, r2, r3) = (radius - hw - f, radius - hw + f, radius + hw - f, radius + hw + f);
        let p = |rr: f32, a: f32| pt(cx + a.sin() * rr, cy - a.cos() * rr);
        let strip = |ra: f32, aa: f32, rb: f32, ab: f32| {
            glBegin(TRIANGLE_STRIP);
            for i in 0..=seg {
                let a = a0 + span * i as f32 / seg as f32;
                let (q0, q1) = (p(ra, a), p(rb, a));
                self.color(&c.alpha(aa));
                self.vertex(q0.x, q0.y);
                self.color(&c.alpha(ab));
                self.vertex(q1.x, q1.y);
            }
            glEnd();
        };
        strip(maxf(0.0, r0), 0.0, maxf(0.0, r1), 1.0);
        if r2 > r1 {
            strip(r1, 1.0, r2, 1.0);
        }
        strip(r2, 1.0, r3, 0.0);
        if round_caps && span < 6.28 {
            let s = p(radius, a0);
            let e = p(radius, a1);
            self.circle(s.x, s.y, hw, c);
            self.circle(e.x, e.y, hw, c);
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Color, round_caps: bool) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-5 {
            return;
        }
        let mut c = c;
        let mut wpx = width * self.scale;
        if wpx < 1.0 {
            c.a *= wpx;
            wpx = 1.0;
        }
        let hw = wpx * 0.5 / self.scale;
        let f = 0.5 / self.scale;
        let (ux, uy) = (dx / len, dy / len);
        let (nx, ny) = (-uy, ux);
        let o = hw + f;
        let inn = maxf(0.0, hw - f);
        let ex = if round_caps { 0.0 } else { f };
        let (ax, ay, bx, by) = (x0 - ux * ex, y0 - uy * ex, x1 + ux * ex, y1 + uy * ex);
        glBegin(TRIANGLE_STRIP);
        self.color(&c.alpha(0.0));
        self.vertex(ax - nx * o, ay - ny * o);
        self.vertex(bx - nx * o, by - ny * o);
        self.color(&c);
        self.vertex(ax - nx * inn, ay - ny * inn);
        self.vertex(bx - nx * inn, by - ny * inn);
        self.vertex(ax + nx * inn, ay + ny * inn);
        self.vertex(bx + nx * inn, by + ny * inn);
        self.color(&c.alpha(0.0));
        self.vertex(ax + nx * o, ay + ny * o);
        self.vertex(bx + nx * o, by + ny * o);
        glEnd();
        if round_caps {
            self.circle(x0, y0, hw, c);
            self.circle(x1, y1, hw, c);
        }
    }

    pub fn polyline(&mut self, pts: &[Point], width: f32, c: Color, closed: bool) {
        if pts.len() < 2 {
            return;
        }
        for i in 0..pts.len() - 1 {
            self.line(pts[i].x, pts[i].y, pts[i + 1].x, pts[i + 1].y, width, c, true);
        }
        if closed {
            let (b, f) = (pts[pts.len() - 1], pts[0]);
            self.line(b.x, b.y, f.x, f.y, width, c, true);
        }
    }

    /// A simple polygon, any winding.
    pub fn polygon(&mut self, pts: &[Point], c: Color) {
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
        // Ear clipping.
        let mut idx: Vec<usize> = (0..n).collect();
        self.color(&c);
        glBegin(TRIANGLES);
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
        glEnd();

        // Feathered outline using per-vertex miter normals.
        let f = 0.75 / self.scale;
        let mut outer = vec![Point::default(); n];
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
            outer[i] = pt(p1.x + m.x * len, p1.y + m.y * len);
        }
        glBegin(TRIANGLE_STRIP);
        for i in 0..=n {
            self.color(&c);
            self.vertex(pts[i % n].x, pts[i % n].y);
            self.color(&c.alpha(0.0));
            self.vertex(outer[i % n].x, outer[i % n].y);
        }
        glEnd();
    }

    pub fn area_under(&mut self, pts: &[Point], baseline: f32, top: Color, bottom: Color) {
        if pts.len() < 2 {
            return;
        }
        glBegin(TRIANGLE_STRIP);
        for p in pts {
            self.color(&top);
            self.vertex(p.x, p.y);
            self.color(&bottom);
            self.vertex(p.x, baseline);
        }
        glEnd();
    }

    pub fn diamond(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        self.polygon(&[pt(cx, cy - radius), pt(cx + radius, cy), pt(cx, cy + radius), pt(cx - radius, cy)], c);
    }

    /// An RGBA texture region drawn into `r` (dp); texture parameters are never modified.
    pub fn image(&mut self, texture: u32, r: Rect, u0: f32, v0: f32, u1: f32, v1: f32, tint: Color) {
        if texture == 0 {
            return;
        }
        glEnable(TEXTURE_2D);
        glBindTexture(TEXTURE_2D, texture);
        self.color(&tint);
        glBegin(QUADS);
        glTexCoord2f(u0, v0);
        self.vertex(r.x, r.y);
        glTexCoord2f(u1, v0);
        self.vertex(r.r(), r.y);
        glTexCoord2f(u1, v1);
        self.vertex(r.r(), r.b());
        glTexCoord2f(u0, v1);
        self.vertex(r.x, r.b());
        glEnd();
        glDisable(TEXTURE_2D);
    }

    /// The texture region mapped onto a disc.
    pub fn image_disc(
        &mut self,
        texture: u32,
        cx: f32,
        cy: f32,
        radius: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        tint: Color,
    ) {
        if texture == 0 || radius <= 0.0 {
            return;
        }
        let seg = clampi((radius * self.scale * 0.9) as i32 + 16, 16, 96);
        let (um, vm) = ((u0 + u1) * 0.5, (v0 + v1) * 0.5);
        let (uh, vh) = ((u1 - u0) * 0.5, (v1 - v0) * 0.5);
        glEnable(TEXTURE_2D);
        glBindTexture(TEXTURE_2D, texture);
        self.color(&tint);
        glBegin(TRIANGLE_FAN);
        glTexCoord2f(um, vm);
        self.vertex(cx, cy);
        for i in 0..=seg {
            let a = 6.283_185_3_f32 * i as f32 / seg as f32;
            let (ca, sa) = (a.cos(), a.sin());
            glTexCoord2f(um + ca * uh, vm + sa * vh);
            self.vertex(cx + ca * radius, cy + sa * radius);
        }
        glEnd();
        glDisable(TEXTURE_2D);
    }

    pub fn begin_glyphs(&mut self, texture: u32, c: Color) {
        glEnable(TEXTURE_2D);
        glBindTexture(TEXTURE_2D, texture);
        self.color(&c);
        glBegin(QUADS);
    }

    pub fn glyph(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, u0: f32, v0: f32, u1: f32, v1: f32) {
        let (ox, oy) = (self.ox * self.scale, self.oy * self.scale);
        glTexCoord2f(u0, v0);
        glVertex2f(x0 + ox, y0 + oy);
        glTexCoord2f(u1, v0);
        glVertex2f(x1 + ox, y0 + oy);
        glTexCoord2f(u1, v1);
        glVertex2f(x1 + ox, y1 + oy);
        glTexCoord2f(u0, v1);
        glVertex2f(x0 + ox, y1 + oy);
    }

    pub fn end_glyphs(&mut self) {
        glEnd();
        glDisable(TEXTURE_2D);
    }

    // ── Backdrop blur ────────────────────────────────────────────────────────────────────────

    fn ensure_blur_targets(&mut self) {
        if self.blur_tex[0] != 0 && self.blur_w == self.pixel_w && self.blur_h == self.pixel_h {
            return;
        }
        self.release_resources();
        self.blur_w = self.pixel_w;
        self.blur_h = self.pixel_h;
        self.blur_tex = gen_textures3();
        let sizes = [
            [self.pixel_w, self.pixel_h],
            [(self.pixel_w / 4).max(1), (self.pixel_h / 4).max(1)],
            [(self.pixel_w / 10).max(1), (self.pixel_h / 10).max(1)],
        ];
        for i in 0..3 {
            glBindTexture(TEXTURE_2D, self.blur_tex[i]);
            glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, LINEAR);
            glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, LINEAR);
            glTexParameteri(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP_TO_EDGE);
            glTexParameteri(TEXTURE_2D, TEXTURE_WRAP_T, CLAMP_TO_EDGE);
            tex_image_2d(RGB, sizes[i][0], sizes[i][1], RGB, None);
        }
    }

    /// Frosted backdrop: blurs what is already on screen, then tints it.
    pub fn backdrop(&mut self, amount: f32, blur_strength: f32, tint: Color) {
        let amount = clampf(amount, 0.0, 1.0);
        if amount <= 0.001 {
            return;
        }
        if blur_strength > 0.01 {
            self.ensure_blur_targets();
            let (w0, h0) = (self.pixel_w, self.pixel_h);
            let (w1, h1) = ((w0 / 4).max(1), (h0 / 4).max(1));
            let (w2, h2) = ((w0 / 10).max(1), (h0 / 10).max(1));
            glDisable(SCISSOR_TEST);
            let ph = self.pixel_h;
            let draw_into = |tex: u32, tex_w: i32, tex_h: i32, w: i32, h: i32, alpha: f32, off_u: f32, off_v: f32| {
                glEnable(TEXTURE_2D);
                glBindTexture(TEXTURE_2D, tex);
                glColor4f(1.0, 1.0, 1.0, alpha);
                let du = off_u / tex_w as f32;
                let dv = off_v / tex_h as f32;
                let y0 = (ph - h) as f32;
                glBegin(QUADS);
                glTexCoord2f(0.0 + du, 1.0 + dv);
                glVertex2f(0.0, y0);
                glTexCoord2f(1.0 + du, 1.0 + dv);
                glVertex2f(w as f32, y0);
                glTexCoord2f(1.0 + du, 0.0 + dv);
                glVertex2f(w as f32, ph as f32);
                glTexCoord2f(0.0 + du, 0.0 + dv);
                glVertex2f(0.0, ph as f32);
                glEnd();
                glDisable(TEXTURE_2D);
            };
            let taps = [[-0.75f32, -0.75], [0.75, -0.75], [-0.75, 0.75], [0.75, 0.75]];
            let bt = self.blur_tex;
            glBindTexture(TEXTURE_2D, bt[0]);
            glCopyTexSubImage2D(TEXTURE_2D, 0, 0, 0, 0, 0, w0, h0);
            for (i, t) in taps.iter().enumerate() {
                draw_into(bt[0], w0, h0, w1, h1, 1.0 / (i as f32 + 1.0), t[0] * 2.0, t[1] * 2.0);
            }
            glBindTexture(TEXTURE_2D, bt[1]);
            glCopyTexSubImage2D(TEXTURE_2D, 0, 0, 0, 0, 0, w1, h1);
            for (i, t) in taps.iter().enumerate() {
                draw_into(bt[1], w1, h1, w2, h2, 1.0 / (i as f32 + 1.0), t[0], t[1]);
            }
            glBindTexture(TEXTURE_2D, bt[2]);
            glCopyTexSubImage2D(TEXTURE_2D, 0, 0, 0, 0, 0, w2, h2);
            draw_into(bt[0], w0, h0, w0, h0, 1.0, 0.0, 0.0);
            let strength = clampf(blur_strength, 0.0, 1.0) * amount;
            for (i, t) in taps.iter().enumerate() {
                let a = (strength * 0.25) / maxf(1e-4, 1.0 - (3 - i as i32) as f32 * strength * 0.25);
                draw_into(bt[2], w2, h2, w0, h0, a, t[0] * 0.5, t[1] * 0.5);
            }
            self.apply_clip();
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

/// `glx::createTextureRGBA`: nearest filtering, clamped (pixel art such as generated faces).
pub fn create_texture_rgba(w: i32, h: i32, pixels: &[u8]) -> u32 {
    let tex = gen_texture();
    glBindTexture(TEXTURE_2D, tex);
    glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
    glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
    glTexParameteri(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP_TO_EDGE);
    glTexParameteri(TEXTURE_2D, TEXTURE_WRAP_T, CLAMP_TO_EDGE);
    glPixelStorei(UNPACK_ALIGNMENT, 1);
    tex_image_2d(RGBA, w, h, RGBA, Some(pixels));
    tex
}

/// `glx::createFramebuffer`: an RGBA texture attached to a new framebuffer, bound; 0 without FBOs.
pub fn create_framebuffer(w: i32, h: i32) -> (u32, u32) {
    ext_load();
    if !has_framebuffers() {
        return (0, 0);
    }
    let color_tex = gen_texture();
    glBindTexture(TEXTURE_2D, color_tex);
    glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, LINEAR);
    glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, LINEAR);
    tex_image_2d(RGBA, w, h, RGBA, None);
    let fbo = gen_framebuffer();
    bind_framebuffer(FRAMEBUFFER, fbo);
    framebuffer_texture_2d(FRAMEBUFFER, COLOR_ATTACHMENT0, TEXTURE_2D, color_tex, 0);
    (fbo, color_tex)
}

pub fn delete_framebuffer_and_texture(fbo: u32, color_tex: u32) {
    if fbo != 0 {
        delete_framebuffer(fbo);
    }
    if color_tex != 0 {
        delete_texture(color_tex);
    }
}
