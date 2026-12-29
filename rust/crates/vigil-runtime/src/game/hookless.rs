//! Minecraft 1.8.9 where Vigil has no hook of the window nor of the call that shows a frame, as on Linux (docs/DESIGN.md,
//! "Linux and macOS"). What `modern/picture.rs` and `modern/input.rs` are for the later versions:
//!
//! * [`draw_after_the_game`] puts a class of Vigil's in the place of the game's notes about achievements (`java/src/VigilNotes.java`), which the
//!   game draws last. From then on the game calls Vigil for every frame, and Vigil draws with OpenGL into the picture that the game is making.
//! * [`Lwjgl`] asks LWJGL 2 which keys are down. While the menu is open its screen tells the rest (`java/src/VigilOldInputScreen.java`).
//! * [`Chat`] and [`Chest`] put Vigil's chat and Vigil's chest in the place of the game's: for `/vigil`, and for Fast Buy.

use super::bootstrap::define_class;
use super::bytecode::{VIGIL_NOTES, VIGIL_OLD_CHAT_SCREEN, VIGIL_OLD_SHOP_SCREEN};
use super::jvm::globals;
use super::modern::ids::{Find, asked, keep};
use crate::log;
use std::ffi::CStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Native, Obj, jni_failed};

/// `native`: what the game calls after it has drawn a frame. Err: what was missing; then the game keeps its notes.
pub fn draw_after_the_game(env: &dyn Jni, mc: Obj, native: usize) -> Result<(), &'static str> {
    let draw = Native { name: c"nativeDraw", sig: c"(Ljava/lang/Object;)V", fn_ptr: native };
    let notes = define_class(env, globals().inject_class_loader, c"VigilNotes", VIGIL_NOTES, &[draw])
        .ok_or("VigilNotes was not defined")?;
    let class = env.get_object_class(mc);
    let field = asked(env, class, |env| {
        env.get_field_id(class, c"guiAchievement", c"Lnet/minecraft/client/gui/achievement/GuiAchievement;")
    });
    env.delete_local_ref(class);
    let make = asked(env, notes, |env| env.get_method_id(notes, c"<init>", c"(Lnet/minecraft/client/Minecraft;)V"));
    let ready = !field.is_null() && !make.is_null();
    let own = if ready { env.new_object(notes, make, &[Arg::L(mc)]) } else { Obj::NULL };
    env.delete_global_ref(notes);
    if jni_failed(env) || own.is_null() {
        return Err("VigilNotes could not be made");
    }
    env.set_object_field(mc, field, own);
    env.delete_local_ref(own);
    if jni_failed(env) { Err("the game keeps its notes") } else { Ok(()) }
}

/// The keyboard as LWJGL 2 has it, and the window's size.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lwjgl {
    keyboard: Obj,
    is_down: Mid,
    width: Fid,
    height: Fid,
}

impl Lwjgl {
    /// With what is missing.
    pub fn find(env: &dyn Jni, find: Find, mc: Obj) -> (Lwjgl, Vec<&'static str>) {
        let keyboard = keep(env, find(env, c"org/lwjgl/input/Keyboard"));
        let class = env.get_object_class(mc);
        let field = |name: &CStr| asked(env, class, |env| env.get_field_id(class, name, c"I"));
        let found = Lwjgl {
            keyboard,
            is_down: asked(env, keyboard, |env| env.get_static_method_id(keyboard, c"isKeyDown", c"(I)Z")),
            width: field(c"displayWidth"),
            height: field(c"displayHeight"),
        };
        env.delete_local_ref(class);
        let missing = [
            (found.is_down.is_null(), "missing: isKeyDown"),
            (found.width.is_null(), "missing: displayWidth"),
            (found.height.is_null(), "missing: displayHeight"),
        ];
        (found, missing.into_iter().filter(|(gone, _)| *gone).map(|(_, note)| note).collect())
    }

    /// In pixels.
    pub fn size(&self, env: &dyn Jni, mc: Obj) -> Option<(i32, i32)> {
        if mc.is_null() || self.width.is_null() || self.height.is_null() {
            return None;
        }
        let size = (env.get_int_field(mc, self.width), env.get_int_field(mc, self.height));
        (!jni_failed(env) && size.0 > 0 && size.1 > 0).then_some(size)
    }

