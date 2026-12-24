//! Vigil's picture, drawn by the game (docs/plans/MC_26.md, "Drawing without OpenGL"). From 26.4 on Minecraft may draw with Vulkan, which
//! Vigil does not speak. But the game collects its own interface anew for every frame, as a list of elements, and whatever draws these also
//! draws Vigil's, if they are of the same kind.
//!
//! * [`backend`] stands where OpenGL does otherwise: the toolkit gives it a frame, and it is kept, as quads (`vigil_ui::flat`).
//! * [`Picture::begin`] puts a class of Vigil's in the place of the game's notes in the corner (`java/src/VigilToasts.java`), which the
//!   game asks last. From then on the game calls Vigil for every frame (`sys/entries.rs`).
//! * [`Picture::show`] then hands over what was kept, as elements (`java/src/VigilPicture.java`), on top of everything.
//!
//! An error in an element would end the game, so nothing is handed over that is not complete, or whose texture is closed.

use super::ids::{Find, bindings, int, keep, object, static_object, yes};
use crate::game::sampler::BindingReport;
use crate::game::{bootstrap, bytecode, hookless, jvm};
use crate::{log, names, sys};
use std::collections::{HashMap, VecDeque};
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Native, Obj, jni_failed};
use vigil_jni::record;
use vigil_ui::draw::{Backend, DrawList, Format, Frame, Texture, TextureId, TextureOp};
use vigil_ui::flat::{Flat, Part};
use vigil_ui::gfx::usual_backend;

bindings! {
    c"net/minecraft/client/Minecraft" {
        method window = c"getWindow" c"()Lcom/mojang/blaze3d/platform/Window;";
        field options = c"options" c"Lnet/minecraft/client/Options;";
        field gui = c"gui" c"Lnet/minecraft/client/gui/Gui;";
        field notes = c"toastManager" c"Lnet/minecraft/client/gui/components/toasts/ToastManager;" [before V26_2];
    }
    c"net/minecraft/client/gui/Gui" {
        field notes_of_gui = c"toastManager" c"Lnet/minecraft/client/gui/components/toasts/ToastManager;" [since V26_2];
    }
    c"com/mojang/blaze3d/platform/Window" {
        method gui_scale = c"getGuiScale" c"()I";
    }
    c"net/minecraft/client/gui/GuiGraphics" {
        field collected = c"guiRenderState" c"Lnet/minecraft/client/gui/render/state/GuiRenderState;";
        method next_layer = c"nextStratum" c"()V";
        method blur_below = c"blurBeforeThisStratum" c"()V";
    }
    c"net/minecraft/client/gui/render/state/GuiRenderState" {
        method add_element = c"submitGuiElement" c"(Lnet/minecraft/client/gui/render/state/GuiElementRenderState;)V";
    }
    c"net/minecraft/client/gui/navigation/ScreenRectangle" {
        class rectangle;
        method new_rectangle = c"<init>" c"(IIII)V";
    }
    c"net/minecraft/client/gui/render/TextureSetup" {
        class setups;
        static_method no_texture = c"noTexture" c"()Lnet/minecraft/client/gui/render/TextureSetup;";
        static_method one_texture = c"singleTexture" c"(Lcom/mojang/blaze3d/textures/GpuTextureView;Lcom/mojang/blaze3d/textures/GpuSampler;)Lnet/minecraft/client/gui/render/TextureSetup;";
    }
    c"net/minecraft/client/renderer/RenderPipelines" {
        value plain = c"GUI" c"Lcom/mojang/blaze3d/pipeline/RenderPipeline;";
        value textured = c"GUI_TEXTURED" c"Lcom/mojang/blaze3d/pipeline/RenderPipeline;";
    }
    c"com/mojang/blaze3d/systems/RenderSystem" {
        class system;
        static_method device = c"getDevice" c"()Lcom/mojang/blaze3d/systems/GpuDevice;";
        static_method samplers = c"getSamplerCache" c"()Lcom/mojang/blaze3d/systems/SamplerCache;";
    }
    c"com/mojang/blaze3d/systems/SamplerCache" {
        method sampler = c"getClampToEdge" c"(Lcom/mojang/blaze3d/textures/FilterMode;)Lcom/mojang/blaze3d/textures/GpuSampler;";
    }
    c"com/mojang/blaze3d/textures/FilterMode" {
        value nearest = c"NEAREST" c"Lcom/mojang/blaze3d/textures/FilterMode;";
    }
    c"com/mojang/blaze3d/systems/GpuDevice" {
        method new_texture = c"createTexture" c"(Ljava/lang/String;ILcom/mojang/blaze3d/textures/TextureFormat;IIII)Lcom/mojang/blaze3d/textures/GpuTexture;";
        method new_view = c"createTextureView" c"(Lcom/mojang/blaze3d/textures/GpuTexture;)Lcom/mojang/blaze3d/textures/GpuTextureView;";
        method commands = c"createCommandEncoder" c"()Lcom/mojang/blaze3d/systems/CommandEncoder;";
    }
    c"com/mojang/blaze3d/systems/CommandEncoder" {
        method write_of = c"writeToTexture" c"(Lcom/mojang/blaze3d/textures/GpuTexture;Ljava/nio/ByteBuffer;Lcom/mojang/blaze3d/platform/NativeImage$Format;IIIIII)V" [before V26_2];
        method write = c"writeToTexture" c"(Lcom/mojang/blaze3d/textures/GpuTexture;Ljava/nio/ByteBuffer;IIIIII)V" [since V26_2];
    }
    c"com/mojang/blaze3d/platform/NativeImage$Format" {
        value rgba = c"RGBA" c"Lcom/mojang/blaze3d/platform/NativeImage$Format;" [before V26_2];
    }
    c"com/mojang/blaze3d/textures/TextureFormat" {
        value rgba8 = c"RGBA8" c"Lcom/mojang/blaze3d/textures/TextureFormat;";
    }
    c"com/mojang/blaze3d/textures/GpuTextureView" {
        method is_closed = c"isClosed" c"()Z";
    }
    c"java/lang/AutoCloseable" {
        method close = c"close" c"()V";
    }
}

