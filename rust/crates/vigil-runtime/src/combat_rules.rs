//! Whether people fight as in 1.8 or as since 1.9 on the server that is played on. The version of the game does not say it: Hypixel lets new
//! versions play with 1.8's combat, and so do many servers.

use vigil_detection::rules::Combat;

pub const SETTING: &str = "combat.rules";

/// Attacks a second at full strength. By hand it is 4 and with a sword 1.6; a server that wants no pause sets it to 16 and more, of which the
/// slowest weapon takes 3.5.
const NO_PAUSE: f64 = 10.0;

/// So long the pause must be back before the rules follow (ms): for a moment after a change of worlds the player has the game's own values.
const SETTLES_AFTER: f64 = 3000.0;

/// What the user chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wanted {
    #[default]
    Automatic,
    Always(Combat),
    /// The server's profile says it (`vigil_formats::servers`), and the user left it to Vigil.
    There(Combat),
}

impl Wanted {
    pub fn of(setting: f64) -> Wanted {
        match setting as i32 {
            1 => Wanted::Always(Combat::OneEight),
            2 => Wanted::Always(Combat::Modern),
            _ => Wanted::Automatic,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Why {
    #[default]
    NothingSeen,
    Chosen,
    Profile,
    Hypixel,
    NoPause,
    Pause,
}

/// The rules in use. They begin as 1.8's, which is what every version had until now.
#[derive(Debug, Default)]
pub struct CombatRules {
    rules: Combat,
    why: Why,
    /// Since when a pause is seen where there was none.
    paused_since: Option<f64>,
}

impl CombatRules {
    pub fn rules(&self) -> Combat {
        self.rules
    }

    pub fn why(&self) -> &'static str {
        match self.why {
            Why::NothingSeen => "Nothing is known about this server yet.",
            Why::Chosen => "You chose these rules in Settings.",
            Why::Profile => "The profile of this server says so.",
            Why::Hypixel => "Hypixel has 1.8's combat in every version.",
            Why::NoPause => "This server has taken away the pause between attacks.",
            Why::Pause => "On this server each attack is followed by a pause.",
        }
    }

    /// The rules and the reason in a few words.
    pub fn in_short(&self) -> String {
        let why = match self.why {
            Why::NothingSeen => "not seen yet",
            Why::Chosen => "your choice",
            Why::Profile => "server profile",
            Why::Hypixel => "Hypixel",
            Why::NoPause => "no attack pause",
            Why::Pause => "attack pause",
        };
        format!("{} \u{b7} {why}", self.rules.name())
    }

    /// Whether the rules or their reason are others now.
    pub fn follow(&mut self, wanted: Wanted, hypixel: bool, attack_speed: Option<f64>, now: f64) -> bool {
        let before = (self.rules, self.why);
        let paused_since = self.paused_since.take();
        (self.rules, self.why) = match (wanted, attack_speed) {
            (Wanted::Always(rules), _) => (rules, Why::Chosen),
            _ if hypixel => (Combat::OneEight, Why::Hypixel),
            (Wanted::There(rules), _) => (rules, Why::Profile),
            (_, None) => before,
            (_, Some(speed)) if speed >= NO_PAUSE => (Combat::OneEight, Why::NoPause),
            (_, Some(_)) => {
                let since = paused_since.unwrap_or(now);
                if before.1 == Why::NoPause && now - since < SETTLES_AFTER {
                    self.paused_since = Some(since);
                    before
                } else {
                    (Combat::Modern, Why::Pause)
                }
            }
        };
        before != (self.rules, self.why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_decides_unless_the_user_does() {
        let mut c = CombatRules::default();
        assert!(!c.follow(Wanted::Automatic, false, None, 0.0));
        assert_eq!((c.rules(), c.in_short().as_str()), (Combat::OneEight, "1.8 \u{b7} not seen yet"));
        assert!(c.follow(Wanted::Automatic, false, Some(1.6), 50.0));
        assert_eq!((c.rules(), c.in_short().as_str()), (Combat::Modern, "Modern \u{b7} attack pause"));
        assert!(!c.follow(Wanted::Automatic, false, Some(4.0), 100.0));
        // (A server that sets 16, and the slowest weapon.)
        assert!(c.follow(Wanted::Automatic, false, Some(16.0 - 3.5), 150.0));
        assert_eq!((c.rules(), c.in_short().as_str()), (Combat::OneEight, "1.8 \u{b7} no attack pause"));
        assert!(c.follow(Wanted::Automatic, true, Some(4.0), 200.0));
        assert_eq!((c.rules(), c.in_short().as_str()), (Combat::OneEight, "1.8 \u{b7} Hypixel"));
        assert!(c.follow(Wanted::of(2.0), true, Some(1024.0), 250.0));
        assert_eq!((c.rules(), c.in_short().as_str()), (Combat::Modern, "Modern \u{b7} your choice"));
        assert!(c.follow(Wanted::of(1.0), false, Some(1.6), 300.0));
        assert_eq!(c.rules(), Combat::OneEight);
        assert_eq!(Wanted::of(0.0), Wanted::Automatic);
        assert!(c.follow(Wanted::There(Combat::Modern), false, Some(1024.0), 350.0));
        assert_eq!((c.rules(), c.in_short().as_str()), (Combat::Modern, "Modern \u{b7} server profile"));
        assert!(c.follow(Wanted::There(Combat::Modern), true, None, 400.0), "Hypixel is known better");
    }

    #[test]
    fn a_moment_with_the_games_own_values_changes_nothing() {
        let mut c = CombatRules::default();
        assert!(c.follow(Wanted::Automatic, false, Some(16.0), 0.0));
        for (now, speed) in [(1000.0, 4.0), (3900.0, 4.0), (4000.0, 16.0), (4100.0, 4.0), (7000.0, 4.0)] {
            assert!(!c.follow(Wanted::Automatic, false, Some(speed), now), "{now}");
        }
        assert!(c.follow(Wanted::Automatic, false, Some(4.0), 7100.0));
        assert_eq!(c.rules(), Combat::Modern);
    }
}
