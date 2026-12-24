//! OpenGL 1.x and what came after it, as far as the old kind of drawing needs it (`gl1.rs`, and the highlight of 1.8.9): on Windows
//! from opengl32.dll, elsewhere from the library that the game has loaded (docs/plans/LINUX_MACOS.md, "Minecraft 1.8.9").
#![allow(unsafe_code)]
#![allow(non_snake_case, clippy::too_many_arguments, missing_debug_implementations)]

use crate::draw::Vertex;
use std::ffi::c_void;
use std::sync::OnceLock;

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
/// In a core profile, in place of `ALPHA`.
pub const RED: u32 = 0x1903;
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
pub(super) const FLOAT: u32 = 0x1406;
const UNSIGNED_INT: u32 = 0x1405;
const STREAM_DRAW: u32 = 0x88E0;
/// GL_MAP_WRITE_BIT | GL_MAP_UNSYNCHRONIZED_BIT | GL_MAP_INVALIDATE_RANGE_BIT
const MAP_WRITE_UNSYNCHRONIZED: u32 = 0x0002 | 0x0020 | 0x0004;
const SYNC_GPU_COMMANDS_COMPLETE: u32 = 0x9117;
const SYNC_FLUSH_COMMANDS_BIT: u32 = 1;
const ALREADY_SIGNALED: u32 = 0x911A;
const CONDITION_SATISFIED: u32 = 0x911C;

/// Where the functions are.
#[cfg(windows)]
pub(super) mod functions {
    use super::super::wglGetCurrentContext;
    use std::ffi::{CStr, c_void};

    // SAFETY: the documented opengl32.dll export with its C signature.
    #[link(name = "opengl32")]
    unsafe extern "system" {
        fn wglGetProcAddress(name: *const u8) -> *const c_void;
    }

    pub fn has_context() -> bool {
        wglGetCurrentContext() != 0
    }

    /// A function newer than OpenGL 1.1, by one of two names; null: this OpenGL does not have it.
    pub fn newer(a: &CStr, b: &CStr) -> *const c_void {
        let find = |name: &CStr| {
            // SAFETY: a NUL-terminated name; null when it is unknown.
            unsafe { wglGetProcAddress(name.as_ptr().cast()) }
        };
        let first = find(a);
        if first.is_null() { find(b) } else { first }
    }
}

/// Where the functions are: in the system's OpenGL, which is loaded when the first one is asked for. Vigil's library does not name it, for
/// Minecraft 26 may run where there is none.
#[cfg(not(windows))]
pub(super) mod functions {
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::sync::OnceLock;

    // SAFETY: the C library's, with their C signatures.
    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    const RTLD_NOW: c_int = 2;
    #[cfg(target_os = "macos")]
    const LIBRARY: &CStr = c"/System/Library/Frameworks/OpenGL.framework/OpenGL";
    #[cfg(target_os = "macos")]
    const CONTEXT: &CStr = c"CGLGetCurrentContext";
    #[cfg(not(target_os = "macos"))]
    const LIBRARY: &CStr = c"libGL.so.1";
    #[cfg(not(target_os = "macos"))]
    const CONTEXT: &CStr = c"glXGetCurrentContext";

    /// The address of a function of the system's OpenGL; null without one.
    pub fn find(name: &CStr) -> *const c_void {
        static OPENGL: OnceLock<usize> = OnceLock::new();
        // SAFETY: a NUL-terminated name. The library is a system's own and stays loaded: the game draws with it.
        let library = *OPENGL.get_or_init(|| unsafe { dlopen(LIBRARY.as_ptr(), RTLD_NOW) } as usize);
        if library == 0 {
            return std::ptr::null();
        }
        // SAFETY: the library is loaded, the name NUL-terminated.
        unsafe { dlsym(library as *mut c_void, name.as_ptr()) }
    }

    pub fn has_context() -> bool {
        let f = find(CONTEXT);
        if f.is_null() {
            return false;
        }
        // SAFETY: `CGLGetCurrentContext` and `glXGetCurrentContext` take nothing and give a pointer.
        !unsafe { std::mem::transmute::<*const c_void, extern "C" fn() -> *const c_void>(f)() }.is_null()
    }

    /// A function newer than OpenGL 1.1, by one of two names; null: this OpenGL does not have it.
    pub fn newer(a: &CStr, b: &CStr) -> *const c_void {
        #[cfg(target_os = "macos")]
        let of_the_context = |_: &CStr| std::ptr::null();
        // (GLX gives an address for names it does not know, too: so the library is asked first.)
        #[cfg(not(target_os = "macos"))]
        let of_the_context = |name: &CStr| {
            let f = find(c"glXGetProcAddressARB");
            if f.is_null() {
                return std::ptr::null();
            }
            // SAFETY: `glXGetProcAddressARB` takes a NUL-terminated name and gives a function's address.
            unsafe {
                std::mem::transmute::<*const c_void, extern "C" fn(*const c_char) -> *const c_void>(f)(name.as_ptr())
            }
        };
        [find(a), find(b)].into_iter().find(|f| !f.is_null()).unwrap_or_else(|| of_the_context(a))
    }
}

