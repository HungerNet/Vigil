//! What a player did, in plain words: one short sentence for every kind of evidence (indicator). The interface shows it
//! before the figures; the engine's own texts (what was measured, and why it matters) stay as they are.

/// By the ids of the check and its indicator.
pub fn what(check: &str, indicator: &str) -> Option<&'static str> {
    Some(match (check, indicator) {
        ("killaura", "outside_view") => "Hits players they are not looking at",
        ("killaura", "multi_target") => "Hits two players at once",
        ("killaura", "snap") => "Aim jumps to a player and stops dead",
        ("killaura", "back") => "Looks at a player for the hit only",
        ("killaura", "tracking") => "Aim sticks to a moving player",
        ("reach", "distance") => "Hits from too far away",
        ("reach", "consistency" | "long" | "sight") => "Hits a little too far, again and again",
        ("autoclicker", "consistency") => "Clicks as evenly as a machine",
        ("autoclicker", "streak") => "Same pause between clicks, over and over",
        ("autoclicker", "rate") => "Clicks faster than a hand can keep up",
        ("velocity", "vertical") => "Is not lifted when hit",
        ("velocity", "horizontal") => "Is not pushed back when hit",
        ("autoblock", "swing_block") => "Attacks without lowering the sword",
        ("autototem", "refill") => "Has the next totem in hand at once",
        ("autototem", "alike") => "Takes totems always after the same time",
        ("nuker", "elsewhere") => "Breaks blocks without looking at them",
        ("nuker", "through") => "Breaks blocks through others",
        ("fakelag", "fights") => "Lags only in fights",
        ("velocity", "cut") => "Stops in the air after being hit",
        ("autoblock", "timed") => "Raises the sword right before each hit",
        ("lungeswap", "alike") => "Lunges with a spear as evenly as a machine",
        ("triggerbot", "rhythm") => "Hits in the rhythm of a machine",
        ("triggerbot", "row") => "Never hits a moment early or late",
        ("hitboxes", "beside") => "Hits players beside their body",
        ("hitflick", "flick") => "Looks away for the hit and back",
        ("breachswap", "alike") => "Swaps to the mace as evenly as a machine",
        ("autoanchor", "fast") => "Charges anchors faster than hands can",
        ("lungeswap", "atonce") => "Swaps, lunges, and swaps back at once",
        ("autopearlcatch", "view") => "View jumps up for a pearl and back",
        ("shieldbreaker", "knew") => "Has the axe before the shield is up",
        ("crystalaura", "go") => "Block, crystal, and explosion at once",
        ("autopearlcatch", "atonce") => "Catches pearls faster than a hand can",
        ("fakelag", "push") => "Is pushed late by some hits only",
        ("fakelag", "ground") => "Is pushed later on the ground than in air",
        ("fakelag", "hits") => "Jumps ahead whenever they hit",
        ("fakelag", "past") => "Hits people where they were long ago",
        ("fakelag", "silence") => "Freezes and jumps ahead, over and over",
        ("fakelag", "aware") => "Freezes, yet knows of the hits meanwhile",
        ("fakelag", "ping") => "Is pushed much later than their ping",
        ("autoblock", "length") => "Blocks for exactly as long every time",
        ("legitscaff", "edge") => "Never sneaks too early at an edge",
        ("safewalk", "edge") => "Stops at edges without sneaking",
        ("criticals", "flat") => "Critical hits without jumping",
        ("crystalaura", "elsewhere") => "Blows up crystals without looking at them",
        ("crystalaura", "early") => "Blows up crystals before seeing them",
        ("crystalaura", "rhythm") => "Blows up crystals as evenly as a machine",
        ("crystalaura", "height") => "Aims at the same height of every crystal",
        ("throwpot", "unseen") => "Throws potions before they are seen",
        ("shieldbreaker", "swap") => "Breaks shields as evenly as a machine",
        ("automace", "jump") => "Aim jumps to a player as the mace hits",
        ("automace", "even") => "Uses the mace as evenly as a machine",
        ("automace", "stun") => "Hits with the mace right after the axe",
        ("automace", "chain") => "Uses axe and mace as evenly as a machine",
        ("fly", "hover") => "Stays in the air without falling",
        ("fly", "water") => "Walks on water",
        ("fly", "climb") => "Climbs a wall without a ladder",
        ("speed", "sustained") => "Moves faster than sprint-jumping",
        ("speed", "ground") => "Runs faster than sprinting",
        ("speed", "burst") => "Sudden burst of speed",
        ("bhop", "short_air") => "Lands too early after a jump",
        ("bhop", "hop_speed") => "Hops faster than sprint-jumping",
        ("bhop", "air_strafe") => "Turns too sharply in the air",
        ("bhop", "air_accel") => "Speeds up in the air",
        ("noslow", "sprint") => "Sprints while using an item",
        ("noslow", "speed") => "Is not slowed by using an item",
        ("keepy", "flat_jump") => "Places several blocks in one jump",
        ("flatscaff", "fast_bridge") => "Bridges faster than walking backward",
        ("legitscaff", "edge_taps") => "Sneaks at every edge with perfect timing",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vigil_detection::engine::Engine;
    use vigil_detection::rules::Game;

    /// A new check or indicator needs its sentence.
    #[test]
    fn every_kind_of_evidence_has_its_sentence() {
        let mut all = std::collections::BTreeSet::new();
        for e in [Engine::of(Game::V1_8_9), Engine::of(Game::V26_4_1)] {
            for c in e.checks() {
                for i in &c.base.indicators {
                    let text = what(c.base.id, i.id);
                    assert!(text.is_some_and(|t| t.len() <= 42), "{}.{}: {text:?}", c.base.id, i.id);
                    all.insert((c.base.id, i.id));
                }
            }
        }
        assert_eq!(all.len(), 69);
        assert_eq!(what("reach", "none"), None);
    }
}
