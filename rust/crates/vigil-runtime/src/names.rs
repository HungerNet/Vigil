//! The game's names (docs/plans/GAME_PROFILES.md). Vigil speaks of Minecraft's classes, fields and methods in the names that Lunar Client
//! has (MCP's). The game as Mojang ships it has short, scrambled ones, and Forge has the readable classes with members called `func_…` and
//! `field_…`, Fabric (Legacy Fabric) names of its own for everything: there [`Named`], between the runtime and Java, says each name as the game has it. `names/1.8.9.txt` is the table, made by
//! `tools/names/make_names.py`.
//!
//! Of 1.21.11 Vigil speaks in the names that Mojang gave (docs/plans/MC_1_21_11.md). NeoForge has them in the running game; the game as Mojang
//! ships it has scrambled ones, and Fabric its own, for the classes too: `names/1.21.11.txt`, made by `tools/names/make_modern_names.py`.
//!
//! From 26.1 on every loader has the names that Mojang gave (docs/plans/MC_26.md). Vigil still says those of 1.21.11, and where a version has
//! renamed something, `names/26.txt` tells its name there; made by `tools/names/make_readable_names.py`.
//!
//! In a game with readable names it passes every call on as it is, so that Java sees the same calls with it and without it.
//!
//! A scrambled name is looked up in the class that *declares* the member. `Entity.entityId` is `c`, and so is another field of its subclass
//! `EntityCreeper`: whoever asks the subclass for `c` gets the wrong one.

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use vigil_app::compatibility::{Loader, Place};
use vigil_detection::rules::Game;
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Native, Obj, Utf};
use vigil_jni::record;

const TABLE: &str = include_str!("names/1.8.9.txt");
const TABLE_1_21_11: &str = include_str!("names/1.21.11.txt");
const TABLE_26: &str = include_str!("names/26.txt");

/// Whose names the game has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Naming {
    /// Vigil's own: Lunar Client's in 1.8.9.
    Readable,
    /// 1.8.9 as Mojang ships it.
    Vanilla,
    /// 1.8.9 with Forge.
    Forge,
    /// 1.8.9 with Fabric, brought there by Legacy Fabric.
    Fabric189,
    /// 1.21.11 as Mojang ships it.
    Vanilla12111,
    /// 1.21.11 with Fabric.
    Fabric12111,
    /// 1.21.11 with NeoForge, Forge or Lunar Client: Vigil's own names.
    NeoForge12111,
    /// 26.1.2, with any loader or none.
    Mojang2612,
    Mojang262,
    Mojang263,
    Mojang264,
    Mojang2641,
}

impl Naming {
    const TABLES: [Naming; 10] = [
        Naming::Vanilla,
        Naming::Forge,
        Naming::Fabric189,
        Naming::Vanilla12111,
        Naming::Fabric12111,
        Naming::Mojang2612,
        Naming::Mojang262,
        Naming::Mojang263,
        Naming::Mojang264,
        Naming::Mojang2641,
    ];
    /// The versions whose running game has the names that Mojang gave, with every loader.
    pub(crate) const READABLE: [Naming; 6] = [
        Naming::NeoForge12111,
        Naming::Mojang2612,
        Naming::Mojang262,
        Naming::Mojang263,
        Naming::Mojang264,
        Naming::Mojang2641,
    ];

    pub(crate) fn game(self) -> Game {
        match self {
            Naming::Readable | Naming::Vanilla | Naming::Forge | Naming::Fabric189 => Game::V1_8_9,
            Naming::Vanilla12111 | Naming::Fabric12111 | Naming::NeoForge12111 => Game::V1_21_11,
            Naming::Mojang2612 => Game::V26_1_2,
            Naming::Mojang262 => Game::V26_2,
            Naming::Mojang263 => Game::V26_3,
            Naming::Mojang264 => Game::V26_4,
            Naming::Mojang2641 => Game::V26_4_1,
        }
    }

    /// Its table, and which word of a class's line and of a member's line is the game's name.
    fn table(self) -> (&'static str, usize, usize) {
        match self {
            Naming::Readable => ("", 0, 0),
            Naming::NeoForge12111 => (TABLE_1_21_11, 0, 0),
            Naming::Vanilla => (TABLE, 1, 2),
            Naming::Forge => (TABLE, 0, 3),
            Naming::Fabric189 => (TABLE, 2, 4),
            Naming::Vanilla12111 => (TABLE_1_21_11, 1, 2),
            Naming::Fabric12111 => (TABLE_1_21_11, 2, 3),
            Naming::Mojang2612 => (TABLE_26, 1, 2),
            Naming::Mojang262 => (TABLE_26, 2, 3),
            Naming::Mojang263 => (TABLE_26, 3, 4),
            Naming::Mojang264 => (TABLE_26, 4, 5),
            Naming::Mojang2641 => (TABLE_26, 5, 6),
        }
    }

    fn is_scrambled(self) -> bool {
        matches!(self, Naming::Vanilla | Naming::Vanilla12111)
    }
}

static NAMING: AtomicU8 = AtomicU8::new(Naming::Readable as u8);

/// From now on the game's names are these.
pub fn set(naming: Naming) {
    *state() = State::default();
    NAMING.store(naming as u8, Ordering::Release);
}

fn naming() -> Naming {
    let now = NAMING.load(Ordering::Acquire);
    [Naming::Readable, Naming::NeoForge12111]
        .into_iter()
        .chain(Naming::TABLES)
        .find(|n| *n as u8 == now)
        .unwrap_or(Naming::Readable)
}

/// The modern game that was found says which version it is. False: Vigil does not know that one.
pub fn settle(version: &str) -> bool {
    let naming = naming();
    if is_modern() && naming.game().version() == version {
        return true;
    }
    // Found as a readable 1.21.11, but it is a later one.
    let theirs = Naming::READABLE.into_iter().find(|n| n.game().version() == version);
    match theirs.filter(|_| naming == Naming::NeoForge12111) {
        Some(theirs) => {
            set(theirs);
            true
        }
        None => false,
    }
}

/// The version that is played.
pub fn game() -> Game {
    naming().game()
}

/// Whether the game is a 1.21.11 or later: other classes, read by `game::modern`.
pub fn is_modern() -> bool {
    game() >= Game::V1_21_11
}

/// Whether the window says that the game is Lunar Client. In 1.8.9 without Forge the names say it.
static LUNAR: AtomicBool = AtomicBool::new(false);

/// The game's window has this title.
pub fn note_title(title: &[u8]) {
    LUNAR.store(title.starts_with(b"Lunar Client"), Ordering::Relaxed);
}

/// Whether the mod brought Vigil.
static BY_MOD: AtomicBool = AtomicBool::new(false);
/// Which of [`Loader::ALL`] is in the game.
static LOADER: AtomicU8 = AtomicU8::new(0);

pub fn note_mod(by_mod: bool) {
    BY_MOD.store(by_mod, Ordering::Relaxed);
}

/// Also while a tape is recorded, for what no tape has: [`place`] does not say it then.
pub fn is_the_mods() -> bool {
    BY_MOD.load(Ordering::Relaxed)
}

pub fn note_loader(loader: Loader) {
    LOADER.store(loader as u8, Ordering::Relaxed);
}

/// Which Vigil this is and the game it is in, for the user. In 1.8.9 Vigil's own names are Lunar Client's; with Forge it has Forge's, and its
/// window says it. A tape has this answer, but not how the edition and the loader were found, nor when: while it is recorded or replayed,
/// neither is said.
pub fn place() -> Place {
    let naming = naming();
    let untold = record::active() || record::replaying();
    let lunar = naming == Naming::Readable || (is_modern() || !untold) && LUNAR.load(Ordering::Relaxed);
    let loader = match naming {
        _ if untold => Loader::None,
        Naming::Forge => Loader::Forge,
        Naming::Fabric189 | Naming::Fabric12111 => Loader::Fabric,
        _ => Loader::ALL[usize::from(LOADER.load(Ordering::Relaxed))],
    };
    Place { by_mod: !untold && BY_MOD.load(Ordering::Relaxed), lunar, loader, minecraft: game().version().into() }
}

/// The game by its names; None: Lunar Client 1.8.9.
pub fn other_game() -> Option<&'static str> {
    match naming() {
        Naming::Readable => None,
        Naming::Vanilla => Some("Vanilla"),
        Naming::Forge => Some("Forge"),
        Naming::Fabric189 => Some("Fabric 1.8.9"),
        Naming::Vanilla12111 => Some("Vanilla 1.21.11"),
        Naming::Fabric12111 => Some("Fabric 1.21.11"),
        Naming::NeoForge12111 => Some("Minecraft 1.21.11"), // NeoForge, Forge or Lunar Client
        Naming::Mojang2612 => Some("Minecraft 26.1.2"),
        Naming::Mojang262 => Some("Minecraft 26.2"),
        Naming::Mojang263 => Some("Minecraft 26.3"),
        Naming::Mojang264 => Some("Minecraft 26.4"),
        Naming::Mojang2641 => Some("Minecraft 26.4.1"),
    }
}

/// The table in use; None: the names are Vigil's own.
fn names() -> Option<&'static Names> {
    static NAMES: [OnceLock<Names>; Naming::TABLES.len()] = [const { OnceLock::new() }; Naming::TABLES.len()];
    let naming = NAMING.load(Ordering::Acquire);
    let k = Naming::TABLES.iter().position(|n| *n as u8 == naming)?;
    Some(NAMES[k].get_or_init(|| Names::of(Naming::TABLES[k])))
}

/// The table for Vigil's own classes: also where the names are Vigil's own, a class may be missing (`Names::absent`).
fn names_for_files() -> Option<&'static Names> {
    static NEOFORGE: OnceLock<Names> = OnceLock::new();
    if naming() == Naming::NeoForge12111 {
        return Some(NEOFORGE.get_or_init(|| Names::of(Naming::NeoForge12111)));
    }
    names()
}

