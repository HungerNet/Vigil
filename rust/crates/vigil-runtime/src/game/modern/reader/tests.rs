//! The reader against a small modern game (`super::super::fake`).

use super::*;
use crate::game::modern::fake::{Fake, GAMES, V, VERSIONS};
use crate::names::{self, Named, Naming};
use std::cell::RefCell;
use vigil_detection::rules::Game;

const REMOTE: &str = "net/minecraft/client/player/RemotePlayer";

struct World {
    java: Named<Fake>,
    mc: Obj,
    level: Obj,
    me: Obj,
    other: Obj,
}

fn player(java: &Fake, class: &str, id: i32, name: &str, place: [f64; 3]) -> Obj {
    let uuid = java.add("java/util/UUID", &[("text", V::Text(format!("uuid-of-{name}")))]);
    let textures = java.add("com/mojang/authlib/properties/Property", &[("value", V::L(java.text("the textures")))]);
    let properties =
        java.add("com/mojang/authlib/properties/PropertyMap", &[("textures", V::L(java.list(&[textures])))]);
    let profile = java.add(
        "com/mojang/authlib/GameProfile",
        &[("id", V::L(uuid)), ("name", V::L(java.text(name))), ("properties", V::L(properties))],
    );
    java.add(
        class,
        &[
            ("getId", V::I(id)),
            ("tickCount", V::I(1)),
            ("position", V::L(java.vec3(place))),
            ("getYRot", V::F(10.0)),
            ("getXRot", V::F(20.0)),
            ("getHealth", V::F(18.5)),
            ("getGameProfile", V::L(profile)),
        ],
    )
}