    /// `key`: LWJGL 2's number.
    pub fn is_down(&self, env: &dyn Jni, key: i32) -> bool {
        super::modern::ids::static_yes(env, self.keyboard, self.is_down, &[Arg::I(key)])
    }
}

/// Windows' number of a key, LWJGL 2's.
const KEYS: &[(i32, i32)] = &[
    (0x1B, 1),
    (0x31, 2), // 1 to 9, 0
    (0x32, 3),
    (0x33, 4),
    (0x34, 5),
    (0x35, 6),
    (0x36, 7),
    (0x37, 8),
    (0x38, 9),
    (0x39, 10),
    (0x30, 11),
    (0xBD, 12), // - =
    (0xBB, 13),
    (0x08, 14),
    (0x09, 15),
    (0x51, 16), // Q W E R T Y U I O P
    (0x57, 17),
    (0x45, 18),
    (0x52, 19),
    (0x54, 20),
    (0x59, 21),
    (0x55, 22),
    (0x49, 23),
    (0x4F, 24),
    (0x50, 25),
    (0xDB, 26), // [ ]
    (0xDD, 27),
    (0x0D, 28),
    (0xA2, 29),
    (0x41, 30), // A S D F G H J K L
    (0x53, 31),
    (0x44, 32),
    (0x46, 33),
    (0x47, 34),
    (0x48, 35),
    (0x4A, 36),
    (0x4B, 37),
    (0x4C, 38),
    (0xBA, 39), // ; ' `
    (0xDE, 40),
    (0xC0, 41),
    (0xA0, 42),
    (0xDC, 43), // \
    (0x5A, 44), // Z X C V B N M
    (0x58, 45),
    (0x43, 46),
    (0x56, 47),
    (0x42, 48),
    (0x4E, 49),
    (0x4D, 50),
    (0xBC, 51), // , . /
    (0xBE, 52),
    (0xBF, 53),
    (0xA1, 54),
    (0x6A, 55),
    (0xA4, 56),
    (0x20, 57),
    (0x14, 58),
    (0x70, 59), // F1 to F10
    (0x71, 60),
    (0x72, 61),
    (0x73, 62),
    (0x74, 63),
    (0x75, 64),
    (0x76, 65),
    (0x77, 66),
    (0x78, 67),
    (0x79, 68),
    (0x90, 69),
    (0x91, 70),
    (0x67, 71), // the number pad
    (0x68, 72),
    (0x69, 73),
    (0x6D, 74),
    (0x64, 75),
    (0x65, 76),
    (0x66, 77),
    (0x6B, 78),
    (0x61, 79),
    (0x62, 80),
    (0x63, 81),
    (0x60, 82),
    (0x6E, 83),
    (0x7A, 87), // F11 to F15
    (0x7B, 88),
    (0x7C, 100),
    (0x7D, 101),
    (0x7E, 102),
    (0x0D, 156), // Enter of the number pad
    (0xA3, 157),
    (0x6F, 181),
    (0x2C, 183),
    (0xA5, 184),
    (0x13, 197),
    (0x24, 199),
    (0x26, 200),
    (0x21, 201),
    (0x25, 203),
    (0x27, 205),
    (0x23, 207),
    (0x28, 208),
    (0x22, 209),
    (0x2D, 210),
    (0x2E, 211),
    (0x5B, 219),
    (0x5C, 220),
];

/// Windows' number of LWJGL 2's key; 0: one that Vigil does not know.
pub fn windows_key(key: i32) -> i32 {
    KEYS.iter().find(|k| k.1 == key).map_or(0, |k| k.0)
}

/// LWJGL 2's number of the key that has this one on Windows.
pub fn lwjgl_key(vk: i32) -> Option<i32> {
    KEYS.iter().find(|k| k.0 == vk).map(|k| k.1)
}

/// One of Vigil's screens that takes the place of the game's of the class `of`.
#[derive(Clone, Copy, Debug)]
struct Stand {
    /// The game's class.
    of: Obj,
    /// Vigil's, once defined; null when the game did not take it.
    own: Obj,
    make: Mid,
}

