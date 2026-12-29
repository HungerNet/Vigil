//! Draws recorded frames with modern OpenGL (3.2 and newer, also the core profile: Minecraft 1.17 and newer, where it does not
//! draw with Vulkan). The old commands of `gl1.rs` do not exist there, so it brings its own program.
//!
//! It draws inside another program's frame, so it saves all state it touches and gives it back, also when it is left by a panic.
//! It asks OpenGL for nothing that the context does not know: the game writes such errors to its log.

use crate::draw::{Backend, Command, Format, Frame, Texture, TextureId, TextureOp, Vertex, wider};
use crate::sys::modern::*;
use crate::sys::*;
use std::collections::HashMap;

const VERTEX: &std::ffi::CStr = c"#version 150 core
uniform vec2 size;
in vec2 pos;
in vec2 uv;
in vec4 color;
out vec2 at;
out vec4 tint;
void main() {
    gl_Position = vec4(2.0 * pos.x / size.x - 1.0, 1.0 - 2.0 * pos.y / size.y, 0.0, 1.0);
    at = uv;
    tint = color;
}";

/// `kind`: the colour alone, times one byte (how much of it is seen), or times a picture.
const FRAGMENT: &std::ffi::CStr = c"#version 150 core
uniform sampler2D image;
uniform int kind;
in vec2 at;
in vec4 tint;
out vec4 color;
void main() {
    vec4 t = kind == 0 ? vec4(1.0) : texture(image, at);
    color = tint * (kind == 1 ? vec4(1.0, 1.0, 1.0, t.r) : t);
}";

const NO_IMAGE: i32 = 0;
const BYTES: i32 = 1;
const PICTURE: i32 = 2;

#[derive(Debug, Default)]
pub struct Gl3 {
    /// The program and its `size` and `kind`. None before the first frame.
    program: Option<(u32, i32, i32)>,
    /// The driver refused the program: nothing is drawn.
    refused: bool,
    textures: HashMap<TextureId, (u32, Format)>,
    frame: Arrays,
    blur: Arrays,
    blur_tex: [u32; 3],
    blur_size: [i32; 2],
    /// For the game's own textures. The game keeps in sampler objects how they are read, and the textures say something else (smooth).
    sharp: u32,
}

/// Switches that would change what is drawn, with the version that brought them.
const OFF: [(i32, u32); 15] = [
    (30, DEPTH_TEST),
    (30, CULL_FACE),
    (30, STENCIL_TEST),
    (30, SCISSOR_TEST),
    (30, COLOR_LOGIC_OP),
    (30, POLYGON_OFFSET_FILL),
    (30, POLYGON_SMOOTH),
    (30, RASTERIZER_DISCARD),
    (30, FRAMEBUFFER_SRGB),
    (30, SAMPLE_ALPHA_TO_COVERAGE),
    (30, SAMPLE_ALPHA_TO_ONE),
    (30, SAMPLE_COVERAGE),
    (31, PRIMITIVE_RESTART),
    (32, SAMPLE_MASK),
    (43, PRIMITIVE_RESTART_FIXED_INDEX),
];
const UNPACK: [(u32, i32); 4] =
    [(UNPACK_ALIGNMENT, 1), (UNPACK_ROW_LENGTH, 0), (UNPACK_SKIP_ROWS, 0), (UNPACK_SKIP_PIXELS, 0)];

struct Saved {
    version: i32,
    /// Bit by bit as `OFF`, then the eight clip distances.
    on: u32,
    output: ColorOutput,
    polygon_mode: u32,
    depth_mask: bool,
    viewport: [i32; 4],
    scissor: [i32; 4],
    unpack: [i32; 4],
    clip: Option<[u32; 2]>,
    program: i32,
    draw_fbo: i32,
    read_fbo: i32,
    array_buf: i32,
    unpack_pbo: i32,
    active_tex: i32,
    /// Of texture unit 0, the only one used.
    texture: i32,
    sampler: i32,
}

impl Saved {
    /// Every switch looked at: its place in `on`.
    fn switches(version: i32) -> impl Iterator<Item = (u32, u32)> {
        let off = OFF.into_iter().enumerate().filter(move |(_, (since, _))| version >= *since);
        off.map(|(i, (_, cap))| (i as u32, cap)).chain((0..8).map(|i| (16 + i, CLIP_DISTANCE0 + i)))
    }

