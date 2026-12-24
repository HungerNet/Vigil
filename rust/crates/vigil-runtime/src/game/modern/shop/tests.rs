use super::super::fake::{Fake, GAMES, V, VERSIONS};
use super::*;
use crate::names::{Named, Naming, set};
use vigil_detection::rules::Game;

/// The shop's first page is open, the mouse over its place 21.
fn game(naming: Naming) -> (Named<Fake>, Obj, Obj, Obj) {
    set(naming);
    let f = Fake::new(naming);
    let stack = |name: &str| f.add("net/minecraft/world/item/ItemStack", &[("getHoverName", V::L(f.component(name)))]);
    let slot = |index: i32, name: &str| {
        f.add("net/minecraft/world/inventory/Slot", &[("index", V::I(index)), ("getItem", V::L(stack(name)))])
    };
    let slots = f.list(&[slot(0, "Quick Buy"), slot(1, "Blocks")]);
    let menu = f.add(
        "net/minecraft/world/inventory/AbstractContainerMenu",
        &[("slots", V::L(slots)), ("containerId", V::I(4))],
    );
    let chest = f.add(
        "net/minecraft/client/gui/screens/inventory/ContainerScreen",
        &[("getMenu", V::L(menu)), ("hoveredSlot", V::L(slot(21, "Wool")))],
    );
    if naming.game() >= Game::V26_4 {
        let widget = f.add(
            "net/minecraft/client/gui/components/inventory/SlotWidget",
            &[("slot", V::L(f.of(chest, "hoveredSlot")))],
        );
        f.set(chest, "getHoveredSlot", V::L(widget));
    }
    let player = f.add("net/minecraft/client/player/LocalPlayer", &[]);
    let mode = f.add("net/minecraft/client/multiplayer/MultiPlayerGameMode", &[]);
    let mc = f.add("net/minecraft/client/Minecraft", &[("player", V::L(player)), ("gameMode", V::L(mode))]);
    (Named(f), mc, chest, player)
}

#[test]
fn a_click_buys_what_the_mouse_is_over() {
    let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for naming in GAMES {
        let (java, mc, chest, player) = game(naming);
        let shop = Shop::look_up(&java, |env, name| env.find_class(name));
        assert!(shop.complete(), "{naming:?}");
        assert_eq!(shop.first_name(&java, chest).as_deref(), Some(&b"Quick Buy"[..]));
        assert_eq!(shop.buy(&java, mc, chest), Some(21));
        assert_eq!(java.0.told.take(), [("handleInventoryMouseClick 4 21 2".to_owned(), player)]);

        // Beside the things nothing is bought, and another screen is no chest.
        for hovered in ["hoveredSlot", "getHoveredSlot"] {
            java.0.set(chest, hovered, V::L(Obj::NULL));
        }
        assert_eq!(shop.buy(&java, mc, chest), Some(-1));
        let other = java.0.add("net/minecraft/client/gui/screens/Screen", &[]);
        assert_eq!(shop.first_name(&java, other), None);
        assert_eq!(shop.first_name(&java, Obj::NULL), None);
        assert!(java.0.told.take().is_empty());
    }
    set(Naming::Readable);
}

#[test]
fn a_refused_click_is_told() {
    let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let refused = ["getMenu", "handleInventoryMouseClick", "gameMode"];
    for (refused, naming) in refused.iter().flat_map(|m| VERSIONS.map(|v| (*m, v))) {
        let (java, mc, chest, _) = game(naming);
        let shop = Shop::look_up(&java, |env, name| env.find_class(name));
        java.0.throws.borrow_mut().push(refused);
        assert_eq!(shop.buy(&java, mc, chest), None, "{refused}");
        assert!(!java.0.exception_check(), "{refused}");
    }
    set(Naming::Readable);
}

/// Where the game gives Vigil its input: the shop's chest becomes Vigil's, once, with the game's things in it.
#[test]
fn the_chest_that_hears_clicks_takes_the_games_place() {
    let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for naming in GAMES {
        let (java, mc, chest, player) = game(naming);
        let mut shop = Shop::look_up(&java, |env, name| env.find_class(name));
        if naming.game() < Game::V1_21_11 {
            assert!(shop.own_chest(&java, mc, chest).is_null(), "{naming:?} has a hook of the window");
            continue;
        }
        let things = java.0.add("net/minecraft/world/entity/player/Inventory", &[]);
        java.0.set(player, "getInventory", V::L(things));
        let own = shop.own_chest(&java, mc, chest);
        assert_eq!((java.0.of(own, "chest"), java.0.of(own, "things")), (chest, things), "{naming:?}");
        assert!(shop.own_chest(&java, mc, own).is_null(), "it stays when it is there");

        // A game that does not take it keeps its own, and is not asked again.
        java.0.throws.borrow_mut().push("<init>");
        assert!(shop.own_chest(&java, mc, chest).is_null() && !java.0.exception_check());
        java.0.throws.borrow_mut().clear();
        assert!(shop.own_chest(&java, mc, chest).is_null());
        assert_eq!(shop.first_name(&java, chest).as_deref(), Some(&b"Quick Buy"[..]));
    }
    set(Naming::Readable);
}
