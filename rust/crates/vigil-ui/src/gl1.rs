//! Draws recorded frames with old OpenGL (the compatibility profile: Minecraft 1.8.9, the launcher, the previews).
//!
//! It draws inside another program's frame, so it saves all state it touches and gives it back, also when it is left by a panic.

use crate::draw::{Backend, Command, Format, Frame, Texture, TextureId, TextureOp, wider};
use crate::sys::*;
use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct Gl1 {
    textures: HashMap<TextureId, u32>,
    /// The frame's vertices and indices.
    buffers: FrameBuffers,
    blur_tex: [u32; 3],
    blur_w: i32,
    blur_h: i32,
}

/// The state that `glPushAttrib` and `glPushClientAttrib` do not cover, or not with every driver.
struct Saved {
    program: i32,
    draw_fbo: i32,
    read_fbo: i32,
    active_tex: i32,
    unpack_pbo: i32,
    array_buf: i32,
    vertex_array: i32,
    /// The index buffer of the vertex array 0.
    element_buf: i32,
    /// The generic vertex arrays that were on in the vertex array 0. The old kind of drawing must not read them: some drivers
    /// take them in place of the position, colour and texture position.
    attribs: u32,
    /// Of texture unit 0, the only one used.
    sampler: i32,
    /// Those of `NEWER_CAPS` that were on.
    caps: u32,
}

/// Newer than `glPushAttrib`: not every driver keeps them there.
const NEWER_CAPS: [u32; 4] = [PRIMITIVE_RESTART, RASTERIZER_DISCARD, FRAMEBUFFER_SRGB, SAMPLE_ALPHA_TO_COVERAGE];

impl Saved {
    fn save_and_set(frame: &Frame<'_>) -> Saved {
        glPushAttrib(ALL_ATTRIB_BITS);
        glPushClientAttrib(CLIENT_ALL_ATTRIB_BITS);
        let vertex_array = get_integer(VERTEX_ARRAY_BINDING);
        bind_vertex_array(0);
        let mut attribs = 0u32;
        for i in 0..vertex_attribs() {
            if vertex_attrib_enabled(i) {
                attribs |= 1 << i;
                enable_vertex_attrib(i, false);
            }
        }
        let saved = Saved {
            program: get_integer(CURRENT_PROGRAM),
            draw_fbo: get_integer(DRAW_FRAMEBUFFER_BINDING),
            read_fbo: get_integer(READ_FRAMEBUFFER_BINDING),
            active_tex: get_integer(ACTIVE_TEXTURE),
            unpack_pbo: get_integer(PIXEL_UNPACK_BUFFER_BINDING),
            array_buf: get_integer(ARRAY_BUFFER_BINDING),
            vertex_array,
            element_buf: get_integer(ELEMENT_ARRAY_BUFFER_BINDING),
            attribs,
            caps: (0..4).filter(|&i| get_integer(NEWER_CAPS[i]) != 0).fold(0, |on, i| on | 1 << i),
            sampler: {
                active_texture(TEXTURE0);
                get_integer(SAMPLER_BINDING)
            },
        };
        while glGetError() != NO_ERROR {}

        use_program(0);
        if frame.to_window {
            bind_framebuffer(FRAMEBUFFER, 0);
        }
        bind_buffer(PIXEL_UNPACK_BUFFER, 0);
        bind_buffer(ARRAY_BUFFER, 0);
        bind_buffer(ELEMENT_ARRAY_BUFFER, 0);
        for unit in (0..=3u32).rev() {
            active_texture(TEXTURE0 + unit);
            for cap in [TEXTURE_2D, TEXTURE_3D, TEXTURE_CUBE_MAP, TEXTURE_GEN_S, TEXTURE_GEN_T] {
                glDisable(cap);
            }
            glMatrixMode(TEXTURE);
            glPushMatrix();
            glLoadIdentity();
            client_active_texture(TEXTURE0 + unit);
            glDisableClientState(TEXTURE_COORD_ARRAY);
        }
        for array in [VERTEX_ARRAY, NORMAL_ARRAY, COLOR_ARRAY, INDEX_ARRAY, EDGE_FLAG_ARRAY] {
            glDisableClientState(array);
        }
        glMatrixMode(PROJECTION);
        glPushMatrix();
        glLoadIdentity();
        glOrtho(0.0, f64::from(frame.width), f64::from(frame.height), 0.0, -1.0, 1.0);
        glMatrixMode(MODELVIEW);
        glPushMatrix();
        glLoadIdentity();

        glViewport(0, 0, frame.width, frame.height);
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
            LINE_SMOOTH,
            POLYGON_SMOOTH,
            COLOR_MATERIAL,
            COLOR_SUM,
            POLYGON_STIPPLE,
            PRIMITIVE_RESTART,
            RASTERIZER_DISCARD,
            FRAMEBUFFER_SRGB,
            SAMPLE_ALPHA_TO_COVERAGE,
        ] {
            glDisable(cap);
        }
        for i in 0..6 {
            glDisable(CLIP_PLANE0 + i);
        }
        bind_sampler(0, 0);
        glDepthMask(FALSE);
        glColorMask(TRUE, TRUE, TRUE, TRUE);
        glShadeModel(SMOOTH);
        glPolygonMode(FRONT_AND_BACK, FILL);
        glEnable(BLEND);
        glBlendFunc(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
        blend_equation(FUNC_ADD);
        glPixelStorei(UNPACK_ALIGNMENT, 1);
        glPixelStorei(UNPACK_ROW_LENGTH, 0);
        glPixelStorei(UNPACK_SKIP_ROWS, 0);
        glPixelStorei(UNPACK_SKIP_PIXELS, 0);
        glTexEnvi(TEXTURE_ENV, TEXTURE_ENV_MODE, MODULATE as i32);
        saved
    }
}

