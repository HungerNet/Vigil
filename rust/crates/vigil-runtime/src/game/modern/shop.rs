//! Fast Buy in Minecraft 1.21.11 and later: whether the open chest is the shop's Quick Buy page, and a middle click on what the mouse is over. What
//! `game/utilities_runtime.rs` does itself in 1.8.9. Where Vigil has no hook of the window, the shop's chest is Vigil's own (`VigilShopScreen`),
//! made from the game's: it asks about each click and does the middle click itself.

use super::ids::{Find, asked, bindings, object, text};
use crate::game::bootstrap::define_class;
use crate::game::bytecode::VIGIL_SHOP_SCREEN;
use crate::game::jvm::globals;
use crate::game::sampler::BindingReport;
use crate::log;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Native, Obj, jni_failed};

bindings! {
    c"net/minecraft/client/Minecraft" {
        field player = c"player" c"Lnet/minecraft/client/player/LocalPlayer;";
        field game_mode = c"gameMode" c"Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;";
    }
    c"net/minecraft/client/gui/screens/inventory/ContainerScreen" {
        class chest_screen;
    }
    c"net/minecraft/world/entity/player/Player" {
        method inventory = c"getInventory" c"()Lnet/minecraft/world/entity/player/Inventory;";
    }
    c"net/minecraft/client/gui/screens/inventory/AbstractContainerScreen" {
        field hovered = c"hoveredSlot" c"Lnet/minecraft/world/inventory/Slot;" [before V26_4];
        method hovered_widget = c"getHoveredSlot" c"()Lnet/minecraft/client/gui/components/inventory/SlotWidget;" [since V26_4];
        method menu = c"getMenu" c"()Lnet/minecraft/world/inventory/AbstractContainerMenu;";
    }
    c"net/minecraft/client/gui/components/inventory/SlotWidget" {
        method widget_slot = c"slot" c"()Lnet/minecraft/world/inventory/Slot;" [since V26_4];
    }
    c"net/minecraft/world/inventory/AbstractContainerMenu" {
        field slots = c"slots" c"Lnet/minecraft/core/NonNullList;";
        field menu_id = c"containerId" c"I";
    }
    c"net/minecraft/world/inventory/Slot" {
        field slot_index = c"index" c"I";
        method slot_stack = c"getItem" c"()Lnet/minecraft/world/item/ItemStack;";
    }
    c"net/minecraft/world/item/ItemStack" {
        method stack_name = c"getHoverName" c"()Lnet/minecraft/network/chat/Component;";
    }
    c"net/minecraft/network/chat/Component" {
        method string = c"getString" c"()Ljava/lang/String;";
    }
    c"java/util/List" {
        method list_get = c"get" c"(I)Ljava/lang/Object;";
    }
    c"net/minecraft/world/inventory/ClickType" {
        value middle_click = c"CLONE" c"Lnet/minecraft/world/inventory/ClickType;";
    }
    c"net/minecraft/client/multiplayer/MultiPlayerGameMode" {
        method click = c"handleInventoryMouseClick" c"(IIILnet/minecraft/world/inventory/ClickType;Lnet/minecraft/world/entity/player/Player;)V";
    }
}

/// `VigilShopScreen.nativeShop` (`sys/entries.rs`).
static NATIVE_SHOP: AtomicUsize = AtomicUsize::new(0);

pub fn set_native(shop: usize) {
    NATIVE_SHOP.store(shop, Ordering::Release);
}

pub fn native() -> usize {
    NATIVE_SHOP.load(Ordering::Acquire)
}

/// Fast Buy on every server: only when a test with a real game asks for it (`tests/real-game`), and in the replay of its recording.
pub fn anywhere() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    let set = |name| std::env::var_os(name).is_some();
    *WANTED.get_or_init(|| set("VIGIL_DATA_DIR") && set("VIGIL_SHOP_ANYWHERE"))
}

/// The shop's part of the game, looked up once.
#[derive(Clone, Copy, Debug)]
pub struct Shop {
    ids: Ids,
    complete: bool,
    /// `VigilShopScreen`, once defined; null when the game did not take it.
    own_chest: Option<Obj>,
}

impl Shop {
    pub fn look_up(env: &dyn Jni, find: Find) -> Shop {
        let mut report = BindingReport::default();
        let ids = Ids::find(env, find, &mut report);
        let complete = report.missing == 0;
        let missing = if complete { String::new() } else { format!("; {}", report.notes.join(", ")) };
        log::write(b"runtime", format!("fast buy: shop members resolved={}{missing}", i32::from(complete)).as_bytes());
        Shop { ids, complete, own_chest: None }
    }

    /// Everything was found.
    pub fn complete(&self) -> bool {
        self.complete
    }

