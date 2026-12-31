//! A Java with a small modern Minecraft in it, for the tests: its classes have the names of the real game (1.21.11 as Mojang ships it, with
//! Fabric or with NeoForge, or a later one), and everything it holds is told by the names that `reader` and `client` ask for (`ASKED`). What
//! the version does not have, this one does not have either.
//!
//! It is as strict as Java's checker (`-Xcheck:jni`): a call must fit the object and the type, and none may be made with an exception pending.

use super::{client, extras, highlight, input, picture, reader};
use crate::names::{Naming, in_the_game};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CStr;
use vigil_detection::rules::Game;
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Native, Obj, Utf};

/// Every modern game that Vigil knows.
pub const GAMES: [Naming; 8] = [
    Naming::NeoForge12111,
    Naming::Vanilla12111,
    Naming::Fabric12111,
    Naming::Mojang2612,
    Naming::Mojang262,
    Naming::Mojang263,
    Naming::Mojang264,
    Naming::Mojang2641,
];
/// One of each version.
pub const VERSIONS: [Naming; 6] = [
    Naming::Vanilla12111,
    Naming::Mojang2612,
    Naming::Mojang262,
    Naming::Mojang263,
    Naming::Mojang264,
    Naming::Mojang2641,
];

#[derive(Clone, Debug)]
pub enum V {
    Z(bool),
    I(i32),
    F(f32),
    D(f64),
    L(Obj),
    Text(String),
    List(Vec<Obj>),
    Numbers(Vec<i32>),
}

/// What is above a class, for those where it matters: Vigil's names.
const ABOVE: &[(&str, &[&str])] = &[
    ("net/minecraft/client/player/LocalPlayer", &["net/minecraft/client/player/AbstractClientPlayer"]),
    ("net/minecraft/client/player/RemotePlayer", &["net/minecraft/client/player/AbstractClientPlayer"]),
    ("net/minecraft/client/player/AbstractClientPlayer", &["net/minecraft/world/entity/player/Player"]),
    ("net/minecraft/world/entity/player/Player", &["net/minecraft/world/entity/LivingEntity"]),
    ("net/minecraft/world/entity/LivingEntity", &["net/minecraft/world/entity/Entity"]),
    ("net/minecraft/client/multiplayer/ClientLevel", &["net/minecraft/world/level/Level"]),
    (
        "net/minecraft/world/level/block/state/BlockState",
        &["net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase"],
    ),
    ("net/minecraft/core/DefaultedRegistry", &["net/minecraft/core/Registry"]),
    ("net/minecraft/world/item/BlockItem", &["net/minecraft/world/item/Item"]),
    ("net/minecraft/world/item/ItemStack", &["net/minecraft/core/component/DataComponentGetter"]),
    ("net/minecraft/network/chat/MutableComponent", &["net/minecraft/network/chat/Component"]),
    ("java/util/ArrayList", &["java/util/List", "java/lang/Iterable"]),
    ("net/minecraft/world/entity/boss/enderdragon/EndCrystal", &["net/minecraft/world/entity/Entity"]),
    (
        "net/minecraft/client/gui/screens/inventory/ContainerScreen",
        &["net/minecraft/client/gui/screens/inventory/AbstractContainerScreen"],
    ),
    ("java/util/List", &["java/util/Collection"]),
    ("it/unimi/dsi/fastutil/ints/Int2ObjectMap", &["java/util/Map"]),
    ("net/minecraft/core/BlockPos", &["net/minecraft/core/Vec3i"]),
    (
        "net/minecraft/client/multiplayer/ClientPacketListener",
        &["net/minecraft/client/multiplayer/ClientCommonPacketListenerImpl"],
    ),
    ("net/minecraft/commands/SuggestionBox", &["net/minecraft/commands/CommandBox"]),
    ("com/mojang/brigadier/tree/RootCommandNode", &["com/mojang/brigadier/tree/CommandNode"]),
    ("com/mojang/brigadier/builder/LiteralArgumentBuilder", &["com/mojang/brigadier/builder/ArgumentBuilder"]),
    ("com/mojang/brigadier/builder/RequiredArgumentBuilder", &["com/mojang/brigadier/builder/ArgumentBuilder"]),
    ("com/mojang/blaze3d/textures/GpuTexture", &["java/lang/AutoCloseable"]),
    ("com/mojang/blaze3d/textures/GpuTextureView", &["java/lang/AutoCloseable"]),
    ("VigilToasts", &["net/minecraft/client/gui/components/toasts/ToastManager"]),
];
const PLAIN: &[&str] = &[
    "net/minecraft/client/gui/screens/inventory/AbstractContainerScreen",
    "net/minecraft/client/multiplayer/ClientCommonPacketListenerImpl",
    "net/minecraft/world/item/Item",
    "net/minecraft/world/level/block/Block",
    "net/minecraft/client/gui/screens/Screen",
    "java/lang/String",
    "java/lang/Class",
    "java/nio/ByteBuffer",
    "int[]",
    "net/minecraft/client/gui/components/toasts/ToastManager",
    "com/mojang/blaze3d/textures/GpuSampler",
];
/// Vigil's own.
const VIGILS: &[(&str, &str, &str, Of)] = &[
    (
        "VigilPicture",
        "<init>",
        "(Lcom/mojang/blaze3d/pipeline/RenderPipeline;Lnet/minecraft/client/gui/render/TextureSetup;Lnet/minecraft/client/gui/navigation/ScreenRectangle;[IIIZ)V",
        Of::Object,
    ),
    ("VigilPicture", "bytes", "([I)Ljava/nio/ByteBuffer;", Of::Class),
    ("VigilToasts", "<init>", "(Lnet/minecraft/client/Minecraft;Lnet/minecraft/client/Options;)V", Of::Object),
];