/// Someone who fights beside the player: sword in the hand, speed II, hurt against a wall, a head that still turns.
fn world(naming: Naming) -> World {
    names::set(naming);
    let java = Fake::new(naming);
    let me = player(&java, "net/minecraft/client/player/LocalPlayer", 7, "Me", [0.5, 65.0, 0.5]);
    let other = player(&java, REMOTE, 42, "\u{a7}cQuill", [3.9, 65.0, 0.5]);

    let holder = |field: &str| java.add("java/lang/String", &[(&format!("static {field}"), V::Z(true))]);
    let (speed, weakness) = (holder("SPEED"), holder("WEAKNESS"));
    for registry in ["static BLOCK", "static ITEM"] {
        java.add("net/minecraft/core/DefaultedRegistry", &[(registry, V::Z(true)), ("registry", V::Z(true))]);
    }
    let effect = |what: Obj, level: i32| {
        java.add(
            "net/minecraft/world/effect/MobEffectInstance",
            &[("getEffect", V::L(what)), ("getAmplifier", V::I(level))],
        )
    };
    let speed_value = java.add(
        "net/minecraft/world/entity/ai/attributes/AttributeInstance",
        &[("getValue", V::D(0.13)), ("minecraft:sprinting", V::Z(true))],
    );
    let sword = java.add(
        "net/minecraft/world/item/Item",
        &[("number", V::I(900)), ("registered", V::Text("minecraft:netherite_sword".into()))],
    );
    let stack = java.add("net/minecraft/world/item/ItemStack", &[("getItem", V::L(sword))]);
    let totem = java.add(
        "net/minecraft/world/item/Item",
        &[("number", V::I(901)), ("registered", V::Text("minecraft:totem_of_undying".into()))],
    );
    let totem = java.add("net/minecraft/world/item/ItemStack", &[("getItem", V::L(totem))]);
    // The hand holds a sword that reaches a little farther than it should; the other one uses something that hardly slows.
    let range = java.add(
        "net/minecraft/world/item/component/AttackRange",
        &[("effectiveMaxRange", V::F(3.5)), ("hitboxMargin", V::F(0.0))],
    );
    let effects = java.add("net/minecraft/world/item/component/UseEffects", &[("speedMultiplier", V::F(0.75))]);
    let kind = java.add("java/lang/String", &[("static USE_EFFECTS", V::Z(true))]);
    let used = java.add("net/minecraft/world/item/ItemStack", &[(&kind.0.to_string(), V::L(effects))]);
    let codec = java
        .add("net/minecraft/network/protocol/game/VecDeltaCodec", &[("getBase", V::L(java.vec3([4.0, 65.0, 0.5])))]);
    // Since 26.3 the turn it goes to is a thing of its own, and so is the swing.
    let later = naming.game() >= Game::V26_3;
    let smoothing = java.add("net/minecraft/world/entity/InterpolationHandler", &[("xRot", V::F(-30.0))]);
    if later {
        let target = java.add("net/minecraft/core/PositionAndRotation", &[("xRot", V::F(-30.0))]);
        java.set(smoothing, "target", V::L(target));
        java.set(other, "isSwinging", V::Z(true));
        let swing = java.add("net/minecraft/world/entity/LivingEntity$SwingState", &[("ticks", V::I(4))]);
        java.set(other, "swingState", V::L(swing));
    }
    let gold = if naming.game() >= Game::V26_2 {
        let gold = java.add("net/minecraft/world/scores/TeamColor", &[("getSerializedName", V::L(java.text("gold")))]);
        java.add("java/util/Optional", &[("orElse", V::L(gold))])
    } else {
        java.add("net/minecraft/ChatFormatting", &[("getName", V::L(java.text("gold")))])
    };
    let team = java.add("net/minecraft/world/scores/PlayerTeam", &[("getColor", V::L(gold))]);
    for (name, value) in [
        ("getPositionCodec", V::L(codec)),
        ("getInterpolation", V::L(smoothing)),
        ("yHeadRot", V::F(90.0)),
        ("lerpYHeadRot", V::D(135.0)),
        ("lerpHeadSteps", V::I(2)),
        ("getMainHandItem", V::L(stack)),
        ("getOffhandItem", V::L(totem)),
        ("getActiveEffects", V::L(java.list(&[effect(speed, 1), effect(weakness, 0)]))),
        ("getAttribute", V::L(speed_value)),
        ("hurtTime", V::I(9)),
        ("swinging", V::Z(true)),
        ("swingTime", V::I(3)),
        ("isSprinting", V::Z(true)),
        ("onGround", V::Z(true)),
        ("getTeam", V::L(team)),
        ("getEyeHeight", V::F(1.25)),
        ("getBbWidth", V::F(0.5)),
        ("getBbHeight", V::F(1.5)),
        ("entityAttackRange", V::L(range)),
        ("getActiveItem", V::L(java.add("net/minecraft/world/item/ItemStack", &[("range", V::L(range))]))),
        ("getUseItem", V::L(used)),
    ] {
        java.set(other, name, value);
    }
    java.set(me, "getTeam", V::L(team));
    // The server was told another turn than the one on the screen, and has allowed the user to fly.
    java.set(me, "yRotLast", V::F(77.0));
    java.set(me, "xRotLast", V::F(-7.0));
    let abilities = java.add("net/minecraft/world/entity/player/Abilities", &[("mayfly", V::Z(true))]);
    java.set(me, "getAbilities", V::L(abilities));

    let block = |number: i32, name: &str, solid: bool| {
        let block = java.add(
            "net/minecraft/world/level/block/Block",
            &[("number", V::I(number)), ("registered", V::Text(name.into()))],
        );
        java.add(
            "net/minecraft/world/level/block/state/BlockState",
            &[("getBlock", V::L(block)), ("blocksMotion", V::Z(solid))],
        )
    };
    let (air, ice, wool) =
        (block(0, "minecraft:air", false), block(1, "minecraft:blue_ice", true), block(2, "minecraft:red_wool", true));
    let level = java.add(
        "net/minecraft/client/multiplayer/ClientLevel",
        &[
            ("players", V::L(java.list(&[me, other]))),
            ("elsewhere", V::L(air)),
            (&format!("{:?} {:?} {:?}", Some(V::I(4)), Some(V::I(64)), Some(V::I(0))), V::L(ice)),
            // At its back, where the turn is 0: z + 0.62.
            (&format!("{:?} {:?} {:?}", Some(V::I(4)), Some(V::I(66)), Some(V::I(1))), V::L(wool)),
        ],
    );
    let info = java.add(
        "net/minecraft/client/multiplayer/PlayerInfo",
        &[
            ("getLatency", V::I(48)),
            ("getGameMode", V::L(java.add("net/minecraft/world/level/GameType", &[("isSurvival", V::Z(true))]))),
            ("getSkin", {
                let path =
                    java.add("net/minecraft/resources/Identifier", &[("text", V::Text("minecraft:skins/1".into()))]);
                let body = java.add("net/minecraft/core/ClientAsset$Texture", &[("texturePath", V::L(path))]);
                V::L(java.add("net/minecraft/world/entity/player/PlayerSkin", &[("body", V::L(body))]))
            }),
        ],
    );
    let connection =
        java.add("net/minecraft/client/multiplayer/ClientPacketListener", &[("uuid-of-\u{a7}cQuill", V::L(info))]);
    let gl = java.add("com/mojang/blaze3d/opengl/GlTexture", &[("glId", V::I(77))]);
    let texture = if naming.game() >= Game::V26_4 {
        let view = java.add("com/mojang/blaze3d/textures/GpuTextureView", &[("texture", V::L(gl))]);
        java.add("net/minecraft/client/renderer/texture/TextureHandle", &[("textureView", V::L(view))])
    } else {
        java.add("net/minecraft/client/renderer/texture/AbstractTexture", &[("getTexture", V::L(gl))])
    };
    let manager = java.add("net/minecraft/client/renderer/texture/TextureManager", &[("getTexture", V::L(texture))]);
    let mc = java.add(
        "net/minecraft/client/Minecraft",
        &[
            ("level", V::L(level)),
            ("player", V::L(me)),
            ("getConnection", V::L(connection)),
            ("getTextureManager", V::L(manager)),
        ],
    );
    World { java: Named(java), mc, level, me, other }
}