/// OpenGL 1.1's functions. The first ones take only values; the second ones take pointers and are wrapped below.
#[cfg(windows)]
macro_rules! opengl {
    (safe { $($s:ident($($a:ident: $t:ty),*) $(-> $r:ty)?;)* } pointers { $($p:ident($($pa:ident: $pt:ty),*) $(-> $pr:ty)?;)* }) => {
        // SAFETY: these are the documented opengl32.dll exports with their C signatures; the `safe` ones take only values.
        #[link(name = "opengl32")]
        unsafe extern "system" {
            $(pub safe fn $s($($a: $t),*) $(-> $r)?;)*
            $(pub(super) fn $p($($pa: $pt),*) $(-> $pr)?;)*
        }
    };
}

/// What a function gives that is not there.
#[cfg(not(windows))]
trait Nothing {
    const NOTHING: Self;
}
#[cfg(not(windows))]
impl Nothing for () {
    const NOTHING: Self = ();
}
#[cfg(not(windows))]
impl Nothing for u32 {
    const NOTHING: Self = 0;
}
#[cfg(not(windows))]
impl Nothing for *const u8 {
    const NOTHING: Self = std::ptr::null();
}

/// The same, each looked up once. Without an OpenGL they do nothing: a recording of 1.8.9 is replayed like that.
#[cfg(not(windows))]
macro_rules! opengl {
    (safe { $($s:ident($($a:ident: $t:ty),*) $(-> $r:ty)?;)* } pointers { $($p:ident($($pa:ident: $pt:ty),*) $(-> $pr:ty)?;)* }) => {
        struct Functions {
            $($s: Option<extern "C" fn($($t),*) $(-> $r)?>,)*
            $($p: Option<unsafe extern "C" fn($($pt),*) $(-> $pr)?>,)*
        }
        static NONE: Functions = Functions { $($s: None,)* $($p: None,)* };

        fn functions() -> &'static Functions {
            static FUNCTIONS: OnceLock<Functions> = OnceLock::new();
            if FUNCTIONS.get().is_none() && !functions::has_context() {
                return &NONE;
            }
            // SAFETY: each address is null or the function of that name, whose C signature is the type it is taken for.
            FUNCTIONS.get_or_init(|| unsafe {
                Functions {
                    $($s: std::mem::transmute::<*const c_void, Option<extern "C" fn($($t),*) $(-> $r)?>>(functions::find(name(concat!(stringify!($s), "\0")))),)*
                    $($p: std::mem::transmute::<*const c_void, Option<unsafe extern "C" fn($($pt),*) $(-> $pr)?>>(functions::find(name(concat!(stringify!($p), "\0")))),)*
                }
            })
        }

        $(pub fn $s($($a: $t),*) $(-> $r)? { functions().$s.map_or(Nothing::NOTHING, |f| f($($a),*)) })*
        $(
            /// # Safety
            /// As OpenGL has it for its pointers.
            pub(super) unsafe fn $p($($pa: $pt),*) $(-> $pr)? {
                // SAFETY: the caller's promise.
                functions().$p.map_or(Nothing::NOTHING, |f| unsafe { f($($pa),*) })
            }
        )*
    };
}

