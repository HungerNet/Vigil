//! OpenGL 3.2 and newer: what `gl3.rs` needs beyond the old functions, which a core profile no longer has.
//!
//! Every value asked for or set here exists in the version of the context (`version`): a call the driver would refuse shows up
//! in the game's log.

use super::opengl::{FLOAT, glGetIntegerv, mark, upload};
use super::*;
use crate::draw::Vertex;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::OnceLock;

/// A function of the context that is current; null: it does not have it.
fn proc(name: &str) -> *const c_void {
    CString::new(name).map_or(std::ptr::null(), |name| opengl::functions::newer(&name, &name))
}

pub const R8: u32 = 0x8229;
pub const RGBA8: u32 = 0x8058;
pub const RGB8: u32 = 0x8051;
pub const PRIMITIVE_RESTART_FIXED_INDEX: u32 = 0x8D69;
pub const SAMPLE_ALPHA_TO_ONE: u32 = 0x809F;
pub const SAMPLE_COVERAGE: u32 = 0x80A0;
pub const SAMPLE_MASK: u32 = 0x8E51;
pub const CLIP_DISTANCE0: u32 = 0x3000;
const VERTEX_SHADER: u32 = 0x8B31;
const FRAGMENT_SHADER: u32 = 0x8B30;
const COMPILE_STATUS: u32 = 0x8B81;
const LINK_STATUS: u32 = 0x8B82;
const MAJOR_VERSION: u32 = 0x821B;
const MINOR_VERSION: u32 = 0x821C;
const CONTEXT_PROFILE_MASK: u32 = 0x9126;
const CORE_PROFILE_BIT: i32 = 1;
const COLOR_WRITEMASK: u32 = 0x0C23;
const SCISSOR_BOX: u32 = 0x0C10;
const POLYGON_MODE: u32 = 0x0B40;
const CLIP_ORIGIN: u32 = 0x935C;
const CLIP_DEPTH_MODE: u32 = 0x935D;
pub const LOWER_LEFT: u32 = 0x8CA1;
/// Source and destination of the colour, then of the alpha; the equations of both.
const BLEND_STATE: [u32; 6] = [0x80C9, 0x80C8, 0x80CB, 0x80CA, 0x8009, 0x883D];

// SAFETY: a documented opengl32.dll export that takes one value.
#[link(name = "opengl32")]
unsafe extern "system" {
    safe fn glIsEnabled(cap: u32) -> u8;
}

macro_rules! functions {
    ($($name:ident: fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        #[derive(Clone, Copy)]
        struct Modern { $($name: Option<unsafe extern "system" fn($($t),*) $(-> $r)?>,)* }
        impl Modern {
            fn load() -> Modern {
                // SAFETY: a pointer that is not null is the named function, whose documented signature is the one declared below.
                // `Option` of a function pointer is null for None.
                unsafe { Modern { $($name: std::mem::transmute::<*const c_void, Option<unsafe extern "system" fn($($t),*) $(-> $r)?>>(
                    proc(stringify!($name))),)* } }
            }
        }
    };
}

functions! {
    glCreateShader: fn(u32) -> u32;
    glShaderSource: fn(u32, i32, *const *const c_char, *const i32);
    glCompileShader: fn(u32);
    glGetShaderiv: fn(u32, u32, *mut i32);
    glDeleteShader: fn(u32);
    glCreateProgram: fn() -> u32;
    glAttachShader: fn(u32, u32);
    glBindAttribLocation: fn(u32, u32, *const c_char);
    glLinkProgram: fn(u32);
    glGetProgramiv: fn(u32, u32, *mut i32);
    glDeleteProgram: fn(u32);
    glGetUniformLocation: fn(u32, *const c_char) -> i32;
    glUniform1i: fn(i32, i32);
    glUniform2f: fn(i32, f32, f32);
    glGenVertexArrays: fn(i32, *mut u32);
    glDeleteVertexArrays: fn(i32, *const u32);
    glVertexAttribPointer: fn(u32, i32, u32, u8, i32, *const c_void);
    glEnablei: fn(u32, u32);
    glDisablei: fn(u32, u32);
    glIsEnabledi: fn(u32, u32) -> u8;
    glGetBooleani_v: fn(u32, u32, *mut u8);
    glGetIntegeri_v: fn(u32, u32, *mut i32);
    glColorMaski: fn(u32, u8, u8, u8, u8);
    glBlendFuncSeparate: fn(u32, u32, u32, u32);
    glBlendEquationSeparate: fn(u32, u32);
    glBlendFuncSeparatei: fn(u32, u32, u32, u32, u32);
    glBlendEquationSeparatei: fn(u32, u32, u32);
    glClipControl: fn(u32, u32);
    glGenSamplers: fn(i32, *mut u32);
    glSamplerParameteri: fn(u32, u32, i32);
    glDeleteSamplers: fn(i32, *const u32);
}

static MODERN: OnceLock<Modern> = OnceLock::new();

fn modern() -> &'static Modern {
    MODERN.get_or_init(Modern::load)
}