/// `GpuTexture.USAGE_COPY_DST | USAGE_TEXTURE_BINDING`: written to by Vigil, read when it is drawn.
const USAGE: i32 = 1 | 4;
/// Numbers a corner takes in `VigilPicture`.
const CORNER: i32 = 5;
/// Frames that a texture stays open after it was shown last: what the game has collected it draws later.
const FRAMES_OPEN: u64 = 8;

/// Whether the game draws Vigil's picture.
static DRAWS: AtomicBool = AtomicBool::new(false);
/// Whether the game calls Vigil for every frame: it draws Vigil's picture, or is 1.8.9 and lets Vigil draw into its own.
static CALLS: AtomicBool = AtomicBool::new(false);
/// `VigilToasts.nativeDraw` and `VigilNotes.nativeDraw` (`sys/entries.rs`).
static NATIVE_DRAW: AtomicUsize = AtomicUsize::new(0);
static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());
/// The game's own textures that Vigil shows (faces): their numbers, and their views as weak references. The game throws them away as it likes.
static HOSTS: Mutex<Vec<(u32, Obj)>> = Mutex::new(Vec::new());

fn lock<T>(of: &'static Mutex<T>) -> MutexGuard<'static, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn draws() -> bool {
    DRAWS.load(Ordering::Acquire)
}

pub fn calls() -> bool {
    CALLS.load(Ordering::Acquire)
}

pub fn set_native(address: usize) {
    NATIVE_DRAW.store(address, Ordering::Release);
}

/// What the toolkit has drawn since the game was here last.
#[derive(Debug)]
enum Job {
    Show {
        of: u32,
        /// In units of the window: pixels.
        size: [i32; 2],
        flat: Arc<Flat>,
        /// Another number: another picture than the last one of this renderer.
        version: u64,
        textures: Vec<TextureOp>,
    },
    End {
        of: u32,
    },
}

/// Keeps the frames of one renderer of the toolkit, whose textures have numbers of their own.
#[derive(Debug)]
struct Recorder {
    of: u32,
    /// The picture shown last. A menu that rests is the same picture in every frame, of ten thousand quads: it is taken apart once.
    last: DrawList,
    flat: Arc<Flat>,
    version: u64,
}

impl Recorder {
    fn new() -> Recorder {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let of = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        Recorder { of, last: DrawList::default(), flat: Arc::default(), version: 0 }
    }
}

impl Backend for Recorder {
    fn draw(&mut self, frame: &Frame<'_>) {
        if !frame.list.is_like(&self.last) {
            self.last.copy_from(frame.list);
            // (Where the game has not been here since, the picture before this one is still wanted.)
            match Arc::get_mut(&mut self.flat) {
                Some(flat) => flat.fill(frame.list),
                None => self.flat = Arc::new(Flat::of(frame.list)),
            }
            self.version += 1;
        }
        lock(&JOBS).push(Job::Show {
            of: self.of,
            size: [frame.width, frame.height],
            flat: self.flat.clone(),
            version: self.version,
            textures: frame.textures.to_vec(),
        });
    }
    fn release(&mut self, _: &[TextureOp]) {
        lock(&JOBS).push(Job::End { of: self.of });
    }
}

/// OpenGL into the picture that the game is making, which it shows in the window only later (1.8.9).
struct IntoTheGames(Box<dyn Backend>);

impl std::fmt::Debug for IntoTheGames {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IntoTheGames")
    }
}