    fn save_and_set(frame: &Frame<'_>, version: i32) -> Saved {
        let active_tex = get_integer(ACTIVE_TEXTURE);
        active_texture(TEXTURE0);
        let saved = Saved {
            version,
            on: Saved::switches(version).filter(|&(_, cap)| is_enabled(cap)).fold(0, |on, (i, _)| on | 1 << i),
            output: ColorOutput::get(version),
            polygon_mode: polygon_mode(),
            depth_mask: get_integer(DEPTH_WRITEMASK) != 0,
            viewport: get_viewport(),
            scissor: get_scissor(),
            unpack: UNPACK.map(|(name, _)| get_integer(name)),
            clip: (version >= 45).then(clip_control),
            program: get_integer(CURRENT_PROGRAM),
            draw_fbo: get_integer(DRAW_FRAMEBUFFER_BINDING),
            read_fbo: get_integer(READ_FRAMEBUFFER_BINDING),
            array_buf: get_integer(ARRAY_BUFFER_BINDING),
            unpack_pbo: get_integer(PIXEL_UNPACK_BUFFER_BINDING),
            active_tex,
            texture: get_integer(TEXTURE_BINDING_2D),
            sampler: if version >= 33 { get_integer(SAMPLER_BINDING) } else { 0 },
        };
        for (_, cap) in Saved::switches(version) {
            glDisable(cap);
        }
        ColorOutput::TOOLKIT.set(version);
        glPolygonMode(FRONT_AND_BACK, FILL);
        glDepthMask(FALSE);
        if frame.to_window {
            bind_framebuffer(FRAMEBUFFER, 0);
        }
        glViewport(0, 0, frame.width, frame.height);
        bind_buffer(PIXEL_UNPACK_BUFFER, 0);
        for (name, v) in UNPACK {
            glPixelStorei(name, v);
        }
        if let Some([origin, depth]) = saved.clip
            && origin != LOWER_LEFT
        {
            set_clip_control([LOWER_LEFT, depth]);
        }
        if version >= 33 {
            bind_sampler(0, 0);
        }
        saved
    }
}

impl Drop for Saved {
    fn drop(&mut self) {
        glBindTexture(TEXTURE_2D, self.texture as u32);
        if self.version >= 33 {
            bind_sampler(0, self.sampler as u32);
        }
        active_texture(self.active_tex as u32);
        use_program(self.program);
        bind_buffer(ARRAY_BUFFER, self.array_buf as u32);
        bind_buffer(PIXEL_UNPACK_BUFFER, self.unpack_pbo as u32);
        bind_framebuffer(DRAW_FRAMEBUFFER, self.draw_fbo as u32);
        bind_framebuffer(READ_FRAMEBUFFER, self.read_fbo as u32);
        for ((name, _), v) in UNPACK.into_iter().zip(self.unpack) {
            glPixelStorei(name, v);
        }
        if let Some(clip) = self.clip.filter(|c| c[0] != LOWER_LEFT) {
            set_clip_control(clip);
        }
        let ([x, y, w, h], [sx, sy, sw, sh]) = (self.viewport, self.scissor);
        glViewport(x, y, w, h);
        glScissor(sx, sy, sw, sh);
        glDepthMask(u8::from(self.depth_mask));
        glPolygonMode(FRONT_AND_BACK, self.polygon_mode);
        self.output.set(self.version);
        for (i, cap) in Saved::switches(self.version) {
            if self.on & (1 << i) != 0 {
                glEnable(cap);
            } else {
                glDisable(cap);
            }
        }
    }
}