/// What the checker knows of a member: whose it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Object,
    Class,
}

#[derive(Debug)]
struct Class {
    ours: String,
    theirs: String,
    /// (Vigil's name, the game's name, the game's type, whose it is)
    members: Vec<(String, String, String, Of)>,
}

#[derive(Clone, Debug)]
struct Thing {
    class: usize,
    values: HashMap<String, V>,
}

/// Objects are their place in `things`, from 1; classes from `CLASS` on; ids are class × 1000 + member + 1.
const CLASS: usize = 1_000_000;

#[derive(Debug)]
pub struct Fake {
    classes: Vec<Class>,
    things: RefCell<Vec<Thing>>,
    pending: Cell<bool>,
    /// Global references taken and not given back.
    pub kept: Cell<i32>,
    /// Calls that answer with an exception, by Vigil's name of the member; not those to a class, which are the translator's.
    pub throws: RefCell<Vec<&'static str>>,
    pub calls: Cell<usize>,
    /// Calls without an answer: Vigil's name of the method, and what it was given.
    pub told: RefCell<Vec<(String, Obj)>>,
    /// Keys that are down, with the game's numbers.
    pub held: RefCell<Vec<i32>>,
}

/// What `hookless.rs` asks of 1.8.9.
const OLD: &[(&str, &str, &str, Of)] = {
    const GUI: &str = "net/minecraft/client/gui/GuiScreen";
    const CHEST: &str = "net/minecraft/client/gui/inventory/GuiChest";
    &[
        (
            "net/minecraft/client/Minecraft",
            "guiAchievement",
            "Lnet/minecraft/client/gui/achievement/GuiAchievement;",
            Of::Object,
        ),
        ("net/minecraft/client/Minecraft", "displayWidth", "I", Of::Object),
        ("net/minecraft/client/Minecraft", "displayHeight", "I", Of::Object),
        (
            "net/minecraft/client/gui/achievement/GuiAchievement",
            "<init>",
            "(Lnet/minecraft/client/Minecraft;)V",
            Of::Object,
        ),
        ("net/minecraft/client/gui/GuiChat", "<init>", "(Ljava/lang/String;)V", Of::Object),
        (GUI, "<init>", "()V", Of::Object),
        (CHEST, "<init>", "(Lnet/minecraft/inventory/IInventory;Lnet/minecraft/inventory/IInventory;)V", Of::Object),
        (
            "net/minecraft/entity/player/EntityPlayer",
            "inventory",
            "Lnet/minecraft/entity/player/InventoryPlayer;",
            Of::Object,
        ),
        (
            "net/minecraft/entity/player/InventoryPlayer",
            "<init>",
            "(Lnet/minecraft/entity/player/EntityPlayer;)V",
            Of::Object,
        ),
        ("org/lwjgl/input/Keyboard", "isKeyDown", "(I)Z", Of::Class),
        ("VigilNotes", "<init>", "(Lnet/minecraft/client/Minecraft;)V", Of::Object),
        ("VigilOldChatScreen", "<init>", "(Ljava/lang/String;)V", Of::Object),
        (
            "VigilOldShopScreen",
            "<init>",
            "(Lnet/minecraft/client/gui/inventory/GuiChest;Lnet/minecraft/inventory/IInventory;)V",
            Of::Object,
        ),
    ]
};