impl Backend for IntoTheGames {
    fn draw(&mut self, frame: &Frame<'_>) {
        let Frame { width, height, list, textures, .. } = *frame;
        self.0.draw(&Frame { width, height, to_window: false, list, textures });
    }
    fn release(&mut self, textures: &[TextureOp]) {
        self.0.release(textures);
    }
}

/// OpenGL or the game: known only once the game is there, and so chosen at the first frame.
#[derive(Debug, Default)]
struct Chosen(Option<Box<dyn Backend>>);

impl Backend for Chosen {
    fn draw(&mut self, frame: &Frame<'_>) {
        let choose = || -> Box<dyn Backend> {
            match (draws(), calls()) {
                (true, _) => Box::new(Recorder::new()),
                (false, true) => Box::new(IntoTheGames(usual_backend())),
                (false, false) => usual_backend(),
            }
        };
        self.0.get_or_insert_with(choose).draw(frame);
    }
    fn release(&mut self, textures: &[TextureOp]) {
        if let Some(mut chosen) = self.0.take() {
            chosen.release(textures);
        }
    }
}

/// What the toolkit draws with inside a running game (`vigil_ui::gfx::set_backend`).
pub fn backend() -> Box<dyn Backend> {
    Box::<Chosen>::default()
}

/// The number for `Texture::Host` of a texture of the game's: the one it has already, or a new one. None: there is no texture.
pub fn number_of(env: &dyn Jni, view: Obj) -> Option<u32> {
    static LAST: AtomicU32 = AtomicU32::new(0);
    if view.is_null() {
        return None;
    }
    let mut hosts = lock(&HOSTS);
    if let Some((number, _)) = hosts.iter().find(|(_, weak)| env.is_same_object(*weak, view)) {
        return Some(*number);
    }
    hosts.retain(|(_, weak)| {
        let gone = env.is_same_object(*weak, Obj::NULL);
        if gone {
            env.delete_weak_global_ref(*weak);
        }
        !gone
    });
    let weak = env.new_weak_global_ref(view);
    if jni_failed(env) || weak.is_null() {
        return None;
    }
    let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    hosts.push((number, weak));
    Some(number)
}

/// A texture of the toolkit's in the game; all three are global references.
#[derive(Clone, Copy, Debug)]
struct Kept {
    texture: Obj,
    view: Obj,
    /// `TextureSetup`.
    setup: Obj,
    format: Format,
}

/// `VigilPicture`, and what is asked of it.
#[derive(Clone, Copy, Debug, Default)]
struct Element {
    class: Obj,
    new: Mid,
    /// `bytes`.
    bytes: Mid,
}