fn new_reader() -> Reader {
    Reader::new(|env, name| {
        let class = env.find_class(name);
        if jni_failed(env) { Obj::NULL } else { class }
    })
}

fn sample(reader: &mut Reader, w: &World) -> Option<(WorldFrame, bool)> {
    let (mut frame, mut changed) = (WorldFrame::default(), false);
    reader.sample(&w.java, w.mc, &mut frame, &mut changed, &|_, _, _, _| {}).then_some((frame, changed))
}

/// The names in use are the process's: these tests run one after another, and leave Vigil's own.
fn alone(test: impl FnOnce()) {
    let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    test();
    names::set(Naming::Readable);
}

#[test]
fn a_frame_is_the_same_under_all_names() {
    alone(|| {
        for naming in GAMES {
            let w = world(naming);
            let mut reader = new_reader();
            let seen = RefCell::new(Vec::new());
            let (mut frame, mut changed) = (WorldFrame::default(), true);
            let observe = |key: &[u8], name: &[u8], uuid: &[u8], textures: &[u8]| {
                seen.borrow_mut().push([key, name, uuid, textures].map(|t| String::from_utf8_lossy(t).into_owned()));
            };
            assert!(reader.sample(&w.java, w.mc, &mut frame, &mut changed, &observe), "{naming:?}");
            assert_eq!(reader.bindings().notes, Vec::<String>::new(), "{naming:?}");
            assert!(!changed && frame.tick == 1 && frame.skipped_ticks == 0 && frame.players.len() == 2);

            let me = &frame.players[0];
            assert!(me.is_local && me.tab_listed && !me.server_position && me.name == b"Me");
            assert_eq!((me.pos, me.yaw, me.pitch), ([0.5, 65.0, 0.5], 77.0, -7.0), "as the server was told");
            assert_eq!((me.held_item, me.block_below), (things::NOTHING, 0));

            let quill = PlayerFrame {
                entity_id: 42,
                uuid: "uuid-of-\u{a7}cQuill".into(),
                name: b"Quill".to_vec(),
                is_teammate: true,
                // Where the server put it, not where the game draws it; the head at the end of its turn.
                pos: [4.0, 65.0, 0.5],
                server_position: true,
                yaw: 135.0,
                pitch: -30.0,
                on_ground: true,
                sprinting: true,
                sprint_modifier: true,
                move_speed_attribute: 0.13,
                held_item: 276,
                swing_in_progress: true,
                swing_progress: 3,
                hurt_time: 9,
                health: 18.5,
                potions: vigil_detection::types::Potions { speed: 1, count: 2, ..Default::default() },
                potions_known: true,
                block_below: 174,
                block_above_head: 0,
                wall_near: true,
                wall_mask: 0b1, // the wool at z 1 is 0.62 away, straight ahead of the turn 0
                tab_known: true,
                tab_listed: true,
                ping_ms: 48,
                ..PlayerFrame::default()
            };
            assert_eq!(frame.players[1], quill, "{naming:?}");
            let (bodies, usual) = (reader.take_bodies(), body::of_1_8_9(me));
            assert_eq!(bodies.iter().map(|b| b.0).collect::<Vec<_>>(), [7, 42]);
            let totems = Totems { off_hand: true, ..Totems::default() };
            let expected = Body { eye: 1.25, half_width: 0.25, height: 1.5, reach: 3.5, totems, ..usual };
            assert_eq!((bodies[0].1.below, bodies[0].1.may_fly), (Below::Nothing, true));
            assert_eq!(bodies[0].1.totems, Totems { off_hand_empty: true, ..Totems::default() });
            assert_eq!(bodies[1].1, expected, "{naming:?}");
            assert_eq!(*seen.borrow(), [["uuid-of-\u{a7}cQuill", "Quill", "uuid-of-\u{a7}cQuill", "the textures"]]);
            assert_eq!(reader.take_spawns(), [42]);
            assert_eq!(reader.face_texture("uuid-of-\u{a7}cQuill".as_bytes()), Some(77));

            reader.release(&w.java);
            assert_eq!(w.java.0.kept.get(), 0, "{naming:?}: references that nobody gives back");
        }
    });
}