impl Fake {
    pub fn new(naming: Naming) -> Fake {
        let of_class = [
            ("getName", "()Ljava/lang/String;"),
            ("getSuperclass", "()Ljava/lang/Class;"),
            ("getInterfaces", "()[Ljava/lang/Class;"),
        ];
        let mut classes: Vec<Class> = Vec::new();
        let mut add = |ours: &str, members: Vec<(&str, &str, Of)>| {
            let at = classes.iter().position(|c| c.ours == ours).unwrap_or_else(|| {
                let theirs = in_the_game(naming, ours, "", "").0;
                classes.push(Class { ours: ours.into(), theirs, members: vec![] });
                classes.len() - 1
            });
            for (name, kind, of) in members {
                let (_, theirs, kind) = in_the_game(naming, ours, name, kind);
                let member = (name.to_owned(), theirs, kind, of);
                if !classes[at].members.contains(&member) {
                    classes[at].members.push(member);
                }
            }
        };
        add("java/lang/Class", of_class.map(|(name, kind)| (name, kind, Of::Object)).to_vec());
        let asked = reader::ASKED.iter().chain(client::ASKED).chain(highlight::ASKED);
        for (class, members) in asked.chain(picture::ASKED).chain(input::ASKED).chain(extras::ASKED) {
            let of = |kind: &str| if matches!(kind, "static_method" | "value") { Of::Class } else { Of::Object };
            let there = || members.iter().filter(|m| m.3.has(naming.game()));
            if there().next().is_none() {
                continue;
            }
            let members = there().filter(|m| m.0 != "class");
            let mut members: Vec<_> =
                members.map(|m| (m.1.to_str().unwrap(), m.2.to_str().unwrap(), of(m.0))).collect();
            if *class == c"net/minecraft/resources/Identifier" {
                members.push(("parse", "(Ljava/lang/String;)Lnet/minecraft/resources/Identifier;", Of::Class));
            }
            add(class.to_str().unwrap(), members);
        }
        for class in ABOVE.iter().map(|(class, _)| class).chain(PLAIN) {
            add(class, vec![]);
        }
        let old: &[_] = if naming.game() == Game::V1_8_9 { OLD } else { &[] };
        for (class, name, kind, of) in VIGILS.iter().chain(old) {
            add(class, vec![(name, kind, *of)]);
        }
        Fake {
            classes,
            things: RefCell::default(),
            pending: Cell::default(),
            kept: Cell::default(),
            throws: RefCell::default(),
            calls: Cell::default(),
            told: RefCell::default(),
            held: RefCell::default(),
        }
    }

    fn class(&self, ours: &str) -> usize {
        self.classes.iter().position(|c| c.ours == ours).unwrap_or_else(|| panic!("no class {ours}"))
    }

    /// The class and all above it.
    fn line(&self, class: usize) -> Vec<usize> {
        let mut line = vec![class];
        let mut k = 0;
        while k < line.len() {
            let above = ABOVE.iter().find(|(c, _)| *c == self.classes[line[k]].ours).map_or(&[][..], |(_, a)| a);
            line.extend(above.iter().map(|c| self.class(c)));
            k += 1;
        }
        line
    }

