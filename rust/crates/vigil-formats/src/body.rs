//! What was the same for every player in 1.8.9, and differs from player to player in newer versions: how tall somebody is right now, how far
//! the weapon in their hand reaches, how much an item slows them.
//!
//! The recorded frames (`PlayerFrame`) stay what they always were. A newer game's reader gives these beside them, once per tick, and whoever
//! has none is as everyone was in 1.8.9 (`vigil_detection::body`). A trace file has them with each player (`trace.rs`, `b`).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// The eyes above the feet.
    pub eye: f64,
    pub half_width: f64,
    pub height: f64,
    /// How far a hit with the thing in the hand reaches, and how far beside the body it still counts.
    pub reach: f64,
    pub margin: f64,
    /// The speed that is left while the item in use is used.
    pub use_speed: f64,
    /// Something other than the legs moves this player: an elytra, a riptide trident, the lunge of a spear.
    pub launched: bool,
    /// A splash potion just left this player's hand.
    pub threw: bool,
    /// Who hurt this player last, as the server told it.
    pub hurt_by: HurtBy,
    /// That hit was the blow of a mace after a fall.
    pub smashed: bool,
    /// The marks of a critical hit fly around this player (for three ticks after one).
    pub critical: bool,
    pub totems: Totems,
    pub below: Below,
    /// The game says that this player may fly: neither in survival nor in adventure mode.
    pub may_fly: bool,
    pub mining: Option<Mining>,
    /// The end crystal that this player just made explode.
    pub blew_up: Option<Crystal>,
}

/// An end crystal that somebody made explode, as the server tells it with whom it hurt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crystal {
    /// The place on its block: the crystal reaches from one block beside its middle to the other, and two up.
    pub at: [i32; 3],
    /// For how many ticks it was there to be seen.
    pub ticks: i32,
}

impl Crystal {
    pub(crate) fn numbers(&self) -> [i32; 4] {
        let [x, y, z] = self.at;
        [x, y, z, self.ticks]
    }

    pub(crate) fn of([x, y, z, ticks]: [i32; 4]) -> Result<Crystal, String> {
        if ticks < 0 {
            return Err(format!("bodies: no crystal is there for {ticks} ticks"));
        }
        Ok(Crystal { at: [x, y, z], ticks })
    }
}

/// The block that somebody is breaking, as the server shows it to everybody else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mining {
    pub at: [i32; 3],
    /// How far it is broken: 0 to 9.
    pub stage: u8,
    /// Whole blocks are on every side of it (of both halves of a bed), so that nobody can see any of it.
    pub enclosed: bool,
}

impl Mining {
    pub(crate) fn numbers(&self) -> [i32; 4] {
        let [x, y, z] = self.at;
        [x, y, z, i32::from(self.stage) | i32::from(self.enclosed) << 4]
    }

    pub(crate) fn of([x, y, z, how]: [i32; 4]) -> Result<Mining, String> {
        match (how & 15, how >> 4) {
            (stage @ 0..=9, more @ 0..=1) => Ok(Mining { at: [x, y, z], stage: stage as u8, enclosed: more == 1 }),
            _ => Err(format!("bodies: a block is not broken by {how}")),
        }
    }
}

/// What is directly under a player, across their whole width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Below {
    /// A block that is neither air nor liquid; or it is not known.
    #[default]
    Something,
    Nothing,
    /// Water or lava, and otherwise only air.
    Liquid,
    /// Only blocks that were put there a moment ago, each with nothing but air or liquid under it: a bridge that is being built.
    /// (A Vigil up to 1.0-alpha.17 reads it as [`Below::Something`].)
    NewBridge,
}

impl Below {
    /// Whether a block carries them.
    pub fn carries(self) -> bool {
        matches!(self, Below::Something | Below::NewBridge)
    }
}

impl Body {
    /// What moves this player, and what they just threw.
    pub(crate) fn flags(&self) -> u8 {
        u8::from(self.launched) | u8::from(self.threw) << 1
    }

    /// What is only said when there is something to say: the totems, what is below, who may fly, the blow of a mace, and a
    /// critical hit.
    pub(crate) fn more(&self) -> u8 {
        let below = match self.below {
            Below::Something => 0,
            Below::Nothing => 1,
            Below::Liquid => 2,
            Below::NewBridge => 3,
        };
        self.totems.bits()
            | below << 3
            | u8::from(self.may_fly) << 5
            | u8::from(self.smashed) << 6
            | u8::from(self.critical) << 7
    }

    pub(crate) fn with_more(self, more: u8) -> Body {
        let below = match more >> 3 & 3 {
            1 => Below::Nothing,
            2 => Below::Liquid,
            3 => Below::NewBridge,
            _ => Below::Something,
        };
        let has = |bit: u8| more >> bit & 1 != 0;
        Body { totems: Totems::of(more), below, may_fly: has(5), smashed: has(6), critical: has(7), ..self }
    }
}

/// In which hands somebody holds a totem of undying, and whether the other hand is empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totems {
    pub main_hand: bool,
    pub off_hand: bool,
    pub off_hand_empty: bool,
}

impl Totems {
    pub(crate) fn bits(self) -> u8 {
        u8::from(self.main_hand) | u8::from(self.off_hand) << 1 | u8::from(self.off_hand_empty) << 2
    }

    pub(crate) fn of(bits: u8) -> Totems {
        Totems { main_hand: bits & 1 != 0, off_hand: bits & 2 != 0, off_hand_empty: bits & 4 != 0 }
    }
}

/// What a server tells about a hit since 1.19.4. One that is itself older tells nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HurtBy {
    #[default]
    Unsaid,
    /// A fall, fire, an arrow, an explosion; or somebody out of sight.
    NoMelee,
    /// Hit by hand or with what is in it, by the entity with this number.
    Melee(i32),
}