#[test]
fn ticks_worlds_and_what_is_smoothed() {
    alone(|| {
        let w = world(Naming::Fabric12111);
        let mut reader = new_reader();
        assert!(sample(&mut reader, &w).is_some());
        assert!(sample(&mut reader, &w).is_none(), "the same tick");
        assert_eq!(reader.attack_speed(), None, "this one says nothing about it");
        let attacks = w.java.0.add(
            "net/minecraft/world/entity/ai/attributes/AttributeInstance",
            &[("getValue", V::D(1.6)), ("minecraft:sprinting", V::Z(false))],
        );
        w.java.0.set(w.me, "getAttribute", V::L(attacks));
        w.java.0.set(w.me, "tickCount", V::I(5));
        w.java.0.set(w.other, "lerpHeadSteps", V::I(0));
        let (frame, _) = sample(&mut reader, &w).unwrap();
        assert_eq!((frame.tick, frame.skipped_ticks, frame.players[1].yaw), (5, 3, 90.0), "the head has arrived");
        assert_eq!(reader.attack_speed(), Some(1.6));

        // The last packet says something far from the player: a place it has left.
        w.java.0.set(w.other, "position", V::L(w.java.0.vec3([90.0, 65.0, 0.5])));
        w.java.0.set(w.me, "tickCount", V::I(6));
        let (frame, _) = sample(&mut reader, &w).unwrap();
        assert!(!frame.players[1].server_position && frame.players[1].pos == [90.0, 65.0, 0.5]);

        let kept = w.java.0.kept.get();
        let elsewhere = w.java.0.add(
            "net/minecraft/client/multiplayer/ClientLevel",
            &[("players", V::L(w.java.0.list(&[w.me]))), ("elsewhere", V::L(Obj::NULL))],
        );
        w.java.0.set(w.mc, "level", V::L(elsewhere));
        let (frame, changed) = sample(&mut reader, &w).unwrap();
        assert!(changed && frame.players.len() == 1 && frame.players[0].block_below == -1);
        assert_eq!(w.java.0.kept.get(), kept - 1, "the other player's identity is given back");
        w.java.0.set(w.mc, "level", V::L(Obj::NULL));
        let (mut frame, mut changed) = (WorldFrame::default(), false);
        assert!(!reader.sample(&w.java, w.mc, &mut frame, &mut changed, &|_, _, _, _| {}) && changed);
        w.java.0.set(w.mc, "level", V::L(w.level));
        assert!(sample(&mut reader, &w).is_some_and(|(_, changed)| !changed), "from no world into one");
        reader.release(&w.java);
        assert_eq!(w.java.0.kept.get(), 0);
    });
}

/// Only a color that both have makes teammates: many servers give everyone a team, for the order in the list of players.
#[test]
fn a_team_without_a_color_makes_no_teammates() {
    alone(|| {
        for (color, teammates) in [("gold", true), ("reset", false), ("white", false), ("red", false)] {
            let w = world(Naming::Fabric12111);
            let team = |color: &str| {
                let color = w.java.0.add("net/minecraft/ChatFormatting", &[("getName", V::L(w.java.0.text(color)))]);
                V::L(w.java.0.add("net/minecraft/world/scores/PlayerTeam", &[("getColor", V::L(color))]))
            };
            w.java.0.set(w.other, "getTeam", team(color));
            w.java.0.set(w.me, "getTeam", team(if color == "red" { "blue" } else { color }));
            let mut reader = new_reader();
            assert_eq!(sample(&mut reader, &w).unwrap().0.players[1].is_teammate, teammates, "{color}");
            reader.release(&w.java);
        }
    });
}

/// What moves somebody without their legs, what they use, how they stand.
#[test]
fn bodies_follow_what_a_player_does() {
    alone(|| {
        let w = world(Naming::Vanilla12111);
        let mut reader = new_reader();
        let mut tick = 1;
        let mut quill = |changes: &[(&str, V)]| {
            for (name, value) in changes {
                w.java.0.set(w.other, name, value.clone());
            }
            tick += 1;
            w.java.0.set(w.me, "tickCount", V::I(tick));
            let (frame, _) = sample(&mut reader, &w).unwrap();
            (reader.take_bodies()[1].1, frame.players[1].blocking)
        };
        assert!(!quill(&[]).0.launched);
        assert!(quill(&[("isFallFlying", V::Z(true))]).0.launched);
        assert!(quill(&[("isFallFlying", V::Z(false)), ("isAutoSpinAttack", V::Z(true))]).0.launched);
        assert!(!quill(&[("isAutoSpinAttack", V::Z(false))]).0.launched);

        let speed = |(body, blocking): (Body, bool)| (body.use_speed, blocking);
        assert_eq!(speed(quill(&[])), (USE_SPEED, false), "nothing is used");
        assert_eq!(speed(quill(&[("isUsingItem", V::Z(true))])), (0.75, false));
        let bread = w.java.0.add("net/minecraft/world/item/ItemStack", &[]);
        assert_eq!(speed(quill(&[("getUseItem", V::L(bread))])), (USE_SPEED, false), "without a speed of its own");
        let sword = V::L(w.java.0.of(w.other, "getMainHandItem"));
        assert_eq!(
            speed(quill(&[("getUseItem", sword)])),
            (USE_SPEED, true),
            "a sword that is used is raised to block"
        );

        assert!(
            (quill(&[("isShiftKeyDown", V::Z(true))]).0.height - 1.8).abs() < 1e-6,
            "as tall as in an older version"
        );

        // A spear: it needs a distance, reaches far, and may throw who stabs with it.
        let spear = w.java.0.add(
            "net/minecraft/world/item/component/AttackRange",
            &[("effectiveMaxRange", V::F(4.5)), ("effectiveMinRange", V::F(2.0)), ("hitboxMargin", V::F(0.125))],
        );
        let body = quill(&[("entityAttackRange", V::L(spear))]).0;
        assert_eq!((body.reach, body.margin, body.launched), (4.5, 0.125, true));
        assert!(!quill(&[("swinging", V::Z(false))]).0.launched, "held, not stabbed with");
        reader.release(&w.java);
    });
}

