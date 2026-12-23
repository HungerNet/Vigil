//! The platform the toolkit draws on: OpenGL 1.x, WGL and its extension entry points, GDI (fonts and
//! glyph outlines), user32 (the preview's window, key names) and winmm (interface sounds) — hand-written
//! bindings (P7B_PLAN.md D2), with its part `sys/modern.rs` the only module of `vigil-ui` with `unsafe` code.
//!
//! Functions that take only values are declared `safe` in their `unsafe extern` blocks: calling them
//! cannot violate memory safety (without a current GL context a GL call is a no-op that sets an error).
//! Functions that take pointers are declared unsafe and wrapped here with slices and owned buffers.
#![allow(unsafe_code)]
#![allow(non_snake_case, clippy::too_many_arguments, missing_debug_implementations)]

use crate::draw::Vertex;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::OnceLock;

pub mod modern;

/// A Win32 handle (`HWND`, `HDC`, `HGLRC`, `HFONT`, `HANDLE`, `HMODULE`); 0 = none.
pub type Handle = isize;

// ── OpenGL 1.x ───────────────────────────────────────────────────────────────────────────────

pub const POINTS_NONE: u32 = 0;
pub const LINES: u32 = 0x0001;
pub const LINE_LOOP: u32 = 0x0002;
pub const TRIANGLES: u32 = 0x0004;
pub const TRIANGLE_STRIP: u32 = 0x0005;
pub const TRIANGLE_FAN: u32 = 0x0006;
pub const QUADS: u32 = 0x0007;
pub const TEXTURE_2D: u32 = 0x0DE1;
pub const BLEND: u32 = 0x0BE2;
pub const SRC_ALPHA: u32 = 0x0302;
pub const ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
pub const SCISSOR_TEST: u32 = 0x0C11;
pub const DEPTH_TEST: u32 = 0x0B71;
pub const CULL_FACE: u32 = 0x0B44;
pub const LIGHTING: u32 = 0x0B50;
pub const FOG: u32 = 0x0B60;
pub const ALPHA_TEST: u32 = 0x0BC0;
pub const STENCIL_TEST: u32 = 0x0B90;
pub const COLOR_LOGIC_OP: u32 = 0x0BF2;
pub const POLYGON_OFFSET_FILL: u32 = 0x8037;
pub const TEXTURE_GEN_S: u32 = 0x0C60;
pub const TEXTURE_GEN_T: u32 = 0x0C61;
pub const LINE_SMOOTH: u32 = 0x0B20;
pub const POLYGON_SMOOTH: u32 = 0x0B41;
pub const COLOR_MATERIAL: u32 = 0x0B57;
pub const SMOOTH: u32 = 0x1D01;
pub const FRONT_AND_BACK: u32 = 0x0408;
pub const FILL: u32 = 0x1B02;
pub const UNPACK_ALIGNMENT: u32 = 0x0CF5;
pub const UNPACK_ROW_LENGTH: u32 = 0x0CF2;
pub const PACK_ALIGNMENT: u32 = 0x0D05;
pub const TEXTURE_ENV: u32 = 0x2300;
pub const TEXTURE_ENV_MODE: u32 = 0x2200;
pub const MODULATE: u32 = 0x2100;
pub const TEXTURE: u32 = 0x1702;
pub const PROJECTION: u32 = 0x1701;
pub const MODELVIEW: u32 = 0x1700;
pub const ALL_ATTRIB_BITS: u32 = 0x000F_FFFF;
pub const CLIENT_ALL_ATTRIB_BITS: u32 = 0xFFFF_FFFF;
pub const NO_ERROR: u32 = 0;
pub const TEXTURE_MIN_FILTER: u32 = 0x2801;
pub const TEXTURE_MAG_FILTER: u32 = 0x2800;
pub const TEXTURE_WRAP_S: u32 = 0x2802;
pub const TEXTURE_WRAP_T: u32 = 0x2803;
pub const NEAREST: i32 = 0x2600;
pub const LINEAR: i32 = 0x2601;
pub const CLAMP_TO_EDGE: i32 = 0x812F;
pub const RGBA: u32 = 0x1908;
pub const RGB: u32 = 0x1907;
pub const ALPHA: u32 = 0x1906;
pub const UNSIGNED_BYTE: u32 = 0x1401;
pub const COLOR_BUFFER_BIT: u32 = 0x4000;
pub const DEPTH_BUFFER_BIT: u32 = 0x0100;
pub const LINE_BIT: u32 = 0x0004;
pub const ENABLE_BIT: u32 = 0x2000;
pub const FALSE: u8 = 0;
pub const TRUE: u8 = 1;

pub const CURRENT_PROGRAM: u32 = 0x8B8D;
pub const FRAMEBUFFER: u32 = 0x8D40;
pub const READ_FRAMEBUFFER: u32 = 0x8CA8;
pub const DRAW_FRAMEBUFFER: u32 = 0x8CA9;
pub const DRAW_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
pub const READ_FRAMEBUFFER_BINDING: u32 = 0x8CAA;
pub const ACTIVE_TEXTURE: u32 = 0x84E0;
pub const TEXTURE0: u32 = 0x84C0;
pub const PIXEL_UNPACK_BUFFER: u32 = 0x88EC;
pub const PIXEL_UNPACK_BUFFER_BINDING: u32 = 0x88EF;
pub const ARRAY_BUFFER: u32 = 0x8892;
pub const ARRAY_BUFFER_BINDING: u32 = 0x8894;
pub const COLOR_ATTACHMENT0: u32 = 0x8CE0;
pub const ELEMENT_ARRAY_BUFFER: u32 = 0x8893;
pub const ELEMENT_ARRAY_BUFFER_BINDING: u32 = 0x8895;
pub const VERTEX_ARRAY_BINDING: u32 = 0x85B5;
pub const SAMPLER_BINDING: u32 = 0x8919;
pub const FUNC_ADD: u32 = 0x8006;
pub const TEXTURE_3D: u32 = 0x806F;
pub const TEXTURE_CUBE_MAP: u32 = 0x8513;
pub const TEXTURE_BINDING_2D: u32 = 0x8069;
pub const DEPTH_WRITEMASK: u32 = 0x0B72;
pub const COLOR_SUM: u32 = 0x8458;
pub const POLYGON_STIPPLE: u32 = 0x0B42;
pub const CLIP_PLANE0: u32 = 0x3000;
pub const PRIMITIVE_RESTART: u32 = 0x8F9D;
pub const RASTERIZER_DISCARD: u32 = 0x8C89;
pub const FRAMEBUFFER_SRGB: u32 = 0x8DB9;
pub const SAMPLE_ALPHA_TO_COVERAGE: u32 = 0x809E;
pub const MAX_VERTEX_ATTRIBS: u32 = 0x8869;
const VERTEX_ATTRIB_ARRAY_ENABLED: u32 = 0x8622;
pub const VERTEX_ARRAY: u32 = 0x8074;
pub const NORMAL_ARRAY: u32 = 0x8075;
pub const COLOR_ARRAY: u32 = 0x8076;
pub const INDEX_ARRAY: u32 = 0x8077;
pub const TEXTURE_COORD_ARRAY: u32 = 0x8078;
pub const EDGE_FLAG_ARRAY: u32 = 0x8079;
pub const UNPACK_SKIP_ROWS: u32 = 0x0CF3;
pub const UNPACK_SKIP_PIXELS: u32 = 0x0CF4;
const FLOAT: u32 = 0x1406;
const UNSIGNED_INT: u32 = 0x1405;
const STREAM_DRAW: u32 = 0x88E0;
/// GL_MAP_WRITE_BIT | GL_MAP_UNSYNCHRONIZED_BIT | GL_MAP_INVALIDATE_RANGE_BIT
const MAP_WRITE_UNSYNCHRONIZED: u32 = 0x0002 | 0x0020 | 0x0004;
const SYNC_GPU_COMMANDS_COMPLETE: u32 = 0x9117;
const SYNC_FLUSH_COMMANDS_BIT: u32 = 1;
const ALREADY_SIGNALED: u32 = 0x911A;
const CONDITION_SATISFIED: u32 = 0x911C;

