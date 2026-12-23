//! As `busy.rs`, in a context that has only the modern functions (docs/plans/DRAWING.md, D7). Vigil must also cause no OpenGL error
//! there: the game writes them to its log.

use super::{Game, glIsEnabled, ints, wglGetProcAddress};
use std::ffi::{CStr, c_char, c_void};
use vigil_ui::sys::{self, glDisable, glEnable, glGetError};

newer! {
    glActiveTexture: fn(u32);
    glUseProgram: fn(u32);
    glCreateProgram: fn() -> u32;
    glCreateShader: fn(u32) -> u32;
    glShaderSource: fn(u32, i32, *const *const c_char, *const i32);
    glCompileShader: fn(u32);
    glAttachShader: fn(u32, u32);
    glLinkProgram: fn(u32);
    glGenBuffers: fn(i32, *mut u32);
    glBindBuffer: fn(u32, u32);
    glBufferData: fn(u32, isize, *const c_void, u32);
    glGenVertexArrays: fn(i32, *mut u32);
    glBindVertexArray: fn(u32);
    glEnableVertexAttribArray: fn(u32);
    glVertexAttribPointer: fn(u32, i32, u32, u8, i32, *const c_void);
    glGetVertexAttribiv: fn(u32, u32, *mut i32);
    glBlendEquationSeparate: fn(u32, u32);
    glBlendFuncSeparate: fn(u32, u32, u32, u32);
    glBlendEquationSeparatei: fn(u32, u32, u32);
    glBlendFuncSeparatei: fn(u32, u32, u32, u32, u32);
    glColorMaski: fn(u32, u8, u8, u8, u8);
    glEnablei: fn(u32, u32);
    glDisablei: fn(u32, u32);
    glIsEnabledi: fn(u32, u32) -> u8;
    glGetBooleani_v: fn(u32, u32, *mut u8);
    glGetIntegeri_v: fn(u32, u32, *mut i32);
    glGenSamplers: fn(i32, *mut u32);
    glSamplerParameteri: fn(u32, u32, i32);
    glBindSampler: fn(u32, u32);
    glPrimitiveRestartIndex: fn(u32);
    glSampleMaski: fn(u32, u32);
    glClipControl: fn(u32, u32);
}

/// Name, value, the version that brought it.
const CAPS: &[(&str, u32, i32)] = &[
    ("DEPTH_TEST", 0x0B71, 30),
    ("CULL_FACE", 0x0B44, 30),
    ("STENCIL_TEST", 0x0B90, 30),
    ("SCISSOR_TEST", 0x0C11, 30),
    ("COLOR_LOGIC_OP", 0x0BF2, 30),
    ("POLYGON_OFFSET_FILL", 0x8037, 30),
    ("POLYGON_SMOOTH", 0x0B41, 30),
    ("RASTERIZER_DISCARD", 0x8C89, 30),
    ("FRAMEBUFFER_SRGB", 0x8DB9, 30),
    ("SAMPLE_ALPHA_TO_COVERAGE", 0x809E, 30),
    ("SAMPLE_ALPHA_TO_ONE", 0x809F, 30),
    ("SAMPLE_COVERAGE", 0x80A0, 30),
    ("CLIP_DISTANCE0", 0x3000, 30),
    ("CLIP_DISTANCE7", 0x3007, 30),
    ("PRIMITIVE_RESTART", 0x8F9D, 31),
    ("SAMPLE_MASK", 0x8E51, 32),
    ("PRIMITIVE_RESTART_FIXED_INDEX", 0x8D69, 43),
];