    pub fn add(&self, class: &str, values: &[(&str, V)]) -> Obj {
        let values = values.iter().map(|(name, v)| ((*name).to_owned(), v.clone())).collect();
        self.things.borrow_mut().push(Thing { class: self.class(class), values });
        Obj(self.things.borrow().len())
    }
    pub fn text(&self, text: &str) -> Obj {
        self.add("java/lang/String", &[("text", V::Text(text.into()))])
    }
    pub fn list(&self, of: &[Obj]) -> Obj {
        self.add("java/util/ArrayList", &[("list", V::List(of.to_vec()))])
    }
    pub fn vec3(&self, [x, y, z]: [f64; 3]) -> Obj {
        self.add("net/minecraft/world/phys/Vec3", &[("x", V::D(x)), ("y", V::D(y)), ("z", V::D(z))])
    }
    /// A text of the game's own.
    pub fn component(&self, text: &str) -> Obj {
        self.add("net/minecraft/network/chat/MutableComponent", &[("getString", V::L(self.text(text)))])
    }
    pub fn set(&self, thing: Obj, name: &str, value: V) {
        self.things.borrow_mut()[thing.0 - 1].values.insert(name.into(), value);
    }
    fn value(&self, thing: Obj, name: &str) -> Option<V> {
        self.things.borrow()[thing.0 - 1].values.get(name).cloned()
    }
    /// The object that a thing has there; it must have one.
    pub fn of(&self, thing: Obj, name: &str) -> Obj {
        match self.value(thing, name) {
            Some(V::L(o)) if !o.is_null() => o,
            other => panic!("{name}: {other:?}"),
        }
    }
    pub fn class_of(&self, thing: Obj) -> String {
        self.classes[self.things.borrow()[thing.0 - 1].class].ours.clone()
    }
    pub fn text_of(&self, thing: Obj) -> String {
        match self.value(thing, "text") {
            Some(V::Text(t)) => t,
            other => panic!("{other:?} is no text"),
        }
    }
    pub fn numbers_of(&self, thing: Obj) -> Vec<i32> {
        match self.value(thing, "numbers") {
            Some(V::Numbers(n)) => n,
            other => panic!("{other:?} are no numbers"),
        }
    }
    /// The only thing of its class.
    fn the(&self, class: &str) -> Obj {
        let known = self.things.borrow().iter().position(|t| self.classes[t.class].ours == class);
        known.map_or_else(|| self.add(class, &[]), |k| Obj(k + 1))
    }
    fn items(&self, list: Obj) -> Vec<Obj> {
        match self.value(list, "list") {
            Some(V::List(l)) => l,
            other => panic!("{other:?} is no list"),
        }
    }

    fn id(&self, of: Of, cls: Obj, name: &CStr, sig: &CStr) -> usize {
        assert!(!self.pending.get(), "{name:?}: a lookup with an exception pending");
        let (name, sig) = (name.to_str().unwrap(), sig.to_str().unwrap());
        for c in self.line(cls.0 - CLASS) {
            if let Some(k) = self.classes[c].members.iter().position(|m| (&*m.1, &*m.2, m.3) == (name, sig, of)) {
                return c * 1000 + k + 1;
            }
        }
        self.pending.set(true);
        0
    }

    /// The member's name for Vigil, after checking that the object has it and that it gives this kind of value.
    fn member(&self, obj: Obj, id: usize, gives: char) -> String {
        assert!(!self.pending.get(), "a call with an exception pending");
        assert!(id != 0 && !obj.is_null(), "a call without an object or a method");
        self.calls.set(self.calls.get() + 1);
        let (class, member) = (id / 1000, id % 1000 - 1);
        let (ours, _, kind, whose) = &self.classes[class].members[member];
        if *whose == Of::Class {
            assert_eq!(obj.0, class + CLASS, "{ours}: not that class's");
        } else {
            let of = if obj.0 >= CLASS { self.class("java/lang/Class") } else { self.things.borrow()[obj.0 - 1].class };
            assert!(self.line(of).contains(&class), "{} has no {ours}", self.classes[of].ours);
        }
        let kind = kind.rsplit(')').next().unwrap().chars().next().unwrap();
        assert_eq!(if kind == '[' { 'L' } else { kind }, gives, "{ours}");
        ours.clone()
    }

    fn copy_of(&self, thing: Obj) -> Obj {
        let copy = Thing { ..self.things.borrow()[thing.0 - 1].clone() };
        self.things.borrow_mut().push(copy);
        Obj(self.things.borrow().len())
    }