// SAFETY: these are the documented opengl32.dll exports with their C signatures; the `safe` ones
// take only values.
#[link(name = "opengl32")]
unsafe extern "system" {
    pub safe fn glBegin(mode: u32);
    pub safe fn glEnd();
    pub safe fn glVertex2f(x: f32, y: f32);
    pub safe fn glVertex3d(x: f64, y: f64, z: f64);
    pub safe fn glLineWidth(width: f32);
    pub safe fn glTranslated(x: f64, y: f64, z: f64);
    pub safe fn glRotatef(angle: f32, x: f32, y: f32, z: f32);
    pub safe fn glScalef(x: f32, y: f32, z: f32);
    pub safe fn glColor4f(r: f32, g: f32, b: f32, a: f32);
    pub safe fn glColor3f(r: f32, g: f32, b: f32);
    pub safe fn glTexCoord2f(s: f32, t: f32);
    pub safe fn glEnable(cap: u32);
    pub safe fn glDisable(cap: u32);
    pub safe fn glBlendFunc(s: u32, d: u32);
    pub safe fn glPushAttrib(mask: u32);
    pub safe fn glPopAttrib();
    pub safe fn glPushClientAttrib(mask: u32);
    pub safe fn glPopClientAttrib();
    pub safe fn glGetError() -> u32;
    pub safe fn glMatrixMode(mode: u32);
    pub safe fn glPushMatrix();
    pub safe fn glPopMatrix();
    pub safe fn glLoadIdentity();
    pub safe fn glOrtho(l: f64, r: f64, b: f64, t: f64, n: f64, f: f64);
    pub safe fn glViewport(x: i32, y: i32, w: i32, h: i32);
    pub safe fn glDepthMask(flag: u8);
    pub safe fn glColorMask(r: u8, g: u8, b: u8, a: u8);
    pub safe fn glShadeModel(mode: u32);
    pub safe fn glPolygonMode(face: u32, mode: u32);
    pub safe fn glPixelStorei(pname: u32, param: i32);
    pub safe fn glTexEnvi(target: u32, pname: u32, param: i32);
    pub safe fn glScissor(x: i32, y: i32, w: i32, h: i32);
    pub safe fn glBindTexture(target: u32, tex: u32);
    pub safe fn glTexParameteri(target: u32, pname: u32, param: i32);
    pub safe fn glCopyTexSubImage2D(target: u32, level: i32, xo: i32, yo: i32, x: i32, y: i32, w: i32, h: i32);
    pub safe fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    pub safe fn glClear(mask: u32);
    pub safe fn glFinish();
    pub safe fn glFlush();
    pub safe fn glEnableClientState(array: u32);
    pub safe fn glDisableClientState(array: u32);
    fn glVertexPointer(size: i32, ty: u32, stride: i32, data: *const c_void);
    fn glTexCoordPointer(size: i32, ty: u32, stride: i32, data: *const c_void);
    fn glColorPointer(size: i32, ty: u32, stride: i32, data: *const c_void);
    fn glDrawElements(mode: u32, count: i32, ty: u32, indices: *const c_void);
    fn glGetIntegerv(pname: u32, out: *mut i32);
    fn glGetString(name: u32) -> *const u8;
    fn glGenTextures(n: i32, out: *mut u32);
    fn glDeleteTextures(n: i32, tex: *const u32);
    fn glTexImage2D(t: u32, level: i32, ifmt: i32, w: i32, h: i32, border: i32, fmt: u32, ty: u32, data: *const c_void);
    fn glTexSubImage2D(t: u32, level: i32, xo: i32, yo: i32, w: i32, h: i32, fmt: u32, ty: u32, data: *const c_void);
    fn glReadPixels(x: i32, y: i32, w: i32, h: i32, fmt: u32, ty: u32, data: *mut c_void);
    fn wglGetProcAddress(name: *const u8) -> *const c_void;
    pub safe fn wglGetCurrentContext() -> Handle;
    pub safe fn wglCreateContext(dc: Handle) -> Handle;
    pub safe fn wglMakeCurrent(dc: Handle, rc: Handle) -> i32;
    pub safe fn wglDeleteContext(rc: Handle) -> i32;
}

pub fn get_integer(pname: u32) -> i32 {
    let mut v = 0i32;
    // SAFETY: glGetIntegerv writes one integer for the pnames this crate asks for.
    unsafe { glGetIntegerv(pname, &mut v) };
    v
}

/// `GL_VIEWPORT`: x, y, width, height.
pub fn get_viewport() -> [i32; 4] {
    let mut v = [0i32; 4];
    // SAFETY: glGetIntegerv writes four integers for GL_VIEWPORT.
    unsafe { glGetIntegerv(0x0BA2, v.as_mut_ptr()) };
    v
}

pub const VENDOR: u32 = 0x1F00;
pub const RENDERER: u32 = 0x1F01;
pub const VERSION: u32 = 0x1F02;

/// `glGetString` (VENDOR, RENDERER, VERSION) of the current context; "?" without one.
pub fn get_string(name: u32) -> String {
    // SAFETY: glGetString returns null or a static NUL-terminated string owned by the driver.
    let p = unsafe { glGetString(name) };
    if p.is_null() {
        return "?".to_string();
    }
    // SAFETY: `p` is non-null and NUL-terminated (above); it is read once, before any other GL call.
    unsafe { std::ffi::CStr::from_ptr(p.cast()) }.to_string_lossy().into_owned()
}

pub fn gen_texture() -> u32 {
    let mut t = 0u32;
    // SAFETY: one name written to `t`.
    unsafe { glGenTextures(1, &mut t) };
    t
}

pub fn gen_textures3() -> [u32; 3] {
    let mut t = [0u32; 3];
    // SAFETY: three names written to `t`.
    unsafe { glGenTextures(3, t.as_mut_ptr()) };
    t
}

pub fn delete_texture(t: u32) {
    // SAFETY: one name read from `t`.
    unsafe { glDeleteTextures(1, &t) };
}

/// `glTexImage2D`; `data` None allocates, otherwise it must hold the whole image.
pub fn tex_image_2d(ifmt: u32, w: i32, h: i32, fmt: u32, data: Option<&[u8]>) {
    let bpp = match fmt {
        RGBA => 4,
        RGB => 3,
        _ => 1,
    };
    let p = match data {
        Some(d) => {
            assert!(d.len() >= (w.max(0) as usize) * (h.max(0) as usize) * bpp, "texture data too short");
            d.as_ptr().cast::<c_void>()
        }
        None => std::ptr::null(),
    };
    // SAFETY: `p` is null or covers w*h pixels of `fmt` (asserted; unpack alignment 1, row length 0).
    unsafe { glTexImage2D(TEXTURE_2D, 0, ifmt as i32, w, h, 0, fmt, UNSIGNED_BYTE, p) };
}

