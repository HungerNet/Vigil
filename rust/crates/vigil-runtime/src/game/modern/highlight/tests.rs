use super::super::fake::{Fake, GAMES, V, VERSIONS};
use super::*;
use crate::names::{Named, Naming, set};
use std::f64::consts::FRAC_1_SQRT_2;
use vigil_detection::rules::Game;

/// Straight ahead (towards −z) at a right angle in both directions.
const AHEAD: Lens = Lens {
    rows: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0]],
    turn: [0.0, 0.0, 0.0, 1.0],
    eye: [0.0; 3],
};

fn style() -> HighlightStyle {
    HighlightStyle {
        rgb: 0xFF_8800,
        ring_rgb: 0xFF_0000,
        fill_alpha: 0.1,
        marker: true,
        tier: 2,
        confidence: 80.0,
        ..HighlightStyle::default()
    }
}

fn near(a: f32, b: f64) -> bool {
    (f64::from(a) - b).abs() < 1e-5
}

#[test]
fn a_box_is_drawn_where_its_player_stands() {
    let m = mark(&AHEAD, [0.0, -1.0, -10.0], 1.0, 2.0, &style(), 2.0).expect("in sight");
    assert_eq!((m.edges.len(), m.outline.len()), (12, 4));
    // The near side, 9.5 away, is the larger one.
    let reach = 0.5 / 9.5;
    for (k, half) in [(0, reach / 2.0), (1, reach)] {
        let of: Vec<f32> = m.outline.iter().map(|p| p[k]).collect();
        let (low, high) = (of.iter().copied().fold(1.0, f32::min), of.iter().copied().fold(0.0, f32::max));
        assert!(near(low, 0.5 - half) && near(high, 0.5 + half), "{low} to {high}");
    }
    let [x, y, unit] = m.marker.expect("above the head");
    assert!(near(x, 0.5) && near(y, 0.5 - 0.5 * 1.55 / 10.0) && near(unit, 0.025 / 20.0), "{x} {y} {unit}");

    // The same place for a camera that turned to the right, looks east and stands elsewhere.
    let east = Lens { turn: [0.0, -FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2], eye: [5.0, 1.0, 7.0], ..AHEAD };
    let same = mark(&east, [15.0, 0.0, 7.0], 1.0, 2.0, &style(), 2.0).expect("in sight");
    assert!(same.marker.unwrap().iter().zip([x, y, unit]).all(|(a, b)| near(*a, f64::from(b))), "{same:?}");
}

#[test]
fn what_is_behind_the_eye_is_not_drawn() {
    let at = |z: f64| mark(&AHEAD, [0.0, -1.0, z], 1.0, 2.0, &style(), 2.0);
    assert_eq!(at(10.0), None);
    // The eye is inside: the edges in front of it, none of them longer than twice the screen, and no filling.
    let inside = at(0.0).expect("partly in sight");
    assert!(!inside.edges.is_empty() && inside.edges.len() < 12 && inside.outline.is_empty(), "{inside:?}");
    assert!(inside.edges.as_flattened().iter().all(|v| (-0.6..=1.6).contains(v)), "{inside:?}");
    assert_eq!(inside.marker, None);
    // Far to the side: not on the screen.
    assert_eq!(mark(&AHEAD, [90.0, 0.0, -10.0], 1.0, 2.0, &style(), 2.0), None);
    // Without a tier and unconfirmed there is a box and no marker.
    let plain = mark(&AHEAD, [0.0, 0.0, -5.0], 1.0, 2.0, &HighlightStyle { tier: 0, ..style() }, 2.0);
    assert_eq!(plain.unwrap().marker, None);
}

/// A game that shows a player ten blocks ahead.
struct Shown {
    java: Named<Fake>,
    mc: Obj,
    gui: Obj,
    player: Obj,
    other: Obj,
    level: Obj,
}