/// The game's side (module docs). It stays as long as the game does: the toolkit counts on its textures.
#[derive(Debug, Default)]
pub struct Picture {
    asked: bool,
    failed: bool,
    ids: Ids,
    element: Element,
    no_texture: Obj,
    frames: u64,
    textures: HashMap<(u32, TextureId), Kept>,
    /// What is to be closed, and after which frame.
    closing: VecDeque<(u64, Kept)>,
    /// The corners shown last, by renderer: of which picture, at which size of the game's units, and their `int[]` (a global reference).
    corners: HashMap<u32, ((u64, i32), Obj)>,
    /// Memory for them.
    numbers: Vec<i32>,
}

/// The game draws even though it has OpenGL: for a comparison, in the tests with a real game (`tests/real-game`).
fn wanted() -> bool {
    std::env::var_os("VIGIL_DATA_DIR").is_some() && std::env::var_os("VIGIL_DRAW_WITH_GAME").is_some()
}

impl Picture {
    /// On the game's thread, before the first frame: finds out who draws, once.
    pub fn begin(&mut self, env: &dyn Jni, find: Find, mc: Obj) {
        if std::mem::replace(&mut self.asked, true) {
            return;
        }
        if !names::is_modern() {
            if !record::replaying() && (cfg!(not(windows)) || wanted()) {
                match hookless::draw_after_the_game(env, mc, NATIVE_DRAW.load(Ordering::Acquire)) {
                    Ok(()) => {
                        record::stop("the game calls Vigil for its picture");
                        CALLS.store(true, Ordering::Release);
                        log::write(b"runtime", b"Vigil draws into the game's picture, when the game has drawn its own");
                    }
                    Err(what) => {
                        log::write(b"runtime", format!("Vigil cannot be seen in this game: {what}").as_bytes());
                    }
                }
            }
            return;
        }
        // (What a recording is of was drawn with OpenGL, whatever this computer has.)
        if record::replaying() || sys::win::has_gl_context() && !wanted() {
            return;
        }
        match self.replace_the_notes(env, find, mc) {
            Ok(()) => {
                // A tape has no place for it.
                record::stop("the game draws Vigil's picture");
                DRAWS.store(true, Ordering::Release);
                CALLS.store(true, Ordering::Release);
                log::write(b"runtime", b"the game draws Vigil's picture, together with its own interface");
            }
            Err(what) => {
                log::write(b"runtime", format!("Vigil cannot be seen in this game: {what}").as_bytes());
            }
        }
    }

    fn replace_the_notes(&mut self, env: &dyn Jni, find: Find, mc: Obj) -> Result<(), String> {
        let mut report = BindingReport::default();
        self.ids = Ids::find(env, find, &mut report);
        if report.missing > 0 {
            return Err(report.notes.join(", "));
        }
        let d = &self.ids;
        let loader = jvm::globals().inject_class_loader;
        let draw =
            Native { name: c"nativeDraw", sig: c"(Ljava/lang/Object;)V", fn_ptr: NATIVE_DRAW.load(Ordering::Acquire) };
        let class = |name: &'static CStr, bytes: &[u8], natives: &[Native]| {
            bootstrap::define_class(env, loader, name, bytes, natives).ok_or(format!("no {name:?}"))
        };
        let picture = class(c"VigilPicture", bytecode::VIGIL_PICTURE, &[])?;
        let toasts = class(c"VigilToasts", bytecode::VIGIL_TOASTS, &[draw])?;
        let new = env.get_method_id(
            picture,
            c"<init>",
            c"(Lcom/mojang/blaze3d/pipeline/RenderPipeline;Lnet/minecraft/client/gui/render/TextureSetup;Lnet/minecraft/client/gui/navigation/ScreenRectangle;[IIIZ)V",
        );
        if jni_failed(env) {
            return Err("VigilPicture's constructor".into());
        }
        let bytes = env.get_static_method_id(picture, c"bytes", c"([I)Ljava/nio/ByteBuffer;");
        if jni_failed(env) {
            return Err("VigilPicture.bytes".into());
        }
        self.element = Element { class: picture, new, bytes };
        self.no_texture = keep(env, static_object(env, d.setups, d.no_texture, &[]));
        if self.no_texture.is_null() {
            return Err("no element without a texture".into());
        }