/// `fmt`: `ALPHA`, in a core profile `RED`.
pub fn tex_sub_image_2d_bytes(x: i32, y: i32, w: i32, h: i32, fmt: u32, data: &[u8]) {
    assert!(fmt == ALPHA || fmt == modern::RED);
    assert!(data.len() >= (w.max(0) as usize) * (h.max(0) as usize));
    // SAFETY: `data` covers w*h single-byte pixels.
    unsafe { glTexSubImage2D(TEXTURE_2D, 0, x, y, w, h, fmt, UNSIGNED_BYTE, data.as_ptr().cast::<c_void>()) };
}

/// A frame's vertices and indices as `with_triangles` gave them to OpenGL.
#[derive(Debug)]
pub struct Triangles<'a> {
    vertices: &'a [Vertex],
    indices: &'a [u32],
    buffers: bool,
}

impl Triangles<'_> {
    /// Draws the triangles of `indices[first..first + count]`.
    pub fn draw(&self, first: usize, count: usize) {
        let part = &self.indices[first..first + count];
        if !self.buffers {
            glBegin(TRIANGLES);
            for &i in part {
                let v = &self.vertices[i as usize];
                glColor4f(v.color[0], v.color[1], v.color[2], v.color[3]);
                glTexCoord2f(v.uv[0], v.uv[1]);
                glVertex2f(v.pos[0], v.pos[1]);
            }
            glEnd();
            return;
        }
        let offset = std::ptr::without_provenance::<c_void>(first * size_of::<u32>());
        // SAFETY: `with_triangles` put `indices` in the index buffer that is bound, so the offset and `count` stay inside it, and
        // every index is of a vertex in the buffer the arrays read.
        unsafe { glDrawElements(TRIANGLES, part.len() as i32, UNSIGNED_INT, offset) };
    }
}

/// The buffers of OpenGL's that hold a frame's vertices and indices. Three pairs by turns: the graphics card may still read the ones of
/// the frames before. Their memory is kept and refilled, once the card is done with it: refilled earlier, the driver would keep
/// copies, more with every frame that the card is behind.
#[derive(Debug, Default)]
pub struct FrameBuffers {
    names: [[u32; 2]; 3],
    /// How many bytes each has room for.
    room: [[usize; 2]; 3],
    /// OpenGL's mark behind the last frame that used each pair; 0: none.
    used: [isize; 3],
    turn: usize,
}

/// Puts the frame's triangles into the next pair of `buffers` (made at the first use) and binds it. False: OpenGL has no buffers.
fn upload(buffers: &mut FrameBuffers, vertices: &[Vertex], indices: &[u32]) -> bool {
    let e = ext();
    let (Some(generate), Some(bind), Some(data), Some(part)) =
        (e.gen_buffers, e.bind_buffer, e.buffer_data, e.buffer_sub_data)
    else {
        return false;
    };
    assert!(indices.iter().fold(0, |m, &i| m.max(i as usize + 1)) <= vertices.len(), "an index without a vertex");
    buffers.turn = (buffers.turn + 1) % 3;
    let free = wait_for(std::mem::take(&mut buffers.used[buffers.turn])) && e.fence_sync.is_some();
    let (names, room) = (&mut buffers.names[buffers.turn], &mut buffers.room[buffers.turn]);
    if names[0] == 0 {
        // SAFETY: two names written to `names`.
        unsafe { generate(2, names.as_mut_ptr()) };
    }
    bind(ARRAY_BUFFER, names[0]);
    bind(ELEMENT_ARRAY_BUFFER, names[1]);
    // SAFETY: the data are `vertices` and `indices`, whole, copied by the call.
    unsafe {
        for (i, target, bytes, from) in [
            (0, ARRAY_BUFFER, size_of_val(vertices), vertices.as_ptr().cast::<c_void>()),
            (1, ELEMENT_ARRAY_BUFFER, size_of_val(indices), indices.as_ptr().cast::<c_void>()),
        ] {
            if room[i] < bytes {
                room[i] = (bytes + bytes / 2).max(1 << 16);
                data(target, room[i] as isize, std::ptr::null(), STREAM_DRAW);
            }
            // Straight into the buffer: the card is done with it, so the driver need not keep a copy.
            let to = match (e.map_buffer_range, e.unmap_buffer) {
                (Some(map), Some(_)) if bytes > 0 && free => map(target, 0, bytes as isize, MAP_WRITE_UNSYNCHRONIZED),
                _ => std::ptr::null_mut(),
            };
            if to.is_null() {
                part(target, 0, bytes as isize, from);
            } else {
                std::ptr::copy_nonoverlapping(from.cast::<u8>(), to.cast::<u8>(), bytes);
                if let Some(unmap) = e.unmap_buffer {
                    unmap(target);
                }
            }
        }
    }
    true
}

/// Puts OpenGL's mark behind the frame that used the pair of `upload`.
fn mark(buffers: &mut FrameBuffers) {
    if let Some(fence) = ext().fence_sync {
        buffers.used[buffers.turn] = fence(SYNC_GPU_COMMANDS_COMPLETE, 0);
    }
}