/// Somebody runs along x with a block in the hand, looking down, and a block lies there two blocks before they come to it: over nothing that is a
/// bridge. On a floor, or where the blocks were there before, it is none.
#[test]
fn a_bridge_is_what_was_just_built_over_nothing() {
    alone(|| {
        // What is there from the beginning: the floor under the row, or the row; and whether they hold a block and look down.
        for (floor, row, holds, pitch, bridge) in [
            (false, false, true, 70.0, true),
            (true, false, true, 70.0, false),
            (false, true, true, 70.0, false),
            (false, false, false, 70.0, false),
            (false, false, true, 10.0, false),
        ] {
            let w = world(Naming::Fabric12111);
            let java = &w.java.0;
            let wool = java.add(
                "net/minecraft/world/level/block/Block",
                &[("number", V::I(2)), ("registered", V::Text("minecraft:red_wool".into()))],
            );
            let wool = java.add(
                "net/minecraft/world/level/block/state/BlockState",
                &[("getBlock", V::L(wool)), ("blocksMotion", V::Z(true))],
            );
            let put = |x: i32, y: i32| {
                let place = format!("{:?} {:?} {:?}", Some(V::I(x)), Some(V::I(y)), Some(V::I(0)));
                java.set(w.level, &place, V::L(wool));
            };
            for x in 0..40 {
                if floor {
                    put(x, 63);
                }
                if row || x < 6 {
                    put(x, 64);
                }
            }
            if holds {
                let item = java.add(
                    "net/minecraft/world/item/BlockItem",
                    &[("number", V::I(902)), ("registered", V::Text("minecraft:red_wool".into()))],
                );
                let stack = java.add("net/minecraft/world/item/ItemStack", &[("getItem", V::L(item))]);
                java.set(w.other, "getMainHandItem", V::L(stack));
            }
            java.set(java.of(w.other, "getInterpolation"), "xRot", V::F(pitch));
            let mut reader = new_reader();
            let mut seen = Vec::new();
            for tick in 2..62 {
                let x = 4.5 + 0.3 * f64::from(tick - 2);
                put(x as i32 + 2, 64);
                let codec = java.add(
                    "net/minecraft/network/protocol/game/VecDeltaCodec",
                    &[("getBase", V::L(java.vec3([x, 65.0, 0.5])))],
                );
                java.set(w.other, "getPositionCodec", V::L(codec));
                java.set(w.other, "position", V::L(java.vec3([x, 65.0, 0.5])));
                java.set(w.me, "tickCount", V::I(tick));
                assert!(sample(&mut reader, &w).is_some());
                seen.push(reader.take_bodies()[1].1.below);
            }
            let what = format!("floor {floor}, row {row}, holds {holds}, {pitch}: {seen:?}");
            assert_eq!(seen[0], Below::Something, "{what}");
            assert_eq!(seen[20..].iter().all(|b| *b == Below::NewBridge), bridge, "{what}");
            assert_eq!(seen.contains(&Below::NewBridge), bridge, "{what}");
            reader.release(&w.java);
            assert_eq!(java.kept.get(), 0);
        }
    });
}

/// Since 26.3 the arm and the turn are things of their own, which may be at rest.
#[test]
fn an_arm_at_rest_and_a_turn_that_has_arrived() {
    alone(|| {
        for naming in VERSIONS.into_iter().filter(|n| n.game() >= Game::V26_3) {
            let w = world(naming);
            let mut reader = new_reader();
            let mut next = |tick: i32| {
                w.java.0.set(w.me, "tickCount", V::I(tick));
                let (frame, _) = sample(&mut reader, &w).unwrap();
                let quill = &frame.players[1];
                (quill.swing_in_progress, quill.swing_progress, quill.pitch)
            };
            assert_eq!(next(2), (true, 3, -30.0), "{naming:?}");
            w.java.0.set(w.java.0.of(w.other, "swingState"), "ticks", V::I(0));
            assert_eq!(next(3), (true, -1, -30.0), "the first tick, as `swingTime` had it");
            w.java.0.set(w.other, "isSwinging", V::Z(false));
            w.java.0.set(w.java.0.of(w.other, "getInterpolation"), "target", V::L(Obj::NULL));
            assert_eq!(next(4), (false, 0, 20.0), "at rest, and looking where it is seen to look");
            reader.release(&w.java);
            assert_eq!(w.java.0.kept.get(), 0);
        }
    });
}