    fn call(&self, obj: Obj, id: usize, args: &[Arg], gives: char) -> V {
        let name = self.member(obj, id, gives);
        let of_a_class = obj.0 >= CLASS && ["getName", "getSuperclass", "getInterfaces"].contains(&name.as_str());
        if !of_a_class && self.throws.borrow().contains(&name.as_str()) {
            self.pending.set(true);
            return V::L(Obj::NULL);
        }
        let given = |k: usize| match args[k] {
            Arg::L(o) => o,
            other => panic!("{name}: {other:?}"),
        };
        if obj.0 >= CLASS {
            return match name.as_str() {
                "getName" => V::L(self.text(&self.classes[obj.0 - CLASS].theirs.replace('/', "."))),
                "getSuperclass" => V::L(self.line(obj.0 - CLASS).get(1).map_or(Obj::NULL, |c| Obj(c + CLASS))),
                "getInterfaces" => V::L(self.list(&[])),
                "parse" => {
                    V::L(self.add("net/minecraft/resources/Identifier", &[("text", V::Text(self.text_of(given(0))))]))
                }
                "literal" if self.classes[obj.0 - CLASS].ours.starts_with("com/mojang/brigadier/") => {
                    let word = V::Text(self.text_of(given(0)));
                    V::L(self.add("com/mojang/brigadier/builder/LiteralArgumentBuilder", &[("text", word)]))
                }
                "argument" => {
                    assert_eq!(self.class_of(given(1)), "com/mojang/brigadier/arguments/StringArgumentType");
                    let name = V::Text(format!("<{}>", self.text_of(given(0))));
                    V::L(self.add("com/mojang/brigadier/builder/RequiredArgumentBuilder", &[("text", name)]))
                }
                "greedyString" => V::L(self.the("com/mojang/brigadier/arguments/StringArgumentType")),
                "literal" => V::L(self.component(&self.text_of(given(0)))),
                "direct" => V::L(self.add("net/minecraft/core/Holder", &[("value", V::L(given(0)))])),
                "forUI" => {
                    let class = "net/minecraft/client/resources/sounds/SimpleSoundInstance";
                    let (Arg::F(pitch), Some(Arg::F(0.25))) = (args[1], args.get(2)) else { panic!("{args:?}") };
                    V::L(self.add(class, &[("sound", V::L(given(0))), ("pitch", V::F(pitch))]))
                }
                "isKeyDown" => {
                    let Some(Arg::I(key)) = args.last() else { panic!("{args:?}") };
                    V::Z(self.held.borrow().contains(key))
                }
                "getDevice" => V::L(self.the("com/mojang/blaze3d/systems/GpuDevice")),
                "getSamplerCache" => V::L(self.the("com/mojang/blaze3d/systems/SamplerCache")),
                "noTexture" => V::L(self.add("net/minecraft/client/gui/render/TextureSetup", &[])),
                "singleTexture" => {
                    assert_eq!(self.class_of(given(1)), "com/mojang/blaze3d/textures/GpuSampler");
                    V::L(self.add("net/minecraft/client/gui/render/TextureSetup", &[("view", V::L(given(0)))]))
                }
                "bytes" => {
                    let numbers = V::Numbers(self.numbers_of(given(0)));
                    V::L(self.add("java/nio/ByteBuffer", &[("numbers", numbers)]))
                }
                other => panic!("{other}"),
            };
        }
        // What changes a thing gives back a changed one, or itself.
        let changed = |part: &str| {
            let new = if part == "style" { obj } else { self.copy_of(obj) };
            self.set(new, part, V::L(given(0)));
            V::L(new)
        };
        match (name.as_str(), self.value(obj, &name)) {
            ("getAttackRangeWith", _) => self.value(given(0), "range").unwrap_or(V::L(Obj::NULL)),
            ("createTexture", _) => V::L(self.add("com/mojang/blaze3d/textures/GpuTexture", &[])),
            ("createTextureView", _) => {
                V::L(self.add("com/mojang/blaze3d/textures/GpuTextureView", &[("texture", V::L(given(0)))]))
            }
            ("createCommandEncoder", _) => V::L(self.the("com/mojang/blaze3d/systems/CommandEncoder")),
            ("getClampToEdge", _) => V::L(self.the("com/mojang/blaze3d/textures/GpuSampler")),
            (_, Some(value)) => value,
            ("setStyle", _) => changed("style"),
            ("withClickEvent", _) => changed("click"),
            ("withHoverEvent", _) => changed("hover"),
            ("getChild", _) => self.value(obj, &self.text_of(given(0))).unwrap_or(V::L(Obj::NULL)),
            ("then", _) => {
                self.told.borrow_mut().push((name.clone(), given(0)));
                V::L(obj)
            }
            ("register", _) => {
                self.told.borrow_mut().push((name.clone(), given(0)));
                self.set(self.of(obj, "getRoot"), &self.text_of(given(0)), V::L(given(0)));
                V::L(Obj::NULL)
            }
            ("play", _) => {
                self.told.borrow_mut().push((name.clone(), given(0)));
                V::L(Obj::NULL)
            }
            ("getDisplayObjective" | "listPlayerScores", _) => {
                self.value(obj, &format!("{name} {}", given(0).0)).unwrap_or(V::L(Obj::NULL))
            }
            ("getPlayersTeam", _) => {
                self.value(obj, &format!("team of {}", self.text_of(given(0)))).unwrap_or(V::L(Obj::NULL))
            }
            ("toString", _) => V::L(self.text(&self.text_of(obj))),
            ("size", _) => V::I(self.items(obj).len() as i32),
            ("toArray", _) => V::L(obj),
            ("iterator", _) => {
                V::L(self.add("java/util/Iterator", &[("list", V::List(self.items(obj))), ("at", V::I(0))]))
            }
            ("hasNext" | "next", _) => {
                let (Some(V::List(all)), Some(V::I(at))) = (self.value(obj, "list"), self.value(obj, "at")) else {
                    panic!("no iterator")
                };
                if name == "hasNext" {
                    return V::Z((at as usize) < all.len());
                }
                self.set(obj, "at", V::I(at + 1));
                V::L(all[at as usize])
            }
            ("isEmpty", _) => V::Z(self.items(self.of(obj, "values")).is_empty()),
            ("isCollisionShapeFullBlock", _) => {
                assert!(
                    self.class_of(given(0)).ends_with("ClientLevel") && self.class_of(given(1)).ends_with("BlockPos")
                );
                V::Z(self.value(obj, "blocksMotion").is_some_and(|v| matches!(v, V::Z(true))))
            }
            ("getId", _) if self.value(obj, "registry").is_some() => self.value(given(0), "number").unwrap(),
            ("getKey", _) => {
                let name = self.value(given(0), "registered").unwrap();
                V::L(self.add("net/minecraft/resources/Identifier", &[("text", name)]))
            }
            ("getBlockState", _) => {
                let [x, y, z] = ["x", "y", "z"].map(|v| self.value(given(0), v));
                let place = format!("{x:?} {y:?} {z:?}");
                let there = self.value(obj, &place);
                there.unwrap_or_else(|| self.value(obj, "elsewhere").unwrap())
            }
            ("getPlayerInfo", _) => self.value(obj, &self.text_of(given(0))).unwrap_or(V::L(Obj::NULL)),
            ("hasModifier", _) => V::Z(self.value(obj, &self.text_of(given(0))).is_some()),
            ("get", _) => match args[0] {
                Arg::I(i) => V::L(self.items(obj)[i as usize]),
                // A map: by the text of the key, or by the key itself.
                Arg::L(key) => {
                    let by_text = self.value(key, "text").and_then(|_| self.value(obj, &self.text_of(key)));
                    by_text.or_else(|| self.value(obj, &format!("{}", key.0))).unwrap_or(V::L(Obj::NULL))
                }
                other => panic!("{other:?}"),
            },
            // What a test does not say is nothing: no, zero, null.
            _ => match gives {
                'Z' => V::Z(false),
                'I' => V::I(0),
                'F' => V::F(0.0),
                'D' => V::D(0.0),
                _ => V::L(Obj::NULL),
            },
        }
    }
}