const INTS: &[(&str, u32, usize, i32)] = &[
    ("VIEWPORT", 0x0BA2, 4, 30),
    ("SCISSOR_BOX", 0x0C10, 4, 30),
    ("DEPTH_WRITEMASK", 0x0B72, 1, 30),
    ("DEPTH_FUNC", 0x0B74, 1, 30),
    ("POLYGON_MODE", 0x0B40, 1, 30),
    ("CULL_FACE_MODE", 0x0B45, 1, 30),
    ("STENCIL_FUNC", 0x0B92, 1, 30),
    ("LOGIC_OP_MODE", 0x0BF0, 1, 30),
    ("CURRENT_PROGRAM", 0x8B8D, 1, 30),
    ("DRAW_FRAMEBUFFER", 0x8CA6, 1, 30),
    ("READ_FRAMEBUFFER", 0x8CAA, 1, 30),
    ("ACTIVE_TEXTURE", 0x84E0, 1, 30),
    ("ARRAY_BUFFER", 0x8894, 1, 30),
    ("ELEMENT_ARRAY_BUFFER", 0x8895, 1, 30),
    ("PIXEL_UNPACK_BUFFER", 0x88EF, 1, 30),
    ("VERTEX_ARRAY_BINDING", 0x85B5, 1, 30),
    ("UNPACK_ALIGNMENT", 0x0CF5, 1, 30),
    ("UNPACK_ROW_LENGTH", 0x0CF2, 1, 30),
    ("UNPACK_SKIP_ROWS", 0x0CF3, 1, 30),
    ("UNPACK_SKIP_PIXELS", 0x0CF4, 1, 30),
    ("PRIMITIVE_RESTART_INDEX", 0x8F9E, 1, 31),
    ("CLIP_ORIGIN", 0x935C, 1, 45),
    ("CLIP_DEPTH_MODE", 0x935D, 1, 45),
];
/// Of each colour buffer.
const BLEND: &[(&str, u32)] = &[
    ("BLEND_SRC_RGB", 0x80C9),
    ("BLEND_DST_RGB", 0x80C8),
    ("BLEND_SRC_ALPHA", 0x80CB),
    ("BLEND_DST_ALPHA", 0x80CA),
    ("BLEND_EQUATION_RGB", 0x8009),
    ("BLEND_EQUATION_ALPHA", 0x883D),
];

static POINTS: [f32; 64] = [0.5; 64];

pub struct Busy {
    gl: Newer,
    version: i32,
    program: u32,
    vertex_array: u32,
    buffers: [u32; 3],
    texture: u32,
    sampler: u32,
    entered: Option<Vec<String>>,
    differences: Vec<String>,
}

impl Busy {
    pub fn new() -> Busy {
        let gl = Newer::load();
        let (mut vertex_array, mut buffers, mut sampler) = (0, [0; 3], 0);
        let version = sys::modern::version();
        // SAFETY: objects of our own, sources that outlive their calls, and pointers to as many names as asked for.
        let program = unsafe {
            let program = gl.glCreateProgram.expect("OpenGL 3.2")();
            for (kind, source) in [
                (0x8B31, c"#version 150 core\nin vec4 p;\nvoid main() { gl_Position = p; }"),
                (0x8B30, c"#version 150 core\nout vec4 c;\nvoid main() { c = vec4(1.0, 0.0, 0.0, 1.0); }"),
            ] {
                let source: &CStr = source;
                let s = gl.glCreateShader.expect("OpenGL 3.2")(kind);
                gl.glShaderSource.expect("OpenGL 3.2")(s, 1, &source.as_ptr(), std::ptr::null());
                gl.glCompileShader.expect("OpenGL 3.2")(s);
                gl.glAttachShader.expect("OpenGL 3.2")(program, s);
            }
            gl.glLinkProgram.expect("OpenGL 3.2")(program);
            gl.glGenBuffers.expect("OpenGL 3.2")(3, buffers.as_mut_ptr());
            gl.glGenVertexArrays.expect("OpenGL 3.2")(1, &mut vertex_array);
            if version >= 33 {
                gl.glGenSamplers.expect("OpenGL 3.3")(1, &mut sampler);
                gl.glSamplerParameteri.expect("OpenGL 3.3")(sampler, sys::TEXTURE_MAG_FILTER, sys::LINEAR);
                gl.glSamplerParameteri.expect("OpenGL 3.3")(sampler, sys::TEXTURE_MIN_FILTER, 0x2700);
            }
            program
        };
        let texture =
            vigil_ui::gl1::create_texture_rgba(2, 2, &[0, 255, 0, 128, 0, 0, 0, 0, 9, 9, 9, 9, 255, 0, 255, 255]);
        while glGetError() != 0 {}
        Busy { gl, version, program, vertex_array, buffers, texture, sampler, entered: None, differences: Vec::new() }
    }