/// Whatever throws: no call with the exception pending (the stand-in checks), nothing kept, and the rest of the frame is there.
#[test]
fn every_call_may_throw() {
    alone(|| {
        let members: Vec<&'static str> = ASKED
            .iter()
            .flat_map(|(_, m)| m.iter())
            .filter(|m| m.0 == "method")
            .map(|m| m.1.to_str().unwrap())
            .chain(["parse"])
            .collect();
        assert!(members.len() > 50);
        for (throws, naming) in members.iter().flat_map(|m| VERSIONS.map(|v| (*m, v))) {
            let w = world(naming);
            let mut reader = new_reader();
            w.java.0.throws.borrow_mut().push(throws);
            // (What the translator asks of classes does not throw: `Fake::throws`.)
            let frame = sample(&mut reader, &w);
            let without_players = ["players", "size", "get"].contains(&throws);
            assert_eq!(frame.map(|(f, _)| f.players.len()), Some(if without_players { 0 } else { 2 }), "{throws}");
            assert!(!w.java.exception_check(), "{throws}");
            reader.release(&w.java);
            assert_eq!(w.java.0.kept.get(), 0, "{throws}");
        }
    });
}

/// `tools/names/asked-1.21.11.txt`, `changed-26.txt` and the tables made from them have everything that is asked for, in the versions in which
/// it is asked for, and nothing that is said to be gone.
#[test]
fn the_table_has_what_is_asked_for() {
    for (class, members) in ASKED
        .iter()
        .chain(crate::game::modern::client::ASKED)
        .chain(crate::game::modern::highlight::ASKED)
        .chain(crate::game::modern::picture::ASKED)
        .chain(crate::game::modern::input::ASKED)
        .chain(crate::game::modern::extras::ASKED)
        .chain(crate::game::modern::film::ASKED)
        .filter(|(c, _)| {
            let theirs = [&b"net/minecraft/"[..], b"com/mojang/blaze3d/", b"com/mojang/renderpearl/"];
            theirs.iter().any(|p| c.to_bytes().starts_with(p))
        })
    {
        let class = class.to_str().unwrap();
        for (_, name, kind, span) in members.iter().filter(|m| m.0 != "class") {
            let (name, kind) = (name.to_str().unwrap(), kind.to_str().unwrap());
            for naming in VERSIONS {
                let known = names::is_in_the_table(naming, class, name, kind);
                assert_eq!(known, span.has(naming.game()), "{naming:?}: {class}.{name} {kind}");
            }
            if span.has(Naming::Vanilla12111.game()) {
                let theirs = names::in_the_game(Naming::Vanilla12111, class, name, kind);
                // (Mojang leaves the names of some of the renderer's classes as they are.)
                let scrambled =
                    !theirs.0.contains('/') || theirs.0 == class && class.starts_with("com/mojang/blaze3d/");
                assert!(scrambled && !theirs.2.contains("net/minecraft"), "{class}.{name} {kind}");
            }
        }
    }
}

/// Around whom the marks of a critical hit fly, and not those of anything else.
#[test]
fn a_critical_hit_is_seen_on_whom_it_struck() {
    alone(|| {
        for naming in GAMES {
            let w = world(naming);
            let java = &w.java.0;
            let kind = |field: &str| java.add("java/lang/String", &[(&format!("static {field}"), V::Z(true))]);
            let (critical, enchanted) = (kind("CRIT"), kind("ENCHANTED_HIT"));
            let mut reader = new_reader();
            let mut tick = 1;
            let mut struck = |all: &[(Obj, Obj)]| {
                let all: Vec<Obj> = all
                    .iter()
                    .map(|(who, what)| {
                        let values = [("entity", V::L(*who)), ("particleType", V::L(*what))];
                        java.add("net/minecraft/client/particle/TrackingEmitter", &values)
                    })
                    .collect();
                let queue = ("trackingEmitters", V::L(java.list(&all)));
                let engine = java.add("net/minecraft/client/particle/ParticleEngine", &[queue]);
                java.set(w.mc, "particleEngine", V::L(engine));
                tick += 1;
                java.set(w.me, "tickCount", V::I(tick));
                assert!(sample(&mut reader, &w).is_some());
                reader.take_bodies().into_iter().map(|b| b.1.critical).collect::<Vec<_>>()
            };
            assert_eq!(struck(&[]), [false, false], "{naming:?}");
            assert_eq!(struck(&[(w.other, critical)]), [false, true], "{naming:?}");
            assert_eq!(struck(&[(w.other, enchanted), (w.me, critical)]), [true, false], "{naming:?}");
            assert_eq!(struck(&[(w.other, enchanted)]), [false, false], "{naming:?}");
        }
    });
}

