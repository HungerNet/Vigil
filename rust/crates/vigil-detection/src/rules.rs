//! What each check can judge in the version of Minecraft that is played.
//!
//! The checks' limits were found in Minecraft 1.8.9. Another version has other rules, so a check starts there in beta: it writes down
//! what it finds, but it alerts nobody and makes no player look suspicious. It goes to [`Standing::On`] when recordings of honest play in
//! that version stay clean (docs/DESIGN.md).

use vigil_formats::json::Value;

/// Newer than 1.8.9: so many ticks after a hit the turn that was made with it can still come into sight. The server tells of a hit at once, of
/// turns every second tick, and the game then goes there in three steps (seen in recordings: 2 to 4).
pub const TURN_ARRIVES_WITHIN: i32 = 5;

/// A version of Minecraft, the oldest first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Game {
    #[default]
    V1_8_9,
    V1_21_11,
    V26_1_2,
    V26_2,
    V26_3,
    V26_4,
    V26_4_1,
}

/// What a check may do in a game. The text says why, for the user.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Standing {
    #[default]
    On,
    Trial(&'static str),
    /// It does not run: the way of fighting here has nothing that it could judge.
    Off(&'static str),
}

/// How people fight on a server. That is the server's choice, whatever version of Minecraft is played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Combat {
    /// As in 1.8: every click hits with full strength.
    #[default]
    OneEight,
    /// As since 1.9: each attack is followed by a pause.
    Modern,
}

impl Combat {
    pub const fn name(self) -> &'static str {
        match self {
            Combat::OneEight => "1.8",
            Combat::Modern => "Modern",
        }
    }
}

impl Game {
    pub const ALL: [Game; 7] =
        [Game::V1_8_9, Game::V1_21_11, Game::V26_1_2, Game::V26_2, Game::V26_3, Game::V26_4, Game::V26_4_1];

    pub const fn version(self) -> &'static str {
        match self {
            Game::V1_8_9 => "1.8.9",
            Game::V1_21_11 => "1.21.11",
            Game::V26_1_2 => "26.1.2",
            Game::V26_2 => "26.2",
            Game::V26_3 => "26.3",
            Game::V26_4 => "26.4",
            Game::V26_4_1 => "26.4.1",
        }
    }

    pub fn of_version(version: &[u8]) -> Option<Game> {
        Self::ALL.into_iter().find(|g| g.version().as_bytes() == version)
    }

    /// Where the check `id` stands in this game.
    pub fn standing(self, id: &str) -> Standing {
        if self == Game::V1_8_9 {
            // (Asked for on 2026-12-25: those that are new or were given another way of judging lately.)
            return match id {
                "legitscaff" => {
                    Standing::Trial("How evenly careful players sneak at the edges is not measured well enough yet.")
                }
                "fakelag" => {
                    Standing::Trial("How often honest connections pause in fights is not measured well enough yet.")
                }
                "nuker" => Standing::Trial(
                    "Where honest players look while they break a block is not measured well enough yet.",
                ),
                "safewalk" => {
                    Standing::Trial("How often honest players stop at an edge by hand is not measured well enough yet.")
                }
                "throwpot" => {
                    Standing::Trial("How quickly honest players throw their potions is not measured well enough yet.")
                }
                "hitflick" => Standing::Trial(
                    "How often honest players look away and back as they hit is not measured well enough yet.",
                ),
                _ => Standing::On,
            };
        }
        match id {
            "autototem" => Standing::Trial("How fast honest players take the next totem is not measured yet."),
            "automace" => {
                Standing::Trial("How honest players turn before a hit with the mace is not measured well enough yet.")
            }
            "criticals" => {
                Standing::Trial("Whether honest critical hits are always seen as falls is not measured yet.")
            }
            "fakelag" => {
                Standing::Trial("How often honest connections pause in fights is not measured well enough yet.")
            }
            "crystalaura" => Standing::Trial("How honest players fight with end crystals is not measured yet."),
            "shieldbreaker" => {
                Standing::Trial("How evenly honest players change to the axe and back is not measured well enough yet.")
            }
            "lungeswap" => Standing::Trial(
                "How evenly honest players change to the spear and back is not measured well enough yet.",
            ),
            "autopearlcatch" => {
                Standing::Trial("How fast honest players catch their pearls is not measured well enough yet.")
            }
            "triggerbot" => Standing::Trial("How evenly honest players hit is not measured well enough yet."),
            "hitboxes" => {
                Standing::Trial("How often honest hits look as if they were beside is not measured well enough yet.")
            }
            "breachswap" => Standing::Trial(
                "How evenly honest players change to the mace and back is not measured well enough yet.",
            ),
            "autoanchor" => Standing::Trial("How fast honest players use anchors is not measured well enough yet."),
            "hitflick" => Standing::Trial(
                "How often honest players look away and back as they hit is not measured well enough yet.",
            ),
            "nuker" => Standing::Trial("Where honest players look while they break a block is not measured yet."),
            "fly" => Standing::Trial("There are many new ways to move through the air here."),
            "autoblock" => Standing::Trial("Here it is a shield that blocks, and a sword only on some servers."),
            "autoclicker" => Standing::Trial("Attacks have a cooldown here, which changes how people click."),
            "killaura" => Standing::Trial("Turning and hitting work as in 1.8.9, but are not confirmed here yet."),
            "noslow" => Standing::Trial("Each item has a slowdown of its own here."),
            "reach" => Standing::Trial("Each weapon has a reach of its own here."),
            "keepy" | "flatscaff" | "legitscaff" | "safewalk" => {
                Standing::Trial("There are new ways to build a bridge here.")
            }
            "speed" | "bhop" => Standing::Trial("There are new ways to be fast here."),
            "velocity" => Standing::Trial("Knockback has new rules here."),
            _ => Standing::Trial("Its limits are not confirmed in this version yet."),
        }
    }

    /// Where the check `id` stands in this game where people fight like this.
    pub fn standing_with(self, id: &str, combat: Combat) -> Standing {
        match (id, combat) {
            ("autoclicker", Combat::Modern) if self != Game::V1_8_9 => {
                Standing::Off("Attacks are followed by a pause here, so nobody gains from clicking fast and evenly.")
            }
            ("triggerbot", Combat::OneEight) if self != Game::V1_8_9 => {
                Standing::Off("With 1.8's combat nobody waits for a weapon. AutoClicker looks at the clicks there.")
            }
            ("automace", Combat::OneEight) if self != Game::V1_8_9 => {
                Standing::Off("Nobody fights with a mace where 1.8's combat is used.")
            }
            ("crystalaura", Combat::OneEight) if self != Game::V1_8_9 => {
                Standing::Off("Nobody fights with end crystals where 1.8's combat is used.")
            }
            ("breachswap", Combat::OneEight) if self != Game::V1_8_9 => {
                Standing::Off("Nobody fights with a mace where 1.8's combat is used.")
            }
            ("autoanchor", Combat::OneEight) if self != Game::V1_8_9 => {
                Standing::Off("Nobody fights with anchors where 1.8's combat is used.")
            }
            _ => self.standing(id),
        }
    }

    /// Why an indicator of the check `id` has nothing to go by in this game, if so.
    pub fn missing(self, id: &str, indicator: &str) -> Option<&'static str> {
        match (id, indicator) {
            // Only the start of a sprint asks for the hands since 1.21; who sprints already goes on.
            ("noslow", "sprint") if self >= Game::V1_21_11 => {
                Some("In this version players keep sprinting while they use an item.")
            }
            _ => None,
        }
    }
}