    /// The first two colour buffers are written each in its own way.
    fn outputs(&self, busy: bool) {
        let gl = self.gl;
        // SAFETY: values.
        unsafe {
            if busy {
                gl.glColorMaski.expect("OpenGL 3.2")(0, 1, 0, 1, 0);
                gl.glColorMaski.expect("OpenGL 3.2")(1, 0, 1, 0, 1);
                gl.glDisablei.expect("OpenGL 3.2")(0x0BE2, 0);
                gl.glEnablei.expect("OpenGL 3.2")(0x0BE2, 1);
                gl.glBlendFuncSeparate.expect("OpenGL 3.2")(1, 0x0300, 0, 1);
                gl.glBlendEquationSeparate.expect("OpenGL 3.2")(0x800B, 0x8007); // reverse subtract, minimum
                if self.version >= 40 {
                    gl.glBlendFuncSeparatei.expect("OpenGL 4.0")(1, 0x0306, 0, 1, 1);
                    gl.glBlendEquationSeparatei.expect("OpenGL 4.0")(1, 0x8008, 0x800A);
                }
            } else {
                sys::glColorMask(1, 1, 1, 1);
                glDisable(sys::BLEND);
                sys::glBlendFunc(1, 0);
                gl.glBlendEquationSeparate.expect("OpenGL 3.2")(0x8006, 0x8006);
            }
        }
    }

    fn state(&self) -> Vec<String> {
        let gl = self.gl;
        let has = |since: i32| self.version >= since;
        let mut out: Vec<String> = Vec::new();
        out.extend(CAPS.iter().filter(|c| has(c.2)).map(|(n, c, _)| format!("{n} {}", glIsEnabled(*c))));
        out.extend(INTS.iter().filter(|c| has(c.3)).map(|&(n, id, k, _)| format!("{n} {:?}", ints(id, k))));
        let active = ints(0x84E0, 1)[0] as u32;
        // SAFETY: values, and pointers to variables as large as the value asked for.
        unsafe {
            for i in 0..2 {
                let mut mask = [0u8; 4];
                gl.glGetBooleani_v.expect("OpenGL 3.2")(0x0C23, i, mask.as_mut_ptr());
                out.push(format!("output {i} COLOR_WRITEMASK {mask:?}"));
                out.push(format!("output {i} BLEND {}", gl.glIsEnabledi.expect("OpenGL 3.2")(0x0BE2, i)));
                for &(n, id) in BLEND {
                    let mut v = 0;
                    if has(40) {
                        gl.glGetIntegeri_v.expect("OpenGL 3.2")(id, i, &mut v);
                    } else {
                        v = ints(id, 1)[0];
                    }
                    out.push(format!("output {i} {n} {v}"));
                }
            }
            for unit in 0..4u32 {
                gl.glActiveTexture.expect("OpenGL 3.2")(0x84C0 + unit);
                out.push(format!("unit {unit} TEXTURE_BINDING_2D {:?}", ints(0x8069, 1)));
                if has(33) {
                    out.push(format!("unit {unit} SAMPLER_BINDING {:?}", ints(0x8919, 1)));
                }
            }
            gl.glActiveTexture.expect("OpenGL 3.2")(active);
            for i in 0..16u32 {
                let mut v = [0i32; 4];
                for (k, name) in [0x8622, 0x8623, 0x8624, 0x889F].into_iter().enumerate() {
                    gl.glGetVertexAttribiv.expect("OpenGL 3.2")(i, name, &mut v[k]);
                }
                out.push(format!("array {i} on, size, stride, buffer {v:?}"));
            }
        }
        out
    }
}

