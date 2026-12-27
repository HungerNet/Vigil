//! The body everyone had in 1.8.9, for whoever comes without one of their own ([`vigil_formats::body`]).

use crate::types::{PlayerFrame, mc};
pub use vigil_formats::body::{Below, Body, Crystal, HurtBy, Mining, Totems, decode, encode};

/// The speed that is left while an item is used, in 1.8.9 and for most items since.
pub const USE_SPEED: f64 = 0.2;
/// The item number that newer versions give a mace. 1.8.9 has none; there the number is that of a golden pickaxe.
pub const MACE: i32 = 285;
/// A wind charge, in newer versions. (The number of a snowball, which has it there too.)
pub const WIND_CHARGE: i32 = 332;
/// Nothing in the hand.
pub const NOTHING: i32 = -1;
/// Any potion of 1.8.9.
pub const POTION: i32 = 373;
/// Any axe, in newer versions: it takes a raised shield down. (The number of 1.8.9's diamond axe.)
pub const AXE: i32 = 279;
/// Any spear. (The number of a golden shovel.)
pub const SPEAR: i32 = 284;
/// A respawn anchor, which explodes where nobody can respawn at it. (No block of 1.8.9 has the number.)
pub const ANCHOR: i32 = 255;
/// What an anchor is charged with.
pub const GLOWSTONE: i32 = 89;

pub fn of_1_8_9(f: &PlayerFrame) -> Body {
    Body {
        eye: if f.sneaking { mc::EYE_HEIGHT_SNEAKING } else { mc::EYE_HEIGHT },
        half_width: mc::PLAYER_HALF_WIDTH,
        height: mc::PLAYER_HEIGHT,
        reach: mc::VANILLA_REACH,
        margin: mc::HITBOX_BORDER,
        use_speed: USE_SPEED,
        launched: false,
        threw: false,
        hurt_by: HurtBy::Unsaid,
        smashed: false,
        critical: false,
        totems: Totems::default(),
        below: Below::Something,
        may_fly: false,
        mining: None,
        blew_up: None,
    }
}