/// The game, whether the user wants alerts from checks in beta as well, and how people fight on the server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub game: Game,
    pub trial_alerts: bool,
    /// Always 1.8's in 1.8.9.
    pub combat: Combat,
}

impl Rules {
    /// The member of the configuration document (`rules`); none for 1.8.9, whose document stays as it always was.
    pub fn to_value(self) -> Option<Value> {
        if self.game == Game::V1_8_9 {
            return None;
        }
        let mut v = Value::object();
        v.set("game", Value::from(self.game.version()));
        v.set("trialAlerts", Value::Bool(self.trial_alerts));
        v.set("modernCombat", Value::Bool(self.combat == Combat::Modern));
        Some(v)
    }

    pub fn from_value(v: &Value) -> Result<Rules, String> {
        if !v.is_object() {
            return Ok(Rules::default());
        }
        let game =
            Game::of_version(v.get("game").as_bytes()).ok_or("the rules name a game this engine does not know")?;
        let combat = if v.get("modernCombat").as_bool() { Combat::Modern } else { Combat::OneEight };
        Ok(Rules { game, trial_alerts: v.get("trialAlerts").as_bool(), combat })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;

    #[test]
    fn what_is_in_beta_has_a_reason() {
        for c in Engine::of(Game::V1_8_9).checks() {
            let id = c.base.id;
            let beta = ["legitscaff", "fakelag", "nuker", "safewalk", "throwpot", "hitflick"].contains(&id);
            assert_eq!(matches!(c.base.standing, Standing::Trial(why) if why.ends_with('.')), beta, "{id}");
            assert!(beta || c.base.standing == Standing::On);
            assert_eq!(Game::V1_8_9.standing_with(id, Combat::Modern), c.base.standing);
        }
        for c in Engine::of(Game::V26_4_1).checks() {
            let id = c.base.id;
            for game in &Game::ALL[1..] {
                let version = game.version();
                match game.standing(id) {
                    Standing::On => panic!("{id} needs recordings of honest play before it is on in {version}"),
                    Standing::Off(_) => panic!("{id} runs with 1.8's combat"),
                    Standing::Trial(why) => {
                        assert!(why.ends_with('.') && !why.contains("not confirmed in this version"), "{id}: {why}");
                    }
                }
                let modern = game.standing_with(id, Combat::Modern);
                assert_eq!(matches!(modern, Standing::Off(_)), id == "autoclicker", "{id} in {version}");
                let old = game.standing_with(id, Combat::OneEight);
                let rests = ["automace", "crystalaura", "triggerbot", "breachswap", "autoanchor"].contains(&id);
                assert_eq!(matches!(old, Standing::Off(_)), rests, "{id} in {version}");
                assert!(rests || old == game.standing(id));
            }
        }
    }

    #[test]
    fn the_rules_travel_with_the_configuration() {
        assert_eq!(Rules::default().to_value(), None);
        for (game, trial_alerts) in [(Game::V1_21_11, false), (Game::V1_21_11, true), (Game::V26_1_2, true)] {
            for combat in [Combat::OneEight, Combat::Modern] {
                let rules = Rules { game, trial_alerts, combat };
                assert_eq!(Rules::from_value(&rules.to_value().unwrap()), Ok(rules));
            }
        }
        let mut other = Value::object();
        other.set("game", Value::from("1.7.10"));
        assert!(Rules::from_value(&other).is_err());
    }
}