macro_rules! give {
    ($self:ident $obj:ident $id:expr, $args:expr, $gives:literal $kind:ident) => {
        match $self.call($obj, $id, $args, $gives) {
            V::$kind(v) => v,
            _ if $self.pending.get() => Default::default(),
            other => panic!("{other:?}"),
        }
    };
}

#[rustfmt::skip]
impl Jni for Fake {
    fn find_class(&self, name: &CStr) -> Obj {
        assert!(!self.pending.get(), "a lookup with an exception pending");
        let found = self.classes.iter().position(|c| c.theirs.as_str() == name.to_str().unwrap());
        self.pending.set(found.is_none());
        found.map_or(Obj::NULL, |c| Obj(c + CLASS))
    }
    fn get_object_class(&self, obj: Obj) -> Obj {
        Obj(CLASS + if obj.0 >= CLASS { self.class("java/lang/Class") } else { self.things.borrow()[obj.0 - 1].class })
    }
    fn get_method_id(&self, c: Obj, n: &CStr, s: &CStr) -> Mid { Mid(self.id(Of::Object, c, n, s)) }
    fn get_static_method_id(&self, c: Obj, n: &CStr, s: &CStr) -> Mid { Mid(self.id(Of::Class, c, n, s)) }
    fn get_field_id(&self, c: Obj, n: &CStr, s: &CStr) -> Fid { Fid(self.id(Of::Object, c, n, s)) }
    fn get_static_field_id(&self, c: Obj, n: &CStr, s: &CStr) -> Fid { Fid(self.id(Of::Class, c, n, s)) }

