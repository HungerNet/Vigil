use super::super::fake::{Fake, V, VERSIONS};
use super::*;
use crate::names::{Named, Naming};
use vigil_detection::rules::Game;
use vigil_ui::draw::{Command, DrawList, Shape, Vertex};

const TOASTS: &str = "net/minecraft/client/gui/components/toasts/ToastManager";

struct TheGame {
    java: Named<Fake>,
    mc: Obj,
    /// Who holds the notes.
    owner: Obj,
    graphics: Obj,
    collected: Obj,
}

fn game(naming: Naming) -> TheGame {
    names::set(naming);
    let java = Fake::new(naming);
    let window = java.add("com/mojang/blaze3d/platform/Window", &[("getGuiScale", V::I(3))]);
    let options = java.add("net/minecraft/client/Options", &[]);
    let gui = java.add("net/minecraft/client/gui/Gui", &[]);
    let mc = java.add(
        "net/minecraft/client/Minecraft",
        &[("getWindow", V::L(window)), ("options", V::L(options)), ("gui", V::L(gui))],
    );
    let collected = java.add("net/minecraft/client/gui/render/state/GuiRenderState", &[]);
    let graphics = java.add("net/minecraft/client/gui/GuiGraphics", &[("guiRenderState", V::L(collected))]);
    let owner = if naming.game() >= Game::V26_2 { gui } else { mc };
    java.set(owner, "toastManager", V::L(java.add(TOASTS, &[])));
    TheGame { java: Named(java), mc, owner, graphics, collected }
}

fn find(env: &dyn Jni, name: &CStr) -> Obj {
    let class = env.find_class(name);
    if jni_failed(env) { Obj::NULL } else { class }
}

/// What is told is the process's: these tests run one after another, and leave everything as it was.
fn alone(test: impl FnOnce()) {
    let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    lock(&JOBS).clear();
    test();
    DRAWS.store(false, Ordering::Release);
    CALLS.store(false, Ordering::Release);
    lock(&JOBS).clear();
    lock(&HOSTS).clear();
    names::set(Naming::Readable);
}

fn later() -> impl Iterator<Item = Naming> {
    VERSIONS.into_iter().filter(|n| n.game() >= Game::V1_21_11)
}

/// A square, 3 pixels wide, `x` pixels from the left.
fn square(list: &mut DrawList, x: f32, texture: Texture) {
    list.open();
    for (dx, dy) in [(0.0, 0.0), (3.0, 0.0), (3.0, 3.0), (0.0, 3.0)] {
        list.vertices.push(Vertex { pos: [x + dx, dy], uv: [dx / 3.0, dy / 3.0], color: [1.0, 0.5, 0.0, 1.0] });
    }
    list.close(Shape::Quads, texture, None);
}

fn frame(to: &mut dyn Backend, list: &DrawList, textures: &[TextureOp]) {
    to.draw(&Frame { width: 1000, height: 600, to_window: true, list, textures });
}

fn told(g: &TheGame) -> Vec<String> {
    std::mem::take(&mut *g.java.0.told.borrow_mut()).into_iter().map(|(what, _)| what).collect()
}

#[test]
fn the_games_notes_make_room() {
    alone(|| {
        if cfg!(windows) {
            names::set(Naming::Readable);
            let java = Named(Fake::new(Naming::Readable));
            Picture::default().begin(&java, find, Obj(1));
            assert!(java.0.calls.get() == 0 && !calls() && !draws(), "in 1.8.9 Vigil has its hooks");
        }
        for naming in later() {
            let g = game(naming);
            DRAWS.store(false, Ordering::Release);
            let mut picture = Picture::default();
            for _ in 0..2 {
                picture.begin(&g.java, find, g.mc);
                assert!(draws(), "{naming:?}");
            }
            let notes = g.java.0.of(g.owner, "toastManager");
            assert_eq!(g.java.0.class_of(notes), "VigilToasts", "{naming:?}");
            assert_eq!(g.java.0.of(notes, "mc"), g.mc, "{naming:?}");
        }

        // Whatever is missing: the game keeps its notes, and Vigil says so in its log.
        for throws in ["<init>", "noTexture"] {
            let g = game(Naming::Mojang264);
            DRAWS.store(false, Ordering::Release);
            g.java.0.throws.borrow_mut().push(throws);
            Picture::default().begin(&g.java, find, g.mc);
            assert!(!g.java.exception_check());
            let notes = g.java.0.of(g.owner, "toastManager");
            assert_eq!((draws(), g.java.0.class_of(notes).as_str()), (false, TOASTS), "{throws}");
        }
    });
}

