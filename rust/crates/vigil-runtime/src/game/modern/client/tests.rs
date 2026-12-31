//! The client against a small modern game (`super::super::fake`).

use super::*;
use crate::game::alerts::{ChatMarks, ReportClick, build_alert_json, chat_prefix, clicked_player};
use crate::game::modern::fake::{Fake, GAMES, V, VERSIONS};
use crate::host::RuntimeAlert;
use crate::names::{self, Named, Naming};
use vigil_detection::rules::Game as Version;

struct Game {
    java: Named<Fake>,
    mc: Obj,
    client: Client,
}

/// On Hypixel in a Bed Wars game, the chat open, two lines in it.
fn game(naming: Naming) -> Game {
    names::set(naming);
    let java = Fake::new(naming);
    java.add("net/minecraft/network/chat/Style", &[("static EMPTY", V::Z(true))]);
    let address = V::L(java.text("mc.hypixel.net"));
    let server = java.add("net/minecraft/client/multiplayer/ServerData", &[("ip", address)]);

    let line = |owner: &str, value: i32| {
        java.add(
            "net/minecraft/world/scores/PlayerScoreEntry",
            &[("owner", V::L(java.text(owner))), ("value", V::I(value))],
        )
    };
    // As a server sends it: the words in a team's prefix and suffix, around an owner that shows nothing.
    let mut scores: Vec<Obj> = (1..=17).map(|n| line(&format!("\u{a7}{n}"), n)).collect();
    scores.push(line("#hidden", 99));
    java.set(scores[16], "display", V::L(java.component("\u{a7}eTime Left: 12:00")));
    let shown = java.add(
        "net/minecraft/world/scores/Objective",
        &[("getDisplayName", V::L(java.component("\u{a7}e\u{a7}lBED WARS")))],
    );
    let team = java.add(
        "net/minecraft/world/scores/PlayerTeam",
        &[
            ("getPlayerPrefix", V::L(java.component("\u{a7}cR \u{a7}fRe"))),
            ("getPlayerSuffix", V::L(java.component("d: \u{a7}a3"))),
        ],
    );
    let sidebar = java.add("java/lang/String", &[("static SIDEBAR", V::Z(true))]);
    let board = java.add(
        "net/minecraft/world/scores/Scoreboard",
        &[
            (&format!("getDisplayObjective {}", sidebar.0), V::L(shown)),
            (&format!("listPlayerScores {}", shown.0), V::L(java.list(&scores))),
            ("team of \u{a7}5", V::L(team)),
        ],
    );
    let connection = java.add("net/minecraft/client/multiplayer/ClientPacketListener", &[("scoreboard", V::L(board))]);
    let commands = java.add(
        "com/mojang/brigadier/CommandDispatcher",
        &[("getRoot", V::L(java.add("com/mojang/brigadier/tree/RootCommandNode", &[])))],
    );
    // Since 26.4 they are in a box.
    if naming.game() >= Version::V26_4 {
        let commands = java.add("net/minecraft/commands/SuggestionBox", &[("dispatcher", V::L(commands))]);
        java.set(connection, "commandSuggestions", V::L(commands));
    } else {
        java.set(connection, "getCommands", V::L(commands));
    }
    let message = |text: &str| java.add("net/minecraft/client/GuiMessage", &[("content", V::L(java.component(text)))]);
    let messages = java.list(&[message("Quill: gg"), message("\u{a7}aWelcome")]);
    let chat = java.add("net/minecraft/client/gui/components/ChatComponent", &[("allMessages", V::L(messages))]);
    // Since 26.2 the chat is the HUD's, and the open screen the interface's.
    let gui = java.add("net/minecraft/client/gui/Gui", &[("getChat", V::L(chat))]);
    if naming.game() >= Version::V26_2 {
        java.set(gui, "hud", V::L(java.add("net/minecraft/client/gui/Hud", &[("getChat", V::L(chat))])));
    }
    let field =
        java.add("net/minecraft/client/gui/components/EditBox", &[("getValue", V::L(java.text("/vigil \u{e9}")))]);
    let screen = java.add("net/minecraft/client/gui/screens/ChatScreen", &[("input", V::L(field))]);
    java.set(gui, "screen", V::L(screen));
    let sounds = java.add("net/minecraft/client/sounds/SoundManager", &[]);
    let limit = java.add("com/mojang/blaze3d/platform/FramerateLimitTracker", &[]);
    let me = java.add("net/minecraft/client/player/LocalPlayer", &[]);
    let mc = java.add(
        "net/minecraft/client/Minecraft",
        &[
            ("player", V::L(me)),
            ("gui", V::L(gui)),
            ("screen", V::L(screen)),
            ("getConnection", V::L(connection)),
            ("getCurrentServer", V::L(server)),
            ("getSoundManager", V::L(sounds)),
            ("getFramerateLimitTracker", V::L(limit)),
        ],
    );
    let java = Named(java);
    let client = Client::look_up(&java, |env, name| {
        let class = env.find_class(name);
        if jni_failed(env) { Obj::NULL } else { class }
    });
    Game { java, mc, client }
}