/// What stands above the game's classes that Vigil's own are made from, as far as they use what is declared there. A class of the game that
/// Vigil asks Java about needs none of it: there Java says what is above it (`Named::above`).
const ABOVE: &[(&str, &str)] = &[
    (
        "net/minecraft/client/gui/screens/inventory/ContainerScreen",
        "net/minecraft/client/gui/screens/inventory/AbstractContainerScreen",
    ),
    ("net/minecraft/client/gui/screens/inventory/AbstractContainerScreen", "net/minecraft/client/gui/screens/Screen"),
    ("net/minecraft/client/gui/screens/ChatScreen", "net/minecraft/client/gui/screens/Screen"),
    ("net/minecraft/client/gui/inventory/GuiChest", "net/minecraft/client/gui/inventory/GuiContainer"),
    ("net/minecraft/client/gui/inventory/GuiContainer", "net/minecraft/client/gui/GuiScreen"),
    ("net/minecraft/client/gui/GuiChat", "net/minecraft/client/gui/GuiScreen"),
    ("net/minecraft/client/gui/screens/Screen", "net/minecraft/client/gui/components/events/GuiEventListener"),
    ("net/minecraft/client/gui/render/state/GuiElementRenderState", "net/minecraft/client/gui/render/state/ScreenArea"),
];

/// Any game's names for the tests, which ask for thousands: each table is read once.
#[cfg(test)]
fn names_of(naming: Naming) -> &'static Names {
    static READ: [OnceLock<Names>; 16] = [const { OnceLock::new() }; 16];
    READ[naming as usize].get_or_init(|| Names::of(naming))
}

/// A class, a member it declares and its type as that game has them; what the table does not have keeps its name.
#[cfg(test)]
pub(crate) fn in_the_game(naming: Naming, class: &str, member: &str, kind: &str) -> (String, String, String) {
    let names = names_of(naming);
    let theirs = names.class(class);
    (theirs.into(), names.member(theirs, member, kind).unwrap_or(member).into(), names.kind(kind))
}

#[cfg(test)]
pub(crate) fn is_in_the_table(naming: Naming, class: &str, member: &str, kind: &str) -> bool {
    let names = names_of(naming);
    names.member(names.class(class), member, kind).is_some()
}

/// One game's names. Classes are written with slashes.
#[derive(Debug)]
struct Names {
    naming: Naming,
    /// Vigil's name of a class → the game's.
    classes: HashMap<&'static str, &'static str>,
    /// Classes that this version does not have, in Vigil's names.
    absent: HashSet<&'static str>,
    /// (the game's name of the class that declares it, Vigil's name of the member) → each type, in Vigil's names, with the game's name.
    members: HashMap<(&'static str, &'static str), Vec<(&'static str, &'static str)>>,
}

impl Names {
    fn of(naming: Naming) -> Names {
        let mut names = Names { naming, classes: HashMap::new(), absent: HashSet::new(), members: HashMap::new() };
        let (table, of_class, of_member) = naming.table();
        let mut class = "";
        for line in table.lines().filter(|l| !l.starts_with('#')) {
            let words: Vec<&'static str> = line.split_whitespace().collect();
            if words.get(if line.starts_with(' ') { of_member } else { of_class }) == Some(&"-") {
                // That version does not have it.
                if !line.starts_with(' ') {
                    names.absent.insert(words[0]);
                }
            } else if line.starts_with(' ') {
                names.members.entry((class, words[0])).or_default().push((words[1], words[of_member]));
            } else if !words.is_empty() {
                class = words[of_class];
                names.classes.insert(words[0], class);
            }
        }
        if naming.game() == Game::V1_21_11 {
            // What only the later ones have is said in their table.
            let later =
                TABLE_26.lines().filter(|l| !l.starts_with(['#', ' '])).filter_map(|l| l.split_whitespace().next());
            names.absent.extend(later.filter(|class| !names.classes.contains_key(class)));
        }
        names
    }

    fn class<'a>(&self, name: &'a str) -> &'a str {
        self.classes.get(name).copied().unwrap_or(name)
    }

    /// A field's or method's type with the game's names for the classes in it.
    fn kind(&self, kind: &str) -> String {
        self.kind_with(kind, |class| self.class(class))
    }

    /// A class in one of Vigil's compiled ones. One that this version does not have is Java's `Object` there: a method with it is nobody's, and
    /// whoever lists the methods (a mod, Java's own reflection) does not run into a class that is missing.
    fn class_in_a_file<'a>(&self, name: &'a str) -> &'a str {
        if self.absent.contains(name) { "java/lang/Object" } else { self.class(name) }
    }

    fn kind_with<'a>(&self, kind: &'a str, theirs: impl Fn(&'a str) -> &'a str) -> String {
        let (mut out, mut rest) = (String::with_capacity(kind.len()), kind);
        while let Some((before, (class, after))) = rest.split_once('L').and_then(|(b, r)| Some((b, r.split_once(';')?)))
        {
            out.push_str(before);
            out.push('L');
            out.push_str(theirs(class));
            out.push(';');
            rest = after;
        }
        out + rest
    }

    /// The game's name of a member that its class `class` declares.
    fn member(&self, class: &str, name: &str, kind: &str) -> Option<&'static str> {
        self.members.get(&(class, name))?.iter().find(|(k, _)| *k == kind).map(|(_, theirs)| *theirs)
    }

    /// Whether a class is the game's own, by its name. The scrambled ones are in no package, as Vigil's are. The launcher that Forge and OptiFine
    /// start 1.8.9 with has the same first name, but it has its own names in every game: its class loader is what finds the game's classes.
    fn is_the_games(&self, class: &str) -> bool {
        (class.starts_with("net/minecraft/") && !class.starts_with("net/minecraft/launchwrapper/"))
            || (self.naming.is_scrambled() && !class.contains('/') && !class.starts_with("Vigil"))
    }
}

/// How a member is asked for.
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
enum How {
    Method,
    StaticMethod,
    Field,
    StaticField,
}

/// What an earlier lookup of the same member of the same class came to. The game's classes stay loaded, and so its ids stay valid.
#[derive(Clone, Copy, Debug)]
enum Found {
    Id(usize),
    /// Nothing above this class is the game's: Java is asked as it is.
    Foreign,
    Missing,
}

#[derive(Debug, Default)]
struct State {
    /// By the way it was asked for, the class's name, the member's and its type.
    found: HashMap<Vec<u8>, Found>,
    /// `java.lang.Class`'s getName, getSuperclass and getInterfaces.
    of_class: Option<[Mid; 3]>,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Java, spoken to in Vigil's names (module docs).
#[derive(Debug)]
pub struct Named<J>(pub J);

impl<J: Jni> Named<J> {
    fn ask(&self, how: How, cls: Obj, name: &CStr, sig: &CStr) -> usize {
        match how {
            How::Method => self.0.get_method_id(cls, name, sig).0,
            How::StaticMethod => self.0.get_static_method_id(cls, name, sig).0,
            How::Field => self.0.get_field_id(cls, name, sig).0,
            How::StaticField => self.0.get_static_field_id(cls, name, sig).0,
        }
    }

    /// `Get…ID` in the game's names. 0 leaves Java's exception pending, as there.
    fn id(&self, how: How, cls: Obj, name: &CStr, sig: &CStr) -> usize {
        let Some(names) = names() else { return self.ask(how, cls, name, sig) };
        let (Ok(member), Ok(kind)) = (name.to_str(), sig.to_str()) else { return self.ask(how, cls, name, sig) };
        let Ok(theirs) = CString::new(names.kind(kind)) else { return self.ask(how, cls, name, sig) };
        if cls.is_null() || member == "<init>" {
            return self.ask(how, cls, name, &theirs);
        }
        if self.0.exception_check() {
            return 0; // Java has to be asked more than once, which it does not allow then.
        }
        let Some(of_class) = self.of_class(cls) else { return 0 };
        let class = self.class_name(of_class, cls);
        let key = [&[how as u8][..], class.as_bytes(), &[0], name.to_bytes_with_nul(), sig.to_bytes()].concat();
        let known = state().found.get(&key).copied();
        let found = match known {
            Some(found) => found,
            None => {
                let found = self.search(names, of_class, how, cls, (member, kind), &theirs);
                state().found.insert(key, found);
                found
            }
        };
        match found {
            Found::Id(id) => id,
            Found::Foreign => self.ask(how, cls, name, &theirs),
            // What `java.lang.Object` has, every class has; for the rest it gives the same exception as a readable game.
            Found::Missing => {
                let object = self.0.find_class(c"java/lang/Object");
                let id = if object.is_null() { 0 } else { self.ask(how, object, name, &theirs) };
                self.0.delete_local_ref(object);
                id
            }
        }
    }

    /// Finds the class at or above `cls` that declares the member, and asks that one.
    fn search(&self, names: &Names, of: [Mid; 3], how: How, cls: Obj, what: (&str, &str), theirs: &CStr) -> Found {
        if self.0.push_local_frame(64) != 0 {
            self.0.exception_clear();
            return Found::Missing;
        }
        let classes = self.above(of, cls);
        let declared = classes.iter().find_map(|(c, class)| Some((*c, names.member(class, what.0, what.1)?)));
        let found = match declared {
            Some((c, name)) => {
                let name = CString::new(name).unwrap_or_default();
                match self.ask(how, c, &name, theirs) {
                    0 => {
                        self.0.exception_clear();
                        Found::Missing
                    }
                    id => Found::Id(id),
                }
            }
            // A class of Vigil's own that is made from one of the game's (VigilPicture): no table has what only it declares.
            None if classes.first().is_some_and(|(_, class)| class.starts_with("Vigil")) => {
                match self.ask(how, cls, &CString::new(what.0).unwrap_or_default(), theirs) {
                    0 => {
                        self.0.exception_clear();
                        Found::Missing
                    }
                    id => Found::Id(id),
                }
            }
            None if classes.iter().any(|(_, class)| names.is_the_games(class)) => Found::Missing,
            None => Found::Foreign,
        };
        self.0.pop_local_frame(Obj::NULL);
        found
    }