#[test]
fn a_frame_becomes_elements_of_the_games_interface() {
    alone(|| {
        for naming in later() {
            let g = game(naming);
            let mut picture = Picture::default();
            picture.begin(&g.java, find, g.mc);
            let mut toolkit = backend();

            let id = TextureId(1);
            let mut list = DrawList::default();
            square(&mut list, 3.0, Texture::None);
            list.commands.push(Command::Blur { strength: 1.0 });
            list.commands.push(Command::Blur { strength: 1.0 });
            square(&mut list, 6.0, Texture::Own(id));
            square(&mut list, 9.0, Texture::Host(99)); // no longer there
            let letters = TextureOp::Create { id, w: 2, h: 1, format: Format::Alpha, pixels: vec![0, 255] };
            let change = TextureOp::Update { id, x: 1, y: 0, w: 1, h: 1, pixels: vec![128] };
            frame(&mut *toolkit, &list, &[letters, change]);
            picture.show(&g.java, g.mc, g.graphics);

            let expected = [
                "writeToTexture 0 0 2 1: [16777215, -1]",
                "writeToTexture 1 0 1 1: [-2130706433]",
                "nextStratum",
                "submitGuiElement",
                "nextStratum",
                "blurBeforeThisStratum",
                "submitGuiElement",
            ];
            let all = std::mem::take(&mut *g.java.0.told.borrow_mut());
            assert_eq!(all.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), expected, "{naming:?}");

            // 1000 × 600 pixels are 334 × 200 of the interface's units; corners go down, right, up.
            let elements: Vec<Obj> = all.iter().filter(|t| t.0 == "submitGuiElement").map(|t| t.1).collect();
            let [plain, letters] = elements[..] else { panic!("{elements:?}") };
            let java = &g.java.0;
            assert_eq!(java.numbers_of(java.of(plain, "area")), [0, 0, 334, 200]);
            assert_eq!(java.of(plain, "corners"), java.of(letters, "corners"), "one array for a frame");
            assert_eq!((java.numbers_of(plain), java.numbers_of(letters)), (vec![0, 20, 0], vec![20, 40, 1]));
            let corners = java.numbers_of(java.of(plain, "corners"));
            let of = |c: usize| {
                let at = |k: usize| f32::from_bits(corners[c * 5 + k] as u32);
                ([at(0), at(1), at(2), at(3)], corners[c * 5 + 4] as u32)
            };
            assert_eq!(of(0), ([1.0, 0.0, 0.0, 0.0], 0xFFFF_8000));
            assert_eq!(of(1), ([1.0, 1.0, 0.0, 1.0], 0xFFFF_8000));
            assert_eq!(of(2).0, [2.0, 1.0, 1.0, 1.0]);
            assert_eq!(of(4).0, [2.0, 0.0, 0.0, 0.0]);

            // Nothing new: nothing to do. An empty frame: no layer.
            picture.show(&g.java, g.mc, g.graphics);
            frame(&mut *toolkit, &DrawList::default(), &[]);
            picture.show(&g.java, g.mc, g.graphics);
            assert_eq!(told(&g), Vec::<String>::new());
            assert!(java.of(g.graphics, "guiRenderState") == g.collected && !picture.failed);
        }
    });
}

/// The memory of the graphics card is given back, but not before the game has drawn what it was handed.
#[test]
fn nothing_is_kept_longer_than_needed() {
    alone(|| {
        let g = game(Naming::Mojang2641);
        let mut picture = Picture::default();
        picture.begin(&g.java, find, g.mc);
        let mut toolkit = backend();
        let at_rest = g.java.0.kept.get();
        let mut closed = 0;
        for n in 1..=200 {
            let id = TextureId(n);
            let mut list = DrawList::default();
            square(&mut list, n as f32, Texture::Own(id));
            let new = TextureOp::Create { id, w: 1, h: 1, format: Format::Rgba, pixels: vec![1, 2, 3, 4] };
            frame(&mut *toolkit, &list, &[new, TextureOp::Delete { id }]);
            picture.show(&g.java, g.mc, g.graphics);
            closed += told(&g).iter().filter(|t| *t == "close").count();
            let open = n.min(FRAMES_OPEN as u32 + 1);
            assert_eq!(closed, 2 * (n - open) as usize, "frame {n}");
            assert_eq!(g.java.0.kept.get(), at_rest + 3 * open as i32 + 1, "frame {n}");
        }

        // The toolkit ends, with a texture that it has not deleted.
        let new = TextureOp::Create { id: TextureId(999), w: 1, h: 1, format: Format::Alpha, pixels: vec![1] };
        frame(&mut *toolkit, &DrawList::default(), &[new]);
        toolkit.release(&[]);
        for _ in 0..FRAMES_OPEN + 2 {
            picture.show(&g.java, g.mc, g.graphics);
        }
        assert_eq!((g.java.0.kept.get(), picture.textures.len(), picture.corners.len()), (at_rest, 0, 0));
        assert!(!picture.failed);
    });
}