impl HurtBy {
    pub(crate) fn number(self) -> i32 {
        match self {
            HurtBy::Unsaid => -1,
            HurtBy::NoMelee => -2,
            HurtBy::Melee(id) => id,
        }
    }

    pub(crate) fn of(number: i32) -> Result<HurtBy, String> {
        match number {
            -1 => Ok(HurtBy::Unsaid),
            -2 => Ok(HurtBy::NoMelee),
            0.. => Ok(HurtBy::Melee(number)),
            _ => Err(format!("bodies: {number} is nobody")),
        }
    }
}

/// One body in the record of [`encode`]: the entity's number, six numbers, a flag, who hurt it, [`Body::more`], whether it mines what, and
/// whether it blew up what.
const SIZE: usize = 4 + 6 * 8 + 1 + 4 + 1 + 2 * THING;
const THING: usize = 1 + 4 * 4;

impl Body {
    /// From [`Body::numbers`]. Nothing of a player is negative or that large.
    pub(crate) fn of(numbers: [f64; 6], flags: u8, hurt_by: HurtBy) -> Result<Body, String> {
        if let Some(v) = numbers.iter().find(|v| !(0.0..=1000.0).contains(*v)) {
            return Err(format!("bodies: {v} is no size, reach, or speed"));
        }
        let [eye, half_width, height, reach, margin, use_speed] = numbers;
        Ok(Body {
            eye,
            half_width,
            height,
            reach,
            margin,
            use_speed,
            launched: flags & 1 != 0,
            threw: flags & 2 != 0,
            hurt_by,
            smashed: false,
            critical: false,
            totems: Totems::default(),
            below: Below::default(),
            may_fly: false,
            mining: None,
            blew_up: None,
        })
    }

    pub(crate) fn numbers(&self) -> [f64; 6] {
        [self.eye, self.half_width, self.height, self.reach, self.margin, self.use_speed]
    }
}

/// The bodies of a tick by the entities' numbers, as they cross the engine's boundary (little-endian).
pub fn encode(bodies: &[(i32, Body)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bodies.len() * SIZE);
    for (id, body) in bodies {
        out.extend_from_slice(&id.to_le_bytes());
        for v in body.numbers() {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(body.flags());
        out.extend_from_slice(&body.hurt_by.number().to_le_bytes());
        out.push(body.more());
        for thing in [body.mining.map(|m| m.numbers()), body.blew_up.map(|c| c.numbers())] {
            out.push(u8::from(thing.is_some()));
            for v in thing.unwrap_or_default() {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    out
}

pub fn decode(record: &[u8]) -> Result<Vec<(i32, Body)>, String> {
    if record.len() % SIZE != 0 {
        return Err(format!("bodies: {} bytes are no whole number of bodies", record.len()));
    }
    let one = |b: &[u8]| {
        let whole = |at: usize| i32::from_le_bytes(std::array::from_fn(|i| b[at + i]));
        let mut v = [0.0; 6];
        for (v, bytes) in v.iter_mut().zip(b[4..].chunks_exact(8)) {
            let mut raw = [0; 8];
            raw.copy_from_slice(bytes);
            *v = f64::from_le_bytes(raw);
        }
        let (b, things) = b.split_at(SIZE - 2 * THING);
        let end = b.len();
        let body = Body::of(v, b[end - 6], HurtBy::of(whole(end - 5))?)?.with_more(b[end - 1]);
        let thing = |n: usize| {
            let of = &things[n * THING..];
            let number = |i: usize| i32::from_le_bytes(std::array::from_fn(|k| of[1 + i * 4 + k]));
            (of[0] != 0).then(|| std::array::from_fn(number))
        };
        let mining = thing(0).map(Mining::of).transpose()?;
        let blew_up = thing(1).map(Crystal::of).transpose()?;
        Ok((whole(0), Body { mining, blew_up, ..body }))
    };
    record.chunks_exact(SIZE).map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_cross_the_boundary() {
        let usual = Body {
            eye: 1.62,
            half_width: 0.3,
            height: 1.8,
            reach: 3.0,
            margin: 0.1,
            use_speed: 0.2,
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
        };
        let gliding = Body {
            eye: 0.4,
            height: 0.6,
            reach: 4.5,
            use_speed: 1.0,
            launched: true,
            threw: true,
            hurt_by: HurtBy::Melee(42),
            smashed: true,
            totems: Totems { off_hand: true, ..Totems::default() },
            below: Below::Nothing,
            may_fly: true,
            mining: Some(Mining { at: [-30, 64, 1_000_000], stage: 9, enclosed: true }),
            blew_up: Some(Crystal { at: [-31, -64, 7], ticks: 3 }),
            ..usual
        };
        let bodies = vec![
            (42, usual),
            (-7, gliding),
            (9, Body { threw: true, ..usual }),
            (8, Body { hurt_by: HurtBy::NoMelee, below: Below::Liquid, ..usual }),
        ];
        for more in 0..=255 {
            assert_eq!(usual.with_more(more).more(), more);
        }
        assert_eq!(decode(&encode(&bodies)), Ok(bodies.clone()));
        assert_eq!(decode(&[]), Ok(vec![]));
        assert!(decode(&encode(&bodies)[1..]).is_err());
        for wrong in [f64::NAN, -1.0, f64::INFINITY] {
            assert!(decode(&encode(&[(1, Body { reach: wrong, ..usual })])).is_err(), "{wrong}");
        }
        let mining = Some(Mining { at: [0; 3], stage: 10, enclosed: false });
        assert!(decode(&encode(&[(1, Body { mining, ..usual })])).is_err());
    }
}