fn shown(naming: Naming) -> Shown {
    set(naming);
    let f = Fake::new(naming);
    let rows = |rows: [[f64; 4]; 4]| {
        let names: Vec<String> = (0..16).map(|k| format!("m{}{}", k % 4, k / 4)).collect();
        let values: Vec<(&str, V)> =
            names.iter().zip(rows.as_flattened()).map(|(n, v)| (n.as_str(), V::F(*v as f32))).collect();
        f.add("org/joml/Matrix4f", &values)
    };
    let whole = rows([AHEAD.rows[0], AHEAD.rows[1], [0.0; 4], AHEAD.rows[2]]);
    let projection = f.add("org/joml/Matrix4f", &[("mul", V::L(whole))]);
    let numbers = ["x", "y", "z", "w"].map(|n| (n, V::F(if n == "w" { 1.0 } else { 0.0 })));
    let turn = f.add("org/joml/Quaternionf", &numbers);
    let camera =
        f.add("net/minecraft/client/Camera", &[("position", V::L(f.vec3([0.0; 3]))), ("rotation", V::L(turn))]);
    let mut asked = vec![("getMainCamera", V::L(camera))];
    if naming.game() < Game::V26_1_2 {
        asked.extend([("getFov", V::F(90.0)), ("getProjectionMatrix", V::L(projection))]);
    } else {
        let state = "net/minecraft/client/renderer/state";
        let kept = f.add(&format!("{state}/level/CameraRenderState"), &[("projectionMatrix", V::L(projection))]);
        let level = f.add(&format!("{state}/level/LevelRenderState"), &[("cameraRenderState", V::L(kept))]);
        let frame = f.add(&format!("{state}/GameRenderState"), &[("levelRenderState", V::L(level))]);
        asked.push(("getGameRenderState", V::L(frame)));
    }
    let renderer = f.add("net/minecraft/client/renderer/GameRenderer", &asked);
    let on = f.add("java/lang/Boolean", &[("booleanValue", V::Z(true))]);
    let bobbing = f.add("net/minecraft/client/OptionInstance", &[("get", V::L(on))]);
    let options = f.add("net/minecraft/client/Options", &[("bobView", V::L(bobbing))]);
    let delta = f.add("net/minecraft/client/DeltaTracker", &[("getGameTimeDeltaPartialTick", V::F(0.5))]);
    let player = f.add("net/minecraft/client/player/LocalPlayer", &[("hasLineOfSight", V::Z(true))]);
    let at = f.vec3([0.0, -1.0, -10.0]);
    let size = [("getBbWidth", V::F(1.0)), ("getBbHeight", V::F(2.0))];
    let other = f.add("net/minecraft/client/player/RemotePlayer", &[&[("getPosition", V::L(at))][..], &size].concat());
    let level = f.add("net/minecraft/client/multiplayer/ClientLevel", &[("getEntity", V::L(other))]);
    let gui = f.add("net/minecraft/client/gui/Gui", &[]);
    let mc = f.add(
        "net/minecraft/client/Minecraft",
        &[
            ("gui", V::L(gui)),
            ("player", V::L(player)),
            ("level", V::L(level)),
            ("options", V::L(options)),
            ("gameRenderer", V::L(renderer)),
            ("getDeltaTracker", V::L(delta)),
        ],
    );
    Shown { java: Named(f), mc, gui, player, other, level }
}

fn found(game: &Shown) -> Vec<Marked> {
    let find: Find = |env, name| env.find_class(name);
    let all = Highlight::default().marked(&game.java, game.mc, find, &[(7, style())], 2.0);
    assert!(!game.java.0.exception_check(), "an exception is left");
    all
}

#[test]
fn a_suspect_in_sight_is_marked_in_every_game() {
    let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for naming in GAMES {
        let game = shown(naming);
        let f = &game.java.0;
        assert_eq!(found(&game), [mark(&AHEAD, [0.0, -1.0, -10.0], 1.0, 2.0, &style(), 2.0).unwrap()], "{naming:?}");
        let told: Vec<String> = f.told.borrow().iter().map(|(name, _)| name.clone()).collect();
        assert_eq!(told, ["bobHurt", "bobView"], "the view as the game moves it");

        // A wall; an invisible one; one who left; an open chest, and the chat.
        f.set(game.player, "hasLineOfSight", V::Z(false));
        assert!(found(&game).is_empty(), "seen through a wall");
        f.set(game.player, "hasLineOfSight", V::Z(true));
        f.set(game.other, "isInvisibleTo", V::Z(true));
        assert!(found(&game).is_empty(), "seen although invisible");
        f.set(game.other, "isInvisibleTo", V::Z(false));
        let shows = if naming.game() >= Game::V26_2 { game.gui } else { game.mc };
        f.set(shows, "screen", V::L(f.add("net/minecraft/client/gui/screens/Screen", &[])));
        assert!(found(&game).is_empty(), "drawn over a screen");
        f.set(shows, "screen", V::L(f.add("net/minecraft/client/gui/screens/ChatScreen", &[])));
        assert_eq!(found(&game).len(), 1);
        f.set(game.level, "getEntity", V::L(Obj::NULL));
        assert!(found(&game).is_empty());
    }
    set(Naming::Readable);
}

#[test]
fn whatever_the_game_refuses_nothing_wrong_is_marked() {
    let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let right = found(&shown(Naming::Vanilla12111));
    let members = ASKED.iter().flat_map(|(_, members)| *members).filter(|m| m.0 == "method");
    for (refused, naming) in members.flat_map(|m| VERSIONS.map(|v| (m.1.to_str().unwrap(), v))) {
        let game = shown(naming);
        game.java.0.throws.borrow_mut().push(refused);
        let now = found(&game);
        assert!(now.is_empty() || now == right, "{refused}: {now:?}");
    }
    set(Naming::Readable);
}