impl Stand {
    fn new(env: &dyn Jni, find: Find, of: &CStr, own: (&CStr, &[u8]), native: Native, make: &CStr) -> Stand {
        let of = keep(env, find(env, of));
        let own = define_class(env, globals().inject_class_loader, own.0, own.1, &[native]).unwrap_or(Obj::NULL);
        let make = asked(env, own, |env| env.get_method_id(own, c"<init>", make));
        Stand { of, own, make }
    }

    /// Whether `screen` is just the game's: not Vigil's already, nor one of the game's or a mod's that is more than that.
    fn may_replace(&self, env: &dyn Jni, screen: Obj) -> bool {
        if [self.of, self.own].contains(&Obj::NULL) || self.make.is_null() {
            return false;
        }
        let class = env.get_object_class(screen);
        let the_games = env.is_same_object(class, self.of);
        env.delete_local_ref(class);
        the_games
    }

    fn new_screen(&mut self, env: &dyn Jni, with: &[Arg]) -> Obj {
        let new = env.new_object(self.own, self.make, with);
        if jni_failed(env) || new.is_null() {
            self.make = Mid::default(); // and not again with every tick
            return Obj::NULL;
        }
        new
    }
}

/// Vigil's chat.
#[derive(Clone, Copy, Debug)]
pub struct Chat(Stand);

impl Chat {
    pub fn new(env: &dyn Jni, find: Find, native: usize) -> Chat {
        let native = Native { name: c"nativeChat", sig: c"(Ljava/lang/String;)Z", fn_ptr: native };
        let own = (c"VigilOldChatScreen", VIGIL_OLD_CHAT_SCREEN);
        let chat = Stand::new(env, find, c"net/minecraft/client/gui/GuiChat", own, native, c"(Ljava/lang/String;)V");
        if chat.make.is_null() {
            log::write(b"runtime", b"no chat of Vigil's: the server sees /vigil when it is typed");
        }
        Chat(chat)
    }

    /// In place of the game's on `screen`, with what is `typed` in it so far (a local reference); null: that one stays.
    pub fn own(&mut self, env: &dyn Jni, screen: Obj, typed: &[u8]) -> Obj {
        if !self.0.may_replace(env, screen) {
            return Obj::NULL;
        }
        let text = env.new_string_utf(typed);
        let new = self.0.new_screen(env, &[Arg::L(text)]);
        env.delete_local_ref(text);
        new
    }
}

/// `VigilOldShopScreen.nativeShop` (`sys/entries.rs`).
static NATIVE_SHOP: AtomicUsize = AtomicUsize::new(0);

pub fn set_native_shop(shop: usize) {
    NATIVE_SHOP.store(shop, Ordering::Release);
}

pub fn native_shop() -> usize {
    NATIVE_SHOP.load(Ordering::Acquire)
}

/// Vigil's chest for the shop.
#[derive(Clone, Copy, Debug)]
pub struct Chest {
    chest: Stand,
    /// The player's things.
    inventory: Fid,
}

impl Chest {
    pub fn new(env: &dyn Jni, find: Find, native: usize) -> Chest {
        let native = Native { name: c"nativeShop", sig: c"(I)Z", fn_ptr: native };
        const MAKE: &CStr = c"(Lnet/minecraft/client/gui/inventory/GuiChest;Lnet/minecraft/inventory/IInventory;)V";
        let own = (c"VigilOldShopScreen", VIGIL_OLD_SHOP_SCREEN);
        let chest = Stand::new(env, find, c"net/minecraft/client/gui/inventory/GuiChest", own, native, MAKE);
        log::write(b"runtime", format!("fast buy: a chest of Vigil's={}", i32::from(!chest.make.is_null())).as_bytes());
        let player = find(env, c"net/minecraft/entity/player/EntityPlayer");
        let kind = c"Lnet/minecraft/entity/player/InventoryPlayer;";
        let inventory = asked(env, player, |env| env.get_field_id(player, c"inventory", kind));
        if !player.is_null() {
            env.delete_local_ref(player);
        }
        Chest { chest, inventory }
    }