/// The names in use are the process's: these tests run one after another, and leave Vigil's own.
fn alone(test: impl FnOnce()) {
    let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    test();
    names::set(Naming::Readable);
}

fn alert(click_to_report: bool) -> Vec<u8> {
    let alert = RuntimeAlert {
        seq: 1,
        player_key: b"quill".to_vec(),
        name: b"Quill".to_vec(),
        check: 0,
        check_name: b"Reach".to_vec(),
        confidence: 91.0,
        reasons: vec![b"4.2 blocks".to_vec(), b"twice".to_vec()],
        confirmed: false,
        watched: true,
    };
    build_alert_json(
        &alert,
        click_to_report.then_some(ReportClick { line: b"/wdr Quill", text: b"/wdr Quill   " }),
        &ChatMarks { glyph: "!", confirmed: false, watched: true },
    )
}

#[test]
fn what_vigil_asks_is_the_same_under_all_names() {
    alone(|| {
        for naming in GAMES {
            let g = game(naming);
            let (java, mc, client) = (&g.java, g.mc, g.client);
            assert_eq!(client.server_host(java, mc), Some(b"mc.hypixel.net".to_vec()), "{naming:?}");

            // The fifteen highest from the bottom up, without their codes.
            let (title, lines) = client.sidebar(java, mc).unwrap();
            let lines: Vec<String> = lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect();
            assert_eq!((title.as_slice(), lines.len()), (&b"BED WARS"[..], 15), "{lines:?}");
            assert_eq!((lines[2].as_str(), lines[14].as_str()), ("R Red: 3", "Time Left: 12:00"));

            let ids = client.chat_ids();
            let list = java.get_object_field(client.chat(java, mc), ids.lines);
            assert_eq!(java.call_int_method(list, ids.size, &[]), 2);
            let newest = java.call_object_method(list, ids.get, &[Arg::I(0)]);
            let words = java.call_object_method(java.call_object_method(newest, ids.component, &[]), ids.text, &[]);
            assert_eq!(text(java, words), b"Quill: gg");

            let screen = client.screen(java, mc);
            assert!(client.is_chat(java, screen) && !client.set_screen(java, mc).1.is_null());
            assert_eq!(client.typed(java, screen), "/vigil \u{e9}".as_bytes());
            let other = java.0.add("net/minecraft/client/gui/screens/Screen", &[]);
            assert!(!client.is_chat(java, other));
            // Its menu opens over these, and not where somebody types, or over a chest.
            for name in ["TitleScreen", "PauseScreen", "options/OptionsScreen", "multiplayer/JoinMultiplayerScreen"] {
                let menu = java.0.add(&format!("net/minecraft/client/gui/screens/{name}"), &[]);
                assert!(client.lets_vigil_open(java, menu), "{naming:?}: {name}");
            }
            let chest = java.0.add("net/minecraft/client/gui/screens/inventory/ContainerScreen", &[]);
            assert!(![screen, other, chest].into_iter().any(|s| client.lets_vigil_open(java, s)));

            java.0.set(mc, "player", V::L(Obj::NULL));
            assert_eq!(client.sidebar(java, mc), None, "no player");
            client.release(java);
            assert_eq!(java.0.kept.get(), 0, "{naming:?}: references that nobody gives back");
        }
    });
}

