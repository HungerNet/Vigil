//! `--busy` (docs/plans/DRAWING.md, D2): every frame is drawn while OpenGL is as a game may leave it, with everything on that could
//! change what Vigil draws. The frame must look the same as ever, and every value must be the same after it.
#![allow(unsafe_code)]
#![allow(non_snake_case)]

use std::ffi::{CStr, c_char, c_void};
use vigil_ui::sys::{self, glDisable, glEnable, glGetError, glLoadIdentity, glMatrixMode, glPopMatrix, glPushMatrix};

// SAFETY: the documented opengl32.dll exports with their C signatures; the `safe` ones take only values.
#[link(name = "opengl32")]
unsafe extern "system" {
    safe fn glIsEnabled(cap: u32) -> u8;
    safe fn glAlphaFunc(f: u32, r: f32);
    safe fn glStencilFunc(f: u32, r: i32, mask: u32);
    safe fn glLogicOp(op: u32);
    safe fn glPolygonOffset(f: f32, u: f32);
    safe fn glDepthFunc(f: u32);
    safe fn glDepthRange(n: f64, f: f64);
    safe fn glCullFace(f: u32);
    safe fn glNormal3f(x: f32, y: f32, z: f32);
    fn glGetFloatv(name: u32, out: *mut f32);
    fn glGetIntegerv(name: u32, out: *mut i32);
    fn glGetPointerv(name: u32, out: *mut *mut c_void);
    fn glGetTexEnviv(target: u32, name: u32, out: *mut i32);
    fn glVertexPointer(size: i32, ty: u32, stride: i32, data: *const c_void);
    fn glColorPointer(size: i32, ty: u32, stride: i32, data: *const c_void);
    fn wglGetProcAddress(name: *const c_char) -> *const c_void;
}