    /// In place of the game's on `screen`, with the same things in it (a local reference); null: that one stays.
    pub fn own(&mut self, env: &dyn Jni, player: Obj, screen: Obj) -> Obj {
        if player.is_null() || self.inventory.is_null() || !self.chest.may_replace(env, screen) {
            return Obj::NULL;
        }
        let things = env.get_object_field(player, self.inventory);
        if jni_failed(env) || things.is_null() {
            return Obj::NULL;
        }
        let new = self.chest.new_screen(env, &[Arg::L(screen), Arg::L(things)]);
        env.delete_local_ref(things);
        if new.is_null() {
            log::write(b"runtime", b"fast buy: the shop's chest could not be made anew");
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::super::modern::fake::{Fake, V};
    use super::*;
    use crate::names::{self, Named, Naming};

    #[test]
    fn every_key_has_one_number_on_each_side() {
        for (i, (vk, key)) in KEYS.iter().enumerate() {
            assert_eq!(windows_key(*key), *vk);
            assert!(KEYS[..i].iter().all(|k| k.1 != *key), "{key} twice");
            // (Both Enter keys are one on Windows.)
            assert!(lwjgl_key(*vk) == Some(*key) || *vk == 0x0D, "{vk:#x}");
        }
        assert_eq!((lwjgl_key(0x78), windows_key(0), lwjgl_key(5)), (Some(67), 0, None));
    }

    fn find(env: &dyn Jni, name: &CStr) -> Obj {
        let class = env.find_class(name);
        if jni_failed(env) { Obj::NULL } else { class }
    }

    /// Vigil's take the game's places, once; what the game does not take stays the game's, and is not tried with every tick.
    #[test]
    fn vigils_screens_and_notes_take_the_games_places() {
        let _serial = log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for naming in [Naming::Readable, Naming::Vanilla, Naming::Forge, Naming::Fabric189] {
            names::set(naming);
            let java = Named(Fake::new(naming));
            let f = &java.0;
            let games = f.add("net/minecraft/client/gui/achievement/GuiAchievement", &[]);
            let size = [("displayWidth", V::I(960)), ("displayHeight", V::I(540)), ("guiAchievement", V::L(games))];
            let mc = f.add("net/minecraft/client/Minecraft", &size);
            f.throws.borrow_mut().push("<init>");
            assert!(draw_after_the_game(&java, mc, 1).is_err() && !java.exception_check());
            assert_eq!(f.of(mc, "guiAchievement"), games);
            f.throws.borrow_mut().clear();
            assert_eq!(draw_after_the_game(&java, mc, 1), Ok(()));
            assert_eq!(f.class_of(f.of(mc, "guiAchievement")), "VigilNotes");

            let (lwjgl, missing) = Lwjgl::find(&java, find, mc);
            assert!(missing.is_empty(), "{naming:?}: {missing:?}");
            assert_eq!(lwjgl.size(&java, mc), Some((960, 540)));
            assert_eq!(lwjgl.size(&java, Obj::NULL), None);

            let mut chat = Chat::new(&java, find, 1);
            let screen = f.add("net/minecraft/client/gui/GuiChat", &[]);
            let own = chat.own(&java, screen, b"/vig");
            assert_eq!(f.class_of(own), "VigilOldChatScreen");
            assert_eq!(f.text_of(f.of(own, "of")), "/vig");
            assert!(chat.own(&java, own, b"").is_null(), "it stays when it is there");
            let other = f.add("net/minecraft/client/gui/GuiScreen", &[]);
            assert!(chat.own(&java, other, b"").is_null(), "that is no chat");

            let things = f.add("net/minecraft/entity/player/InventoryPlayer", &[]);
            let player = f.add("net/minecraft/entity/player/EntityPlayer", &[("inventory", V::L(things))]);
            let mut shop = Chest::new(&java, find, 1);
            let chest = f.add("net/minecraft/client/gui/inventory/GuiChest", &[]);
            let own = shop.own(&java, player, chest);
            assert_eq!((f.of(own, "chest"), f.of(own, "things")), (chest, things));
            assert!(shop.own(&java, player, own).is_null() && shop.own(&java, Obj::NULL, chest).is_null());
            f.throws.borrow_mut().push("<init>");
            assert!(shop.own(&java, player, chest).is_null() && !java.exception_check());
            f.throws.borrow_mut().clear();
            assert!(shop.own(&java, player, chest).is_null());
        }
        names::set(Naming::Readable);
    }
}