/// Who blew up which end crystal, how old it was, and that nobody goes through the world while there are none in anybody's hand.
#[test]
fn a_crystal_that_explodes_has_somebody_who_did_it() {
    alone(|| {
        for naming in GAMES {
            let w = world(naming);
            let java = &w.java.0;
            let item = java.add(
                "net/minecraft/world/item/Item",
                &[("number", V::I(902)), ("registered", V::Text("minecraft:end_crystal".into()))],
            );
            let stack = java.add("net/minecraft/world/item/ItemStack", &[("getItem", V::L(item))]);
            let crystal = |id: i32, x: f64, age: i32| {
                let values =
                    [("getId", V::I(id)), ("position", V::L(java.vec3([x, 65.0, 0.5]))), ("tickCount", V::I(age))];
                java.add("net/minecraft/world/entity/boss/enderdragon/EndCrystal", &values)
            };
            let explosion = || {
                let kind = V::L(java.text("explosion.player"));
                java.add(
                    "net/minecraft/world/damagesource/DamageSource",
                    &[("getEntity", V::L(w.me)), ("getDirectEntity", V::L(Obj::NULL)), ("getMsgId", kind)],
                )
            };
            let mut reader = new_reader();
            let mut tick = 1;
            // What is there now, and for how long the other one shows the last hit.
            let mut blown = |there: &[Obj], hurt: i32| {
                let all = [&[w.me, w.other], there].concat();
                java.set(w.level, "entitiesForRendering", V::L(java.list(&all)));
                java.set(w.other, "hurtTime", V::I(hurt));
                if hurt == 9 {
                    java.set(w.other, "getLastDamageSource", V::L(explosion()));
                }
                tick += 1;
                java.set(w.me, "tickCount", V::I(tick));
                assert!(sample(&mut reader, &w).is_some());
                reader.take_bodies().into_iter().map(|b| b.1.blew_up).collect::<Vec<_>>()
            };
            let (near, beside, far) = (crystal(500, 6.5, 0), crystal(501, 8.5, 3), crystal(502, 60.5, 9));
            blown(&[near], 0);
            assert_eq!(blown(&[], 9), [None, None], "{naming:?}: nobody has any, so nobody looked");
            java.set(w.me, "getOffhandItem", V::L(stack));
            (0..5).for_each(|_| assert_eq!(blown(&[], 0), [None, None]));

            blown(&[near, far], 0);
            blown(&[near, far], 0);
            let ate = |x: i32, ticks: i32| [Some(Crystal { at: [x, 65, 0], ticks }), None];
            assert_eq!(blown(&[], 9), ate(6, 2), "{naming:?}: the far one went away as well");
            // The same hit is shown for a while; what explodes meanwhile may be anybody's.
            assert_eq!(blown(&[beside], 8), [None, None], "{naming:?}");
            assert_eq!(blown(&[], 7), [None, None], "{naming:?}");
            (0..5).for_each(|_| assert_eq!(blown(&[beside], 0), [None, None]));
            // It was there before anybody looked. The news of the hit comes a tick later.
            assert_eq!(blown(&[], 0), [None, None], "{naming:?}");
            assert_eq!(blown(&[], 9), ate(8, 8), "{naming:?}");
            (0..5).for_each(|_| assert_eq!(blown(&[near, beside], 0), [None, None]));
            assert_eq!(blown(&[], 9), [None, None], "{naming:?}: one of two");
            java.set(w.other, "getLastDamageSource", V::L(Obj::NULL));
        }
    });
}