/// The version of the current context: 32 for OpenGL 3.2. Below 3.0 there is no such value.
pub fn version() -> i32 {
    let text = get_string(VERSION);
    if !text.starts_with(|c: char| ('3'..='9').contains(&c)) {
        return 0;
    }
    get_integer(MAJOR_VERSION) * 10 + get_integer(MINOR_VERSION)
}

/// Whether the current context has only the modern functions.
pub fn core_profile() -> bool {
    version() >= 32 && get_integer(CONTEXT_PROFILE_MASK) & CORE_PROFILE_BIT != 0
}

/// A program of the two shaders, whose inputs `pos`, `uv` and `color` are the arrays 0 to 2. None: the driver refused it.
pub fn create_program(vertex: &CStr, fragment: &CStr) -> Option<u32> {
    let m = modern();
    // SAFETY: sources and names that outlive their calls, one integer each for the status, and objects made here.
    unsafe {
        let program = m.glCreateProgram?();
        let mut ok = true;
        for (kind, source) in [(VERTEX_SHADER, vertex), (FRAGMENT_SHADER, fragment)] {
            let shader = m.glCreateShader?(kind);
            m.glShaderSource?(shader, 1, &source.as_ptr(), std::ptr::null());
            m.glCompileShader?(shader);
            let mut status = 0;
            m.glGetShaderiv?(shader, COMPILE_STATUS, &mut status);
            ok &= status != 0;
            m.glAttachShader?(program, shader);
            m.glDeleteShader?(shader); // It goes with the program.
        }
        for (i, name) in [c"pos", c"uv", c"color"].into_iter().enumerate() {
            m.glBindAttribLocation?(program, i as u32, name.as_ptr());
        }
        m.glLinkProgram?(program);
        let mut status = 0;
        m.glGetProgramiv?(program, LINK_STATUS, &mut status);
        if status == 0 || !ok {
            delete_program(program);
            return None;
        }
        Some(program)
    }
}

pub fn delete_program(program: u32) {
    if let Some(f) = modern().glDeleteProgram {
        // SAFETY: a value.
        unsafe { f(program) };
    }
}

/// A sampler that reads any texture without smoothing, whatever the texture says itself. From OpenGL 3.3 on; 0: there is none.
pub fn sharp_sampler() -> u32 {
    let m = modern();
    let (Some(make), Some(set)) = (m.glGenSamplers, m.glSamplerParameteri) else { return 0 };
    let mut sampler = 0;
    // SAFETY: one name is asked for, and values for the sampler made here.
    unsafe {
        make(1, &mut sampler);
        for (name, v) in [
            (TEXTURE_MIN_FILTER, NEAREST),
            (TEXTURE_MAG_FILTER, NEAREST),
            (TEXTURE_WRAP_S, CLAMP_TO_EDGE),
            (TEXTURE_WRAP_T, CLAMP_TO_EDGE),
        ] {
            set(sampler, name, v);
        }
    }
    sampler
}