impl Backend for Gl3 {
    fn draw(&mut self, frame: &Frame<'_>) {
        if self.refused || !ext_load() {
            return;
        }
        let version = version();
        if self.program.is_none() {
            let made = (version >= 32).then(|| create_program(VERTEX, FRAGMENT)).flatten();
            self.program = made.map(|p| (p, uniform_location(p, c"size"), uniform_location(p, c"kind")));
        }
        let Some((program, size, kind_at)) = self.program else {
            self.refused = true;
            return;
        };
        let _saved = Saved::save_and_set(frame, version);
        if self.sharp == 0 && version >= 33 {
            self.sharp = sharp_sampler();
        }
        self.change_textures(frame.textures);
        use_program(program as i32); // `image` is texture unit 0 from the start.
        uniform_2f(size, frame.width as f32, frame.height as f32);
        let list = frame.list;
        let mut arrays = std::mem::take(&mut self.frame);
        with_arrays(&mut arrays, &list.vertices, &list.indices, |triangles| {
            let (mut clip, mut kind, mut sampler) = (None, -1, 0);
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
                        let (name, now) = match texture {
                            Texture::None => (0, NO_IMAGE),
                            Texture::Own(id) => match self.textures.get(&id) {
                                Some((name, Format::Alpha)) => (*name, BYTES),
                                Some((name, Format::Rgba)) => (*name, PICTURE),
                                None => (0, NO_IMAGE),
                            },
                            Texture::Host(name) => (name, PICTURE),
                        };
                        if name != 0 {
                            glBindTexture(TEXTURE_2D, name);
                            let wanted = if matches!(texture, Texture::Host(_)) { self.sharp } else { 0 };
                            if wanted != sampler {
                                sampler = wanted;
                                bind_sampler(0, sampler);
                            }
                        }
                        if now != kind {
                            kind = now;
                            uniform_1i(kind_at, kind);
                        }
                        triangles.draw(first, count);
                    }
                    Command::Blur { strength } => {
                        glDisable(SCISSOR_TEST);
                        clip = None;
                        kind = PICTURE;
                        uniform_1i(kind_at, kind);
                        if sampler != 0 {
                            sampler = 0;
                            bind_sampler(0, 0);
                        }
                        self.blur(frame, strength);
                    }
                }
            }
        });
        self.frame = arrays;
        // Hands the frame to the graphics card. Until then the driver keeps the vertices of every frame.
        glFlush();
        self.delete_textures(frame.textures);
    }

    fn release(&mut self, textures: &[TextureOp]) {
        self.delete_textures(textures);
        for (_, (name, _)) in self.textures.drain() {
            delete_texture(name);
        }
        self.release_blur();
        if self.sharp != 0 {
            delete_sampler(std::mem::take(&mut self.sharp));
        }
        delete_arrays(&mut self.frame);
        delete_arrays(&mut self.blur);
        if let Some((program, ..)) = self.program.take() {
            delete_program(program);
        }
    }
}

impl Gl3 {
    fn change_textures(&mut self, ops: &[TextureOp]) {
        for op in ops {
            match op {
                TextureOp::Create { id, w, h, format, pixels } => {
                    let name = gen_texture();
                    texture_like(name, NEAREST);
                    let (inside, given) = match format {
                        Format::Alpha => (R8, RED),
                        Format::Rgba => (RGBA8, RGBA),
                    };
                    tex_image_2d(inside, *w, *h, given, Some(pixels));
                    self.textures.insert(*id, (name, *format));
                }
                TextureOp::Update { id, x, y, w, h, pixels } => {
                    if let Some(&(name, _)) = self.textures.get(id) {
                        glBindTexture(TEXTURE_2D, name);
                        tex_sub_image_2d_bytes(*x, *y, *w, *h, RED, pixels);
                    }
                }
                TextureOp::Delete { .. } => {}
            }
        }
    }

    fn delete_textures(&mut self, ops: &[TextureOp]) {
        for op in ops {
            if let TextureOp::Delete { id } = op
                && let Some((name, _)) = self.textures.remove(id)
            {
                delete_texture(name);
            }
        }
    }

    fn release_blur(&mut self) {
        for t in std::mem::take(&mut self.blur_tex) {
            if t != 0 {
                delete_texture(t);
            }
        }
        self.blur_size = [0; 2];
    }