/// Declares the newer functions the check needs and how they are looked up.
macro_rules! newer {
    ($($name:ident: fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        #[derive(Clone, Copy)]
        struct Newer { $($name: Option<unsafe extern "system" fn($($t),*) $(-> $r)?>,)* }
        impl Newer {
            fn load() -> Newer {
                // SAFETY: a NUL-terminated name each; a pointer that is not null is the named function, whose documented
                // signature is the one declared below. `Option` of a function pointer is null for None.
                unsafe { Newer { $($name: std::mem::transmute::<*const c_void, Option<unsafe extern "system" fn($($t),*) $(-> $r)?>>(
                    wglGetProcAddress(concat!(stringify!($name), "\0").as_ptr().cast())),)* } }
            }
        }
    };
}

#[path = "busy_core.rs"]
pub mod core;

/// The game's side of a frame.
pub trait Game {
    fn enter(&mut self);
    /// Notes what the frame changed, and makes OpenGL clean again.
    fn leave(&mut self);
    fn differences(&self) -> &[String];
}

newer! {
    glActiveTexture: fn(u32);
    glClientActiveTexture: fn(u32);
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
    glDisableVertexAttribArray: fn(u32);
    glVertexAttribPointer: fn(u32, i32, u32, u8, i32, *const c_void);
    glGetVertexAttribiv: fn(u32, u32, *mut i32);
    glBlendEquation: fn(u32);
    glGenSamplers: fn(i32, *mut u32);
    glSamplerParameteri: fn(u32, u32, i32);
    glBindSampler: fn(u32, u32);
    glPrimitiveRestartIndex: fn(u32);
}

const CAPS: &[(&str, u32)] = &[
    ("DEPTH_TEST", 0x0B71),
    ("CULL_FACE", 0x0B44),
    ("LIGHTING", 0x0B50),
    ("LIGHT0", 0x4000),
    ("FOG", 0x0B60),
    ("ALPHA_TEST", 0x0BC0),
    ("STENCIL_TEST", 0x0B90),
    ("SCISSOR_TEST", 0x0C11),
    ("COLOR_LOGIC_OP", 0x0BF2),
    ("POLYGON_OFFSET_FILL", 0x8037),
    ("LINE_SMOOTH", 0x0B20),
    ("POLYGON_SMOOTH", 0x0B41),
    ("COLOR_MATERIAL", 0x0B57),
    ("NORMALIZE", 0x0BA1),
    ("COLOR_SUM", 0x8458),
    ("POLYGON_STIPPLE", 0x0B42),
    ("CLIP_PLANE0", 0x3000),
    ("CLIP_PLANE5", 0x3005),
    ("PRIMITIVE_RESTART", 0x8F9D),
    ("RASTERIZER_DISCARD", 0x8C89),
    ("FRAMEBUFFER_SRGB", 0x8DB9),
    ("SAMPLE_ALPHA_TO_COVERAGE", 0x809E),
];
/// On in each texture unit.
const UNIT_CAPS: &[(&str, u32)] = &[
    ("TEXTURE_2D", 0x0DE1),
    ("TEXTURE_3D", 0x806F),
    ("TEXTURE_CUBE_MAP", 0x8513),
    ("TEXTURE_GEN_S", 0x0C60),
    ("TEXTURE_GEN_T", 0x0C61),
];
const CLIENT_ARRAYS: &[(&str, u32)] =
    &[("VERTEX_ARRAY", 0x8074), ("NORMAL_ARRAY", 0x8075), ("COLOR_ARRAY", 0x8076), ("EDGE_FLAG_ARRAY", 0x8079)];
const TEXTURE_COORD_ARRAY: u32 = 0x8078;

const FLOATS: &[(&str, u32, usize)] = &[
    ("CURRENT_COLOR", 0x0B00, 4),
    ("CURRENT_NORMAL", 0x0B02, 3),
    ("MODELVIEW_MATRIX", 0x0BA6, 16),
    ("PROJECTION_MATRIX", 0x0BA7, 16),
    ("DEPTH_RANGE", 0x0B70, 2),
    ("LINE_WIDTH", 0x0B21, 1),
    ("ALPHA_TEST_REF", 0x0BC2, 1),
    ("POLYGON_OFFSET_FACTOR", 0x8038, 1),
];
const INTS: &[(&str, u32, usize)] = &[
    ("VIEWPORT", 0x0BA2, 4),
    ("SCISSOR_BOX", 0x0C10, 4),
    ("COLOR_WRITEMASK", 0x0C23, 4),
    ("DEPTH_WRITEMASK", 0x0B72, 1),
    ("DEPTH_FUNC", 0x0B74, 1),
    ("SHADE_MODEL", 0x0B54, 1),
    ("POLYGON_MODE", 0x0B40, 2),
    ("CULL_FACE_MODE", 0x0B45, 1),
    ("BLEND", 0x0BE2, 1),
    ("BLEND_SRC", 0x0BE1, 1),
    ("BLEND_DST", 0x0BE0, 1),
    ("BLEND_EQUATION", 0x8009, 1),
    ("ALPHA_TEST_FUNC", 0x0BC1, 1),
    ("STENCIL_FUNC", 0x0B92, 1),
    ("LOGIC_OP_MODE", 0x0BF0, 1),
    ("MATRIX_MODE", 0x0BA0, 1),
    ("MODELVIEW_STACK_DEPTH", 0x0BA3, 1),
    ("PROJECTION_STACK_DEPTH", 0x0BA4, 1),
    ("ATTRIB_STACK_DEPTH", 0x0BB0, 1),
    ("CLIENT_ATTRIB_STACK_DEPTH", 0x0BB1, 1),
    ("CURRENT_PROGRAM", 0x8B8D, 1),
    ("DRAW_FRAMEBUFFER", 0x8CA6, 1),
    ("READ_FRAMEBUFFER", 0x8CAA, 1),
    ("ACTIVE_TEXTURE", 0x84E0, 1),
    ("CLIENT_ACTIVE_TEXTURE", 0x84E1, 1),
    ("ARRAY_BUFFER", 0x8894, 1),
    ("ELEMENT_ARRAY_BUFFER", 0x8895, 1),
    ("PIXEL_UNPACK_BUFFER", 0x88EF, 1),
    ("VERTEX_ARRAY_BINDING", 0x85B5, 1),
    ("UNPACK_ALIGNMENT", 0x0CF5, 1),
    ("UNPACK_ROW_LENGTH", 0x0CF2, 1),
    ("UNPACK_SKIP_ROWS", 0x0CF3, 1),
    ("UNPACK_SKIP_PIXELS", 0x0CF4, 1),
    ("PRIMITIVE_RESTART_INDEX", 0x8F9E, 1),
];

fn ints(name: u32, n: usize) -> Vec<i32> {
    let mut v = [0i32; 16];
    // SAFETY: no value asked for has more than 16 parts.
    unsafe { glGetIntegerv(name, v.as_mut_ptr()) };
    v[..n].to_vec()
}

fn floats(name: u32, n: usize) -> Vec<f32> {
    let mut v = [0f32; 16];
    // SAFETY: as in `ints`.
    unsafe { glGetFloatv(name, v.as_mut_ptr()) };
    v[..n].to_vec()
}

#[derive(Debug)]
struct Objects {
    program: u32,
    vertex_array: u32,
    buffers: [u32; 3],
    texture: u32,
    sampler: u32,
}

/// A game that draws with the old functions (1.8.9).
pub struct Busy {
    gl: Newer,
    objects: Objects,
    /// The game has a vertex array of its own on; else it works with the arrays of vertex array 0. By turns.
    own_vertex_array: bool,
    entered: Option<Vec<String>>,
    differences: Vec<String>,
}

/// What the old kind of drawing would read if Vigil left the game's arrays on.
static POINTS: [f32; 64] = [0.5; 64];

impl Busy {
    pub fn new() -> Busy {
        let gl = Newer::load();
        let mut o = Objects { program: 0, vertex_array: 0, buffers: [0; 3], texture: 0, sampler: 0 };
        // SAFETY: objects of our own, sources that outlive their calls, and pointers to as many names as asked for.
        unsafe {
            let program = gl.glCreateProgram.expect("OpenGL 2.0")();
            for (kind, source) in [
                (0x8B31, c"void main() { gl_Position = vec4(0.0); }"),
                (0x8B30, c"void main() { gl_FragColor = vec4(1.0, 0.0, 0.0, 1.0); }"),
            ] {
                let source: &CStr = source;
                let s = gl.glCreateShader.expect("OpenGL 2.0")(kind);
                gl.glShaderSource.expect("OpenGL 2.0")(s, 1, &source.as_ptr(), std::ptr::null());
                gl.glCompileShader.expect("OpenGL 2.0")(s);
                gl.glAttachShader.expect("OpenGL 2.0")(program, s);
            }
            gl.glLinkProgram.expect("OpenGL 2.0")(program);
            o.program = program;
            gl.glGenBuffers.expect("OpenGL 1.5")(3, o.buffers.as_mut_ptr());
            if let Some(f) = gl.glGenVertexArrays {
                f(1, &mut o.vertex_array);
            }
            if let Some(f) = gl.glGenSamplers {
                f(1, &mut o.sampler);
                gl.glSamplerParameteri.expect("OpenGL 3.3")(o.sampler, sys::TEXTURE_MAG_FILTER, sys::LINEAR);
                gl.glSamplerParameteri.expect("OpenGL 3.3")(o.sampler, sys::TEXTURE_MIN_FILTER, 0x2700);
            }
        }
        o.texture =
            vigil_ui::gl1::create_texture_rgba(2, 2, &[0, 255, 0, 128, 0, 0, 0, 0, 9, 9, 9, 9, 255, 0, 255, 255]);
        Busy { gl, objects: o, own_vertex_array: true, entered: None, differences: Vec::new() }
    }
}

impl Game for Busy {
    fn enter(&mut self) {
        sys::glPushAttrib(sys::ALL_ATTRIB_BITS);
        sys::glPushClientAttrib(sys::CLIENT_ALL_ATTRIB_BITS);
        let (gl, o) = (self.gl, &self.objects);
        self.own_vertex_array = !self.own_vertex_array;
        // SAFETY: values, names of objects made in `new`, and pointers to `POINTS` (static) or offsets into bound buffers.
        // Nothing is drawn with them unless Vigil fails the check.
        unsafe {
            if self.own_vertex_array
                && let Some(f) = gl.glBindVertexArray
            {
                f(o.vertex_array);
            }
            let bind = gl.glBindBuffer.expect("OpenGL 1.5");
            for (target, b) in [(0x8892u32, o.buffers[0]), (0x8893, o.buffers[1]), (0x88EC, o.buffers[2])] {
                bind(target, b);
                gl.glBufferData.expect("OpenGL 1.5")(target, 256, POINTS.as_ptr().cast(), 0x88E4);
            }
            for i in [0, 2, 3, 8] {
                gl.glVertexAttribPointer.expect("OpenGL 2.0")(i, 4, 0x1406, 0, 0, std::ptr::null());
                gl.glEnableVertexAttribArray.expect("OpenGL 2.0")(i);
            }
            glVertexPointer(3, 0x1406, 0, std::ptr::null());
            glColorPointer(4, 0x1406, 16, std::ptr::null());
            for (_, a) in CLIENT_ARRAYS {
                sys::glEnableClientState(*a);
            }
            for unit in 0..4u32 {
                gl.glActiveTexture.expect("OpenGL 1.3")(0x84C0 + unit);
                gl.glClientActiveTexture.expect("OpenGL 1.3")(0x84C0 + unit);
                sys::glEnableClientState(TEXTURE_COORD_ARRAY);
                sys::glBindTexture(sys::TEXTURE_2D, o.texture);
                for (_, c) in UNIT_CAPS {
                    glEnable(*c);
                }
                sys::glTexEnvi(sys::TEXTURE_ENV, sys::TEXTURE_ENV_MODE, 0x0104); // GL_ADD
                glMatrixMode(sys::TEXTURE);
                glPushMatrix();
                sys::glScalef(0.25, 3.0, 1.0);
                if let Some(f) = gl.glBindSampler {
                    f(unit, o.sampler);
                }
            }
            gl.glActiveTexture.expect("OpenGL 1.3")(0x84C2);
            gl.glClientActiveTexture.expect("OpenGL 1.3")(0x84C1);
            gl.glUseProgram.expect("OpenGL 2.0")(o.program);
            if let Some(f) = gl.glBlendEquation {
                f(0x800B); // GL_FUNC_REVERSE_SUBTRACT
            }
            if let Some(f) = gl.glPrimitiveRestartIndex {
                f(1);
            }
        }
        for m in [sys::PROJECTION, sys::MODELVIEW] {
            glMatrixMode(m);
            glPushMatrix();
            sys::glTranslated(0.3, -0.2, 0.1);
            sys::glRotatef(30.0, 0.0, 0.0, 1.0);
        }
        for (_, c) in CAPS {
            glEnable(*c);
        }
        glDisable(sys::BLEND);
        sys::glBlendFunc(1, 1);
        glAlphaFunc(0x0200, 0.7); // never
        glStencilFunc(0x0200, 3, 0xFF);
        glDepthFunc(0x0200);
        glDepthRange(0.25, 0.5);
        glLogicOp(0x150A); // GL_INVERT
        glPolygonOffset(2.0, 3.0);
        glCullFace(0x0408); // front and back
        glNormal3f(0.0, 1.0, 0.0);
        sys::glColor4f(0.1, 0.2, 0.3, 0.4);
        sys::glLineWidth(3.0);
        sys::glShadeModel(0x1D00); // flat
        sys::glPolygonMode(0x0408, 0x1B01); // lines
        sys::glDepthMask(1);
        sys::glColorMask(1, 0, 1, 0);
        sys::glViewport(3, 4, 5, 6);
        sys::glScissor(1, 2, 3, 4);
        for (name, v) in [(0x0CF5, 8), (0x0CF2, 7), (0x0CF3, 2), (0x0CF4, 1)] {
            sys::glPixelStorei(name, v);
        }
        glMatrixMode(sys::MODELVIEW);
        while glGetError() != 0 {}
        self.entered = Some(self.state());
    }

    fn leave(&mut self) {
        let Some(before) = self.entered.take() else { return };
        for (b, a) in before.iter().zip(self.state()) {
            if *b != a {
                self.differences.push(format!("before {b} | after {a}"));
            }
        }
        for m in [sys::PROJECTION, sys::MODELVIEW] {
            glMatrixMode(m);
            glPopMatrix();
            glLoadIdentity();
        }
        // SAFETY: values and the names 0, which unbind.
        unsafe {
            for unit in (0..4u32).rev() {
                self.gl.glActiveTexture.expect("OpenGL 1.3")(0x84C0 + unit);
                glMatrixMode(sys::TEXTURE);
                glPopMatrix();
                if let Some(f) = self.gl.glBindSampler {
                    f(unit, 0);
                }
            }
            self.gl.glUseProgram.expect("OpenGL 2.0")(0);
            if let Some(f) = self.gl.glBindVertexArray {
                f(0);
            }
            for i in 0..16 {
                self.gl.glDisableVertexAttribArray.expect("OpenGL 2.0")(i);
            }
            for target in [0x8892, 0x8893, 0x88EC] {
                self.gl.glBindBuffer.expect("OpenGL 1.5")(target, 0);
            }
        }
        sys::glPopClientAttrib();
        sys::glPopAttrib();
        while glGetError() != 0 {}
    }

    fn differences(&self) -> &[String] {
        &self.differences
    }
}

impl Busy {
    /// Everything looked at, as `NAME value` lines.
    fn state(&self) -> Vec<String> {
        let gl = self.gl;
        let mut out = Vec::new();
        for (n, c) in CAPS.iter().chain(CLIENT_ARRAYS) {
            out.push(format!("{n} {}", glIsEnabled(*c)));
        }
        out.extend(FLOATS.iter().map(|&(n, id, k)| format!("{n} {:?}", floats(id, k))));
        out.extend(INTS.iter().map(|&(n, id, k)| format!("{n} {:?}", ints(id, k))));
        let (active, client) = (ints(0x84E0, 1)[0] as u32, ints(0x84E1, 1)[0] as u32);
        // SAFETY: values, and pointers to variables as large as the value asked for.
        unsafe {
            for unit in 0..4u32 {
                gl.glActiveTexture.expect("OpenGL 1.3")(0x84C0 + unit);
                gl.glClientActiveTexture.expect("OpenGL 1.3")(0x84C0 + unit);
                for (n, c) in UNIT_CAPS {
                    out.push(format!("unit {unit} {n} {}", glIsEnabled(*c)));
                }
                let mut mode = 0;
                glGetTexEnviv(sys::TEXTURE_ENV, sys::TEXTURE_ENV_MODE, &mut mode);
                out.push(format!("unit {unit} TEXTURE_ENV_MODE {mode}"));
                out.push(format!("unit {unit} TEXTURE_COORD_ARRAY {}", glIsEnabled(TEXTURE_COORD_ARRAY)));
                out.push(format!("unit {unit} TEXTURE_BINDING_2D {:?}", ints(0x8069, 1)));
                out.push(format!("unit {unit} SAMPLER_BINDING {:?}", ints(0x8919, 1)));
                out.push(format!("unit {unit} TEXTURE_MATRIX {:?} {:?}", ints(0x0BA5, 1), floats(0x0BA8, 16)));
                out.push(format!("unit {unit} CURRENT_TEXTURE_COORDS {:?}", floats(0x0B03, 4)));
            }
            gl.glActiveTexture.expect("OpenGL 1.3")(active);
            gl.glClientActiveTexture.expect("OpenGL 1.3")(client);
            for i in 0..16u32 {
                let mut v = [0i32; 4];
                for (k, name) in [0x8622, 0x8623, 0x8624, 0x889F].into_iter().enumerate() {
                    gl.glGetVertexAttribiv.expect("OpenGL 2.0")(i, name, &mut v[k]);
                }
                out.push(format!("generic array {i} on, size, stride, buffer {v:?}"));
            }
            for (n, id) in [
                ("VERTEX_ARRAY_POINTER", 0x808E),
                ("COLOR_ARRAY_POINTER", 0x8090),
                ("TEXTURE_COORD_ARRAY_POINTER", 0x8092),
            ] {
                let mut p = std::ptr::null_mut();
                glGetPointerv(id, &mut p);
                out.push(format!("{n} {p:?}"));
            }
        }
        out.extend(
            [
                ("VERTEX_ARRAY_SIZE", 0x807A),
                ("VERTEX_ARRAY_BUFFER", 0x8896),
                ("COLOR_ARRAY_STRIDE", 0x8083),
                ("COLOR_ARRAY_BUFFER", 0x8898),
            ]
            .map(|(n, id)| format!("{n} {:?}", ints(id, 1))),
        );
        while glGetError() != 0 {}
        out
    }
}