pub fn delete_sampler(sampler: u32) {
    if let Some(f) = modern().glDeleteSamplers {
        // SAFETY: one name.
        unsafe { f(1, &sampler) };
    }
}

pub fn uniform_location(program: u32, name: &CStr) -> i32 {
    // SAFETY: a name that outlives the call.
    modern().glGetUniformLocation.map_or(-1, |f| unsafe { f(program, name.as_ptr()) })
}

pub fn uniform_1i(at: i32, v: i32) {
    if let Some(f) = modern().glUniform1i {
        // SAFETY: values.
        unsafe { f(at, v) };
    }
}

pub fn uniform_2f(at: i32, a: f32, b: f32) {
    if let Some(f) = modern().glUniform2f {
        // SAFETY: values.
        unsafe { f(at, a, b) };
    }
}

pub fn is_enabled(cap: u32) -> bool {
    glIsEnabled(cap) != 0
}

pub fn get_scissor() -> [i32; 4] {
    let mut v = [0; 4];
    // SAFETY: four integers for this name.
    unsafe { glGetIntegerv(SCISSOR_BOX, v.as_mut_ptr()) };
    v
}

/// How triangles are filled. (Some drivers answer with a second value, for their back.)
pub fn polygon_mode() -> u32 {
    let mut v = [0; 2];
    // SAFETY: two integers at most for this name.
    unsafe { glGetIntegerv(POLYGON_MODE, v.as_mut_ptr()) };
    v[0] as u32
}

/// How the first colour buffer is written: which colours, and how they are mixed. The others are left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorOutput {
    mask: [u8; 4],
    blend: bool,
    /// As `BLEND_STATE`.
    mix: [i32; 6],
}

impl ColorOutput {
    /// All colours; `SRC_ALPHA`, `ONE_MINUS_SRC_ALPHA`, added.
    pub const TOOLKIT: ColorOutput = ColorOutput {
        mask: [1; 4],
        blend: true,
        mix: [
            SRC_ALPHA as i32,
            ONE_MINUS_SRC_ALPHA as i32,
            SRC_ALPHA as i32,
            ONE_MINUS_SRC_ALPHA as i32,
            FUNC_ADD as i32,
            FUNC_ADD as i32,
        ],
    };

    pub fn get(version: i32) -> ColorOutput {
        let m = modern();
        let mut out = ColorOutput::TOOLKIT;
        // SAFETY: four bytes for the mask, one integer for each other name.
        unsafe {
            if let Some(f) = m.glGetBooleani_v {
                f(COLOR_WRITEMASK, 0, out.mask.as_mut_ptr());
            }
            out.blend = m.glIsEnabledi.is_some_and(|f| f(BLEND, 0) != 0);
            for (v, name) in out.mix.iter_mut().zip(BLEND_STATE) {
                match m.glGetIntegeri_v {
                    Some(f) if version >= 40 => f(name, 0, v),
                    _ => glGetIntegerv(name, v),
                }
            }
        }
        out
    }

    pub fn set(&self, version: i32) {
        let m = modern();
        let [r, g, b, a] = self.mask;
        let v = self.mix.map(|v| v as u32);
        // SAFETY: values.
        unsafe {
            if let Some(f) = m.glColorMaski {
                f(0, r, g, b, a);
            }
            if let Some(f) = if self.blend { m.glEnablei } else { m.glDisablei } {
                f(BLEND, 0);
            }
            match (m.glBlendFuncSeparatei, m.glBlendEquationSeparatei) {
                (Some(func), Some(equation)) if version >= 40 => {
                    func(0, v[0], v[1], v[2], v[3]);
                    equation(0, v[4], v[5]);
                }
                _ => {
                    if let (Some(func), Some(equation)) = (m.glBlendFuncSeparate, m.glBlendEquationSeparate) {
                        func(v[0], v[1], v[2], v[3]);
                        equation(v[4], v[5]);
                    }
                }
            }
        }
    }
}

