//! `src/game/context.{h,cpp}`: where the player is (lobby, pre-game, in a game, a replay), read from the
//! sidebar scoreboard every 500 ms.

use super::class_finder::find_class;
use super::jvm::jstring_to_utf8;
use super::mc::resolve_field_flex;
use super::minecraft_util::{lower_ascii, strip_minecraft_formatting, trim};
use crate::log;
use vigil_detection::types::game_context_name;
use vigil_formats::trace::GameContext;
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
}

impl ContextDetector {
    pub fn context(&self) -> GameContext {
        self.context
    }
    /// e.g. "BED WARS".
    pub fn detail(&self) -> &[u8] {
        &self.detail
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
        if now_ms - self.last_poll_ms < 500.0 {
            return;
        }
        self.last_poll_ms = now_ms;
        if mc.is_null() {
            return;
        }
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
            self.context = GameContext::Unknown;
            self.detail.clear();
            return;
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
            let mid_slot = env.get_method_id(
                sb_class,
                c"getObjectiveInDisplaySlot",
                c"(I)Lnet/minecraft/scoreboard/ScoreObjective;",
            );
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