    /// `cls` and all above it, each with its name, in the order in which Java looks: the superclasses, then the interfaces.
    fn above(&self, of: [Mid; 3], cls: Obj) -> Vec<(Obj, String)> {
        let [_, superclass, interfaces] = of;
        let mut classes: Vec<(Obj, String)> = Vec::new();
        let mut next = cls;
        while !next.is_null() {
            classes.push((next, self.class_name(of, next)));
            next = self.0.call_object_method(next, superclass, &[]);
            if self.failed() {
                break;
            }
        }
        let mut k = 0;
        while k < classes.len() {
            let list = self.0.call_object_method(classes[k].0, interfaces, &[]);
            let count = if self.failed() || list.is_null() { 0 } else { self.0.get_array_length(list) };
            for i in 0..count {
                let c = self.0.get_object_array_element(list, i);
                let name = self.class_name(of, c);
                if !classes.iter().any(|(_, seen)| *seen == name) {
                    classes.push((c, name));
                }
            }
            k += 1;
        }
        classes
    }

    fn failed(&self) -> bool {
        vigil_jni::jni::jni_failed(&self.0)
    }

    /// The ids of `java.lang.Class`, which `cls` is an instance of.
    fn of_class(&self, cls: Obj) -> Option<[Mid; 3]> {
        if let Some(ids) = state().of_class {
            return Some(ids);
        }
        let class = self.0.get_object_class(cls);
        let ids = [
            (c"getName", c"()Ljava/lang/String;"),
            (c"getSuperclass", c"()Ljava/lang/Class;"),
            (c"getInterfaces", c"()[Ljava/lang/Class;"),
        ]
        .map(|(name, sig)| if self.0.exception_check() { Mid::NULL } else { self.0.get_method_id(class, name, sig) });
        self.0.delete_local_ref(class);
        if ids.iter().any(|id| id.is_null()) {
            return None;
        }
        state().of_class = Some(ids);
        Some(ids)
    }

    /// A class's name with slashes; empty when Java does not say.
    fn class_name(&self, of: [Mid; 3], cls: Obj) -> String {
        let name = self.0.call_object_method(cls, of[0], &[]);
        if self.failed() || name.is_null() {
            return String::new();
        }
        let text = vigil_jni::jni::jstring_to_utf8(&self.0, name);
        self.0.delete_local_ref(name);
        String::from_utf8_lossy(&text).replace('.', "/")
    }
}

impl<J: Jni> Jni for Named<J> {
    fn find_class(&self, name: &CStr) -> Obj {
        let theirs = names().and_then(|n| CString::new(n.class(name.to_str().ok()?)).ok());
        self.0.find_class(theirs.as_deref().unwrap_or(name))
    }

    fn get_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid {
        Mid(self.id(How::Method, cls, name, sig))
    }
    fn get_static_method_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Mid {
        Mid(self.id(How::StaticMethod, cls, name, sig))
    }
    fn get_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid {
        Fid(self.id(How::Field, cls, name, sig))
    }
    fn get_static_field_id(&self, cls: Obj, name: &CStr, sig: &CStr) -> Fid {
        Fid(self.id(How::StaticField, cls, name, sig))
    }

    /// A text that is the whole name of a class of the game (`net.minecraft.entity.Entity`) is for a class loader.
    fn new_string_utf(&self, bytes: &[u8]) -> Obj {
        let is_a_class = bytes.starts_with(b"net.minecraft.") || bytes.starts_with(b"com.mojang.");
        let theirs = names().filter(|_| is_a_class).and_then(|n| {
            let class = std::str::from_utf8(bytes).ok()?.replace('.', "/");
            Some(n.classes.get(class.as_str())?.replace('/', "."))
        });
        self.0.new_string_utf(theirs.as_deref().map_or(bytes, str::as_bytes))
    }

    fn define_class(&self, name: &CStr, loader: Obj, bytes: &[u8]) -> Obj {
        let theirs = names_for_files().and_then(|n| in_their_names(n, bytes));
        self.0.define_class(name, loader, theirs.as_deref().unwrap_or(bytes))
    }

    fn get_object_class(&self, obj: Obj) -> Obj {
        self.0.get_object_class(obj)
    }
    fn call_object_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> Obj {
        self.0.call_object_method(obj, mid, args)
    }
    fn call_boolean_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> bool {
        self.0.call_boolean_method(obj, mid, args)
    }
    fn call_int_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> i32 {
        self.0.call_int_method(obj, mid, args)
    }
    fn call_float_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f32 {
        self.0.call_float_method(obj, mid, args)
    }
    fn call_double_method(&self, obj: Obj, mid: Mid, args: &[Arg]) -> f64 {
        self.0.call_double_method(obj, mid, args)
    }
    fn call_void_method(&self, obj: Obj, mid: Mid, args: &[Arg]) {
        self.0.call_void_method(obj, mid, args);
    }
    fn call_static_object_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj {
        self.0.call_static_object_method(cls, mid, args)
    }
    fn call_static_int_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> i32 {
        self.0.call_static_int_method(cls, mid, args)
    }
    fn call_static_void_method(&self, cls: Obj, mid: Mid, args: &[Arg]) {
        self.0.call_static_void_method(cls, mid, args);
    }
    fn new_object(&self, cls: Obj, mid: Mid, args: &[Arg]) -> Obj {
        self.0.new_object(cls, mid, args)
    }
    fn get_object_field(&self, obj: Obj, fid: Fid) -> Obj {
        self.0.get_object_field(obj, fid)
    }
    fn get_boolean_field(&self, obj: Obj, fid: Fid) -> bool {
        self.0.get_boolean_field(obj, fid)
    }
    fn get_int_field(&self, obj: Obj, fid: Fid) -> i32 {
        self.0.get_int_field(obj, fid)
    }
    fn get_float_field(&self, obj: Obj, fid: Fid) -> f32 {
        self.0.get_float_field(obj, fid)
    }
    fn get_double_field(&self, obj: Obj, fid: Fid) -> f64 {
        self.0.get_double_field(obj, fid)
    }
    fn get_static_object_field(&self, cls: Obj, fid: Fid) -> Obj {
        self.0.get_static_object_field(cls, fid)
    }
    fn set_object_field(&self, obj: Obj, fid: Fid, value: Obj) {
        self.0.set_object_field(obj, fid, value);
    }
    fn new_global_ref(&self, obj: Obj) -> Obj {
        self.0.new_global_ref(obj)
    }
    fn delete_global_ref(&self, obj: Obj) {
        self.0.delete_global_ref(obj);
    }
    fn delete_local_ref(&self, obj: Obj) {
        self.0.delete_local_ref(obj);
    }
    fn new_local_ref(&self, obj: Obj) -> Obj {
        self.0.new_local_ref(obj)
    }
    fn new_weak_global_ref(&self, obj: Obj) -> Obj {
        self.0.new_weak_global_ref(obj)
    }
    fn delete_weak_global_ref(&self, obj: Obj) {
        self.0.delete_weak_global_ref(obj);
    }
    fn is_same_object(&self, a: Obj, b: Obj) -> bool {
        self.0.is_same_object(a, b)
    }
    fn is_instance_of(&self, obj: Obj, cls: Obj) -> bool {
        self.0.is_instance_of(obj, cls)
    }
    fn exception_check(&self) -> bool {
        self.0.exception_check()
    }
    fn exception_clear(&self) {
        self.0.exception_clear();
    }
    fn exception_occurred(&self) -> Obj {
        self.0.exception_occurred()
    }
    fn get_string_utf_chars(&self, s: Obj) -> Option<Utf> {
        self.0.get_string_utf_chars(s)
    }
    fn release_string_utf_chars(&self, s: Obj, chars: &Utf) {
        self.0.release_string_utf_chars(s, chars);
    }
    fn get_array_length(&self, arr: Obj) -> i32 {
        self.0.get_array_length(arr)
    }
    fn get_object_array_element(&self, arr: Obj, index: i32) -> Obj {
        self.0.get_object_array_element(arr, index)
    }
    fn call_static_boolean_method(&self, cls: Obj, mid: Mid, args: &[Arg]) -> bool {
        self.0.call_static_boolean_method(cls, mid, args)
    }
    fn new_int_array(&self, numbers: &[i32]) -> Obj {
        self.0.new_int_array(numbers)
    }
    fn register_natives(&self, cls: Obj, methods: &[Native]) -> i32 {
        self.0.register_natives(cls, methods)
    }
    fn push_local_frame(&self, capacity: i32) -> i32 {
        self.0.push_local_frame(capacity)
    }
    fn pop_local_frame(&self, result: Obj) -> Obj {
        self.0.pop_local_frame(result)
    }
}

/// An entry of a compiled class's constant pool, as far as names go through it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Constant {
    Text(String),
    Class(u16),
    /// A field or method: its class, its name and type.
    Member(u8, u16, u16),
    NameAndType(u16, u16),
    /// Everything else, with its bytes; and the unused place behind a long or double.
    Other(Vec<u8>),
}

/// Reads a compiled class from front to back; None at its end.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(taken)
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
}