/// Which way is up, and the range of the depth (OpenGL 4.5).
pub fn clip_control() -> [u32; 2] {
    [get_integer(CLIP_ORIGIN) as u32, get_integer(CLIP_DEPTH_MODE) as u32]
}

pub fn set_clip_control(v: [u32; 2]) {
    if let Some(f) = modern().glClipControl {
        // SAFETY: values.
        unsafe { f(v[0], v[1]) };
    }
}

/// Buffers and the vertex array that reads them.
#[derive(Debug, Default)]
pub struct Arrays {
    array: u32,
    buffers: FrameBuffers,
}

/// As `super::with_triangles`, for shaders: position, texture position and colour are the arrays 0 to 2. The vertex array that
/// was on is on again after it. `ARRAY_BUFFER` ends as 0.
pub fn with_arrays(a: &mut Arrays, vertices: &[Vertex], indices: &[u32], f: impl FnOnce(&Triangles<'_>)) {
    let (Some(generate), Some(pointer)) = (modern().glGenVertexArrays, modern().glVertexAttribPointer) else { return };
    struct Before(u32);
    impl Drop for Before {
        fn drop(&mut self) {
            bind_vertex_array(self.0);
            bind_buffer(ARRAY_BUFFER, 0);
        }
    }
    let _before = Before(get_integer(VERTEX_ARRAY_BINDING) as u32);
    if a.array == 0 {
        // SAFETY: one name written to `array`.
        unsafe { generate(1, &mut a.array) };
    }
    bind_vertex_array(a.array);
    if !upload(&mut a.buffers, vertices, indices) {
        return;
    }
    let stride = size_of::<Vertex>() as i32;
    for (i, parts, at) in [
        (0, 2, std::mem::offset_of!(Vertex, pos)),
        (1, 2, std::mem::offset_of!(Vertex, uv)),
        (2, 4, std::mem::offset_of!(Vertex, color)),
    ] {
        // SAFETY: offsets into the buffer that `upload` bound, as the layout of `Vertex` (`repr(C)`) has them.
        unsafe { pointer(i, parts, FLOAT, 0, stride, std::ptr::without_provenance(at)) };
        enable_vertex_attrib(i, true);
    }
    f(&Triangles { vertices, indices, buffers: true });
    mark(&mut a.buffers);
}

pub fn delete_arrays(a: &mut Arrays) {
    delete_buffers(&mut a.buffers);
    if let Some(f) = modern().glDeleteVertexArrays {
        // SAFETY: one name read from `array`; 0 is ignored.
        unsafe { f(1, &a.array) };
    }
    a.array = 0;
}

/// Makes a context of `version` with only the modern functions, and makes it current in place of `rc`, which is deleted.
/// None: the driver has no such context.
pub(super) fn core_context(dc: Handle, rc: Handle, version: i32) -> Option<Handle> {
    type Create = unsafe extern "system" fn(Handle, Handle, *const i32) -> Handle;
    let create = proc("wglCreateContextAttribsARB");
    // SAFETY: null is None; else the function with the signature that WGL_ARB_create_context documents.
    let create = unsafe { std::mem::transmute::<*const c_void, Option<Create>>(create) }?;
    // Major and minor version, forward-compatible, core profile: as Minecraft asks for it.
    let attributes = [0x2091, version / 10, 0x2092, version % 10, 0x2094, 2, 0x9126, 1, 0];
    // SAFETY: a list of pairs that ends with 0 and outlives the call.
    let new = unsafe { create(dc, 0, attributes.as_ptr()) };
    if new == 0 || wglMakeCurrent(dc, new) == 0 {
        return None;
    }
    wglDeleteContext(rc);
    Some(new)
}