        let new_toasts =
            env.get_method_id(toasts, c"<init>", c"(Lnet/minecraft/client/Minecraft;Lnet/minecraft/client/Options;)V");
        if jni_failed(env) {
            return Err("VigilToasts' constructor".into());
        }
        let options = env.get_object_field(mc, d.options);
        let notes = env.new_object(toasts, new_toasts, &[Arg::L(mc), Arg::L(options)]);
        env.delete_local_ref(options);
        env.delete_global_ref(toasts);
        if jni_failed(env) || notes.is_null() {
            return Err("VigilToasts could not be made".into());
        }
        if d.notes_of_gui.is_null() {
            env.set_object_field(mc, d.notes, notes);
        } else {
            let gui = env.get_object_field(mc, d.gui);
            if gui.is_null() {
                return Err("the game has no interface yet".into());
            }
            env.set_object_field(gui, d.notes_of_gui, notes);
            env.delete_local_ref(gui);
        }
        env.delete_local_ref(notes);
        if jni_failed(env) { Err("the game keeps its notes".into()) } else { Ok(()) }
    }

    /// Hands what the toolkit has drawn over to the game, which collects its interface in `graphics` (a `GuiGraphics`).
    pub fn show(&mut self, env: &dyn Jni, mc: Obj, graphics: Obj) {
        self.frames += 1;
        self.close_old(env);
        if lock(&JOBS).is_empty() {
            return;
        }
        if env.push_local_frame(64) != 0 {
            env.exception_clear();
            return;
        }
        let d = &self.ids;
        let scale = int(env, object(env, mc, d.window, &[]), d.gui_scale, &[]).unwrap_or(1).max(1);
        let to = env.get_object_field(graphics, d.collected);
        let mut may_blur = true;
        for job in std::mem::take(&mut *lock(&JOBS)) {
            match job {
                Job::Show { of, size, flat, version, textures } => {
                    self.make(env, of, &textures);
                    if !to.is_null() {
                        self.hand_over(env, (graphics, to), (of, size, &flat, version), scale, &mut may_blur);
                    }
                    for op in &textures {
                        if let TextureOp::Delete { id } = op
                            && let Some(kept) = self.textures.remove(&(of, *id))
                        {
                            self.closing.push_back((self.frames + FRAMES_OPEN, kept));
                        }
                    }
                }
                Job::End { of } => {
                    let last = self.frames + FRAMES_OPEN;
                    let ids: Vec<_> = self.textures.keys().filter(|(from, _)| *from == of).copied().collect();
                    self.closing.extend(ids.iter().filter_map(|id| self.textures.remove(id)).map(|kept| (last, kept)));
                    if let Some((_, array)) = self.corners.remove(&of) {
                        env.delete_global_ref(array);
                    }
                }
            }
        }
        env.pop_local_frame(Obj::NULL);
    }

    fn hand_over(
        &mut self,
        env: &dyn Jni,
        (graphics, to): (Obj, Obj),
        (of, [width, height], flat, version): (u32, [i32; 2], &Flat, u64),
        scale: i32,
        may_blur: &mut bool,
    ) {
        if flat.parts.is_empty() {
            return;
        }
        let corners = self.corners(env, of, flat, (version, scale));
        let d = &self.ids;
        // Rounded up: all of the window.
        let size = [width, height].map(|v| Arg::I((v + scale - 1) / scale));
        let area = env.new_object(d.rectangle, d.new_rectangle, &[Arg::I(0), Arg::I(0), size[0], size[1]]);
        if jni_failed(env) || corners.is_null() || area.is_null() {
            return self.complain("the game took no picture");
        }
        env.call_void_method(graphics, d.next_layer, &[]);
        let mut bad = jni_failed(env);
        for part in &flat.parts {
            let (texture, first, count) = match *part {
                // The game blurs once in a frame, and all or nothing.
                Part::Blur { strength } => {
                    if strength >= 0.5 && std::mem::replace(may_blur, false) {
                        env.call_void_method(graphics, d.next_layer, &[]);
                        bad |= jni_failed(env);
                        env.call_void_method(graphics, d.blur_below, &[]);
                        jni_failed(env); // a screen of the game's has blurred already
                    }
                    continue;
                }
                Part::Quads { texture, first, count } => (texture, first as i32, count as i32),
            };
            let (pipeline, setup) = match texture {
                Texture::None => (d.plain, self.no_texture),
                Texture::Own(id) => (d.textured, self.textures.get(&(of, id)).map_or(Obj::NULL, |t| t.setup)),
                Texture::Host(number) => (d.textured, self.of_host(env, number)),
            };
            if setup.is_null() {
                continue;
            }
            let element = env.new_object(
                self.element.class,
                self.element.new,
                &[
                    Arg::L(pipeline),
                    Arg::L(setup),
                    Arg::L(area),
                    Arg::L(corners),
                    Arg::I(first * CORNER),
                    Arg::I((first + count) * CORNER),
                    Arg::Z(texture != Texture::None),
                ],
            );
            if jni_failed(env) || element.is_null() {
                bad = true;
                break;
            }
            env.call_void_method(to, d.add_element, &[Arg::L(element)]);
            bad |= jni_failed(env);
            env.delete_local_ref(element);
            if matches!(texture, Texture::Host(_)) {
                env.delete_local_ref(setup);
            }
        }
        if bad {
            self.complain("the game took only a part of the picture");
        }
    }

    /// Once, not for every frame.
    fn complain(&mut self, what: &str) {
        if !std::mem::replace(&mut self.failed, true) {
            log::write(b"runtime", what.as_bytes());
        }
    }

    /// The `int[]` with these corners.
    fn corners(&mut self, env: &dyn Jni, of: u32, flat: &Flat, which: (u64, i32)) -> Obj {
        if let Some((last, array)) = self.corners.get(&of)
            && *last == which
        {
            return *array;
        }
        numbers(flat, which.1 as f32, &mut self.numbers);
        let array = keep(env, env.new_int_array(&self.numbers));
        let before = if array.is_null() { self.corners.remove(&of) } else { self.corners.insert(of, (which, array)) };
        if let Some((_, old)) = before {
            env.delete_global_ref(old);
        }
        array
    }

    /// The `TextureSetup` of a texture of the game's (a local reference), or null: the game may have closed it.
    fn of_host(&self, env: &dyn Jni, number: u32) -> Obj {
        let Some(weak) = lock(&HOSTS).iter().find(|(n, _)| *n == number).map(|(_, weak)| *weak) else {
            return Obj::NULL;
        };
        let view = env.new_local_ref(weak);
        if view.is_null() || yes(env, view, self.ids.is_closed) {
            return Obj::NULL;
        }
        let setup = self.setup(env, view);
        env.delete_local_ref(view);
        setup
    }

    /// A texture as the game's interface takes it, read without smoothing.
    fn setup(&self, env: &dyn Jni, view: Obj) -> Obj {
        let d = &self.ids;
        let samplers = static_object(env, d.system, d.samplers, &[]);
        let sampler = object(env, samplers, d.sampler, &[Arg::L(d.nearest)]);
        env.delete_local_ref(samplers);
        if sampler.is_null() {
            return Obj::NULL;
        }
        let setup = static_object(env, d.setups, d.one_texture, &[Arg::L(view), Arg::L(sampler)]);
        env.delete_local_ref(sampler);
        setup
    }

    /// Makes the new textures and changes the old ones.
    fn make(&mut self, env: &dyn Jni, of: u32, textures: &[TextureOp]) {
        for op in textures {
            let done = match op {
                TextureOp::Create { id, w, h, format, pixels } if *w > 0 && *h > 0 => {
                    self.create(env, *w, *h, *format).is_some_and(|kept| {
                        self.textures.insert((of, *id), kept);
                        self.write(env, kept, [0, 0, *w, *h], pixels)
                    })
                }
                TextureOp::Update { id, x, y, w, h, pixels } if *w > 0 && *h > 0 => {
                    let kept = self.textures.get(&(of, *id)).copied();
                    kept.is_some_and(|kept| self.write(env, kept, [*x, *y, *w, *h], pixels))
                }
                _ => true,
            };
            if !done {
                self.complain("a texture of Vigil's could not be made");
            }
        }
    }

    fn create(&self, env: &dyn Jni, w: i32, h: i32, format: Format) -> Option<Kept> {
        let d = &self.ids;
        let device = static_object(env, d.system, d.device, &[]);
        let name = env.new_string_utf(b"Vigil");
        let like = [Arg::L(name), Arg::I(USAGE), Arg::L(d.rgba8), Arg::I(w), Arg::I(h), Arg::I(1), Arg::I(1)];
        let texture = object(env, device, d.new_texture, &like);
        let view = if texture.is_null() { texture } else { object(env, device, d.new_view, &[Arg::L(texture)]) };
        let setup = if view.is_null() { view } else { self.setup(env, view) };
        if setup.is_null() {
            for part in [view, texture].into_iter().filter(|p| !p.is_null()) {
                self.close(env, part);
            }
            return None;
        }
        let [texture, view, setup] = [texture, view, setup].map(|o| keep(env, o));
        Some(Kept { texture, view, setup, format })
    }

    fn write(&self, env: &dyn Jni, kept: Kept, [x, y, w, h]: [i32; 4], pixels: &[u8]) -> bool {
        let d = &self.ids;
        let corners = env.new_int_array(&in_the_games_format(kept.format, pixels));
        if jni_failed(env) || corners.is_null() {
            return false;
        }
        let bytes = static_object(env, self.element.class, self.element.bytes, &[Arg::L(corners)]);
        env.delete_local_ref(corners);
        let device = static_object(env, d.system, d.device, &[]);
        let commands = object(env, device, d.commands, &[]);
        if bytes.is_null() || commands.is_null() {
            return false;
        }
        let mut given = vec![Arg::L(kept.texture), Arg::L(bytes)];
        if d.write.is_null() {
            given.push(Arg::L(d.rgba));
        }
        // Of the whole-sized picture, of the first layer.
        given.extend([0, 0, x, y, w, h].map(Arg::I));
        env.call_void_method(commands, if d.write.is_null() { d.write_of } else { d.write }, &given);
        let done = !jni_failed(env);
        for local in [bytes, commands, device] {
            env.delete_local_ref(local);
        }
        done
    }

    fn close(&self, env: &dyn Jni, what: Obj) {
        env.call_void_method(what, self.ids.close, &[]);
        jni_failed(env);
    }

    fn close_old(&mut self, env: &dyn Jni) {
        while self.closing.front().is_some_and(|(after, _)| *after < self.frames)
            && let Some((_, kept)) = self.closing.pop_front()
        {
            self.close(env, kept.view);
            self.close(env, kept.texture);
            for global in [kept.setup, kept.view, kept.texture] {
                env.delete_global_ref(global);
            }
        }
    }
}

/// The corners as `VigilPicture` takes them, in the units of the game's interface.
fn numbers(flat: &Flat, scale: f32, out: &mut Vec<i32>) {
    out.clear();
    out.reserve(flat.corners.len() * CORNER as usize);
    for c in &flat.corners {
        out.extend([c.pos[0] / scale, c.pos[1] / scale, c.uv[0], c.uv[1]].map(|v| v.to_bits() as i32));
        let [r, g, b, a] = c.color.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32);
        out.push((a << 24 | r << 16 | g << 8 | b) as i32);
    }
}

/// A texture's bytes, four to a pixel. How much of a letter is seen becomes the opacity of white, which the color is multiplied with.
fn in_the_games_format(format: Format, pixels: &[u8]) -> Vec<i32> {
    match format {
        Format::Alpha => pixels.iter().map(|a| i32::from_ne_bytes([255, 255, 255, *a])).collect(),
        Format::Rgba => pixels.chunks_exact(4).map(|p| i32::from_ne_bytes([p[0], p[1], p[2], p[3]])).collect(),
    }
}

#[cfg(test)]
mod tests;