impl Drop for Saved {
    fn drop(&mut self) {
        // A panic between glBegin and glEnd; elsewhere it sets an error, which is read below.
        glEnd();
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
        bind_sampler(0, self.sampler as u32);
        active_texture(if self.active_tex != 0 { self.active_tex as u32 } else { TEXTURE0 });
        bind_buffer(ELEMENT_ARRAY_BUFFER, self.element_buf as u32);
        for i in 0..32 {
            if self.attribs & (1 << i) != 0 {
                enable_vertex_attrib(i, true);
            }
        }
        bind_vertex_array(self.vertex_array as u32);
        bind_buffer(ARRAY_BUFFER, self.array_buf as u32);
        bind_buffer(PIXEL_UNPACK_BUFFER, self.unpack_pbo as u32);
        bind_framebuffer(DRAW_FRAMEBUFFER, self.draw_fbo as u32);
        bind_framebuffer(READ_FRAMEBUFFER, self.read_fbo as u32);
        use_program(self.program);
        glPopClientAttrib();
        glPopAttrib();
        for (i, cap) in NEWER_CAPS.into_iter().enumerate() {
            if self.caps & (1 << i) != 0 {
                glEnable(cap);
            }
        }
        while glGetError() != NO_ERROR {}
    }
}

impl Backend for Gl1 {
    fn draw(&mut self, frame: &Frame<'_>) {
        if !ext_load() {
            return;
        }
        let _saved = Saved::save_and_set(frame);
        self.change_textures(frame.textures);
        let list = frame.list;
        let mut buffers = std::mem::take(&mut self.buffers);
        with_triangles(&mut buffers, &list.vertices, &list.indices, |triangles| {
            let mut clip = None;
            for c in &list.commands {
                match *c {
                    Command::Draw { texture, clip: c, first, count } => {
                        if c != clip {
                            clip = c;
                            if let Some(c) = c {
                                glEnable(SCISSOR_TEST);
                                glScissor(c.x, frame.height - c.y - c.h, c.w, c.h);
                            } else {
                                glDisable(SCISSOR_TEST);
                            }
                        }
                        let name = match texture {
                            Texture::None => None,
                            Texture::Own(id) => self.textures.get(&id).copied(),
                            Texture::Host(name) => Some(name),
                        };
                        if let Some(name) = name {
                            glEnable(TEXTURE_2D);
                            glBindTexture(TEXTURE_2D, name);
                        } else {
                            glDisable(TEXTURE_2D);
                        }
                        triangles.draw(first, count);
                    }
                    Command::Blur { strength } => {
                        glDisable(SCISSOR_TEST);
                        clip = None;
                        self.blur(frame, strength);
                    }
                }
            }
        });
        self.buffers = buffers;
        // Hands the frame to the graphics card. Until then the driver keeps the vertices of every frame.
        glFlush();
        self.delete_textures(frame.textures);
    }

    fn release(&mut self, textures: &[TextureOp]) {
        self.delete_textures(textures);
        for (_, name) in self.textures.drain() {
            delete_texture(name);
        }
        self.release_blur();
        delete_buffers(&mut self.buffers);
    }
}

impl Gl1 {
    fn change_textures(&mut self, ops: &[TextureOp]) {
        for op in ops {
            match op {
                TextureOp::Create { id, w, h, format, pixels } => {
                    let name = gen_texture();
                    glBindTexture(TEXTURE_2D, name);
                    glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
                    glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
                    glTexParameteri(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP_TO_EDGE);
                    glTexParameteri(TEXTURE_2D, TEXTURE_WRAP_T, CLAMP_TO_EDGE);
                    let format = match format {
                        Format::Alpha => ALPHA,
                        Format::Rgba => RGBA,
                    };
                    tex_image_2d(format, *w, *h, format, Some(pixels));
                    self.textures.insert(*id, name);
                }
                TextureOp::Update { id, x, y, w, h, pixels } => {
                    if let Some(&name) = self.textures.get(id) {
                        glBindTexture(TEXTURE_2D, name);
                        tex_sub_image_2d_bytes(*x, *y, *w, *h, ALPHA, pixels);
                    }
                }
                TextureOp::Delete { .. } => {}
            }
        }
    }