    fn call_object_method(&self, o: Obj, m: Mid, a: &[Arg]) -> Obj { give!(self o m.0, a, 'L' L) }
    fn call_boolean_method(&self, o: Obj, m: Mid, a: &[Arg]) -> bool { give!(self o m.0, a, 'Z' Z) }
    fn call_int_method(&self, o: Obj, m: Mid, a: &[Arg]) -> i32 { give!(self o m.0, a, 'I' I) }
    fn call_float_method(&self, o: Obj, m: Mid, a: &[Arg]) -> f32 { give!(self o m.0, a, 'F' F) }
    fn call_double_method(&self, o: Obj, m: Mid, a: &[Arg]) -> f64 { give!(self o m.0, a, 'D' D) }
    fn call_static_object_method(&self, c: Obj, m: Mid, a: &[Arg]) -> Obj { give!(self c m.0, a, 'L' L) }
    fn call_static_boolean_method(&self, c: Obj, m: Mid, a: &[Arg]) -> bool { give!(self c m.0, a, 'Z' Z) }
    fn get_object_field(&self, o: Obj, f: Fid) -> Obj { give!(self o f.0, &[], 'L' L) }
    fn get_boolean_field(&self, o: Obj, f: Fid) -> bool { give!(self o f.0, &[], 'Z' Z) }
    fn get_int_field(&self, o: Obj, f: Fid) -> i32 { give!(self o f.0, &[], 'I' I) }
    fn get_float_field(&self, o: Obj, f: Fid) -> f32 { give!(self o f.0, &[], 'F' F) }
    fn get_double_field(&self, o: Obj, f: Fid) -> f64 { give!(self o f.0, &[], 'D' D) }
    /// The values of static fields are things of their own, one for each field.
    fn get_static_object_field(&self, c: Obj, f: Fid) -> Obj {
        let name = &self.classes[f.0 / 1000].members[f.0 % 1000 - 1].0;
        assert_eq!(c.0 - CLASS, f.0 / 1000, "{name}");
        let of = |t: &Thing| t.values.contains_key(&format!("static {name}"));
        let known = self.things.borrow().iter().position(of);
        // (Some sounds the game keeps in a holder.)
        let class = match name.as_str() {
            n if n.starts_with("NOTE_BLOCK_") || n == "UI_BUTTON_CLICK" => "net/minecraft/core/Holder",
            _ => "java/lang/String",
        };
        if let Some(k) = known {
            return Obj(k + 1);
        }
        let held = self.add("java/lang/String", &[]);
        self.add(class, &[(&format!("static {name}"), V::Z(true)), ("value", V::L(held))])
    }
    fn new_object(&self, c: Obj, m: Mid, a: &[Arg]) -> Obj {
        assert!(!self.pending.get(), "a call with an exception pending");
        let (class, constructor) = (&self.classes[c.0 - CLASS], &self.classes[m.0 / 1000].members[m.0 % 1000 - 1]);
        assert_eq!((c.0 - CLASS, constructor.0.as_str()), (m.0 / 1000, "<init>"));
        if self.throws.borrow().contains(&"<init>") {
            self.pending.set(true);
            return Obj::NULL;
        }
        match *a {
            [Arg::I(x), Arg::I(y), Arg::I(z)] => self.add(&class.ours, &[("x", V::I(x)), ("y", V::I(y)), ("z", V::I(z))]),
            [Arg::L(of)] if class.ours == "org/joml/Matrix4f" => self.copy_of(of),
            [Arg::L(of)] => self.add(&class.ours, &[("of", V::L(of))]),
            [Arg::L(chest), Arg::L(things)] if class.ours == "VigilOldShopScreen" => {
                self.add(&class.ours, &[("chest", V::L(chest)), ("things", V::L(things))])
            }
            [Arg::L(mc), Arg::L(options)] => self.add(&class.ours, &[("mc", V::L(mc)), ("options", V::L(options))]),
            [Arg::I(x), Arg::I(y), Arg::I(w), Arg::I(h)] => {
                self.add(&class.ours, &[("numbers", V::Numbers(vec![x, y, w, h]))])
            }
            [Arg::L(_), Arg::L(_), Arg::L(area), Arg::L(corners), Arg::I(from), Arg::I(to), Arg::Z(textured)] => {
                let numbers = V::Numbers(vec![from, to, i32::from(textured)]);
                self.add(&class.ours, &[("area", V::L(area)), ("corners", V::L(corners)), ("numbers", numbers)])
            }
            [] => self.add(&class.ours, &[]),
            _ => panic!("{a:?}"),
        }
    }
    fn call_void_method(&self, o: Obj, m: Mid, a: &[Arg]) {
        let name = self.member(o, m.0, 'V');
        if self.throws.borrow().contains(&name.as_str()) {
            self.pending.set(true);
            return;
        }
        // A click in a chest: the player last, and what is clicked before.
        if let [Arg::I(menu), Arg::I(slot), Arg::I(button), Arg::L(_), Arg::L(player)] = *a {
            self.told.borrow_mut().push((format!("{name} {menu} {slot} {button}"), player));
            return;
        }
        // A texture and the bytes for a part of it.
        if let [Arg::L(texture), Arg::L(bytes), .., Arg::I(0), Arg::I(0), Arg::I(x), Arg::I(y), Arg::I(w), Arg::I(h)] = *a {
            let numbers = self.numbers_of(bytes);
            self.told.borrow_mut().push((format!("{name} {x} {y} {w} {h}: {numbers:?}"), texture));
            return;
        }
        let of = match *a {
            [Arg::L(of), ..] => of,
            [] => o,
            _ => panic!("{name}: {a:?}"),
        };
        self.told.borrow_mut().push((name, of));
    }