/// Gives the frame's triangles to OpenGL in `buffers`, and lets the old kind of drawing read them while `f` runs. Without buffers
/// (before OpenGL 1.5) every corner is sent by a call of its own. No other array may be on.
///
/// Buffers, not pointers into memory: with those the driver copies the vertices at every draw call, all of them on some.
pub fn with_triangles(
    buffers: &mut FrameBuffers,
    vertices: &[Vertex],
    indices: &[u32],
    f: impl FnOnce(&Triangles<'_>),
) {
    if !upload(buffers, vertices, indices) {
        return f(&Triangles { vertices, indices, buffers: false });
    }
    let stride = size_of::<Vertex>() as i32;
    let at = std::ptr::without_provenance::<c_void>;
    // SAFETY: offsets into the buffer that `upload` bound, as the layout of `Vertex` (`repr(C)`) has them.
    unsafe {
        glVertexPointer(2, FLOAT, stride, at(std::mem::offset_of!(Vertex, pos)));
        glTexCoordPointer(2, FLOAT, stride, at(std::mem::offset_of!(Vertex, uv)));
        glColorPointer(4, FLOAT, stride, at(std::mem::offset_of!(Vertex, color)));
    }
    const ARRAYS: [u32; 3] = [VERTEX_ARRAY, TEXTURE_COORD_ARRAY, COLOR_ARRAY];
    struct Off;
    impl Drop for Off {
        fn drop(&mut self) {
            for a in ARRAYS {
                glDisableClientState(a);
            }
            bind_buffer(ARRAY_BUFFER, 0);
            bind_buffer(ELEMENT_ARRAY_BUFFER, 0);
        }
    }
    let _off = Off;
    for a in ARRAYS {
        glEnableClientState(a);
    }
    f(&Triangles { vertices, indices, buffers: true });
    mark(buffers);
}

/// Waits until the graphics card has passed `mark`, a second at most, and gives the mark back. True: it has.
fn wait_for(mark: isize) -> bool {
    let e = ext();
    let (Some(wait), Some(delete)) = (e.client_wait_sync, e.delete_sync) else { return false };
    if mark == 0 {
        return true;
    }
    let passed = matches!(wait(mark, SYNC_FLUSH_COMMANDS_BIT, 1_000_000_000), ALREADY_SIGNALED | CONDITION_SATISFIED);
    delete(mark);
    passed
}

pub fn delete_buffers(buffers: &mut FrameBuffers) {
    for mark in buffers.used {
        wait_for(mark);
    }
    if let Some(d) = ext().delete_buffers {
        // SAFETY: six names read from `names`; those that are 0 are ignored.
        unsafe { d(6, buffers.names.as_ptr().cast::<u32>()) };
    }
    *buffers = FrameBuffers::default();
}

/// The RGBA pixels of the current read framebuffer (bottom-up rows).
pub fn read_pixels_rgba(w: i32, h: i32) -> Vec<u8> {
    let mut out = vec![0u8; (w.max(0) as usize) * (h.max(0) as usize) * 4];
    glPixelStorei(PACK_ALIGNMENT, 4);
    // SAFETY: `out` holds w*h RGBA pixels with 4-byte alignment (rows are multiples of 4 bytes).
    unsafe { glReadPixels(0, 0, w, h, RGBA, UNSIGNED_BYTE, out.as_mut_ptr().cast::<c_void>()) };
    out
}

// ── GL extension entry points (`glx` in gfx.cpp) ─────────────────────────────────────────────

type FnU = extern "system" fn(u32);
type FnUU = extern "system" fn(u32, u32);
type FnGen = unsafe extern "system" fn(i32, *mut u32);
type FnDel = unsafe extern "system" fn(i32, *const u32);
type FnFbTex = extern "system" fn(u32, u32, u32, u32, i32);
type FnData = unsafe extern "system" fn(u32, isize, *const c_void, u32);
type FnSubData = unsafe extern "system" fn(u32, isize, isize, *const c_void);
type FnFence = extern "system" fn(u32, u32) -> isize;
type FnWait = extern "system" fn(isize, u32, u64) -> u32;
type FnDelSync = extern "system" fn(isize);
type FnMap = unsafe extern "system" fn(u32, isize, isize, u32) -> *mut c_void;
type FnUnmap = extern "system" fn(u32) -> u8;
type FnGetAttrib = unsafe extern "system" fn(u32, u32, *mut i32);

#[derive(Clone, Copy, Default)]
struct Ext {
    use_program: Option<FnU>,
    bind_framebuffer: Option<FnUU>,
    active_texture: Option<FnU>,
    bind_buffer: Option<FnUU>,
    gen_framebuffers: Option<FnGen>,
    delete_framebuffers: Option<FnDel>,
    framebuffer_texture_2d: Option<FnFbTex>,
    gen_buffers: Option<FnGen>,
    delete_buffers: Option<FnDel>,
    buffer_data: Option<FnData>,
    buffer_sub_data: Option<FnSubData>,
    map_buffer_range: Option<FnMap>,
    unmap_buffer: Option<FnUnmap>,
    fence_sync: Option<FnFence>,
    client_wait_sync: Option<FnWait>,
    delete_sync: Option<FnDelSync>,
    blend_equation: Option<FnU>,
    bind_sampler: Option<FnUU>,
    client_active_texture: Option<FnU>,
    bind_vertex_array: Option<FnU>,
    enable_vertex_attrib: Option<FnU>,
    disable_vertex_attrib: Option<FnU>,
    get_vertex_attrib: Option<FnGetAttrib>,
}

static EXT: OnceLock<Ext> = OnceLock::new();

fn proc(a: &str, b: &str) -> *const c_void {
    let name = |s: &str| {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        v
    };
    let first = name(a);
    // SAFETY: a NUL-terminated name; wglGetProcAddress returns null when it is unknown.
    let mut p = unsafe { wglGetProcAddress(first.as_ptr()) };
    if p.is_null() {
        let second = name(b);
        // SAFETY: as above.
        p = unsafe { wglGetProcAddress(second.as_ptr()) };
    }
    p
}

/// Resolves the extension entry points once a context is current (`glx::load`). False: no context.
pub fn ext_load() -> bool {
    if EXT.get().is_some() {
        return true;
    }
    if wglGetCurrentContext() == 0 {
        return false;
    }
    // SAFETY: each non-null pointer is the named GL entry point, whose C signature is the type it is
    // cast to (OpenGL 2.0 / ARB_framebuffer_object / EXT_framebuffer_object).
    let ext = unsafe {
        let f = |a, b| proc(a, b);
        let u = f("glUseProgram", "glUseProgramObjectARB");
        let bf = f("glBindFramebuffer", "glBindFramebufferEXT");
        let at = f("glActiveTexture", "glActiveTextureARB");
        let bb = f("glBindBuffer", "glBindBufferARB");
        let gf = f("glGenFramebuffers", "glGenFramebuffersEXT");
        let df = f("glDeleteFramebuffers", "glDeleteFramebuffersEXT");
        let ft = f("glFramebufferTexture2D", "glFramebufferTexture2DEXT");
        let gb = f("glGenBuffers", "glGenBuffersARB");
        let db = f("glDeleteBuffers", "glDeleteBuffersARB");
        let bd = f("glBufferData", "glBufferDataARB");
        let bs = f("glBufferSubData", "glBufferSubDataARB");
        let mb = f("glMapBufferRange", "glMapBufferRange");
        let ub = f("glUnmapBuffer", "glUnmapBufferARB");
        let fs = f("glFenceSync", "glFenceSync");
        let ws = f("glClientWaitSync", "glClientWaitSync");
        let ds = f("glDeleteSync", "glDeleteSync");
        let be = f("glBlendEquation", "glBlendEquationEXT");
        let sa = f("glBindSampler", "glBindSampler");
        let ct = f("glClientActiveTexture", "glClientActiveTextureARB");
        let va = f("glBindVertexArray", "glBindVertexArrayAPPLE");
        let ea = f("glEnableVertexAttribArray", "glEnableVertexAttribArrayARB");
        let da = f("glDisableVertexAttribArray", "glDisableVertexAttribArrayARB");
        let ga = f("glGetVertexAttribiv", "glGetVertexAttribivARB");
        Ext {
            use_program: (!u.is_null()).then(|| std::mem::transmute::<*const c_void, FnU>(u)),
            bind_framebuffer: (!bf.is_null()).then(|| std::mem::transmute::<*const c_void, FnUU>(bf)),
            active_texture: (!at.is_null()).then(|| std::mem::transmute::<*const c_void, FnU>(at)),
            bind_buffer: (!bb.is_null()).then(|| std::mem::transmute::<*const c_void, FnUU>(bb)),
            gen_framebuffers: (!gf.is_null()).then(|| std::mem::transmute::<*const c_void, FnGen>(gf)),
            delete_framebuffers: (!df.is_null()).then(|| std::mem::transmute::<*const c_void, FnDel>(df)),
            framebuffer_texture_2d: (!ft.is_null()).then(|| std::mem::transmute::<*const c_void, FnFbTex>(ft)),
            gen_buffers: (!gb.is_null()).then(|| std::mem::transmute::<*const c_void, FnGen>(gb)),
            delete_buffers: (!db.is_null()).then(|| std::mem::transmute::<*const c_void, FnDel>(db)),
            buffer_data: (!bd.is_null()).then(|| std::mem::transmute::<*const c_void, FnData>(bd)),
            buffer_sub_data: (!bs.is_null()).then(|| std::mem::transmute::<*const c_void, FnSubData>(bs)),
            map_buffer_range: (!mb.is_null()).then(|| std::mem::transmute::<*const c_void, FnMap>(mb)),
            unmap_buffer: (!ub.is_null()).then(|| std::mem::transmute::<*const c_void, FnUnmap>(ub)),
            fence_sync: (!fs.is_null()).then(|| std::mem::transmute::<*const c_void, FnFence>(fs)),
            client_wait_sync: (!ws.is_null()).then(|| std::mem::transmute::<*const c_void, FnWait>(ws)),
            delete_sync: (!ds.is_null()).then(|| std::mem::transmute::<*const c_void, FnDelSync>(ds)),
            blend_equation: (!be.is_null()).then(|| std::mem::transmute::<*const c_void, FnU>(be)),
            bind_sampler: (!sa.is_null()).then(|| std::mem::transmute::<*const c_void, FnUU>(sa)),
            client_active_texture: (!ct.is_null()).then(|| std::mem::transmute::<*const c_void, FnU>(ct)),
            bind_vertex_array: (!va.is_null()).then(|| std::mem::transmute::<*const c_void, FnU>(va)),
            enable_vertex_attrib: (!ea.is_null()).then(|| std::mem::transmute::<*const c_void, FnU>(ea)),
            disable_vertex_attrib: (!da.is_null()).then(|| std::mem::transmute::<*const c_void, FnU>(da)),
            get_vertex_attrib: (!ga.is_null()).then(|| std::mem::transmute::<*const c_void, FnGetAttrib>(ga)),
        }
    };
    let _ = EXT.set(ext);
    true
}

fn ext() -> Ext {
    EXT.get().copied().unwrap_or_default()
}

pub fn use_program(p: i32) {
    if let Some(f) = ext().use_program {
        f(p as u32);
    }
}
pub fn bind_framebuffer(target: u32, fbo: u32) {
    if let Some(f) = ext().bind_framebuffer {
        f(target, fbo);
    }
}
pub fn active_texture(unit: u32) {
    if let Some(f) = ext().active_texture {
        f(unit);
    }
}
pub fn bind_buffer(target: u32, buf: u32) {
    if let Some(f) = ext().bind_buffer {
        f(target, buf);
    }
}
pub fn client_active_texture(unit: u32) {
    if let Some(f) = ext().client_active_texture {
        f(unit);
    }
}
pub fn blend_equation(mode: u32) {
    if let Some(f) = ext().blend_equation {
        f(mode);
    }
}
pub fn bind_sampler(unit: u32, sampler: u32) {
    if let Some(f) = ext().bind_sampler {
        f(unit, sampler);
    }
}
pub fn bind_vertex_array(array: u32) {
    if let Some(f) = ext().bind_vertex_array {
        f(array);
    }
}
/// How many generic vertex arrays there are (at most 32 are looked at).
pub fn vertex_attribs() -> u32 {
    let e = ext();
    if e.get_vertex_attrib.is_none() || e.enable_vertex_attrib.is_none() || e.disable_vertex_attrib.is_none() {
        return 0;
    }
    get_integer(MAX_VERTEX_ATTRIBS).clamp(0, 32) as u32
}
pub fn vertex_attrib_enabled(i: u32) -> bool {
    let mut v = 0i32;
    if let Some(f) = ext().get_vertex_attrib {
        // SAFETY: one integer is written for this name.
        unsafe { f(i, VERTEX_ATTRIB_ARRAY_ENABLED, &mut v) };
    }
    v != 0
}
pub fn enable_vertex_attrib(i: u32, on: bool) {
    let e = ext();
    if let Some(f) = if on { e.enable_vertex_attrib } else { e.disable_vertex_attrib } {
        f(i);
    }
}
pub fn has_framebuffers() -> bool {
    let e = ext();
    e.bind_framebuffer.is_some() && e.gen_framebuffers.is_some() && e.framebuffer_texture_2d.is_some()
}
pub fn gen_framebuffer() -> u32 {
    let mut f = 0u32;
    if let Some(g) = ext().gen_framebuffers {
        // SAFETY: one name written to `f`.
        unsafe { g(1, &mut f) };
    }
    f
}
pub fn delete_framebuffer(fbo: u32) {
    if let Some(d) = ext().delete_framebuffers {
        // SAFETY: one name read from `fbo`.
        unsafe { d(1, &fbo) };
    }
}
pub fn framebuffer_texture_2d(target: u32, attachment: u32, textarget: u32, tex: u32, level: i32) {
    if let Some(f) = ext().framebuffer_texture_2d {
        f(target, attachment, textarget, tex, level);
    }
}

// ── GDI ──────────────────────────────────────────────────────────────────────────────────────

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TextMetricW {
    pub tmHeight: i32,
    pub tmAscent: i32,
    pub tmDescent: i32,
    pub tmInternalLeading: i32,
    pub tmExternalLeading: i32,
    pub tmAveCharWidth: i32,
    pub tmMaxCharWidth: i32,
    pub tmWeight: i32,
    pub tmOverhang: i32,
    pub tmDigitizedAspectX: i32,
    pub tmDigitizedAspectY: i32,
    pub tmFirstChar: u16,
    pub tmLastChar: u16,
    pub tmDefaultChar: u16,
    pub tmBreakChar: u16,
    pub tmItalic: u8,
    pub tmUnderlined: u8,
    pub tmStruckOut: u8,
    pub tmPitchAndFamily: u8,
    pub tmCharSet: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct KerningPair {
    pub first: u16,
    pub second: u16,
    pub amount: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GlyphMetrics {
    pub black_box_x: u32,
    pub black_box_y: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub cell_inc_x: i16,
    pub cell_inc_y: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Fixed {
    fract: u16,
    value: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Mat2 {
    m11: Fixed,
    m12: Fixed,
    m21: Fixed,
    m22: Fixed,
}

pub const FW_DONTCARE: i32 = 0;
pub const FW_NORMAL: i32 = 400;
pub const FW_MEDIUM: i32 = 500;
pub const FW_SEMIBOLD: i32 = 600;
pub const DEFAULT_CHARSET: u32 = 1;
pub const OUT_DEFAULT_PRECIS: u32 = 0;
pub const OUT_TT_ONLY_PRECIS: u32 = 7;
pub const CLIP_DEFAULT_PRECIS: u32 = 0;
pub const ANTIALIASED_QUALITY: u32 = 4;
pub const DEFAULT_PITCH: u32 = 0;
const GGO_GRAY8_BITMAP: u32 = 6;
const GDI_ERROR: u32 = 0xFFFF_FFFF;

// SAFETY: the documented gdi32.dll exports with their C signatures.
#[link(name = "gdi32")]
unsafe extern "system" {
    pub safe fn CreateCompatibleDC(dc: Handle) -> Handle;
    pub safe fn DeleteDC(dc: Handle) -> i32;
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        orient: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        outprec: u32,
        clipprec: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> Handle;
    pub safe fn SelectObject(dc: Handle, obj: Handle) -> Handle;
    pub safe fn DeleteObject(obj: Handle) -> i32;
    fn GetTextFaceW(dc: Handle, n: i32, out: *mut u16) -> i32;
    fn GetTextMetricsW(dc: Handle, out: *mut TextMetricW) -> i32;
    fn GetKerningPairsW(dc: Handle, n: u32, out: *mut KerningPair) -> u32;
    fn GetGlyphOutlineW(
        dc: Handle,
        ch: u32,
        fmt: u32,
        gm: *mut GlyphMetrics,
        cb: u32,
        buf: *mut c_void,
        mat: *const Mat2,
    ) -> u32;
    fn AddFontMemResourceEx(data: *const c_void, size: u32, reserved: *mut c_void, count: *mut u32) -> Handle;
    pub safe fn RemoveFontMemResourceEx(h: Handle) -> i32;
    fn ChoosePixelFormat(dc: Handle, pfd: *const PixelFormatDescriptor) -> i32;
    safe fn SwapBuffers(dc: Handle) -> i32;
    fn SetPixelFormat(dc: Handle, fmt: i32, pfd: *const PixelFormatDescriptor) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn create_font(px: i32, weight: i32, out_precision: u32, face: &str) -> Handle {
    let w = wide(face);
    // SAFETY: `w` is a NUL-terminated UTF-16 face name that outlives the call.
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            out_precision,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            DEFAULT_PITCH,
            w.as_ptr(),
        )
    }
}

/// The face name selected into `dc`.
pub fn text_face(dc: Handle) -> Vec<u16> {
    let mut buf = [0u16; 64];
    // SAFETY: at most 64 UTF-16 units written to `buf`.
    unsafe { GetTextFaceW(dc, 64, buf.as_mut_ptr()) };
    let n = buf.iter().position(|&c| c == 0).unwrap_or(64);
    buf[..n].to_vec()
}

pub fn text_metrics(dc: Handle) -> TextMetricW {
    let mut tm = TextMetricW::default();
    // SAFETY: one TEXTMETRICW written to `tm`.
    unsafe { GetTextMetricsW(dc, &mut tm) };
    tm
}

/// The font's kerning pairs, read as `Fonts::Impl::atlas` reads them (0 or ≥ 100 000: none).
pub fn kerning_pairs(dc: Handle) -> Vec<KerningPair> {
    // SAFETY: a null buffer with count 0 asks for the number of pairs.
    let n = unsafe { GetKerningPairsW(dc, 0, std::ptr::null_mut()) };
    if n == 0 || n >= 100_000 {
        return Vec::new();
    }
    let mut v = vec![KerningPair::default(); n as usize];
    // SAFETY: room for `n` pairs.
    unsafe { GetKerningPairsW(dc, n, v.as_mut_ptr()) };
    v
}

/// `GetGlyphOutlineW(GGO_GRAY8_BITMAP)` with the identity matrix: the metrics and, when the glyph has
/// a bitmap, its bytes (rows padded to 4 bytes, values 0..64).
pub fn glyph_gray8(dc: Handle, cp: u32) -> (GlyphMetrics, Option<Vec<u8>>) {
    let one = Fixed { fract: 0, value: 1 };
    let zero = Fixed { fract: 0, value: 0 };
    let identity = Mat2 { m11: one, m12: zero, m21: zero, m22: one };
    let mut gm = GlyphMetrics::default();
    // SAFETY: a size query (no buffer); `gm` and `identity` are valid for the call.
    let size = unsafe { GetGlyphOutlineW(dc, cp, GGO_GRAY8_BITMAP, &mut gm, 0, std::ptr::null_mut(), &identity) };
    if size == GDI_ERROR || size == 0 {
        return (gm, None);
    }
    let mut buf = vec![0u8; size as usize];
    // SAFETY: `buf` holds the `size` bytes the query asked for.
    unsafe { GetGlyphOutlineW(dc, cp, GGO_GRAY8_BITMAP, &mut gm, size, buf.as_mut_ptr().cast::<c_void>(), &identity) };
    (gm, Some(buf))
}

/// Registers a font from memory for this process; 0 on failure.
pub fn add_font_mem(data: &'static [u8]) -> Handle {
    let mut count = 0u32;
    // SAFETY: GDI copies the font data during the call; `count` receives the number of faces.
    unsafe { AddFontMemResourceEx(data.as_ptr().cast::<c_void>(), data.len() as u32, std::ptr::null_mut(), &mut count) }
}

// ── user32, kernel32: the preview's window ───────────────────────────────────────────────────

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PixelFormatDescriptor {
    pub n_size: u16,
    pub n_version: u16,
    pub dw_flags: u32,
    pub i_pixel_type: u8,
    pub c_color_bits: u8,
    pub rest: [u8; 18],
    pub dw_layer_mask: u32,
    pub dw_visible_mask: u32,
    pub dw_damage_mask: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

type WndProc = extern "system" fn(Handle, u32, usize, isize) -> isize;

#[repr(C)]
struct WndClassA {
    style: u32,
    wnd_proc: WndProc,
    cls_extra: i32,
    wnd_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu_name: *const u8,
    class_name: *const u8,
}

const CS_OWNDC: u32 = 0x0020;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000_u32 as i32;
const PFD_DRAW_TO_WINDOW: u32 = 0x4;
const PFD_SUPPORT_OPENGL: u32 = 0x20;
const PFD_DOUBLEBUFFER: u32 = 0x1;
const MAPVK_VK_TO_VSC: u32 = 0;
const SW_SHOW: i32 = 5;
const PM_REMOVE: u32 = 1;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const WM_CLOSE: u32 = 0x0010;
const WM_SETCURSOR: u32 = 0x0020;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const HTCLIENT: usize = 1;

/// `MSG`.
#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: [i32; 2],
}

// SAFETY: the documented user32.dll / kernel32.dll exports with their C signatures.
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassA(wc: *const WndClassA) -> u16;
    fn CreateWindowExA(
        ex: u32,
        class: *const u8,
        title: *const u8,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Handle,
        menu: Handle,
        inst: Handle,
        param: *mut c_void,
    ) -> Handle;
    pub safe fn DefWindowProcA(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize;
    pub safe fn GetDC(hwnd: Handle) -> Handle;
    pub safe fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    pub safe fn DestroyWindow(hwnd: Handle) -> i32;
    fn AdjustWindowRect(r: *mut Rect, style: u32, menu: i32) -> i32;
    pub safe fn MapVirtualKeyA(code: u32, map: u32) -> u32;
    fn GetKeyNameTextA(lparam: i32, out: *mut u8, n: i32) -> i32;
    safe fn ShowWindow(hwnd: Handle, show: i32) -> i32;
    fn PeekMessageA(msg: *mut Msg, hwnd: Handle, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageA(msg: *const Msg) -> isize;
    fn GetClientRect(hwnd: Handle, r: *mut Rect) -> i32;
    safe fn GetKeyState(vk: i32) -> i16;
    safe fn LoadCursorA(inst: Handle, id: usize) -> Handle;
    safe fn SetCursor(cursor: Handle) -> Handle;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleA(name: *const u8) -> Handle;
}

/// What a shown window received (`GlWindow::events`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowEvent {
    Close,
    MouseMove(i32, i32),
    /// The left button: pressed, x, y.
    Button(bool, i32, i32),
    /// Wheel notches, up is positive.
    Wheel(f32),
    Char(u32),
    KeyDown {
        vk: i32,
        ctrl: bool,
        shift: bool,
    },
}

thread_local! {
    /// The events of this thread's shown window since the last `events` call; None before `show` (a capture's
    /// hidden window reads none).
    static EVENTS: RefCell<Option<Vec<WindowEvent>>> = const { RefCell::new(None) };
    /// The system cursor over the shown window (`IDC_*`).
    static CURSOR: Cell<usize> = const { Cell::new(IDC_ARROW) };
}

pub const IDC_ARROW: usize = 32512;
pub const IDC_IBEAM: usize = 32513;
pub const IDC_SIZEWE: usize = 32644;
pub const IDC_HAND: usize = 32649;

extern "system" fn wnd_proc(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    let shown = EVENTS.with_borrow(Option::is_some);
    let (x, y) = (i32::from(lp as u16 as i16), i32::from((lp >> 16) as u16 as i16));
    let event = match msg {
        _ if !shown => None,
        WM_CLOSE => Some(WindowEvent::Close),
        WM_MOUSEMOVE => Some(WindowEvent::MouseMove(x, y)),
        WM_LBUTTONDOWN => Some(WindowEvent::Button(true, x, y)),
        WM_LBUTTONUP => Some(WindowEvent::Button(false, x, y)),
        WM_MOUSEWHEEL => Some(WindowEvent::Wheel(f32::from((wp >> 16) as u16 as i16) / 120.0)),
        WM_CHAR => Some(WindowEvent::Char(wp as u32)),
        WM_KEYDOWN => Some(WindowEvent::KeyDown {
            vk: wp as i32,
            ctrl: GetKeyState(VK_CONTROL) < 0,
            shift: GetKeyState(VK_SHIFT) < 0,
        }),
        WM_SETCURSOR if lp as usize & 0xFFFF == HTCLIENT => {
            SetCursor(LoadCursorA(0, CURSOR.get()));
            return 1;
        }
        _ => None,
    };
    let Some(event) = event else { return DefWindowProcA(hwnd, msg, wp, lp) };
    EVENTS.with_borrow_mut(|q| q.get_or_insert_default().push(event));
    0
}

/// A hidden window with an OpenGL context current on this thread, made as the C++ preview made
/// its own (the same pixel format request).
pub struct GlWindow {
    pub hwnd: Handle,
    pub dc: Handle,
    pub rc: Handle,
}

impl GlWindow {
    pub fn create(w: i32, h: i32) -> Option<GlWindow> {
        GlWindow::with_version(w, h, None)
    }

    /// `core`: only the modern functions, of this version (32 for OpenGL 3.2), as newer versions of Minecraft have them.
    pub fn with_version(w: i32, h: i32, core: Option<i32>) -> Option<GlWindow> {
        // SAFETY: null asks for the executable's module.
        let inst = unsafe { GetModuleHandleA(std::ptr::null()) };
        let class = b"VigilPreviewRust\0";
        let wc = WndClassA {
            style: CS_OWNDC,
            wnd_proc,
            cls_extra: 0,
            wnd_extra: 0,
            instance: inst,
            icon: 0,
            cursor: 0,
            background: 0,
            menu_name: std::ptr::null(),
            class_name: class.as_ptr(),
        };
        // SAFETY: `wc` and its class name outlive the call (the name is static).
        unsafe { RegisterClassA(&wc) };
        let mut r = Rect { left: 0, top: 0, right: w, bottom: h };
        // SAFETY: `r` is valid for the call.
        unsafe { AdjustWindowRect(&mut r, WS_OVERLAPPEDWINDOW, 0) };
        // SAFETY: registered class, NUL-terminated strings, no parent or menu.
        let hwnd = unsafe {
            CreateWindowExA(
                0,
                class.as_ptr(),
                c"Vigil Preview (Rust)".as_ptr().cast(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                r.right - r.left,
                r.bottom - r.top,
                0,
                0,
                inst,
                std::ptr::null_mut(),
            )
        };
        if hwnd == 0 {
            return None;
        }
        let dc = GetDC(hwnd);
        let mut pfd = PixelFormatDescriptor {
            n_size: std::mem::size_of::<PixelFormatDescriptor>() as u16,
            n_version: 1,
            dw_flags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
            i_pixel_type: 0,
            c_color_bits: 32,
            ..PixelFormatDescriptor::default()
        };
        pfd.rest[13] = 24; // cDepthBits
        // SAFETY: `pfd` is a valid descriptor for both calls.
        unsafe {
            let fmt = ChoosePixelFormat(dc, &pfd);
            SetPixelFormat(dc, fmt, &pfd);
        }
        let mut rc = wglCreateContext(dc);
        if rc == 0 || wglMakeCurrent(dc, rc) == 0 {
            return None;
        }
        if let Some(version) = core {
            rc = modern::core_context(dc, rc, version)?;
        }
        Some(GlWindow { hwnd, dc, rc })
    }

    /// Shows the window; from now on it answers input (`events`).
    pub fn show(&self) {
        EVENTS.set(Some(Vec::new()));
        ShowWindow(self.hwnd, SW_SHOW);
    }

    /// Dispatches the thread's waiting messages: what the shown window received, in order.
    pub fn events(&self) -> Vec<WindowEvent> {
        let mut msg = Msg::default();
        // SAFETY: a writable MSG, then the message PeekMessageA wrote to it.
        unsafe {
            while PeekMessageA(&mut msg, 0, 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageA(&msg);
            }
        }
        EVENTS.with_borrow_mut(|q| q.as_mut().map(std::mem::take)).unwrap_or_default()
    }

    /// The client area's width and height.
    pub fn size(&self) -> (i32, i32) {
        let mut r = Rect::default();
        // SAFETY: a writable RECT.
        unsafe { GetClientRect(self.hwnd, &mut r) };
        (r.right, r.bottom)
    }

    /// The cursor over the window (`IDC_*`), from its next WM_SETCURSOR.
    pub fn set_cursor(&self, id: usize) {
        CURSOR.set(id);
    }

    pub fn swap_buffers(&self) {
        SwapBuffers(self.dc);
    }
}

impl Drop for GlWindow {
    fn drop(&mut self) {
        wglMakeCurrent(0, 0);
        wglDeleteContext(self.rc);
        ReleaseDC(self.hwnd, self.dc);
        DestroyWindow(self.hwnd);
    }
}

/// `MapVirtualKeyA` + `GetKeyNameTextA`, as `keyName` falls back to them.
pub fn key_name_text(vk: i32) -> Option<String> {
    let scan = MapVirtualKeyA(vk as u32, MAPVK_VK_TO_VSC);
    if scan == 0 {
        return None;
    }
    let mut buf = [0u8; 64];
    // SAFETY: at most 64 bytes written to `buf`.
    let n = unsafe { GetKeyNameTextA((scan << 16) as i32, buf.as_mut_ptr(), 64) };
    if n <= 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(64);
    Some(String::from_utf8_lossy(&buf[..len]).into_owned())
}

// ── The clipboard (the text field's Ctrl+V) ──────────────────────────────────────────────────

const CF_TEXT: u32 = 1;

#[link(name = "user32")]
unsafe extern "system" {
    pub safe fn OpenClipboard(owner: Handle) -> i32;
    pub safe fn CloseClipboard() -> i32;
    pub safe fn GetClipboardData(format: u32) -> Handle;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalLock(h: Handle) -> *const u8;
    fn GlobalUnlock(h: Handle) -> i32;
}

/// The clipboard's `CF_TEXT` bytes (up to the NUL), as `textField` reads them; None when it cannot be
/// opened or holds no text.
pub fn clipboard_text() -> Option<Vec<u8>> {
    if OpenClipboard(0) == 0 {
        return None;
    }
    let mut out = None;
    let h = GetClipboardData(CF_TEXT);
    if h != 0 {
        // SAFETY: CF_TEXT data is a NUL-terminated byte string that stays valid while it is locked and
        // the clipboard is open.
        unsafe {
            let p = GlobalLock(h);
            if !p.is_null() {
                out = Some(std::ffi::CStr::from_ptr(p.cast()).to_bytes().to_vec());
                GlobalUnlock(h);
            }
        }
    }
    CloseClipboard();
    out
}

// ── The clipboard (P7C: copy, and import of files copied in Explorer) ───────────────────────

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const GMEM_MOVEABLE: u32 = 0x0002;
const CP_UTF8: u32 = 65001;
const MAX_PATH: usize = 260;

#[link(name = "user32")]
unsafe extern "system" {
    pub safe fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: Handle) -> Handle;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalFree(mem: Handle) -> Handle;
    fn MultiByteToWideChar(cp: u32, flags: u32, s: *const u8, n: i32, w: *mut u16, wn: i32) -> i32;
    fn WideCharToMultiByte(
        cp: u32,
        flags: u32,
        w: *const u16,
        wn: i32,
        s: *mut u8,
        n: i32,
        default_char: *const u8,
        used_default: *mut i32,
    ) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn DragQueryFileW(drop: Handle, index: u32, file: *mut u16, n: u32) -> u32;
}

/// `copyToClipboard`: `text` (UTF-8, cut at the first NUL as the C string is) as `CF_UNICODETEXT`.
pub fn copy_to_clipboard(text: &[u8]) {
    if OpenClipboard(0) == 0 {
        return;
    }
    EmptyClipboard();
    let mut c = text[..text.iter().position(|&b| b == 0).unwrap_or(text.len())].to_vec();
    c.push(0);
    // SAFETY: `c` is NUL-terminated (length -1 reads up to it); the second call writes at most `n` units
    // into the locked block of `n` units; the block is handed to the clipboard or freed.
    unsafe {
        let n = MultiByteToWideChar(CP_UTF8, 0, c.as_ptr(), -1, std::ptr::null_mut(), 0);
        if n > 0 {
            let mem = GlobalAlloc(GMEM_MOVEABLE, n as usize * 2);
            if mem != 0 {
                let p = GlobalLock(mem) as *mut u16;
                if !p.is_null() {
                    MultiByteToWideChar(CP_UTF8, 0, c.as_ptr(), -1, p, n);
                    GlobalUnlock(mem);
                    if SetClipboardData(CF_UNICODETEXT, mem) == 0 {
                        GlobalFree(mem);
                    }
                } else {
                    GlobalFree(mem);
                }
            }
        }
    }
    CloseClipboard();
}

/// What the clipboard holds for an import (`readClipboardForImport`): up to 32 files copied in Explorer
/// (`CF_HDROP`), or else its text as UTF-8 (under 9 MB). The C++ UI converted the file names to the ANSI
/// code page (a file whose name the code page lacks then failed to open); here they stay wide paths, so
/// such a file opens — the same files for every name the code page can spell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardImport {
    pub files: Vec<std::path::PathBuf>,
    pub text: Vec<u8>,
}

pub fn read_clipboard_for_import() -> ClipboardImport {
    let mut out = ClipboardImport::default();
    if OpenClipboard(0) == 0 {
        return out;
    }
    let h = GetClipboardData(CF_HDROP);
    if h != 0 {
        // SAFETY: CF_HDROP data is an HDROP while locked; every buffer passed is as large as declared.
        unsafe {
            let drop = GlobalLock(h);
            if !drop.is_null() {
                let d = drop as Handle;
                let n = DragQueryFileW(d, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
                for i in 0..n.min(32) {
                    let mut path = [0u16; MAX_PATH];
                    if DragQueryFileW(d, i, path.as_mut_ptr(), MAX_PATH as u32) != 0 {
                        use std::os::windows::ffi::OsStringExt;
                        let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
                        out.files.push(std::path::PathBuf::from(std::ffi::OsString::from_wide(&path[..len])));
                    }
                }
                GlobalUnlock(h);
            }
        }
    }
    if out.files.is_empty() {
        let h = GetClipboardData(CF_UNICODETEXT);
        if h != 0 {
            // SAFETY: CF_UNICODETEXT is NUL-terminated UTF-16 while locked; the second call writes `n`
            // bytes into a buffer of `n` bytes.
            unsafe {
                let w = GlobalLock(h) as *const u16;
                if !w.is_null() {
                    let n = WideCharToMultiByte(
                        CP_UTF8,
                        0,
                        w,
                        -1,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                    );
                    if n > 1 && n < 9 * 1024 * 1024 {
                        let mut buf = vec![0u8; n as usize];
                        WideCharToMultiByte(
                            CP_UTF8,
                            0,
                            w,
                            -1,
                            buf.as_mut_ptr(),
                            n,
                            std::ptr::null(),
                            std::ptr::null_mut(),
                        );
                        buf.truncate(n as usize - 1);
                        out.text = buf;
                    }
                    GlobalUnlock(h);
                }
            }
        }
    }
    CloseClipboard();
    out
}

// ── Local time (the CRT's `localtime_s`, as the C++ UI reads it) ──────────────────────────────

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
}

unsafe extern "C" {
    fn _localtime64_s(tm: *mut Tm, t: *const i64) -> i32;
}

/// Broken-down local time of `t` (seconds since 1970) as `localtime_s` gives it: (year, month 1–12,
/// day, hour, minute, second); None where the CRT refuses (outside `0 ..= 32 536 799 999`, checked
/// first: with the default invalid-parameter handler the CRT would terminate the process).
pub fn local_time(t: i64) -> Option<(i32, i32, i32, i32, i32, i32)> {
    if !(0..=32_536_799_999).contains(&t) {
        return None;
    }
    let mut tm = Tm::default();
    // SAFETY: both pointers are valid for the call.
    let r = unsafe { _localtime64_s(&mut tm, &t) };
    if r != 0 {
        return None;
    }
    Some((tm.year + 1900, tm.mon + 1, tm.mday, tm.hour, tm.min, tm.sec))
}

// ── winmm: interface sounds ──────────────────────────────────────────────────────────────────

const SND_ASYNC: u32 = 0x0001;
const SND_NODEFAULT: u32 = 0x0002;
const SND_MEMORY: u32 = 0x0004;

#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u16, module: Handle, flags: u32) -> i32;
}

/// Stops any sound this process plays.
pub fn stop_sound() {
    // SAFETY: a null sound stops playback.
    unsafe { PlaySoundW(std::ptr::null(), 0, 0) };
}

/// Plays a WAV image asynchronously. The buffer must stay alive and unchanged while it plays (the
/// caller keeps it in a cache, as `playSound` does).
pub fn play_wav(wav: &'static [u8]) {
    // SAFETY: SND_MEMORY reads the WAV image at `wav`, which is 'static.
    unsafe { PlaySoundW(wav.as_ptr().cast::<u16>(), 0, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

// ── Memory (the test programs) ───────────────────────────────────────────────────────────────

#[repr(C)]
#[derive(Default)]
struct JobLimits {
    times: [i64; 2],
    flags: u32,
    sets: [usize; 2],
    active: u32,
    affinity: usize,
    classes: [u32; 2],
    io: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peaks: [usize; 2],
}

#[repr(C)]
#[derive(Default)]
struct MemoryCounters {
    size: u32,
    faults: u32,
    sets: [usize; 6],
    commit: usize,
    commit_peak: usize,
}

// SAFETY: the documented kernel32.dll exports with their C signatures.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, size: u32) -> i32;
    safe fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    safe fn GetCurrentProcess() -> Handle;
    fn K32GetProcessMemoryInfo(process: Handle, out: *mut MemoryCounters, size: u32) -> i32;
}

/// From now on Windows gives this program no more than `mb` of memory: a leak ends a test program, not the computer. Every
/// test program that draws calls it first.
pub fn limit_memory(mb: usize) {
    const PROCESS_MEMORY: u32 = 0x100;
    let limits = JobLimits { flags: PROCESS_MEMORY, process_memory: mb << 20, ..JobLimits::default() };
    // SAFETY: a job without a name; `limits` is JOBOBJECT_EXTENDED_LIMIT_INFORMATION (class 9) with its size. The handle stays open:
    // the limit lasts as long as the program.
    let ok = unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        SetInformationJobObject(job, 9, (&raw const limits).cast(), size_of::<JobLimits>() as u32) != 0
            && AssignProcessToJobObject(job, GetCurrentProcess()) != 0
    };
    assert!(ok, "the memory limit could not be set");
}

/// The most memory this program had at any time, in MB.
pub fn peak_memory_mb() -> usize {
    let mut m = MemoryCounters { size: size_of::<MemoryCounters>() as u32, ..MemoryCounters::default() };
    // SAFETY: `m` is PROCESS_MEMORY_COUNTERS with its size.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size_of::<MemoryCounters>() as u32) };
    m.commit_peak >> 20
}