    fn delete_textures(&mut self, ops: &[TextureOp]) {
        for op in ops {
            if let TextureOp::Delete { id } = op
                && let Some(name) = self.textures.remove(id)
            {
                delete_texture(name);
            }
        }
    }

    fn release_blur(&mut self) {
        for t in &mut self.blur_tex {
            if *t != 0 {
                delete_texture(*t);
            }
            *t = 0;
        }
        self.blur_w = 0;
        self.blur_h = 0;
    }

    fn ensure_blur_targets(&mut self, sizes: [[i32; 2]; 3]) {
        let [w, h] = sizes[0];
        if self.blur_tex[0] != 0 && self.blur_w == w && self.blur_h == h {
            return;
        }
        self.release_blur();
        self.blur_w = w;
        self.blur_h = h;
        self.blur_tex = gen_textures3();
        for i in 0..3 {
            glBindTexture(TEXTURE_2D, self.blur_tex[i]);
            glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, LINEAR);
            glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, LINEAR);
            glTexParameteri(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP_TO_EDGE);
            glTexParameteri(TEXTURE_2D, TEXTURE_WRAP_T, CLAMP_TO_EDGE);
            tex_image_2d(RGB, sizes[i][0], sizes[i][1], RGB, None);
        }
    }

    /// Copies the screen, draws it smaller twice (to a quarter, then a tenth, each four times beside itself) into the lower left
    /// corner, puts the copy back and lays the smallest one over it. A stronger blur first draws the smallest one over itself.
    fn blur(&mut self, frame: &Frame<'_>, strength: f32) {
        let (w0, h0) = (frame.width, frame.height);
        let (w1, h1) = ((w0 / 4).max(1), (h0 / 4).max(1));
        let (w2, h2) = ((w0 / 10).max(1), (h0 / 10).max(1));
        self.ensure_blur_targets([[w0, h0], [w1, h1], [w2, h2]]);
        let draw_into = |tex: u32, tex_w: i32, tex_h: i32, w: i32, h: i32, alpha: f32, off_u: f32, off_v: f32| {
            glEnable(TEXTURE_2D);
            glBindTexture(TEXTURE_2D, tex);
            glColor4f(1.0, 1.0, 1.0, alpha);
            let du = off_u / tex_w as f32;
            let dv = off_v / tex_h as f32;
            let y0 = (h0 - h) as f32;
            glBegin(QUADS);
            glTexCoord2f(0.0 + du, 1.0 + dv);
            glVertex2f(0.0, y0);
            glTexCoord2f(1.0 + du, 1.0 + dv);
            glVertex2f(w as f32, y0);
            glTexCoord2f(1.0 + du, 0.0 + dv);
            glVertex2f(w as f32, h0 as f32);
            glTexCoord2f(0.0 + du, 0.0 + dv);
            glVertex2f(0.0, h0 as f32);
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
        for reach in wider(strength) {
            for (i, t) in taps.iter().enumerate() {
                draw_into(bt[2], w2, h2, w2, h2, 1.0 / (i as f32 + 1.0), t[0] * reach, t[1] * reach);
            }
            glBindTexture(TEXTURE_2D, bt[2]);
            glCopyTexSubImage2D(TEXTURE_2D, 0, 0, 0, 0, 0, w2, h2);
        }
        let strength = strength.min(1.0);
        draw_into(bt[0], w0, h0, w0, h0, 1.0, 0.0, 0.0);
        for (i, t) in taps.iter().enumerate() {
            let a = (strength * 0.25) / crate::cpp::maxf(1e-4, 1.0 - (3 - i as i32) as f32 * strength * 0.25);
            draw_into(bt[2], w2, h2, w0, h0, a, t[0] * 0.5, t[1] * 0.5);
        }
    }
}

/// `glx::createTextureRGBA`: a texture of the program drawn into, as a preview needs one. The game reads its own without smoothing; with modern
/// OpenGL only a sampler object says so, and the texture itself says the opposite.
/// (Only the previews make one, and they need Windows, as `sys::modern` does.)
#[cfg(windows)]
pub fn create_texture_rgba(w: i32, h: i32, pixels: &[u8]) -> u32 {
    let filter = if modern::core_profile() && modern::version() >= 33 { LINEAR } else { NEAREST };
    let tex = gen_texture();
    glBindTexture(TEXTURE_2D, tex);
    glTexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, filter);
    glTexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, filter);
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