    /// As `gl1.rs` does it: copies the screen, draws it smaller twice (to a quarter, then a tenth, each four times beside itself)
    /// into the lower left corner, puts the copy back and lays the smallest one over it.
    fn blur(&mut self, frame: &Frame<'_>, strength: f32) {
        let (w0, h0) = (frame.width, frame.height);
        let (w1, h1) = ((w0 / 4).max(1), (h0 / 4).max(1));
        let (w2, h2) = ((w0 / 10).max(1), (h0 / 10).max(1));
        if self.blur_tex[0] == 0 || self.blur_size != [w0, h0] {
            self.release_blur();
            self.blur_size = [w0, h0];
            self.blur_tex = gen_textures3();
            for (tex, (w, h)) in self.blur_tex.into_iter().zip([(w0, h0), (w1, h1), (w2, h2)]) {
                texture_like(tex, LINEAR);
                tex_image_2d(RGB8, w, h, RGB, None);
            }
        }
        // The quads, four corners each, in the order they are drawn.
        let mut corners: Vec<Vertex> = Vec::with_capacity(29 * 4);
        let mut quad = |from: (i32, i32), to: (i32, i32), alpha: f32, off: [f32; 2]| {
            let (du, dv) = (off[0] / from.0 as f32, off[1] / from.1 as f32);
            let (w, y0, y1) = (to.0 as f32, (h0 - to.1) as f32, h0 as f32);
            for (pos, uv) in
                [([0.0, y0], [0.0, 1.0]), ([w, y0], [1.0, 1.0]), ([w, y1], [1.0, 0.0]), ([0.0, y1], [0.0, 0.0])]
            {
                corners.push(Vertex { pos, uv: [uv[0] + du, uv[1] + dv], color: [1.0, 1.0, 1.0, alpha] });
            }
        };
        let taps = [[-0.75f32, -0.75], [0.75, -0.75], [-0.75, 0.75], [0.75, 0.75]];
        for (i, t) in taps.iter().enumerate() {
            quad((w0, h0), (w1, h1), 1.0 / (i as f32 + 1.0), [t[0] * 2.0, t[1] * 2.0]);
        }
        for (i, t) in taps.iter().enumerate() {
            quad((w1, h1), (w2, h2), 1.0 / (i as f32 + 1.0), *t);
        }
        let again = wider(strength);
        for reach in &again {
            for (i, t) in taps.iter().enumerate() {
                quad((w2, h2), (w2, h2), 1.0 / (i as f32 + 1.0), t.map(|t| t * reach));
            }
        }
        let strength = strength.min(1.0);
        quad((w0, h0), (w0, h0), 1.0, [0.0; 2]);
        for (i, t) in taps.iter().enumerate() {
            let a = (strength * 0.25) / crate::cpp::maxf(1e-4, 1.0 - (3 - i as i32) as f32 * strength * 0.25);
            quad((w2, h2), (w0, h0), a, [t[0] * 0.5, t[1] * 0.5]);
        }
        let indices: Vec<u32> =
            (0..corners.len() as u32 / 4).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| q * 4 + i)).collect();
        let [whole, quarter, tenth] = self.blur_tex;
        with_arrays(&mut self.blur, &corners, &indices, |quads| {
            let copy = |tex: u32, w: i32, h: i32| {
                glBindTexture(TEXTURE_2D, tex);
                glCopyTexSubImage2D(TEXTURE_2D, 0, 0, 0, 0, 0, w, h);
            };
            copy(whole, w0, h0);
            quads.draw(0, 4 * 6);
            copy(quarter, w1, h1);
            quads.draw(4 * 6, 4 * 6);
            copy(tenth, w2, h2);
            for i in 0..again.len() {
                quads.draw((8 + i * 4) * 6, 4 * 6);
                copy(tenth, w2, h2);
            }
            let last = 8 + again.len() * 4;
            glBindTexture(TEXTURE_2D, whole);
            quads.draw(last * 6, 6);
            glBindTexture(TEXTURE_2D, tenth);
            quads.draw((last + 1) * 6, 4 * 6);
        });
    }
}

/// Binds a texture that does not repeat.
fn texture_like(name: u32, filter: i32) {
    glBindTexture(TEXTURE_2D, name);
    for (what, v) in [
        (TEXTURE_MIN_FILTER, filter),
        (TEXTURE_MAG_FILTER, filter),
        (TEXTURE_WRAP_S, CLAMP_TO_EDGE),
        (TEXTURE_WRAP_T, CLAMP_TO_EDGE),
    ] {
        glTexParameteri(TEXTURE_2D, what, v);
    }
}