#[test]
fn what_vigil_tells_is_the_same_under_all_names() {
    alone(|| {
        for naming in GAMES {
            let g = game(naming);
            let (java, mc, client) = (&g.java, g.mc, g.client);
            let told = || java.0.told.borrow_mut().drain(..).collect::<Vec<_>>();
            let texts = || told().into_iter().map(|(what, o)| (what, java.0.text_of(o))).collect::<Vec<_>>();
            let of = |what: &str, t: &str| (what.to_owned(), t.to_owned());

            assert!(client.send(java, mc, b"/who") && client.send(java, mc, "gg \u{e9}".as_bytes()));
            client.add_to_sent(java, mc, b"/vigil Quill");
            let sent = [of("sendCommand", "who"), of("sendChat", "gg \u{e9}"), of("addRecentChat", "/vigil Quill")];
            assert_eq!(texts(), sent, "{naming:?}");

            // Among the commands that the chat suggests, once for each list of the server's.
            client.offer_command(java, mc);
            let offered = ["help", "reset", "search", "status", "<player>"].map(|part| of("then", part));
            assert_eq!(texts(), [&offered[..], &[of("register", "vigil")]].concat(), "{naming:?}");
            client.offer_command(java, mc);
            assert_eq!(told(), []);

            client.somebody_is_there(java, mc);
            let heard = told();
            assert_eq!((heard.len(), heard[0].0.as_str()), (1, "onInputReceived"), "{naming:?}");

            assert!(client.print(java, mc, &[&chat_prefix()[..], b"Active."].concat()));
            let line = told();
            assert_eq!((line.len(), line[0].0.as_str()), (1, "addMessage"));
            let words = |component| java.0.text_of(java.0.of(component, "getString"));
            assert_eq!(words(line[0].1), "\u{a7}8[\u{a7}9Vigil\u{a7}8] \u{a7}rActive.");

            for (report, class, value) in [
                (true, "net/minecraft/network/chat/ClickEvent$SuggestCommand", "/wdr Quill   "),
                (false, "net/minecraft/network/chat/ClickEvent$SuggestCommand", "/vigil Quill  "),
            ] {
                assert!(client.print_alert(java, mc, &alert(report)));
                let line = told()[0].1;
                let shown = "\u{a7}8[\u{a7}9Vigil\u{a7}8] \u{a7}b\u{25ce} \u{a7}c! \u{a7}fQuill\u{a7}8 \u{b7} \u{a7}7Reach \u{a7}c91%";
                assert_eq!(words(line), shown, "{naming:?}");
                let style = java.0.of(line, "style");
                let click = java.0.of(style, "click");
                assert_eq!((java.0.class_of(click).as_str(), &*java.0.text_of(java.0.of(click, "of"))), (class, value));
                assert_eq!(clicked_player(value.as_bytes()).is_some(), !report);
                let hover = words(java.0.of(java.0.of(style, "hover"), "of"));
                assert!(hover.starts_with("\u{a7}9\u{a7}lReach\u{a7}c  91% confidence\n"), "{hover}");
                assert!(hover.contains("\u{a7}f\n\u{2022} 4.2 blocks\n\u{a7}7\u{2022} twice\n"), "{hover}");
            }
            assert!(!client.print_alert(java, mc, b"no JSON"));

            for sound in GameSound::ALL {
                client.play_sound(java, mc, GameNote { sound, pitch: 1.6, volume: 0.25 });
                let played = told();
                assert_eq!((played.len(), played[0].0.as_str()), (1, "play"), "{naming:?}: {sound:?}");
            }
            client.release(java);
            assert_eq!(java.0.kept.get(), 0, "{naming:?}");
        }
    });
}

/// Whatever throws: no call with the exception pending (the stand-in checks), nothing kept.
#[test]
fn every_call_may_throw() {
    alone(|| {
        let members: Vec<&'static str> = ASKED
            .iter()
            .flat_map(|(_, m)| m.iter())
            .filter(|m| matches!(m.0, "method" | "static_method"))
            .map(|m| m.1.to_str().unwrap())
            .collect();
        assert!(members.len() > 30);
        for (throws, naming) in members.iter().flat_map(|m| VERSIONS.map(|v| (*m, v))) {
            let g = game(naming);
            let (java, mc, client) = (&g.java, g.mc, g.client);
            java.0.throws.borrow_mut().push(throws);
            client.server_host(java, mc);
            client.sidebar(java, mc);
            client.send(java, mc, b"/who");
            client.send(java, mc, b"gg");
            client.add_to_sent(java, mc, b"gg");
            client.offer_command(java, mc);
            let printed = client.print(java, mc, b"gg");
            assert_eq!(printed, !["getChat", "literal", "addMessage"].contains(&throws), "{throws}");
            let alerted = client.print_alert(java, mc, &alert(true));
            let parts = ["setStyle", "withClickEvent", "withHoverEvent", "<init>"];
            assert_eq!(alerted, printed && !parts.contains(&throws), "{throws}");
            for sound in [GameSound::Pling, GameSound::Orb] {
                client.play_sound(java, mc, GameNote { sound, pitch: 1.6, volume: 0.25 });
            }
            client.typed(java, client.screen(java, mc));
            assert!(!java.exception_check(), "{throws}");
            client.release(java);
            assert_eq!(java.0.kept.get(), 0, "{throws}");
        }
    });
}