/// One of Vigil's compiled classes (`java/src`) in the game's names: the classes it uses, their types, the members it calls, and the methods
/// with which it replaces the game's. None when nothing changes, or when it is no class. Its attributes that only a debugger reads stay.
fn in_their_names(names: &Names, bytes: &[u8]) -> Option<Vec<u8>> {
    let mut r = Bytes(bytes);
    let head = r.take(8)?;
    let mut pool = vec![Constant::Other(Vec::new())]; // 0 is nothing.
    let count = usize::from(r.u16()?);
    while pool.len() < count {
        let tag = r.take(1)?[0];
        let entry = match tag {
            1 => {
                let n = r.u16()?;
                Constant::Text(String::from_utf8(r.take(usize::from(n))?.to_vec()).ok()?)
            }
            7 => Constant::Class(r.u16()?),
            9..=11 => Constant::Member(tag, r.u16()?, r.u16()?),
            12 => Constant::NameAndType(r.u16()?, r.u16()?),
            _ => {
                let n = match tag {
                    8 | 16 | 19 | 20 => 2,
                    15 => 3,
                    3 | 4 | 17 | 18 => 4,
                    5 | 6 => 8,
                    _ => return None,
                };
                Constant::Other([&[tag], r.take(n)?].concat())
            }
        };
        let double = matches!(tag, 5 | 6);
        pool.push(entry);
        if double {
            pool.push(Constant::Other(Vec::new()));
        }
    }
    let before = pool.clone();
    let text = |i: u16| match before.get(usize::from(i)) {
        Some(Constant::Text(t)) => Some(t.as_str()),
        _ => None,
    };
    let class = |i: u16| match before.get(usize::from(i)) {
        Some(Constant::Class(n)) => text(*n),
        _ => None,
    };
    let kind_of = |kind: &str| names.kind_with(kind, |class| names.class_in_a_file(class));
    // Access, this class, the class above it, its interfaces; then its fields and its methods.
    let start = r.take(6)?;
    let interfaces = r.u16()?;
    let interface_list = r.take(usize::from(interfaces) * 2)?;
    let this = class(u16::from_be_bytes([start[2], start[3]]))?;
    let above: Vec<&str> = std::iter::once(&start[4..6])
        .chain(interface_list.chunks_exact(2))
        .map(|i| class(u16::from_be_bytes([i[0], i[1]])))
        .collect::<Option<_>>()?;
    // The first class that declares it, from `owner` upwards.
    let member = |owner: &str, name: &str, kind: &str| {
        let mut todo = if owner == this { above.clone() } else { vec![owner] };
        while let Some(class) = todo.pop() {
            if let Some(theirs) = names.member(names.class(class), name, kind) {
                return Some(theirs);
            }
            todo.extend(ABOVE.iter().filter(|(c, _)| *c == class).map(|(_, above)| *above));
        }
        None
    };
    let add = |pool: &mut Vec<Constant>, c: Constant| {
        let at = pool.iter().position(|p| *p == c).unwrap_or_else(|| {
            pool.push(c);
            pool.len() - 1
        });
        u16::try_from(at).ok()
    };
    for i in 1..before.len() {
        match before[i] {
            Constant::Class(n) => {
                let name = text(n)?;
                let theirs = if name.starts_with('[') { kind_of(name) } else { names.class_in_a_file(name).to_owned() };
                pool[i] = Constant::Class(add(&mut pool, Constant::Text(theirs))?);
            }
            Constant::Member(tag, owner, at) => {
                let Some(Constant::NameAndType(n, k)) = before.get(usize::from(at)) else { return None };
                let (name, kind) = (text(*n)?, text(*k)?);
                let theirs = member(class(owner)?, name, kind).unwrap_or(name).to_owned();
                let n = add(&mut pool, Constant::Text(theirs))?;
                let k = add(&mut pool, Constant::Text(kind_of(kind)))?;
                pool[i] = Constant::Member(tag, owner, add(&mut pool, Constant::NameAndType(n, k))?);
            }
            _ => {}
        }
    }
    let mut body = [start, &interfaces.to_be_bytes(), interface_list].concat();
    for _ in 0..2 {
        let members = r.u16()?;
        body.extend_from_slice(&members.to_be_bytes());
        for _ in 0..members {
            body.extend_from_slice(r.take(2)?);
            let (name, kind) = (text(r.u16()?)?, text(r.u16()?)?);
            let theirs = member(this, name, kind).unwrap_or(name).to_owned();
            body.extend_from_slice(&add(&mut pool, Constant::Text(theirs))?.to_be_bytes());
            body.extend_from_slice(&add(&mut pool, Constant::Text(kind_of(kind)))?.to_be_bytes());
            let attributes = r.u16()?;
            body.extend_from_slice(&attributes.to_be_bytes());
            for _ in 0..attributes {
                body.extend_from_slice(r.take(2)?);
                let n = r.take(4)?;
                body.extend_from_slice(n);
                body.extend_from_slice(r.take(u32::from_be_bytes([n[0], n[1], n[2], n[3]]) as usize)?);
            }
        }
    }
    if pool == before {
        return None;
    }
    let mut out = head.to_vec();
    out.extend_from_slice(&u16::try_from(pool.len()).ok()?.to_be_bytes());
    for c in &pool[1..] {
        match c {
            Constant::Text(t) => {
                out.push(1);
                out.extend_from_slice(&u16::try_from(t.len()).ok()?.to_be_bytes());
                out.extend_from_slice(t.as_bytes());
            }
            Constant::Class(n) => {
                out.push(7);
                out.extend_from_slice(&n.to_be_bytes());
            }
            Constant::Member(tag, a, b) => {
                out.push(*tag);
                out.extend_from_slice(&a.to_be_bytes());
                out.extend_from_slice(&b.to_be_bytes());
            }
            Constant::NameAndType(a, b) => {
                out.push(12);
                out.extend_from_slice(&a.to_be_bytes());
                out.extend_from_slice(&b.to_be_bytes());
            }
            Constant::Other(bytes) => out.extend_from_slice(bytes),
        }
    }
    out.extend_from_slice(&body);
    out.extend_from_slice(r.0);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::bytecode::{
        VIGIL_CHAT_SCREEN, VIGIL_CLIENT_PUMP, VIGIL_HITBOX_INSTALLER, VIGIL_INPUT_SCREEN, VIGIL_MENU_OVER_SCREEN,
        VIGIL_MENU_SCREEN, VIGIL_MODERN_SCREEN, VIGIL_NOTES, VIGIL_OLD_CHAT_SCREEN, VIGIL_OLD_INPUT_SCREEN,
        VIGIL_OLD_SHOP_SCREEN, VIGIL_PICTURE, VIGIL_RENDER_GLOBAL, VIGIL_SHOP_SCREEN, VIGIL_SHUTDOWN, VIGIL_TOASTS,
    };
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;
    use std::path::Path;

    const ENTITY: &str = "net/minecraft/entity/Entity";
    const RENDER: &str = "(Lnet/minecraft/entity/Entity;Lnet/minecraft/client/renderer/culling/ICamera;F)V";

    #[test]
    fn a_name_in_each_game() {
        let (vanilla, forge) = (Names::of(Naming::Vanilla), Names::of(Naming::Forge));
        assert_eq!((vanilla.class(ENTITY), forge.class(ENTITY)), ("pk", ENTITY));
        assert_eq!(vanilla.class("java/util/List"), "java/util/List");
        assert_eq!(vanilla.kind(RENDER), "(Lpk;Lbia;F)V");
        assert_eq!(forge.kind(RENDER), RENDER);
        assert_eq!(
            vanilla.kind("(I[[Lnet/minecraft/entity/Entity;Ljava/lang/String;)J"),
            "(I[[Lpk;Ljava/lang/String;)J"
        );
        assert_eq!((vanilla.kind("D").as_str(), vanilla.kind("()V").as_str()), ("D", "()V"));
        assert_eq!(vanilla.member("pk", "entityId", "I"), Some("c"));
        assert_eq!(forge.member(ENTITY, "entityId", "I"), Some("field_145783_c"));
        assert_eq!(vanilla.member("pk", "entityId", "J"), None);
        assert_eq!(vanilla.member("bfr", "renderEntities", RENDER), Some("a"));
        for (class, theirs) in [
            ("pk", true),
            ("net/minecraft/client/main/Main", true),
            ("VigilMenuScreen", false),
            ("net/minecraft/launchwrapper/LaunchClassLoader", false),
        ] {
            assert_eq!(vanilla.is_the_games(class), theirs, "{class}");
        }
        assert!(!vanilla.is_the_games("java/lang/Object") && !forge.is_the_games("pk") && forge.is_the_games(ENTITY));
    }

    /// A small Java: classes with their members, looked up as Java does, and an exception that stays until it is cleared.
    #[derive(Default)]
    struct Java {
        /// An id is 100 × the class + the member + 1.
        classes: Vec<Class>,
        texts: RefCell<Vec<String>>,
        lists: RefCell<Vec<Vec<usize>>>,
        pending: Cell<bool>,
        /// Lookups that reached Java.
        asked: Cell<usize>,
        defined: RefCell<Vec<u8>>,
    }

    /// Name, superclass, interfaces, members as (kind of lookup, name, type).
    type Class = (&'static str, Option<usize>, Vec<usize>, Vec<(How, &'static str, &'static str)>);

    /// Class `i` is object `i + 1`; texts and lists have ranges of their own.
    const TEXT: usize = 10_000;
    const LIST: usize = 20_000;

    impl Java {
        fn class(&self, name: &str) -> Obj {
            Obj(self.classes.iter().position(|c| c.0 == name).unwrap_or_else(|| panic!("{name}")) + 1)
        }
        fn find(&self, how: How, class: usize, name: &str, sig: &str) -> Option<usize> {
            let (_, above, interfaces, members) = &self.classes[class];
            let own = members.iter().position(|m| m.0 as u8 == how as u8 && (m.1, m.2) == (name, sig));
            if let Some(k) = own {
                return Some(class * 100 + k + 1);
            }
            interfaces.iter().chain(above).find_map(|&c| self.find(how, c, name, sig))
        }
        fn id(&self, how: How, cls: Obj, name: &CStr, sig: &CStr) -> usize {
            assert!(!self.pending.get(), "a lookup with an exception pending");
            self.asked.set(self.asked.get() + 1);
            let found = self.find(how, cls.0 - 1, name.to_str().unwrap(), sig.to_str().unwrap());
            self.pending.set(found.is_none());
            found.unwrap_or(0)
        }
        fn text(&self, s: &str) -> Obj {
            self.texts.borrow_mut().push(s.to_owned());
            Obj(TEXT + self.texts.borrow().len() - 1)
        }
    }

    #[rustfmt::skip]
    impl Jni for Java {
        fn find_class(&self, name: &CStr) -> Obj { self.class(&name.to_str().unwrap().replace('/', ".")) }
        fn get_object_class(&self, _: Obj) -> Obj { self.class("java.lang.Class") }
        fn get_method_id(&self, c: Obj, n: &CStr, s: &CStr) -> Mid { Mid(self.id(How::Method, c, n, s)) }
        fn get_static_method_id(&self, c: Obj, n: &CStr, s: &CStr) -> Mid { Mid(self.id(How::StaticMethod, c, n, s)) }
        fn get_field_id(&self, c: Obj, n: &CStr, s: &CStr) -> Fid { Fid(self.id(How::Field, c, n, s)) }
        fn get_static_field_id(&self, c: Obj, n: &CStr, s: &CStr) -> Fid { Fid(self.id(How::StaticField, c, n, s)) }
        fn call_object_method(&self, obj: Obj, mid: Mid, _: &[Arg]) -> Obj {
            let class = &self.classes[obj.0 - 1];
            match self.classes[mid.0 / 100].3[mid.0 % 100 - 1].1 {
                "getName" => self.text(class.0),
                "getSuperclass" => class.1.map_or(Obj::NULL, |c| Obj(c + 1)),
                "getInterfaces" => {
                    self.lists.borrow_mut().push(class.2.clone());
                    Obj(LIST + self.lists.borrow().len() - 1)
                }
                other => panic!("{other}"),
            }
        }
        fn get_array_length(&self, list: Obj) -> i32 { self.lists.borrow()[list.0 - LIST].len() as i32 }
        fn get_object_array_element(&self, list: Obj, i: i32) -> Obj { Obj(self.lists.borrow()[list.0 - LIST][i as usize] + 1) }
        fn get_string_utf_chars(&self, s: Obj) -> Option<Utf> {
            Some(Utf { ptr: 0, bytes: self.texts.borrow()[s.0 - TEXT].clone().into_bytes() })
        }
        fn release_string_utf_chars(&self, _: Obj, _: &Utf) {}
        fn new_string_utf(&self, bytes: &[u8]) -> Obj { self.text(std::str::from_utf8(bytes).unwrap()) }
        fn define_class(&self, _: &CStr, _: Obj, bytes: &[u8]) -> Obj { *self.defined.borrow_mut() = bytes.to_vec(); Obj(1) }
        fn exception_check(&self) -> bool { self.pending.get() }
        fn exception_clear(&self) { self.pending.set(false) }
        fn delete_local_ref(&self, _: Obj) {}
        fn push_local_frame(&self, _: i32) -> i32 { 0 }
        fn pop_local_frame(&self, _: Obj) -> Obj { Obj::NULL }

        fn call_boolean_method(&self, _: Obj, _: Mid, _: &[Arg]) -> bool { unreachable!() }
        fn call_int_method(&self, _: Obj, _: Mid, _: &[Arg]) -> i32 { unreachable!() }
        fn call_float_method(&self, _: Obj, _: Mid, _: &[Arg]) -> f32 { unreachable!() }
        fn call_double_method(&self, _: Obj, _: Mid, _: &[Arg]) -> f64 { unreachable!() }
        fn call_void_method(&self, _: Obj, _: Mid, _: &[Arg]) { unreachable!() }
        fn call_static_object_method(&self, _: Obj, _: Mid, _: &[Arg]) -> Obj { unreachable!() }
        fn call_static_int_method(&self, _: Obj, _: Mid, _: &[Arg]) -> i32 { unreachable!() }
        fn call_static_void_method(&self, _: Obj, _: Mid, _: &[Arg]) { unreachable!() }
        fn new_object(&self, _: Obj, _: Mid, _: &[Arg]) -> Obj { unreachable!() }
        fn get_object_field(&self, _: Obj, _: Fid) -> Obj { unreachable!() }
        fn get_boolean_field(&self, _: Obj, _: Fid) -> bool { unreachable!() }
        fn get_int_field(&self, _: Obj, _: Fid) -> i32 { unreachable!() }
        fn get_float_field(&self, _: Obj, _: Fid) -> f32 { unreachable!() }
        fn get_double_field(&self, _: Obj, _: Fid) -> f64 { unreachable!() }
        fn get_static_object_field(&self, _: Obj, _: Fid) -> Obj { unreachable!() }
        fn set_object_field(&self, _: Obj, _: Fid, _: Obj) { unreachable!() }
        fn new_global_ref(&self, _: Obj) -> Obj { unreachable!() }
        fn delete_global_ref(&self, _: Obj) { unreachable!() }
        fn new_local_ref(&self, _: Obj) -> Obj { unreachable!() }
        fn new_weak_global_ref(&self, _: Obj) -> Obj { unreachable!() }
        fn delete_weak_global_ref(&self, _: Obj) { unreachable!() }
        fn is_same_object(&self, _: Obj, _: Obj) -> bool { unreachable!() }
        fn is_instance_of(&self, _: Obj, _: Obj) -> bool { unreachable!() }
        fn exception_occurred(&self) -> Obj { unreachable!() }
        fn register_natives(&self, _: Obj, _: &[Native]) -> i32 { unreachable!() }
    }

    /// Lunar Client's, Vanilla's and Forge's names in one Java: an entity, a creeper with a field of its own under the entity's short
    /// name (as in the real game), a mod's creeper, and what is not the game's.
    fn java() -> Java {
        use How::{Field, Method, StaticMethod};
        let (class, text) = ("()Ljava/lang/Class;", "()Ljava/lang/String;");
        Java {
            classes: vec![
                ("java.lang.Object", None, vec![], vec![(Method, "toString", text)]),
                (
                    "java.lang.Class",
                    Some(0),
                    vec![],
                    vec![
                        (Method, "getName", text),
                        (Method, "getSuperclass", class),
                        (Method, "getInterfaces", "()[Ljava/lang/Class;"),
                    ],
                ),
                ("m", None, vec![], vec![(Method, "e_", text)]),
                ("pk", Some(0), vec![2], vec![(Field, "c", "I"), (Method, "a", "(I)V"), (Field, "o", "Ladm;")]),
                ("vn", Some(3), vec![], vec![(Field, "c", "I"), (Method, "<init>", "(Ladm;)V"), (Method, "a", "()V")]),
                ("some.mod.Creeper", Some(4), vec![], vec![(Field, "c", "I")]),
                ("java.util.ArrayList", Some(0), vec![], vec![(Method, "size", "()I"), (Method, "a", "()V")]),
                (
                    "VigilHitboxInstaller",
                    Some(0),
                    vec![],
                    vec![(StaticMethod, "copyRenderGlobalFields", "(Lbfr;Lbfr;)V")],
                ),
                (
                    "net.minecraft.entity.Entity",
                    Some(0),
                    vec![],
                    vec![(Field, "field_145783_c", "I"), (Field, "entityId", "I")],
                ),
                ("VigilPicture", Some(4), vec![], vec![(StaticMethod, "bytes", "([I)Ljava/nio/ByteBuffer;")]),
            ],
            ..Java::default()
        }
    }

    /// One test, since the names in use are the process's.
    #[test]
    fn a_member_is_asked_from_the_class_that_declares_it() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let named = Named(java());
        let class = |name: &str| named.0.class(name);
        let entity_id = |of: &str| named.get_field_id(class(of), c"entityId", c"I");

        // Readable names: Java is asked once, in Vigil's words.
        assert_eq!(entity_id("net.minecraft.entity.Entity"), Fid(802));
        assert_eq!(named.0.asked.get(), 1);
        named.new_string_utf(b"net.minecraft.entity.Entity");
        named.define_class(c"VigilRenderGlobal", Obj(1), VIGIL_RENDER_GLOBAL);
        assert_eq!(*named.0.defined.borrow(), VIGIL_RENDER_GLOBAL);
        assert!(entity_id("pk").is_null() && named.exception_check());
        named.exception_clear();

        set(Naming::Vanilla);
        // The entity's own `c`, also through a creeper or a mod's, which have another.
        for of in ["pk", "vn", "some.mod.Creeper"] {
            assert_eq!(entity_id(of), Fid(301), "{of}");
        }
        let asked = named.0.asked.get();
        assert_eq!(entity_id("vn"), Fid(301));
        assert_eq!(named.0.asked.get(), asked, "remembered");
        let world = c"Lnet/minecraft/world/World;";
        assert_eq!(named.get_field_id(class("vn"), c"worldObj", world), Fid(303));
        assert_eq!(
            named.get_method_id(class("vn"), c"getName", c"()Ljava/lang/String;"),
            Mid(201),
            "from an interface"
        );
        assert_eq!(named.get_method_id(class("vn"), c"toString", c"()Ljava/lang/String;"), Mid(1), "from Object");
        assert_eq!(named.get_method_id(class("vn"), c"<init>", c"(Lnet/minecraft/world/World;)V"), Mid(402));

        // Not there: null with the exception, each time; and an unknown name never finds another member that has it.
        for (name, sig) in [(c"noSuchThing", c"()V"), (c"a", c"()V"), (c"isSneaking", c"()Z")] {
            for _ in 0..2 {
                assert!(named.get_method_id(class("vn"), name, sig).is_null() && named.exception_check(), "{name:?}");
                assert!(named.get_method_id(class("vn"), name, sig).is_null(), "asked with the exception pending");
                named.exception_clear();
            }
        }
        assert!(named.get_static_field_id(class("vn"), c"entityId", c"I").is_null() && named.exception_check());
        named.exception_clear();

        // Java's own and Vigil's: their names, the game's types.
        assert_eq!(named.get_method_id(class("java.util.ArrayList"), c"size", c"()I"), Mid(601));
        assert_eq!(named.get_method_id(class("java.util.ArrayList"), c"a", c"()V"), Mid(602));
        let copy = c"(Lnet/minecraft/client/renderer/RenderGlobal;Lnet/minecraft/client/renderer/RenderGlobal;)V";
        let id = named.get_static_method_id(class("VigilHitboxInstaller"), c"copyRenderGlobalFields", copy);
        assert_eq!(id, Mid(701));
        // Also in a class of Vigil's that is made from one of the game's, whose members keep their names there.
        let of_a_picture = |name| named.get_static_method_id(class("VigilPicture"), name, c"([I)Ljava/nio/ByteBuffer;");
        assert_eq!(of_a_picture(c"bytes"), Mid(901));
        assert_eq!(entity_id("VigilPicture"), Fid(301));
        for _ in 0..2 {
            assert!(of_a_picture(c"noSuchThing").is_null() && named.exception_check());
            named.exception_clear();
        }

        assert_eq!(named.find_class(c"net/minecraft/entity/Entity"), class("pk"));
        assert_eq!(named.find_class(c"java/lang/Object"), class("java.lang.Object"));
        for text in
            [&b"net.minecraft.entity.Entity"[..], b"a chat line about net.minecraft.entity.Entity", b"net.minecraft."]
        {
            named.new_string_utf(text);
        }
        assert_eq!(
            named.0.texts.borrow()[named.0.texts.borrow().len() - 3..],
            ["pk", "a chat line about net.minecraft.entity.Entity", "net.minecraft."]
        );
        named.define_class(c"VigilRenderGlobal", Obj(1), VIGIL_RENDER_GLOBAL);
        assert!(parts(&named.0.defined.borrow()).0.contains("bfr"));

        set(Naming::Forge);
        assert_eq!(entity_id("net.minecraft.entity.Entity"), Fid(801));
        set(Naming::Readable);
        assert_eq!(entity_id("net.minecraft.entity.Entity"), Fid(802));
    }

    /// The texts `c"…"` in the runtime's source for 1.8.9, without its tests. (`mod_list.rs` speaks to the mod loaders alone.)
    fn literals() -> BTreeSet<String> {
        fn files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|n| n != "modern") {
                        files(&path, out);
                    }
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("mod_list.rs") {
                    out.push(path);
                }
            }
        }
        let mut sources = Vec::new();
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("game"), &mut sources);
        assert!(sources.len() > 10);
        let mut out = BTreeSet::new();
        for source in sources {
            let text = std::fs::read_to_string(source).unwrap();
            let text = text.split("#[cfg(test)]\nmod ").next().unwrap().split("#[cfg(test)]\r\nmod ").next().unwrap();
            for part in text.split("c\"").skip(1) {
                out.insert(part.split('"').next().unwrap().to_owned());
            }
        }
        out
    }

    /// Whoever lets Vigil use another class or member of the game adds it to `tools/names/asked-1.8.9.txt` and makes the table again.
    /// `bootstrap.rs` asks both versions; what belongs to 1.21.11 alone is in `game/modern`.
    #[test]
    fn the_table_has_every_name_vigil_uses() {
        let (names, modern) = (Names::of(Naming::Vanilla), Names::of(Naming::Vanilla12111));
        let members: BTreeSet<&str> =
            names.members.keys().chain(modern.members.keys()).map(|(_, name)| *name).collect();
        let mut missing = Vec::new();
        for text in literals() {
            // A class's name, or a type: every class of the game in it becomes one without a package.
            if [&names, &modern].iter().all(|n| n.kind(n.class(&text)).contains("net/minecraft/")) {
                missing.push(text);
                continue;
            }
            let word = text.len() > 2 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if word && !members.contains(text.as_str()) && !NOT_THE_GAMES.contains(&text.as_str()) {
                missing.push(text);
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// 1.21.11: the same things in Vanilla's and in Fabric's names, and what keeps its name is there too.
    #[test]
    fn the_names_of_1_21_11() {
        let (vanilla, fabric) = (Names::of(Naming::Vanilla12111), Names::of(Naming::Fabric12111));
        assert_eq!(vanilla.classes.len(), fabric.classes.len());
        let count = |n: &Names| n.members.values().map(Vec::len).sum::<usize>();
        assert_eq!((count(&vanilla), count(&fabric)), (295, 295));

        let (entity, state) = (
            "net/minecraft/world/entity/Entity",
            "net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase",
        );
        assert_eq!((vanilla.class(entity), fabric.class(entity)), ("cgk", "net/minecraft/class_1297"));
        assert_eq!((vanilla.class(state), fabric.class(state)), ("eog$a", "net/minecraft/class_4970$class_4971"));
        assert_eq!(vanilla.member("cgk", "getId", "()I"), Some("aA"));
        assert_eq!(fabric.member("net/minecraft/class_1297", "getId", "()I"), Some("method_5628"));
        for (names, component) in [(&vanilla, "yh"), (&fabric, "net/minecraft/class_2561")] {
            assert_eq!(names.member(component, "getString", "()Ljava/lang/String;"), Some("getString"));
            assert!(names.is_the_games(component));
            assert!(!names.is_the_games("java/util/List") && !names.is_the_games("com/mojang/authlib/GameProfile"));
        }
        let kind = "(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/level/block/state/BlockState;";
        assert_eq!(vanilla.kind(kind), "(Lis;)Leoh;");
        assert_eq!(fabric.kind(kind), "(Lnet/minecraft/class_2338;)Lnet/minecraft/class_2680;");
    }

    /// The clipboard of Vigil's menu on Linux and macOS: `java.rs` is not among the sources that `literals` reads, for it speaks to Java.
    #[test]
    fn every_modern_version_has_the_names_of_the_clipboard() {
        const KEYBOARD: &str = "net/minecraft/client/KeyboardHandler";
        let asked = [
            ("net/minecraft/client/Minecraft", "keyboardHandler", "Lnet/minecraft/client/KeyboardHandler;"),
            (KEYBOARD, "getClipboard", "()Ljava/lang/String;"),
            (KEYBOARD, "setClipboard", "(Ljava/lang/String;)V"),
        ];
        let source = include_str!("java.rs");
        for naming in [Naming::Vanilla12111, Naming::Fabric12111].iter().chain(&Naming::READABLE[1..]) {
            let names = Names::of(*naming);
            for (class, name, kind) in asked {
                assert!(source.contains(&format!("c\"{name}\", c\"{kind}\"")), "{name}");
                assert!(names.member(names.class(class), name, kind).is_some(), "{naming:?}: {name}");
            }
        }
    }

    /// 26.1.2: its own names; what it calls otherwise than 1.21.11; and what it does not have.
    #[test]
    fn the_names_of_26() {
        let names = Names::of(Naming::Mojang2612);
        let count = |n: &Names| n.members.values().map(Vec::len).sum::<usize>();
        let each = Naming::READABLE[1..].iter().map(|n| count(&Names::of(*n)));
        assert_eq!(each.collect::<Vec<_>>(), [298, 297, 302, 303, 303]);
        let entity = "net/minecraft/world/entity/Entity";
        assert_eq!((names.class(entity), names.member(entity, "getId", "()I")), (entity, Some("getId")));
        let graphics = "(Lnet/minecraft/client/gui/GuiGraphics;IIF)V";
        assert_eq!(names.kind(graphics), "(Lnet/minecraft/client/gui/GuiGraphicsExtractor;IIF)V");
        let screen = "net/minecraft/client/gui/screens/Screen";
        assert_eq!(names.member(screen, "renderBackground", graphics), Some("extractBackground"));
        assert_eq!(
            names.member("net/minecraft/client/renderer/GameRenderer", "getProjectionMatrix", "(F)Lorg/joml/Matrix4f;"),
            None
        );
        let (_, _, methods) = parts(&in_their_names(&names, VIGIL_MODERN_SCREEN).unwrap());
        // Each version calls one of the two; the other one is nobody's there.
        let background = "extractBackground (Lnet/minecraft/client/gui/GuiGraphicsExtractor;IIF)V";
        let since_26_4 = "extractBackground (Lnet/minecraft/client/gui/GuiGraphicsExtractor;)V";
        assert_eq!(methods, ["<init> ()V", background, since_26_4].map(String::from).into());
        let (_, _, methods) = parts(&in_their_names(&Names::of(Naming::Mojang264), VIGIL_MODERN_SCREEN).unwrap());
        assert!(methods.contains(since_26_4), "{methods:?}");

        // Vigil's picture as the game's interface takes it: whatever the pipeline is called.
        for (naming, pipeline) in [
            (Naming::Mojang2612, "com/mojang/blaze3d/pipeline/RenderPipeline"),
            (Naming::Mojang263, "com/mojang/renderpearl/api/pipeline/RenderPipeline"),
            (Naming::Mojang264, "net/minecraft/client/gui/GuiPipeline"),
        ] {
            let names = Names::of(naming);
            let (_, _, methods) = parts(&in_their_names(&names, VIGIL_PICTURE).unwrap());
            assert!(methods.contains(&format!("pipeline ()L{pipeline};")), "{naming:?}: {methods:?}");
            assert!(methods.contains("bounds ()Lnet/minecraft/client/gui/navigation/ScreenRectangle;"), "{methods:?}");
            let (classes, uses, methods) = parts(&in_their_names(&names, VIGIL_TOASTS).unwrap());
            let (theirs, kind) = (
                "net/minecraft/client/gui/components/toasts/ToastManager",
                "(Lnet/minecraft/client/gui/GuiGraphicsExtractor;)V",
            );
            assert_eq!(classes, ["VigilToasts", theirs].map(String::from).into());
            assert!(uses.contains(&format!("{theirs}.extractRenderState {kind}")), "{uses:?}");
            assert!(methods.contains(&format!("extractRenderState {kind}")), "{methods:?}");
        }

        // Vigil's chat: what the game calls with a line that was entered.
        for naming in Naming::READABLE {
            let theirs = in_their_names(&Names::of(naming), VIGIL_CHAT_SCREEN);
            let (_, uses, methods) = parts(theirs.as_deref().unwrap_or(VIGIL_CHAT_SCREEN));
            let line = "handleChatInput (Ljava/lang/String;Z)V";
            assert!(
                methods.contains(line) && uses.contains(&format!("net/minecraft/client/gui/screens/ChatScreen.{line}"))
            );
        }

        // The shop's chest: the method that every click of a place goes through, in the form that this version has.
        for naming in Naming::READABLE[1..].iter().copied() {
            let (_, uses, methods) = parts(&in_their_names(&Names::of(naming), VIGIL_SHOP_SCREEN).unwrap());
            let widget = "net/minecraft/client/gui/components/inventory/SlotWidget";
            let slot = if naming.game() < Game::V26_4 { "net/minecraft/world/inventory/Slot" } else { widget };
            let click = format!("slotClicked (L{slot};IILnet/minecraft/world/inventory/ContainerInput;)V");
            let chest = "net/minecraft/client/gui/screens/inventory/ContainerScreen";
            assert!(methods.contains(&click), "{naming:?}: {methods:?}");
            assert!(uses.contains(&format!("{chest}.{click}")), "{naming:?}: {uses:?}");
            // Nothing in it is missing in this version, or listing its methods would fail (as a mod may do).
            let widgets = methods.iter().chain(&uses).filter(|m| m.contains("SlotWidget")).count();
            assert_eq!(widgets == 0, naming.game() < Game::V26_4, "{naming:?}: {methods:?} {uses:?}");
            for heard in ["mouseClicked", "mouseReleased"] {
                assert!(methods.iter().any(|m| m.starts_with(heard)), "{naming:?}: {methods:?}");
            }
        }

        // The screen that hears keys and the mouse: every method stands in for one of the game's, under its name.
        for naming in Naming::READABLE[1..].iter().copied() {
            let theirs = in_their_names(&Names::of(naming), VIGIL_INPUT_SCREEN);
            let (_, _, methods) = parts(theirs.as_deref().unwrap_or(VIGIL_INPUT_SCREEN));
            for heard in [
                "keyPressed (Lnet/minecraft/client/input/KeyEvent;)Z",
                "keyReleased (Lnet/minecraft/client/input/KeyEvent;)Z",
                "charTyped (Lnet/minecraft/client/input/CharacterEvent;)Z",
                "mouseClicked (Lnet/minecraft/client/input/MouseButtonEvent;Z)Z",
                "mouseReleased (Lnet/minecraft/client/input/MouseButtonEvent;)Z",
                "mouseMoved (DD)V",
                "mouseScrolled (DDDD)Z",
                "nativeInput (IIIDD)V",
            ] {
                assert!(methods.contains(heard), "{naming:?}: {heard} in {methods:?}");
            }
        }

        // The renderer has moved; what it is made with has too.
        let (names, texture) = (Names::of(Naming::Mojang263), "com/mojang/blaze3d/textures/GpuTexture");
        assert_eq!(names.class(texture), "com/mojang/renderpearl/api/textures/GpuTexture");
        assert_eq!(
            names.class("com/mojang/blaze3d/opengl/GlTexture"),
            "com/mojang/renderpearl/backend/opengl/GlTexture"
        );
    }

    /// The version that the game says it is decides, and only one that Vigil knows with the names it was found with.
    #[test]
    fn a_modern_game_says_which_version_it_is() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        for (found, says, then) in [
            (Naming::NeoForge12111, "1.21.11", Some("Minecraft 1.21.11")),
            (Naming::NeoForge12111, "26.1.2", Some("Minecraft 26.1.2")),
            (Naming::NeoForge12111, "26.2", Some("Minecraft 26.2")),
            (Naming::NeoForge12111, "26.3", Some("Minecraft 26.3")),
            (Naming::NeoForge12111, "26.4", Some("Minecraft 26.4")),
            (Naming::NeoForge12111, "26.4.1", Some("Minecraft 26.4.1")),
            (Naming::NeoForge12111, "26.5", None),
            (Naming::NeoForge12111, "26.1.1", None),
            (Naming::NeoForge12111, "1.8.9", None),
            (Naming::NeoForge12111, "", None),
            (Naming::Fabric12111, "1.21.11", Some("Fabric 1.21.11")),
            (Naming::Fabric12111, "26.1.2", None),
            (Naming::Vanilla12111, "1.21.10", None),
        ] {
            set(found);
            assert_eq!(settle(says).then(other_game).flatten(), then, "{found:?} {says}");
            assert!(then.is_none() || game().version() == says);
            if then.is_some() {
                let fabric = found == Naming::Fabric12111;
                note_loader(if fabric { Loader::None } else { Loader::NeoForge });
                let with = if fabric { "Fabric" } else { "NeoForge" };
                assert_eq!(place().game(), format!("Minecraft {says} with {with}"));
                note_title(b"Lunar Client 1.21.11 (84735bf/canary)");
                assert_eq!(place().game(), format!("Lunar Client {says} with {with}"));
                note_title(b"Minecraft 1.21.11");
                note_loader(Loader::None);
            }
        }
        set(Naming::Readable);
        assert!(!settle("1.8.9") && !is_modern() && other_game().is_none());
        assert_eq!(place(), Place::default(), "recordings know nothing else");
        note_mod(true);
        assert!(place().by_mod);
        note_mod(false);
        for (naming, name) in [
            (Naming::Vanilla, "Minecraft 1.8.9"),
            (Naming::Forge, "Minecraft 1.8.9 with Forge"),
            (Naming::Fabric189, "Minecraft 1.8.9 with Fabric"),
        ] {
            set(naming);
            assert_eq!(place().game(), name);
        }
        set(Naming::Forge);
        note_title(b"Lunar Client 1.8.9 (5d18697/canary)");
        assert_eq!(place().game(), "Lunar Client 1.8.9 with Forge");
        note_title(b"Minecraft 1.8.9");
        assert_eq!(place().game(), "Minecraft 1.8.9 with Forge");
        set(Naming::Readable);
    }

    /// Java's, its libraries' and Vigil's own.
    #[rustfmt::skip]
    const NOT_THE_GAMES: &[&str] = &[
        "addShutdownHook", "currentThread", "fromString", "get", "getAllStackTraces", "getClass", "getClassLoader", "getContextClassLoader", "getRuntime",
        "hasNext", "iterator", "keySet", "loadClass", "next", "setContextClassLoader", "size", "toArray", "toString", "values",
        // authlib's GameProfile
        "getId", "getProperties",
        "VigilClientPump", "VigilHitboxInstaller", "VigilMenuOverScreen",
        "VigilMenuScreen", "VigilModernScreen", "VigilInputScreen", "VigilChatScreen", "VigilShopScreen", "VigilRenderGlobal", "VigilShutdown", "copyBfrFields",
        "VigilNotes", "VigilOldInputScreen", "VigilOldChatScreen", "VigilOldShopScreen", "nativeDraw",
        "copyRenderGlobalFields", "nativeAfterRenderEntities", "nativeChat", "nativeClientPump", "nativeInput", "nativeInstallRenderGlobal", "nativeShop", "nativeShutdown",
    ];

    /// The texts of a compiled class that something refers to: (its classes, "class.name type" of its uses, "name type" of its methods).
    fn parts(bytes: &[u8]) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
        let u16_at = |i: usize| usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
        let (mut at, mut offsets) = (10, vec![0]);
        while offsets.len() < u16_at(8) {
            offsets.push(at);
            at += match bytes[at] {
                1 => 3 + u16_at(at + 1),
                5 | 6 => {
                    offsets.push(0); // these take two places
                    9
                }
                7 | 8 => 3,
                3 | 4 | 9..=12 => 5,
                tag => panic!("{tag}"),
            };
        }
        let text = |i: usize| {
            let o = offsets[i];
            assert_eq!(bytes[o], 1);
            String::from_utf8(bytes[o + 3..o + 3 + u16_at(o + 1)].to_vec()).unwrap()
        };
        let class = |i: usize| text(u16_at(offsets[i] + 1));
        let (mut classes, mut uses, mut methods) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for (i, &o) in offsets.iter().enumerate().skip(1) {
            match bytes[o] {
                7 => {
                    classes.insert(class(i));
                }
                9..=11 => {
                    let nt = offsets[u16_at(o + 3)];
                    uses.insert(format!("{}.{} {}", class(u16_at(o + 1)), text(u16_at(nt + 1)), text(u16_at(nt + 3))));
                }
                _ => {}
            }
        }
        at += 6;
        at += 2 + 2 * u16_at(at);
        for are_methods in [false, true] {
            let count = u16_at(at);
            at += 2;
            for _ in 0..count {
                if are_methods {
                    methods.insert(format!("{} {}", text(u16_at(at + 2)), text(u16_at(at + 4))));
                }
                let attributes = u16_at(at + 6);
                at += 8;
                for _ in 0..attributes {
                    at += 6 + (u16_at(at + 2) << 16) + u16_at(at + 4);
                }
            }
        }
        assert_eq!((u16_at(at), at + 2), (0, bytes.len()), "its own attributes");
        (classes, uses, methods)
    }

    #[test]
    fn vigils_classes_in_the_games_names() {
        let (vanilla, forge) = (Names::of(Naming::Vanilla), Names::of(Naming::Forge));
        let has =
            |set: &BTreeSet<String>, all: &[&str]| all.iter().for_each(|t| assert!(set.contains(*t), "{t}: {set:?}"));

        let (classes, uses, methods) = parts(&in_their_names(&vanilla, VIGIL_RENDER_GLOBAL).unwrap());
        assert!(
            classes.iter().chain(&uses).chain(&methods).all(|t| !t.contains("net/minecraft")),
            "{classes:?} {uses:?}"
        );
        has(&classes, &["VigilRenderGlobal", "bfr"]);
        has(&uses, &["bfr.a (Lpk;Lbia;F)V", "bfr.<init> (Lave;)V", "VigilRenderGlobal.nativeAfterRenderEntities ()V"]);
        has(&methods, &["a (Lpk;Lbia;F)V", "<init> (Lave;)V", "nativeAfterRenderEntities ()V"]);

        let (classes, uses, methods) = parts(&in_their_names(&forge, VIGIL_RENDER_GLOBAL).unwrap());
        has(&classes, &["VigilRenderGlobal", "net/minecraft/client/renderer/RenderGlobal"]);
        has(&uses, &[&format!("net/minecraft/client/renderer/RenderGlobal.func_180446_a {RENDER}")]);
        has(&methods, &[&format!("func_180446_a {RENDER}"), "nativeAfterRenderEntities ()V"]);

        let (classes, _, methods) = parts(&in_their_names(&vanilla, VIGIL_HITBOX_INSTALLER).unwrap());
        assert!(classes.iter().chain(&methods).all(|t| !t.contains("net/minecraft")), "{classes:?} {methods:?}");
        has(&classes, &["bfr", "VigilHitboxInstaller", "java/lang/Runnable"]);
        has(&methods, &["copyRenderGlobalFields (Lbfr;Lbfr;)V", "run ()V"]);

        let (classes, uses, _) = parts(&in_their_names(&vanilla, VIGIL_MENU_SCREEN).unwrap());
        assert_eq!(classes, ["VigilMenuScreen", "axu"].map(String::from).into());
        assert_eq!(uses, ["axu.<init> ()V".to_owned()].into());

        let (classes, uses, methods) = parts(&in_their_names(&vanilla, VIGIL_MENU_OVER_SCREEN).unwrap());
        assert_eq!(
            classes,
            ["VigilMenuOverScreen", "axu", "ave", "java/lang/RuntimeException"].map(String::from).into()
        );
        has(&uses, &["axu.<init> ()V", "axu.a (IIF)V", "axu.a (Lave;II)V"]);
        has(&methods, &["a (IIF)V", "a (Lave;II)V"]);
        assert!(uses.iter().chain(&methods).all(|t| !t.contains("net/minecraft")), "{uses:?} {methods:?}");
        let (_, _, methods) = parts(&in_their_names(&forge, VIGIL_MENU_OVER_SCREEN).unwrap());
        has(&methods, &["func_73863_a (IIF)V", "func_146280_a (Lnet/minecraft/client/Minecraft;II)V"]);

        // Where Vigil has no hook: each of them overrides methods, some of a class further up.
        for (class, (v, f)) in [
            (VIGIL_NOTES, (&["a ()V"][..], &["func_146254_a ()V"][..])),
            (
                VIGIL_OLD_INPUT_SCREEN,
                (
                    &["b ()V", "l ()V", "k ()V", "m ()V"],
                    &["func_73866_w_ ()V", "func_146282_l ()V", "func_146274_d ()V", "func_146281_b ()V"],
                ),
            ),
            (VIGIL_OLD_CHAT_SCREEN, (&["b (Ljava/lang/String;Z)V"], &["func_175281_b (Ljava/lang/String;Z)V"])),
            (
                VIGIL_OLD_SHOP_SCREEN,
                (
                    &["a (Lyg;III)V", "a (III)V", "b (III)V"],
                    &[
                        "func_146984_a (Lnet/minecraft/inventory/Slot;III)V",
                        "func_73864_a (III)V",
                        "func_146286_b (III)V",
                    ],
                ),
            ),
        ] {
            let (classes, uses, methods) = parts(&in_their_names(&vanilla, class).unwrap());
            assert!(classes.iter().chain(&uses).all(|t| !t.contains("net/minecraft")), "{classes:?} {uses:?}");
            has(&methods, v);
            has(&parts(&in_their_names(&forge, class).unwrap()).2, f);
        }
        // Fabric has a name of its own for each of the game's.
        let fabric = Names::of(Naming::Fabric189);
        for class in [
            VIGIL_RENDER_GLOBAL,
            VIGIL_HITBOX_INSTALLER,
            VIGIL_MENU_SCREEN,
            VIGIL_NOTES,
            VIGIL_OLD_INPUT_SCREEN,
            VIGIL_OLD_CHAT_SCREEN,
            VIGIL_OLD_SHOP_SCREEN,
        ] {
            let (classes, uses, methods) = parts(&in_their_names(&fabric, class).unwrap());
            for text in classes.iter().chain(&uses).chain(&methods) {
                assert!(text.split("net/minecraft/").skip(1).all(|t| t.starts_with("class_")), "{text}");
            }
        }
        let (_, _, methods) = parts(&in_their_names(&fabric, VIGIL_OLD_SHOP_SCREEN).unwrap());
        assert_eq!(methods.iter().filter(|m| m.starts_with("method_")).count(), 3, "{methods:?}");

        // The one for 1.21.11: it replaces a method of the game's, and calls one that an interface declares.
        for (naming, screen, component, literal, graphics, background) in [
            (Naming::Vanilla12111, "gsb", "yh", "b", "gir", "b"),
            (
                Naming::Fabric12111,
                "net/minecraft/class_437",
                "net/minecraft/class_2561",
                "method_43470",
                "net/minecraft/class_332",
                "method_25420",
            ),
        ] {
            let names = Names::of(naming);
            let (classes, uses, methods) = parts(&in_their_names(&names, VIGIL_MODERN_SCREEN).unwrap());
            let minecraft = names.class("net/minecraft/client/Minecraft");
            assert_eq!(classes, ["VigilModernScreen", screen, component, minecraft].map(String::from).into());
            let text = names.class("net/minecraft/network/chat/MutableComponent");
            has(&uses, &[&format!("{component}.{literal} (Ljava/lang/String;)L{text};")]);
            has(&uses, &[&format!("{screen}.<init> (L{component};)V")]);
            let later = format!("extractBackground (L{graphics};)V"); // nobody calls it here
            assert_eq!(methods, ["<init> ()V".to_owned(), format!("{background} (L{graphics};IIF)V"), later].into());
        }

        // 1.21.11: whatever the table knows by that name and type has the game's name, wherever above it is declared. And no class that it does
        // not have is in them, or listing the methods fails (as a mod may do).
        for (naming, class) in
            [Naming::Vanilla12111, Naming::Fabric12111, Naming::NeoForge12111].into_iter().flat_map(|n| {
                [VIGIL_INPUT_SCREEN, VIGIL_CHAT_SCREEN, VIGIL_SHOP_SCREEN, VIGIL_PICTURE, VIGIL_TOASTS].map(|c| (n, c))
            })
        {
            let (names, before) = (Names::of(naming), parts(class));
            let theirs = in_their_names(&names, class);
            let (classes, uses, methods) = parts(theirs.as_deref().unwrap_or(class));
            assert!(classes.iter().all(|c| !names.absent.contains(c.as_str())), "{naming:?}: {classes:?}");
            assert!(!methods.iter().chain(&uses).any(|m| m.contains("SlotWidget")), "{naming:?}: {methods:?} {uses:?}");
            let mut translated = 0;
            for ((_, name), kinds) in names.members.iter().filter(|((_, name), _)| *name != "<init>") {
                for (kind, theirs) in kinds.iter().filter(|(_, theirs)| theirs != name) {
                    let left = format!("{name} {}", names.kind(kind));
                    assert!(!methods.contains(&left), "{naming:?}: {left} in {methods:?}");
                    let left = format!(".{left}");
                    assert!(!uses.iter().any(|u| u.ends_with(&left)), "{naming:?}: {left} in {uses:?}");
                    let there = format!("{theirs} {}", names.kind(kind));
                    translated += usize::from(methods.contains(&there) && before.2.contains(&format!("{name} {kind}")));
                }
            }
            assert!(naming == Naming::NeoForge12111 || translated > 0, "{naming:?}: {methods:?}");
        }

        // Nothing of the game in them, or already in its names.
        for (names, class) in [
            (&forge, VIGIL_MENU_SCREEN),
            (&vanilla, VIGIL_CLIENT_PUMP),
            (&vanilla, VIGIL_SHUTDOWN),
            (&forge, VIGIL_HITBOX_INSTALLER),
        ] {
            assert!(in_their_names(names, class).is_none());
        }
        // Damaged ones are left to Java.
        for n in 0..VIGIL_RENDER_GLOBAL.len() - 2 {
            assert!(in_their_names(&vanilla, &VIGIL_RENDER_GLOBAL[..n]).is_none(), "{n}");
        }
    }
}