    /// The name of the first thing in the chest on `screen`, by which the shop's pages are told apart; None: no chest is open.
    pub fn first_name(&self, env: &dyn Jni, screen: Obj) -> Option<Vec<u8>> {
        let d = &self.ids;
        if screen.is_null() || !env.is_instance_of(screen, d.chest_screen) || env.push_local_frame(8) != 0 {
            return None;
        }
        let menu = object(env, screen, d.menu, &[]);
        let slot = object(env, field(env, menu, d.slots), d.list_get, &[Arg::I(0)]);
        let name = object(env, object(env, slot, d.slot_stack, &[]), d.stack_name, &[]);
        let name = object(env, name, d.string, &[]);
        let first = (!name.is_null()).then(|| text(env, name));
        env.pop_local_frame(Obj::NULL);
        first
    }

    /// Vigil's own chest in place of the game's on `screen`, with the same things in it (a local reference). Null: this is Vigil's already, or a
    /// mod's that is more than a chest.
    pub fn own_chest(&mut self, env: &dyn Jni, mc: Obj, screen: Obj) -> Obj {
        let (chest, inventory) = (self.ids.chest_screen, self.ids.inventory);
        if inventory.is_null() || self.own_chest == Some(Obj::NULL) {
            return Obj::NULL;
        }
        let class = env.get_object_class(screen);
        let the_games = env.is_same_object(class, chest);
        env.delete_local_ref(class);
        if !the_games {
            return Obj::NULL;
        }
        let own = *self.own_chest.get_or_insert_with(|| {
            let native = Native { name: c"nativeShop", sig: c"(I)Z", fn_ptr: NATIVE_SHOP.load(Ordering::Acquire) };
            let loader = globals().inject_class_loader;
            let class = define_class(env, loader, c"VigilShopScreen", VIGIL_SHOP_SCREEN, &[native]);
            log::write(b"runtime", format!("fast buy: a chest of Vigil's={}", i32::from(class.is_some())).as_bytes());
            class.unwrap_or(Obj::NULL)
        });
        if own.is_null() {
            return Obj::NULL;
        }
        const MAKE: &std::ffi::CStr =
            c"(Lnet/minecraft/client/gui/screens/inventory/ContainerScreen;Lnet/minecraft/world/entity/player/Inventory;)V";
        let make = asked(env, own, |env| env.get_method_id(own, c"<init>", MAKE));
        let player = field(env, mc, self.ids.player);
        let things = object(env, player, inventory, &[]);
        let ready = !make.is_null() && !things.is_null();
        let new = if ready { env.new_object(own, make, &[Arg::L(screen), Arg::L(things)]) } else { Obj::NULL };
        for o in [things, player] {
            if !o.is_null() {
                env.delete_local_ref(o);
            }
        }
        if jni_failed(env) || new.is_null() {
            self.own_chest = Some(Obj::NULL); // and not again with every tick
            log::write(b"runtime", b"fast buy: the shop's chest could not be made anew");
            return Obj::NULL;
        }
        new
    }

    /// A middle click on what the mouse is over in the chest on `screen`: its place, or -1 when there is nothing. None: it failed.
    pub fn buy(&self, env: &dyn Jni, mc: Obj, screen: Obj) -> Option<i32> {
        if env.push_local_frame(8) != 0 {
            jni_failed(env);
            return None;
        }
        let bought = self.click(env, mc, screen);
        env.pop_local_frame(Obj::NULL);
        bought
    }

    fn click(&self, env: &dyn Jni, mc: Obj, screen: Obj) -> Option<i32> {
        let d = &self.ids;
        let menu = object(env, screen, d.menu, &[]);
        let (mode, player) = (field(env, mc, d.game_mode), field(env, mc, d.player));
        if menu.is_null() || mode.is_null() || player.is_null() {
            return None;
        }
        let slot = if d.hovered_widget.is_null() {
            field(env, screen, d.hovered)
        } else {
            object(env, object(env, screen, d.hovered_widget, &[]), d.widget_slot, &[])
        };
        if slot.is_null() {
            return Some(-1);
        }
        let (id, index) = (env.get_int_field(menu, d.menu_id), env.get_int_field(slot, d.slot_index));
        if jni_failed(env) {
            return None;
        }
        let args = [Arg::I(id), Arg::I(index), Arg::I(2), Arg::L(d.middle_click), Arg::L(player)];
        env.call_void_method(mode, d.click, &args);
        (!jni_failed(env)).then_some(index)
    }
}

fn field(env: &dyn Jni, of: Obj, id: Fid) -> Obj {
    if of.is_null() || id.is_null() {
        return Obj::NULL;
    }
    let value = env.get_object_field(of, id);
    if jni_failed(env) { Obj::NULL } else { value }
}

#[cfg(test)]
mod tests;