impl Game for Busy {
    fn enter(&mut self) {
        let gl = self.gl;
        // SAFETY: values, names of objects made in `new`, `POINTS` (static), and offsets into bound buffers.
        unsafe {
            gl.glBindVertexArray.expect("OpenGL 3.2")(self.vertex_array);
            for (target, b) in [(0x8892u32, self.buffers[0]), (0x8893, self.buffers[1]), (0x88EC, self.buffers[2])] {
                gl.glBindBuffer.expect("OpenGL 3.2")(target, b);
                gl.glBufferData.expect("OpenGL 3.2")(target, 256, POINTS.as_ptr().cast(), 0x88E4);
            }
            for i in [0, 2, 3, 8] {
                gl.glVertexAttribPointer.expect("OpenGL 3.2")(i, 4, 0x1406, 0, 0, std::ptr::null());
                gl.glEnableVertexAttribArray.expect("OpenGL 3.2")(i);
            }
            for unit in 0..4u32 {
                gl.glActiveTexture.expect("OpenGL 3.2")(0x84C0 + unit);
                sys::glBindTexture(sys::TEXTURE_2D, self.texture);
                if self.version >= 33 {
                    gl.glBindSampler.expect("OpenGL 3.3")(unit, self.sampler);
                }
            }
            gl.glActiveTexture.expect("OpenGL 3.2")(0x84C2);
            gl.glUseProgram.expect("OpenGL 3.2")(self.program);
            gl.glPrimitiveRestartIndex.expect("OpenGL 3.2")(1);
            gl.glSampleMaski.expect("OpenGL 3.2")(0, 0);
            if self.version >= 45 {
                gl.glClipControl.expect("OpenGL 4.5")(0x8CA2, 0x935F); // the upper left corner, depth from 0 to 1
            }
        }
        for (_, c, _) in CAPS.iter().filter(|c| self.version >= c.2) {
            glEnable(*c);
        }
        self.outputs(true);
        super::glStencilFunc(0x0200, 3, 0xFF); // never
        super::glDepthFunc(0x0200);
        super::glDepthRange(0.25, 0.5);
        super::glLogicOp(0x150A); // GL_INVERT
        super::glPolygonOffset(2.0, 3.0);
        super::glCullFace(0x0408); // front and back
        sys::glPolygonMode(0x0408, 0x1B01); // lines
        sys::glDepthMask(1);
        sys::glViewport(3, 4, 5, 6);
        sys::glScissor(1, 2, 3, 4);
        for (name, v) in [(0x0CF5, 8), (0x0CF2, 7), (0x0CF3, 2), (0x0CF4, 1)] {
            sys::glPixelStorei(name, v);
        }
        let error = glGetError();
        assert_eq!(error, 0, "the test itself caused an OpenGL error");
        self.entered = Some(self.state());
    }

    fn leave(&mut self) {
        let Some(before) = self.entered.take() else { return };
        let error = glGetError();
        if error != 0 {
            self.differences.push(format!("OpenGL error {error:#x}"));
        }
        for (b, a) in before.iter().zip(self.state()) {
            if *b != a {
                self.differences.push(format!("before {b} | after {a}"));
            }
        }
        for (_, c, _) in CAPS.iter().filter(|c| self.version >= c.2) {
            glDisable(*c);
        }
        self.outputs(false);
        sys::glPolygonMode(0x0408, 0x1B02);
        for (name, v) in [(0x0CF5, 4), (0x0CF2, 0), (0x0CF3, 0), (0x0CF4, 0)] {
            sys::glPixelStorei(name, v);
        }
        // SAFETY: values and the name 0, which unbinds.
        unsafe {
            if self.version >= 45 {
                self.gl.glClipControl.expect("OpenGL 4.5")(0x8CA1, 0x935E);
            }
            for unit in (0..4u32).rev() {
                self.gl.glActiveTexture.expect("OpenGL 3.2")(0x84C0 + unit);
                sys::glBindTexture(sys::TEXTURE_2D, 0);
                if self.version >= 33 {
                    self.gl.glBindSampler.expect("OpenGL 3.3")(unit, 0);
                }
            }
            self.gl.glUseProgram.expect("OpenGL 3.2")(0);
            self.gl.glBindVertexArray.expect("OpenGL 3.2")(0);
            self.gl.glBindBuffer.expect("OpenGL 3.2")(0x8892, 0);
            self.gl.glBindBuffer.expect("OpenGL 3.2")(0x88EC, 0);
        }
        while glGetError() != 0 {}
    }

    fn differences(&self) -> &[String] {
        &self.differences
    }
}