    fn new_global_ref(&self, o: Obj) -> Obj { self.kept.set(self.kept.get() + i32::from(!o.is_null())); o }
    fn delete_global_ref(&self, o: Obj) { assert!(!o.is_null()); self.kept.set(self.kept.get() - 1); }
    fn new_weak_global_ref(&self, o: Obj) -> Obj { self.new_global_ref(o) }
    fn delete_weak_global_ref(&self, o: Obj) { self.delete_global_ref(o); }
    fn delete_local_ref(&self, _: Obj) {}
    fn new_local_ref(&self, o: Obj) -> Obj { o }
    fn push_local_frame(&self, _: i32) -> i32 { 0 }
    fn pop_local_frame(&self, o: Obj) -> Obj { o }
    fn is_same_object(&self, a: Obj, b: Obj) -> bool { a == b }
    fn is_instance_of(&self, o: Obj, c: Obj) -> bool {
        assert!(!o.is_null() && !c.is_null());
        self.line(self.things.borrow()[o.0 - 1].class).contains(&(c.0 - CLASS))
    }
    fn exception_check(&self) -> bool { self.pending.get() }
    fn exception_clear(&self) { self.pending.set(false); }
    fn new_string_utf(&self, bytes: &[u8]) -> Obj { self.text(std::str::from_utf8(bytes).unwrap()) }
    fn get_string_utf_chars(&self, s: Obj) -> Option<Utf> { Some(Utf { ptr: 0, bytes: self.text_of(s).into_bytes() }) }
    fn release_string_utf_chars(&self, _: Obj, _: &Utf) {}
    fn get_array_length(&self, a: Obj) -> i32 { self.items(a).len() as i32 }
    fn get_object_array_element(&self, a: Obj, i: i32) -> Obj { self.items(a)[i as usize] }

    fn call_static_int_method(&self, _: Obj, _: Mid, _: &[Arg]) -> i32 { unreachable!() }
    fn call_static_void_method(&self, _: Obj, _: Mid, _: &[Arg]) { unreachable!() }
    fn set_object_field(&self, o: Obj, f: Fid, value: Obj) {
        let name = self.member(o, f.0, 'L');
        self.set(o, &name, V::L(value));
    }
    fn new_int_array(&self, numbers: &[i32]) -> Obj { self.add("int[]", &[("numbers", V::Numbers(numbers.to_vec()))]) }
    fn exception_occurred(&self) -> Obj { unreachable!() }
    fn define_class(&self, name: &CStr, _: Obj, bytes: &[u8]) -> Obj {
        assert_eq!(bytes[..4], [0xCA, 0xFE, 0xBA, 0xBE]);
        Obj(CLASS + self.class(name.to_str().unwrap()))
    }
    fn register_natives(&self, _: Obj, natives: &[Native]) -> i32 {
        assert!(matches!(natives, [Native { name, .. }] if *name == c"nativeDraw" || *name == c"nativeShop" || *name == c"nativeChat"));
        0
    }
}
