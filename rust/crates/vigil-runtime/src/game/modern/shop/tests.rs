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