/// Who breaks which block, and whether anybody could see it: here a bed of two halves, with wool around it.
#[test]
fn a_block_that_is_broken_has_somebody_who_breaks_it() {
    alone(|| {
        for naming in GAMES {
            let w = world(naming);
            let java = &w.java.0;
            let place = |[x, y, z]: [i32; 3]| format!("{:?} {:?} {:?}", Some(V::I(x)), Some(V::I(y)), Some(V::I(z)));
            let put = |at: [i32; 3], number: i32, name: &str| {
                let registered = V::Text(format!("minecraft:{name}"));
                let block = java.add(
                    "net/minecraft/world/level/block/Block",
                    &[("number", V::I(number)), ("registered", registered)],
                );
                let solid = V::Z(name == "red_wool");
                let state = java.add(
                    "net/minecraft/world/level/block/state/BlockState",
                    &[("getBlock", V::L(block)), ("blocksMotion", solid)],
                );
                java.set(w.level, &place(at), V::L(state));
            };
            put([30, 64, 0], 9, "red_bed");
            put([31, 64, 0], 9, "red_bed");
            let cover = [[29, 64, 0], [30, 64, 1], [30, 64, -1], [30, 65, 0], [30, 63, 0], [32, 64, 0]];
            let cover = cover.into_iter().chain([[31, 64, 1], [31, 64, -1], [31, 65, 0], [31, 63, 0]]);
            cover.for_each(|at| put(at, 2, "red_wool"));

            let mut reader = new_reader();
            let mut tick = 1;
            let mut mined = |all: &[(i32, [i32; 3], i32)]| {
                let all: Vec<Obj> = all
                    .iter()
                    .map(|(who, [x, y, z], stage)| {
                        let at = [("getX", V::I(*x)), ("getY", V::I(*y)), ("getZ", V::I(*z))];
                        let at = java.add("net/minecraft/core/BlockPos", &at);
                        java.add(
                            "net/minecraft/server/level/BlockDestructionProgress",
                            &[("getId", V::I(*who)), ("getPos", V::L(at)), ("getProgress", V::I(*stage))],
                        )
                    })
                    .collect();
                let map = java.add("it/unimi/dsi/fastutil/ints/Int2ObjectMap", &[("values", V::L(java.list(&all)))]);
                if naming.game() < Game::V26_2 {
                    let renderer =
                        java.add("net/minecraft/client/renderer/LevelRenderer", &[("destroyingBlocks", V::L(map))]);
                    java.set(w.mc, "levelRenderer", V::L(renderer));
                } else {
                    java.set(w.level, "destroyingBlocks", V::L(map));
                }
                tick += 1;
                java.set(w.me, "tickCount", V::I(tick));
                assert!(sample(&mut reader, &w).is_some());
                reader.take_bodies().into_iter().map(|b| b.1.mining).collect::<Vec<_>>()
            };
            assert_eq!(mined(&[]), [None, None], "{naming:?}");
            let bed = |stage, enclosed| Some(Mining { at: [31, 64, 0], stage, enclosed });
            assert_eq!(mined(&[(42, [31, 64, 0], 3), (99, [0, 0, 0], 1)]), [None, bed(3, true)], "{naming:?}");
            // Somebody opens the other half: then this one can be reached as well.
            put([29, 64, 0], 0, "air");
            assert_eq!(mined(&[(42, [31, 64, 0], 3)]), [None, bed(3, true)], "{naming:?}: no more broken than before");
            assert_eq!(mined(&[(42, [31, 64, 0], 4)]), [None, bed(4, false)], "{naming:?}");
            // Wool under the bed is on its own.
            let wool = Some(Mining { at: [30, 63, 0], stage: 0, enclosed: false });
            assert_eq!(mined(&[(42, [30, 63, 0], 0)]), [None, wool], "{naming:?}");
            assert_eq!(mined(&[(42, [31, 64, 0], 12)]), [None, None], "{naming:?}: no stage that there is");
        }
    });
}

/// Who hit whom: the server says it with each hit since 1.19.4.
#[test]
fn a_hit_says_who_it_was() {
    alone(|| {
        for naming in GAMES {
            let w = world(naming);
            let java = &w.java.0;
            let zombie = java.add("net/minecraft/world/entity/LivingEntity", &[("getId", V::I(99))]);
            let mut reader = new_reader();
            let mut tick = 1;
            let mut hurt = |time: i32, kind: &str, by: Obj, with: Obj| {
                let damage = java.add(
                    "net/minecraft/world/damagesource/DamageSource",
                    &[("getEntity", V::L(by)), ("getDirectEntity", V::L(with)), ("getMsgId", V::L(java.text(kind)))],
                );
                java.set(w.other, "getLastDamageSource", V::L(damage));
                java.set(w.other, "hurtTime", V::I(time));
                tick += 1;
                java.set(w.me, "tickCount", V::I(tick));
                assert!(sample(&mut reader, &w).is_some());
                let body = reader.take_bodies()[1].1;
                assert_eq!(body.smashed, kind == "mace_smash", "{kind}");
                body.hurt_by
            };
            for (kind, by, with, said) in [
                ("player", w.me, w.me, HurtBy::Melee(7)),
                ("mace_smash", w.me, w.me, HurtBy::Melee(7)),
                ("spear", w.me, w.me, HurtBy::Melee(7)),
                ("player", zombie, zombie, HurtBy::Melee(99)),
                ("arrow", w.me, zombie, HurtBy::NoMelee),
                ("thorns", w.me, w.me, HurtBy::NoMelee),
                ("fall", Obj::NULL, Obj::NULL, HurtBy::NoMelee),
                // Hit by somebody whom the game does not have.
                ("player", Obj::NULL, Obj::NULL, HurtBy::NoMelee),
                // What an older server's hits become on their way.
                ("generic", Obj::NULL, Obj::NULL, HurtBy::Unsaid),
            ] {
                assert_eq!(hurt(9, kind, by, with), said, "{naming:?}: {kind}");
            }
            assert_eq!(hurt(4, "player", w.me, w.me), HurtBy::Unsaid, "{naming:?}: long ago");
            java.set(w.other, "getLastDamageSource", V::L(Obj::NULL));
        }
    });
}