#[cfg(not(windows))]
fn name(text: &'static str) -> &'static std::ffi::CStr {
    std::ffi::CStr::from_bytes_until_nul(text.as_bytes()).unwrap_or_default()
}

opengl! {
    safe {
        glBegin(mode: u32);
        glEnd();
        glVertex2f(x: f32, y: f32);
        glVertex3d(x: f64, y: f64, z: f64);
        glLineWidth(width: f32);
        glTranslated(x: f64, y: f64, z: f64);
        glRotatef(angle: f32, x: f32, y: f32, z: f32);
        glScalef(x: f32, y: f32, z: f32);
        glColor4f(r: f32, g: f32, b: f32, a: f32);
        glColor3f(r: f32, g: f32, b: f32);
        glTexCoord2f(s: f32, t: f32);
        glEnable(cap: u32);
        glDisable(cap: u32);
        glBlendFunc(s: u32, d: u32);
        glPushAttrib(mask: u32);
        glPopAttrib();
        glPushClientAttrib(mask: u32);
        glPopClientAttrib();
        glGetError() -> u32;
        glMatrixMode(mode: u32);
        glPushMatrix();
        glPopMatrix();
        glLoadIdentity();
        glOrtho(l: f64, r: f64, b: f64, t: f64, n: f64, f: f64);
        glViewport(x: i32, y: i32, w: i32, h: i32);
        glDepthMask(flag: u8);
        glColorMask(r: u8, g: u8, b: u8, a: u8);
        glShadeModel(mode: u32);
        glPolygonMode(face: u32, mode: u32);
        glPixelStorei(pname: u32, param: i32);
        glTexEnvi(target: u32, pname: u32, param: i32);
        glScissor(x: i32, y: i32, w: i32, h: i32);
        glBindTexture(target: u32, tex: u32);
        glTexParameteri(target: u32, pname: u32, param: i32);
        glCopyTexSubImage2D(target: u32, level: i32, xo: i32, yo: i32, x: i32, y: i32, w: i32, h: i32);
        glClearColor(r: f32, g: f32, b: f32, a: f32);
        glClear(mask: u32);
        glFinish();
        glFlush();
        glEnableClientState(array: u32);
        glDisableClientState(array: u32);
    }
    pointers {
        glVertexPointer(size: i32, ty: u32, stride: i32, data: *const c_void);
        glTexCoordPointer(size: i32, ty: u32, stride: i32, data: *const c_void);
        glColorPointer(size: i32, ty: u32, stride: i32, data: *const c_void);
        glDrawElements(mode: u32, count: i32, ty: u32, indices: *const c_void);
        glGetIntegerv(pname: u32, out: *mut i32);
        glGetString(name: u32) -> *const u8;
        glGenTextures(n: i32, out: *mut u32);
        glDeleteTextures(n: i32, tex: *const u32);
        glTexImage2D(t: u32, level: i32, ifmt: i32, w: i32, h: i32, border: i32, fmt: u32, ty: u32, data: *const c_void);
        glTexSubImage2D(t: u32, level: i32, xo: i32, yo: i32, w: i32, h: i32, fmt: u32, ty: u32, data: *const c_void);
        glReadPixels(x: i32, y: i32, w: i32, h: i32, fmt: u32, ty: u32, data: *mut c_void);
    }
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
    assert!(fmt == ALPHA || fmt == RED);
    assert!(data.len() >= (w.max(0) as usize) * (h.max(0) as usize));
    // SAFETY: `data` covers w*h single-byte pixels.
    unsafe { glTexSubImage2D(TEXTURE_2D, 0, x, y, w, h, fmt, UNSIGNED_BYTE, data.as_ptr().cast::<c_void>()) };
}

/// A frame's vertices and indices as `with_triangles` gave them to OpenGL.
#[derive(Debug)]
pub struct Triangles<'a> {
    pub(super) vertices: &'a [Vertex],
    pub(super) indices: &'a [u32],
    pub(super) buffers: bool,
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
pub(super) fn upload(buffers: &mut FrameBuffers, vertices: &[Vertex], indices: &[u32]) -> bool {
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
pub(super) fn mark(buffers: &mut FrameBuffers) {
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

/// Resolves the extension entry points once a context is current (`glx::load`). False: no context.
pub fn ext_load() -> bool {
    if EXT.get().is_some() {
        return true;
    }
    if !functions::has_context() {
        return false;
    }
    // SAFETY: each non-null pointer is the named GL entry point, whose C signature is the type it is
    // cast to (OpenGL 2.0 / ARB_framebuffer_object / EXT_framebuffer_object).
    let ext = unsafe {
        let f = functions::newer;
        let u = f(c"glUseProgram", c"glUseProgramObjectARB");
        let bf = f(c"glBindFramebuffer", c"glBindFramebufferEXT");
        let at = f(c"glActiveTexture", c"glActiveTextureARB");
        let bb = f(c"glBindBuffer", c"glBindBufferARB");
        let gf = f(c"glGenFramebuffers", c"glGenFramebuffersEXT");
        let df = f(c"glDeleteFramebuffers", c"glDeleteFramebuffersEXT");
        let ft = f(c"glFramebufferTexture2D", c"glFramebufferTexture2DEXT");
        let gb = f(c"glGenBuffers", c"glGenBuffersARB");
        let db = f(c"glDeleteBuffers", c"glDeleteBuffersARB");
        let bd = f(c"glBufferData", c"glBufferDataARB");
        let bs = f(c"glBufferSubData", c"glBufferSubDataARB");
        let mb = f(c"glMapBufferRange", c"glMapBufferRange");
        let ub = f(c"glUnmapBuffer", c"glUnmapBufferARB");
        let fs = f(c"glFenceSync", c"glFenceSync");
        let ws = f(c"glClientWaitSync", c"glClientWaitSync");
        let ds = f(c"glDeleteSync", c"glDeleteSync");
        let be = f(c"glBlendEquation", c"glBlendEquationEXT");
        let sa = f(c"glBindSampler", c"glBindSampler");
        let ct = f(c"glClientActiveTexture", c"glClientActiveTextureARB");
        let va = f(c"glBindVertexArray", c"glBindVertexArrayAPPLE");
        let ea = f(c"glEnableVertexAttribArray", c"glEnableVertexAttribArrayARB");
        let da = f(c"glDisableVertexAttribArray", c"glDisableVertexAttribArrayARB");
        let ga = f(c"glGetVertexAttribiv", c"glGetVertexAttribivARB");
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
