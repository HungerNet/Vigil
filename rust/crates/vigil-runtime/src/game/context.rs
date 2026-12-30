//! Where the player is (lobby, pre-game, in a game, a replay), read from the
//! sidebar scoreboard every 500 ms.

use super::class_finder::find_class;
use super::jvm::jstring_to_utf8;
use super::mc::{modern, resolve_field_flex};
use super::minecraft_util::{lower_ascii, strip_minecraft_formatting, trim};
use crate::log;
use vigil_detection::body::{Body, HurtBy};
use vigil_detection::matchtracker::matches_game_end;
use vigil_detection::roster::uuid_version_of;
use vigil_detection::types::game_context_name;
use vigil_formats::trace::{GameContext, WorldFrame};
use vigil_jni::jni::{Arg, Jni, Mid, Obj, jni_failed};

fn find(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// `ContextDetector`.
#[derive(Debug, Default)]
pub struct ContextDetector {
    context: GameContext,
    detail: Vec<u8>,
    mode: Vec<u8>,
    last_poll_ms: f64,
    /// The sidebar read last was another world's.
    left: bool,
    /// What is known of a match on a server whose sidebar Vigil does not know.
    fight: Fight,
    /// Until then (ms) hits belong to the match that has just ended.
    over_until: f64,
    /// Where the player was in the frame before.
    stood: Option<[f64; 3]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Fight {
    /// Nothing: the sidebar's word counts.
    #[default]
    None,
    /// Somebody has hit somebody, which nobody can in a lobby, or the server said that the match has started.
    On,
    /// It has ended, and the world is still the same: some servers have their lobby and all arenas in one.
    Over,
}

/// The last hits of a match are still seen for so long (ms).
const LAST_HITS: f64 = 5_000.0;
/// Nobody gets so far (blocks) between two frames, but by being sent to another arena or the lobby.
const SENT_AWAY: f64 = 200.0;

/// The words of a server (Minemen Club) at the start of a match. (A player's line has their name before it.)
fn says_start(line: &[u8]) -> bool {
    trim(line) == b"Match started!"
}

fn says_end(line: &[u8]) -> bool {
    trim(line).starts_with(b"Match Results") || matches_game_end(line)
}

/// Whether a player has just hit another one, as the server told it with the hit, or as it looks where it does not say. Those whom a server's
/// own software plays (their numbers say so: UUIDs of version 2) do not count.
fn somebody_fights(frame: &WorldFrame, bodies: &[(i32, Body)]) -> bool {
    let person = |id: i32| frame.players.iter().find(|p| p.entity_id == id && uuid_version_of(&p.uuid) != 2);
    bodies.iter().any(|(id, body)| {
        let Some(hurt) = person(*id).filter(|p| p.hurt_time > 0) else { return false };
        match body.hurt_by {
            HurtBy::Melee(by) => by != *id && person(by).is_some(),
            HurtBy::NoMelee => false,
            HurtBy::Unsaid => {
                hurt.hurt_time >= 8
                    && frame.players.iter().any(|p| {
                        let away: f64 = (0..3).map(|i| (p.pos[i] - hurt.pos[i]).powi(2)).sum();
                        p.entity_id != *id && person(p.entity_id).is_some() && p.swing_in_progress && away < 16.0
                    })
            }
        }
    })
}

impl ContextDetector {
    /// What the detection is told: the context and its detail (e.g. "BED WARS"), unknown from a world change until the
    /// new world's sidebar is read. The old world's "in game" would start, and count, a match with each change.
    pub fn of_this_world(&self) -> (GameContext, &[u8]) {
        if self.left { (GameContext::Unknown, b"") } else { (self.context, &self.detail) }
    }
    /// The same on a server whose sidebar may say anything. There a match, for the checks, goes from the server's word or the first hit between
    /// two players to the server's word, to where the player is sent far away, or to the change of the world.
    pub fn anywhere(&mut self, frame: &WorldFrame, bodies: &[(i32, Body)]) -> (GameContext, &[u8]) {
        let before = self.fight;
        let stands = frame.players.iter().find(|p| p.is_local).map(|p| p.pos);
        let far = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[2] - b[2]) > SENT_AWAY;
        if before == Fight::On && self.stood.zip(stands).is_some_and(|(a, b)| far(a, b)) {
            self.end_fight(frame.time_ms, b"context: sent away from the fight");
        }
        self.stood = stands.or(self.stood);
        if self.fight != Fight::On && frame.time_ms >= self.over_until && somebody_fights(frame, bodies) {
            self.fight = Fight::On;
            log::write(b"runtime", b"context: a fight between players");
        }
        let mut now = self.fight;
        for line in &frame.chat {
            if says_start(line) {
                // (One that goes on already ends for a frame: this is another match.)
                now = if before == Fight::On { Fight::Over } else { Fight::On };
                self.fight = Fight::On;
                log::write(b"runtime", b"context: the server says that a match has started");
            } else if self.fight == Fight::On && says_end(line) {
                // (In this frame it is still on: the detection reads the same line.)
                now = Fight::On;
                self.end_fight(frame.time_ms, b"context: the server says that the match is over");
            }
        }
        match (self.of_this_world(), now) {
            ((GameContext::Unknown | GameContext::Lobby, detail), Fight::On) => (GameContext::InGame, detail),
            // (Unknown would leave the detection in the match.)
            ((GameContext::Unknown, detail), Fight::Over) => (GameContext::Lobby, detail),
            (known, _) => known,
        }
    }
    fn end_fight(&mut self, now_ms: f64, why: &[u8]) {
        self.fight = Fight::Over;
        self.over_until = now_ms + LAST_HITS;
        log::write(b"runtime", why);
    }
    /// The same on an SMP. It has no lobby and no match: whoever is in its world is in the game.
    pub fn of_an_smp(&self) -> (GameContext, &[u8]) {
        if self.left { (GameContext::Unknown, b"") } else { (GameContext::InGame, b"SMP") }
    }
    pub fn world_changed(&mut self) {
        self.fight = Fight::None;
        self.over_until = 0.0;
        self.stood = None;
        self.left = true;
    }
    /// Whether the sidebar is to be read now.
    fn due(&mut self, now_ms: f64) -> bool {
        if now_ms - self.last_poll_ms < 500.0 {
            return false;
        }
        self.last_poll_ms = now_ms;
        self.left = false;
        true
    }
    pub fn mode(&self) -> &[u8] {
        &self.mode
    }
    pub fn bedwars_pregame(&self) -> bool {
        self.context == GameContext::Pregame && find(&self.detail, b"BED WARS")
    }

    /// `classify`: the context from the sidebar's lower-case title and lines; `detail` is the title.
    pub fn classify(title_lower: &[u8], lines: &[u8], detail: &mut Vec<u8>) -> GameContext {
        detail.clear();
        if find(title_lower, b"atlas") {
            *detail = b"Atlas".to_vec();
            return GameContext::Replay;
        }
        if find(title_lower, b"replay") {
            *detail = b"Replay".to_vec();
            return GameContext::Replay;
        }
        let has = |s: &[u8]| find(lines, s);
        let lobby = has(b"tokens") || has(b"lobby:") || has(b" lobby") || lines.starts_with(b"lobby");
        let in_game = !lobby
            && (has(b"red:") || has(b" red ") || has(b"time left:") || has(b"players left:") || has(b"opponent:"));
        let pregame =
            !lobby && !in_game && (has(b"mode") || has(b"starting in") || has(b"players:") || has(b"waiting"));
        *detail = trim(&title_lower.to_ascii_uppercase()).to_vec();
        if in_game {
            GameContext::InGame
        } else if pregame {
            GameContext::Pregame
        } else if lobby {
            GameContext::Lobby
        } else {
            GameContext::Unknown
        }
    }

    pub fn poll(&mut self, env: &dyn Jni, mc: Obj, now_ms: f64) {
        if !self.due(now_ms) || mc.is_null() {
            return;
        }
        let read = match modern(env) {
            Some(game) => game.sidebar(env, mc).map(|(title, lines)| {
                (title, lines.iter().flat_map(|l| [lower_ascii(l), b"\n".to_vec()].concat()).collect())
            }),
            None => read_sidebar(env, mc),
        };
        let Some((title, lines)) = read else {
            self.context = GameContext::Unknown;
            self.detail.clear();
            return;
        };
        self.mode.clear();
        for line in lines.split(|&c| c == b'\n') {
            let line = trim(line);
            if let Some(rest) = line.strip_prefix(b"mode:") {
                self.mode = trim(rest).to_vec();
                break;
            }
        }
        let before = self.context;
        if title.is_empty() && lines.is_empty() {
            self.context = GameContext::Unknown;
            self.detail.clear();
        } else {
            self.context = Self::classify(&lower_ascii(&title), &lines, &mut self.detail);
        }
        if self.context != before {
            let mut m = format!("context: {} (", game_context_name(self.context)).into_bytes();
            m.extend_from_slice(&self.detail);
            m.push(b')');
            log::write(b"runtime", &m);
        }
    }
}

/// The sidebar's title, and its lines in lower case, each with a line's end; both empty without a sidebar. None: no player.
fn read_sidebar(env: &dyn Jni, mc: Obj) -> Option<(Vec<u8>, Vec<u8>)> {
    let mc_class = env.get_object_class(mc);
    let fid_self = resolve_field_flex(
        env,
        mc_class,
        Some(c"thePlayer"),
        Some(c"h"),
        &[c"Lnet/minecraft/client/entity/EntityPlayerSP;"],
    );
    env.delete_local_ref(mc_class);
    let me = if fid_self.is_null() { Obj::NULL } else { env.get_object_field(mc, fid_self) };
    if me.is_null() || jni_failed(env) {
        return None;
    }
    let mut title = Vec::new();
    let mut lines = Vec::new();
    let self_class = env.get_object_class(me);
    let mid_scoreboard =
        env.get_method_id(self_class, c"getWorldScoreboard", c"()Lnet/minecraft/scoreboard/Scoreboard;");
    let mut sb = if !mid_scoreboard.is_null() && !jni_failed(env) {
        env.call_object_method(me, mid_scoreboard, &[])
    } else {
        Obj::NULL
    };
    if jni_failed(env) {
        sb = Obj::NULL;
    }
    if !sb.is_null() {
        let sb_class = env.get_object_class(sb);
        let mid_slot =
            env.get_method_id(sb_class, c"getObjectiveInDisplaySlot", c"(I)Lnet/minecraft/scoreboard/ScoreObjective;");
        let mid_sorted = env.get_method_id(
            sb_class,
            c"getSortedScores",
            c"(Lnet/minecraft/scoreboard/ScoreObjective;)Ljava/util/Collection;",
        );
        let mid_team = env.get_method_id(
            sb_class,
            c"getPlayersTeam",
            c"(Ljava/lang/String;)Lnet/minecraft/scoreboard/ScorePlayerTeam;",
        );
        jni_failed(env);
        let mut objective =
            if mid_slot.is_null() { Obj::NULL } else { env.call_object_method(sb, mid_slot, &[Arg::I(1)]) };
        if jni_failed(env) {
            objective = Obj::NULL;
        }
        if !objective.is_null() {
            let obj_class = env.get_object_class(objective);
            let mid_name = env.get_method_id(obj_class, c"getDisplayName", c"()Ljava/lang/String;");
            if !mid_name.is_null() && !jni_failed(env) {
                let jt = env.call_object_method(objective, mid_name, &[]);
                if !jt.is_null() && !jni_failed(env) {
                    title = strip_minecraft_formatting(&jstring_to_utf8(env, jt));
                }
                if !jt.is_null() {
                    env.delete_local_ref(jt);
                }
            }
            env.delete_local_ref(obj_class);
            let team_class = find_class(env, c"net/minecraft/scoreboard/ScorePlayerTeam");
            let mid_format = if team_class.is_null() {
                Mid::default()
            } else {
                env.get_static_method_id(
                    team_class,
                    c"formatPlayerName",
                    c"(Lnet/minecraft/scoreboard/Team;Ljava/lang/String;)Ljava/lang/String;",
                )
            };
            jni_failed(env);
            let mut scores = if mid_sorted.is_null() {
                Obj::NULL
            } else {
                env.call_object_method(sb, mid_sorted, &[Arg::L(objective)])
            };
            if jni_failed(env) {
                scores = Obj::NULL;
            }
            if !scores.is_null() {
                let coll = env.get_object_class(scores);
                let to_array = env.get_method_id(coll, c"toArray", c"()[Ljava/lang/Object;");
                let mut arr = if !to_array.is_null() && !jni_failed(env) {
                    env.call_object_method(scores, to_array, &[])
                } else {
                    Obj::NULL
                };
                if jni_failed(env) {
                    arr = Obj::NULL;
                }
                if !arr.is_null() {
                    let n = env.get_array_length(arr);
                    for i in 0..n.min(16) {
                        let score = env.get_object_array_element(arr, i);
                        if score.is_null() {
                            continue;
                        }
                        let sc = env.get_object_class(score);
                        let mid_player = env.get_method_id(sc, c"getPlayerName", c"()Ljava/lang/String;");
                        if !mid_player.is_null() && !jni_failed(env) {
                            let jp = env.call_object_method(score, mid_player, &[]);
                            if !jp.is_null() && !jni_failed(env) {
                                let mut line = jstring_to_utf8(env, jp);
                                if !mid_team.is_null() && !mid_format.is_null() {
                                    let mut team = env.call_object_method(sb, mid_team, &[Arg::L(jp)]);
                                    if jni_failed(env) {
                                        team = Obj::NULL;
                                    }
                                    let jf = env.call_static_object_method(
                                        team_class,
                                        mid_format,
                                        &[Arg::L(team), Arg::L(jp)],
                                    );
                                    if !jf.is_null() && !jni_failed(env) {
                                        line = jstring_to_utf8(env, jf);
                                    } else {
                                        jni_failed(env);
                                    }
                                    if !jf.is_null() {
                                        env.delete_local_ref(jf);
                                    }
                                    if !team.is_null() {
                                        env.delete_local_ref(team);
                                    }
                                }
                                lines.extend_from_slice(&lower_ascii(&strip_minecraft_formatting(&line)));
                                lines.push(b'\n');
                            }
                            if !jp.is_null() {
                                env.delete_local_ref(jp);
                            }
                        }
                        env.delete_local_ref(sc);
                        env.delete_local_ref(score);
                    }
                    env.delete_local_ref(arr);
                }
                env.delete_local_ref(coll);
                env.delete_local_ref(scores);
            }
            if !team_class.is_null() {
                env.delete_local_ref(team_class);
            }
            env.delete_local_ref(objective);
        }
        env.delete_local_ref(sb_class);
        env.delete_local_ref(sb);
    }
    env.delete_local_ref(self_class);
    env.delete_local_ref(me);
    Some((title, lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vigil_formats::trace::PlayerFrame;

    #[test]
    fn a_fight_says_where_checks_make_sense() {
        let person = |id: i32, x: f64, uuid: &str| PlayerFrame {
            entity_id: id,
            uuid: uuid.into(),
            pos: [x, 64.0, 0.0],
            hurt_time: 0,
            ..PlayerFrame::default()
        };
        const PERSON: &str = "00000000-0000-4000-8000-000000000001";
        const NPC: &str = "00000000-0000-2000-8000-000000000002";
        // Who is hurt, and what the server says about it; `other` stands beside them.
        let after = |hurt_by: HurtBy, hurt: i32, other: &str, swings: bool, context: GameContext| {
            let mut d = ContextDetector { context, detail: b"FACTIONS".to_vec(), ..ContextDetector::default() };
            let mut frame =
                WorldFrame { players: vec![person(1, 0.0, PERSON), person(2, 2.0, other)], ..WorldFrame::default() };
            frame.players[0].hurt_time = hurt;
            frame.players[1].swing_in_progress = swings;
            let bodies: Vec<_> = frame
                .players
                .iter()
                .map(|p| (p.entity_id, vigil_detection::body::of_1_8_9(p)))
                .map(|(id, body)| (id, if id == 1 { Body { hurt_by, ..body } } else { body }))
                .collect();
            let first = d.anywhere(&frame, &bodies).0;
            // It stays so while nobody fights, up to the next world.
            frame.players[0].hurt_time = 0;
            assert_eq!(d.anywhere(&frame, &[]), (first, &b"FACTIONS"[..]));
            d.world_changed();
            assert_ne!(d.anywhere(&frame, &[]).0, GameContext::InGame);
            first
        };
        use GameContext::{InGame, Lobby, Pregame, Unknown};
        assert_eq!(after(HurtBy::Melee(2), 9, PERSON, false, Unknown), InGame);
        assert_eq!(after(HurtBy::Melee(2), 9, PERSON, false, Lobby), InGame, "its sidebar speaks of tokens, say");
        assert_eq!(after(HurtBy::Melee(2), 9, PERSON, false, Pregame), Pregame);
        assert_eq!(after(HurtBy::Unsaid, 9, PERSON, true, Unknown), InGame, "a server that is a 1.8");
        // A fall, a mob, a server's own figure, somebody who only waves.
        assert_eq!(after(HurtBy::NoMelee, 9, PERSON, true, Unknown), Unknown);
        assert_eq!(after(HurtBy::Melee(77), 9, PERSON, true, Unknown), Unknown);
        assert_eq!(after(HurtBy::Melee(2), 9, NPC, false, Unknown), Unknown);
        assert_eq!(after(HurtBy::Unsaid, 9, PERSON, false, Unknown), Unknown);
        assert_eq!(after(HurtBy::Unsaid, 0, PERSON, true, Unknown), Unknown);
    }

    /// Minemen Club, as a player recorded it: the lobby and all arenas are in one world, and the server says when a match starts and ends.
    #[test]
    fn matches_in_one_world_are_told_apart() {
        use GameContext::{InGame, Lobby, Unknown};
        let mut d = ContextDetector::default();
        let mut at = |ms: f64, x: f64, hit: bool, line: &str| {
            let person = |id: i32| PlayerFrame {
                entity_id: id,
                uuid: "00000000-0000-4000-8000-000000000001".into(),
                pos: [x, 64.0, 0.0],
                is_local: id == 1,
                hurt_time: if hit { 9 } else { 0 },
                ..PlayerFrame::default()
            };
            let mut frame = WorldFrame { time_ms: ms, players: vec![person(1), person(2)], ..WorldFrame::default() };
            frame.chat.extend((!line.is_empty()).then(|| line.into()));
            let body = Body { hurt_by: HurtBy::Melee(2), ..vigil_detection::body::of_1_8_9(&frame.players[0]) };
            d.anywhere(&frame, &[(1, body)]).0
        };
        assert_eq!(at(0.0, 0.0, false, ""), Unknown);
        assert_eq!(at(1e3, 9e3, false, "Casual Match\n \u{25cf} Map: Coral"), Unknown);
        assert_eq!(at(5e3, 9e3, false, "somebody: Match started!"), Unknown);
        assert_eq!(at(6e3, 9e3, false, "Match started!"), InGame);
        assert_eq!(at(7e3, 9e3, true, ""), InGame);
        let end = "Match Results (Click to view)\n Winners: a, b";
        assert_eq!(at(8e3, 9e3, true, end), InGame, "the detection reads that line, too");
        assert_eq!(at(9e3, 9e3, true, ""), Lobby, "the last hit");
        // The next one two seconds later, without the lobby.
        assert_eq!(at(10e3, 5e3, false, "Match started!"), InGame);
        assert_eq!(at(11e3, 5e3, true, "Match started!"), Lobby, "no end was heard: another one begins");
        assert_eq!(at(12e3, 5e3, false, ""), InGame);
        // A server that says nothing: it sends the player away.
        assert_eq!(at(13e3, 5.05e3, true, ""), InGame, "a pearl");
        assert_eq!(at(14e3, 0.0, true, ""), Lobby);
        assert_eq!(at(30e3, 0.0, true, ""), InGame, "a fight without a word");
    }

    /// By hand, with a recording of a real server: how its matches are told apart. `VIGIL_TRACE` in, `VIGIL_TRACE_OUT` the same with the context.
    #[test]
    #[ignore = "needs a recording"]
    fn a_real_recording_has_its_matches() {
        let read = std::fs::read(std::env::var("VIGIL_TRACE").unwrap()).unwrap();
        let mut out =
            std::fs::File::create(std::env::var("VIGIL_TRACE_OUT").unwrap()).map(std::io::BufWriter::new).unwrap();
        let (mut d, mut tracker, mut began) =
            (ContextDetector::default(), vigil_detection::matchtracker::MatchTracker::default(), None);
        for (n, line) in read.split_inclusive(|&b| b == b'\n').enumerate() {
            if n == 0 {
                std::io::Write::write_all(&mut out, line).unwrap(); // What it is.
                continue;
            }
            let (frame, bodies) = vigil_formats::trace::parse_frame_with(line).unwrap();
            let start = *began.get_or_insert(frame.time_ms);
            let context = d.anywhere(&frame, &bodies).0;
            let u = tracker.on_frame(context, &frame.chat, frame.time_ms);
            if u.match_started || u.match_ended {
                println!("{:7.1} {}", (frame.time_ms - start) / 1e3, if u.match_started { "starts" } else { "ends" });
            }
            let mut json = vigil_formats::json::parse(line).unwrap();
            json.set("c", vigil_formats::json::Value::from(i32::from(context as u8)));
            std::io::Write::write_all(&mut out, &[vigil_formats::json::write(&json, -1), b"\n".to_vec()].concat())
                .unwrap();
        }
        println!("{} matches", tracker.match_count());
    }

    #[test]
    fn an_smp_has_no_lobby() {
        let mut d =
            ContextDetector { context: GameContext::Lobby, detail: b"X".to_vec(), ..ContextDetector::default() };
        assert_eq!(d.of_an_smp(), (GameContext::InGame, &b"SMP"[..]));
        d.world_changed();
        assert_eq!(d.of_an_smp().0, GameContext::Unknown, "until the new world is there");
        assert!(d.due(1000.0));
        assert_eq!(d.of_an_smp().0, GameContext::InGame);
    }

    #[test]
    fn classify_as_cpp() {
        let mut d = Vec::new();
        assert_eq!(ContextDetector::classify(b"bed wars", b"mode: doubles\n", &mut d), GameContext::Pregame);
        assert_eq!(d, b"BED WARS");
        assert_eq!(ContextDetector::classify(b"bed wars", b"red: 3\n", &mut d), GameContext::InGame);
        assert_eq!(ContextDetector::classify(b"x", b"lobby: 2\nred: 1\n", &mut d), GameContext::Lobby);
        assert_eq!(ContextDetector::classify(b"atlas", b"", &mut d), GameContext::Replay);
        assert_eq!(d, b"Atlas");
    }

    /// Two games with a lobby between them, 20 frames a second. Hypixel changes the world up to three times within a
    /// tenth of a second, at any moment between two readings of the sidebar.
    #[test]
    fn a_game_left_is_not_counted_again() {
        use GameContext::{InGame, Lobby};
        use vigil_detection::matchtracker::MatchTracker;
        for shift in 0..10 {
            let (mut detector, mut tracker) = (ContextDetector::default(), MatchTracker::default());
            let changes = [2000, 9000, 9050, 9100, 14_000, 21_000, 21_050, 21_100].map(|t| t + shift * 50);
            let (mut started, mut ended) = (0, 0);
            for now in (1000..26_000).step_by(50) {
                if detector.due(f64::from(now)) {
                    let worlds = changes.iter().filter(|&&t| t <= now).count();
                    detector.context = if matches!(worlds, 1 | 5) { InGame } else { Lobby };
                }
                if changes.contains(&now) {
                    detector.world_changed();
                    tracker.on_world_changed();
                }
                let u = tracker.on_frame(detector.of_this_world().0, &[], f64::from(now));
                started += u32::from(u.match_started);
                ended += u32::from(u.match_ended);
            }
            assert_eq!((started, ended, tracker.match_count()), (2, 2, 2), "shifted by {} ms", shift * 50);
        }
    }
}
