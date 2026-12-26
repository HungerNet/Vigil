//! What is recorded in addition, from the small modern game (`super::super::fake`).

use super::*;
use crate::game::modern::fake::{Fake, V, VERSIONS};
use crate::names::{self, Naming};
use vigil_formats::trace::PlayerFrame;

fn finder(env: &dyn Jni, name: &std::ffi::CStr) -> Obj {
    let class = env.find_class(name);
    if jni_failed(env) { Obj::NULL } else { class }
}

/// The user, with a mace and boots, who looks somewhere else than the server was told; a wind charge near, one far off, and a cow.
fn world(java: &Fake) -> Obj {
    for registry in ["static ITEM", "static ENTITY_TYPE"] {
        java.add("net/minecraft/core/DefaultedRegistry", &[(registry, V::Z(true)), ("registry", V::Z(true))]);
    }
    java.add("java/lang/String", &[("static KNOCKBACK_RESISTANCE", V::Z(true))]);
    let item = |number: i32, name: &str| {
        let item = java.add(
            "net/minecraft/world/item/Item",
            &[("number", V::I(number)), ("registered", V::Text(format!("minecraft:{name}")))],
        );
        V::L(java.add("net/minecraft/world/item/ItemStack", &[("getItem", V::L(item))]))
    };
    let resistance = java.add("net/minecraft/world/entity/ai/attributes/AttributeInstance", &[("getValue", V::D(0.4))]);
    let me = java.add(
        "net/minecraft/client/player/LocalPlayer",
        &[
            ("getId", V::I(7)),
            ("getYRot", V::F(10.0)),
            ("getXRot", V::F(20.0)),
            ("getMainHandItem", item(5, "mace")),
            ("getAttribute", V::L(resistance)),
        ],
    );
    let flying = |id: i32, number: i32, name: &str, x: f64| {
        let kind = java.add(
            "net/minecraft/world/item/Item", // (or anything that a registry knows)
            &[("number", V::I(number)), ("registered", V::Text(format!("minecraft:{name}")))],
        );
        let at = V::L(java.vec3([x, 65.5, 0.0]));
        java.add(
            "net/minecraft/client/player/RemotePlayer",
            &[("getId", V::I(id)), ("getType", V::L(kind)), ("position", at)],
        )
    };
    let all = [
        me,
        flying(90, 1, "wind_charge", 3.0),
        flying(91, 1, "wind_charge", 300.0),
        flying(92, 2, "cow", 2.0),
        flying(93, 3, "splash_potion", 90.0),
        flying(94, 4, "lingering_potion", 1.0),
    ];
    java.set(me, "getType", V::L(java.of(all[3], "getType")));
    java.set(me, "position", V::L(java.vec3([0.0, 65.0, 0.0])));
    let level = java.add(
        "net/minecraft/client/multiplayer/ClientLevel",
        &[("players", V::L(java.list(&[me]))), ("entitiesForRendering", V::L(java.list(&all)))],
    );
    java.add("net/minecraft/client/Minecraft", &[("level", V::L(level)), ("player", V::L(me))])
}

#[test]
fn items_the_screen_and_what_flies_about() {
    let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for naming in VERSIONS {
        names::set(naming);
        let java = names::Named(Fake::new(naming));
        let mc = world(&java.0);
        let me = PlayerFrame { entity_id: 7, is_local: true, yaw: -50.0, pitch: 20.0, ..PlayerFrame::default() };
        let mut frame = WorldFrame { players: vec![me], ..WorldFrame::default() };
        frame.players[0].pos = [0.0, 65.0, 0.0];
        let mut extras = Extras::new(finder);
        let more = extras.read(&java, mc, &frame);
        let thing = Thing { kind: b"wind_charge".to_vec(), id: 90, pos: [3.0, 65.5, 0.0] };
        let potion = Thing { kind: b"lingering_potion".to_vec(), id: 94, pos: [1.0, 65.5, 0.0] };
        assert_eq!(more.things, [thing, potion], "{naming:?}");
        // The potions alone: whoever asks for them knows who is near.
        assert_eq!(extras.potions(&java, mc), [(93, [90.0, 65.5, 0.0]), (94, [1.0, 65.5, 0.0])], "{naming:?}");
        let [(7, look)] = &more.players[..] else { panic!("{naming:?}: {more:?}") };
        assert_eq!(look.items.as_ref().unwrap()[..2], [b"mace".to_vec(), vec![]]);
        assert_eq!((look.screen, look.resistance), (Some([10.0, 20.0]), Some(0.4)));
        // The same again is not said again, but for the turn on the screen; another recording begins with all.
        let next = extras.read(&java, mc, &frame);
        assert_eq!(next.players, [(7, Look { screen: Some([10.0, 20.0]), ..Look::default() })]);
        frame.players[0].yaw = 10.0;
        assert_eq!(extras.read(&java, mc, &frame).players, []);
        extras.begin();
        assert!(extras.read(&java, mc, &frame).players[0].1.items.is_some());
        extras.release(&java);
        assert_eq!(java.0.kept.get(), 0);
        // Whatever throws: nothing is kept, and no call is made with the exception pending.
        for (_, name, ..) in ASKED.iter().flat_map(|(_, m)| *m).filter(|m| m.0 == "method") {
            java.0.throws.borrow_mut().push(name.to_str().unwrap());
            extras.read(&java, mc, &frame);
            extras.potions(&java, mc);
            assert!(!java.exception_check(), "{name:?}");
            extras.release(&java);
            assert_eq!(java.0.kept.get(), 0, "{name:?}");
            java.0.throws.borrow_mut().clear();
        }
    }
    names::set(Naming::Readable);
}