#[test]
fn a_picture_at_rest_is_made_once() {
    alone(|| {
        let g = game(Naming::Mojang264);
        let mut picture = Picture::default();
        picture.begin(&g.java, find, g.mc);
        let mut toolkit = backend();
        let mut arrays = Vec::new();
        for x in [1.0, 1.0, 2.0] {
            let mut list = DrawList::default();
            square(&mut list, x, Texture::None);
            frame(&mut *toolkit, &list, &[]);
            picture.show(&g.java, g.mc, g.graphics);
            let all = std::mem::take(&mut *g.java.0.told.borrow_mut());
            arrays.push(g.java.0.of(all.last().unwrap().1, "corners"));
        }
        assert!(arrays[0] == arrays[1] && arrays[1] != arrays[2], "{arrays:?}");

        // Two pictures before the game comes: each keeps its own corners.
        for x in [5.0, 6.0] {
            let mut list = DrawList::default();
            square(&mut list, x, Texture::None);
            frame(&mut *toolkit, &list, &[]);
        }
        picture.show(&g.java, g.mc, g.graphics);
        let all = std::mem::take(&mut *g.java.0.told.borrow_mut());
        let first = |element: Obj| g.java.0.numbers_of(g.java.0.of(element, "corners"))[0];
        let shown: Vec<i32> = all.iter().filter(|t| t.0 == "submitGuiElement").map(|t| first(t.1)).collect();
        assert!(shown.len() == 2 && shown[0] != shown[1], "{shown:?}");
    });
}

#[test]
fn the_games_own_textures_have_numbers() {
    alone(|| {
        let g = game(Naming::Mojang264);
        let mut picture = Picture::default();
        picture.begin(&g.java, find, g.mc);
        let view = || g.java.0.add("com/mojang/blaze3d/textures/GpuTextureView", &[]);
        let (one, two) = (view(), view());
        let numbers = [one, two, one, Obj::NULL].map(|v| number_of(&g.java, v));
        assert!(numbers[0] == numbers[2] && numbers[0] != numbers[1] && numbers[3].is_none(), "{numbers:?}");
        assert_eq!(lock(&HOSTS).len(), 2);

        let mut toolkit = backend();
        let mut shown = |closed: bool| {
            g.java.0.set(two, "isClosed", V::Z(closed));
            let mut list = DrawList::default();
            square(&mut list, 0.0, Texture::Host(numbers[0].unwrap()));
            square(&mut list, 0.0, Texture::Host(numbers[1].unwrap()));
            frame(&mut *toolkit, &list, &[]);
            picture.show(&g.java, g.mc, g.graphics);
            told(&g).iter().filter(|t| *t == "submitGuiElement").count()
        };
        assert_eq!((shown(false), shown(true)), (2, 1), "what the game has closed is not drawn");
    });
}

/// Whatever Java refuses: no exception reaches the game, and the next frame tries again.
#[test]
fn errors_stay_here() {
    alone(|| {
        for throws in [
            "getGuiScale",
            "getDevice",
            "createTexture",
            "createTextureView",
            "getSamplerCache",
            "getClampToEdge",
            "singleTexture",
            "createCommandEncoder",
            "bytes",
            "writeToTexture",
            "nextStratum",
            "blurBeforeThisStratum",
            "submitGuiElement",
            "<init>",
            "close",
        ] {
            let g = game(Naming::Mojang264);
            let mut picture = Picture::default();
            picture.begin(&g.java, find, g.mc);
            g.java.0.throws.borrow_mut().push(throws);
            let mut toolkit = backend();
            for n in 1..=20 {
                let id = TextureId(n);
                let mut list = DrawList::default();
                list.commands.push(Command::Blur { strength: 1.0 });
                square(&mut list, n as f32, Texture::Own(id));
                let new = TextureOp::Create { id, w: 1, h: 1, format: Format::Alpha, pixels: vec![255] };
                frame(&mut *toolkit, &list, &[new, TextureOp::Delete { id }]);
                picture.show(&g.java, g.mc, g.graphics);
                assert!(!g.java.exception_check(), "{throws}");
            }
            assert!(picture.textures.is_empty() && picture.closing.len() <= FRAMES_OPEN as usize + 1, "{throws}");
        }
    });
}
