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
}

/// One body in the record of [`encode`]: the entity's number, six numbers, a flag.
const SIZE: usize = 4 + 6 * 8 + 1;

impl Body {
    /// From [`Body::numbers`]. Nothing of a player is negative or that large.
    pub(crate) fn of(numbers: [f64; 6], launched: bool) -> Result<Body, String> {
        if let Some(v) = numbers.iter().find(|v| !(0.0..=1000.0).contains(*v)) {
            return Err(format!("bodies: {v} is no size, reach or speed"));
        }
        let [eye, half_width, height, reach, margin, use_speed] = numbers;
        Ok(Body { eye, half_width, height, reach, margin, use_speed, launched })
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
        out.push(u8::from(body.launched));
    }
    out
}

pub fn decode(record: &[u8]) -> Result<Vec<(i32, Body)>, String> {
    if record.len() % SIZE != 0 {
        return Err(format!("bodies: {} bytes are no whole number of bodies", record.len()));
    }
    let one = |b: &[u8]| {
        let mut id = [0; 4];
        id.copy_from_slice(&b[..4]);
        let mut v = [0.0; 6];
        for (v, bytes) in v.iter_mut().zip(b[4..].chunks_exact(8)) {
            let mut raw = [0; 8];
            raw.copy_from_slice(bytes);
            *v = f64::from_le_bytes(raw);
        }
        Ok((i32::from_le_bytes(id), Body::of(v, b[SIZE - 1] != 0)?))
    };
    record.chunks_exact(SIZE).map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_cross_the_boundary() {
        let usual =
            Body { eye: 1.62, half_width: 0.3, height: 1.8, reach: 3.0, margin: 0.1, use_speed: 0.2, launched: false };
        let gliding = Body { eye: 0.4, height: 0.6, reach: 4.5, use_speed: 1.0, launched: true, ..usual };
        let bodies = vec![(42, usual), (-7, gliding)];
        assert_eq!(decode(&encode(&bodies)), Ok(bodies.clone()));
        assert_eq!(decode(&[]), Ok(vec![]));
        assert!(decode(&encode(&bodies)[1..]).is_err());
        for wrong in [f64::NAN, -1.0, f64::INFINITY] {
            assert!(decode(&encode(&[(1, Body { reach: wrong, ..usual })])).is_err(), "{wrong}");
        }
    }
}
