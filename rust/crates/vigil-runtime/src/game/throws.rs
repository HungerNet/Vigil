//! Who threw a splash potion. The game does not say it in every version, but a potion begins at the eyes of the one who throws it, and leaves
//! their hand empty.

use std::collections::{HashMap, HashSet};
use vigil_detection::body::{self, Body, NOTHING};
use vigil_formats::trace::{PlayerFrame, WorldFrame};

/// The news of the hand and of the potion may come so far apart, and one potion may follow the other so fast (ticks).
const BESIDE: i64 = 10;
/// Farther from the user nobody's potions are looked for (blocks).
const NEAR: f64 = 48.0;
/// From the eyes to where a potion is first seen, with a step of the player (blocks).
const FROM_THE_EYES: f64 = 3.5;
const EYES: f64 = 1.5;

#[derive(Debug, Default)]
pub struct Throws {
    /// What was in each hand, and at which tick it became empty.
    hands: HashMap<i32, (i32, Option<i64>)>,
    /// The potions that were already there.
    known: HashSet<i32>,
}

impl Throws {
    /// Whether anybody's hand became empty lately: only then somebody has to look for potions.
    pub fn may_have_thrown(&mut self, frame: &WorldFrame, world_changed: bool) -> bool {
        if world_changed {
            *self = Throws::default();
        }
        let before = std::mem::take(&mut self.hands);
        let here = frame.players.iter().find(|p| p.is_local).map(|p| p.pos);
        for p in frame.players.iter().filter(|p| !p.is_local) {
            let near = here.is_some_and(|h| h.iter().zip(p.pos).all(|(a, b)| (a - b).abs() <= NEAR));
            let emptied = match before.get(&p.entity_id) {
                _ if p.held_item != NOTHING || !near => None,
                Some((held, _)) if *held != NOTHING => Some(frame.tick),
                Some((_, since)) => since.filter(|since| frame.tick - since <= BESIDE),
                None => None,
            };
            self.hands.insert(p.entity_id, (p.held_item, emptied));
        }
        let any = self.hands.values().any(|(_, emptied)| emptied.is_some());
        if !any {
            self.known.clear();
        }
        any
    }

    /// Says it of whoever threw one of these potions just now, if it can only have been one.
    pub fn tell(&mut self, frame: &WorldFrame, potions: &[(i32, [f64; 3])], bodies: &mut Vec<(i32, Body)>) {
        for (id, at) in potions {
            if self.known.contains(id) {
                continue;
            }
            let could = |p: &&PlayerFrame| {
                let [x, y, z] = p.pos;
                self.hands.get(&p.entity_id).is_some_and(|(_, emptied)| emptied.is_some())
                    && (at[0] - x).hypot(at[2] - z).hypot(at[1] - y - EYES) <= FROM_THE_EYES
            };
            let mut could = frame.players.iter().filter(could);
            let (Some(who), None) = (could.next(), could.next()) else { continue };
            // (The next one may follow while the hand is still empty.)
            self.hands.insert(who.entity_id, (who.held_item, Some(frame.tick)));
            match bodies.iter_mut().find(|(id, _)| *id == who.entity_id) {
                Some((_, body)) => body.threw = true,
                None => bodies.push((who.entity_id, Body { threw: true, ..body::of_1_8_9(who) })),
            }
        }
        self.known = potions.iter().map(|(id, _)| *id).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SWORD: i32 = 276;
    const NO: i32 = NOTHING;

    fn player(id: i32, held_item: i32, x: f64) -> PlayerFrame {
        PlayerFrame { entity_id: id, is_local: id == 1, held_item, pos: [x, 64.0, 0.0], ..PlayerFrame::default() }
    }

    /// What 2 and 3 hold, where 3 stands, and the potions with their places.
    type Seen<'a> = (i32, i32, f64, &'a [(i32, f64)]);

    /// Who threw one of the potions in each of these ticks.
    fn thrown(ticks: &[Seen<'_>]) -> Vec<Vec<i32>> {
        let mut throws = Throws::default();
        let one = |(tick, (two, three, x, potions)): (usize, &Seen<'_>)| {
            let players = vec![player(1, SWORD, -4.0), player(2, *two, 0.0), player(3, *three, *x)];
            let frame = WorldFrame { tick: tick as i64, players, ..WorldFrame::default() };
            let mut bodies = Vec::new();
            if throws.may_have_thrown(&frame, false) {
                let potions: Vec<_> = potions.iter().map(|(id, x)| (*id, [*x, 65.4, 0.3])).collect();
                throws.tell(&frame, &potions, &mut bodies);
            }
            bodies.iter().filter(|b| b.1.threw).map(|b| b.0).collect()
        };
        ticks.iter().enumerate().map(one).collect()
    }

    #[test]
    fn whose_potion_it_was() {
        let far = 9.0;
        // From the sword straight to the empty hand, with the potion beside; each potion is told of once.
        let one: &[(i32, f64)] = &[(70, 0.4)];
        let software =
            [(SWORD, SWORD, far, &[][..]), (NO, SWORD, far, one), (NO, SWORD, far, one), (SWORD, SWORD, far, &[])];
        assert_eq!(thrown(&software), [vec![], vec![2], vec![], vec![]]);
        // Another one from the still empty hand; and one that is seen a tick after the hand.
        let two = [
            (SWORD, SWORD, far, &[][..]),
            (NO, SWORD, far, &[]),
            (NO, SWORD, far, one),
            (NO, SWORD, far, &[(71, 0.4)]),
        ];
        assert_eq!(thrown(&two), [vec![], vec![], vec![2], vec![2]]);
        // Nobody's hand became empty; it was empty all the time; the potion is somewhere else.
        assert_eq!(thrown(&[(SWORD, SWORD, far, one), (SWORD, SWORD, far, one)]), [vec![], vec![]] as [Vec<i32>; 2]);
        assert_eq!(thrown(&[(NO, SWORD, far, &[]), (NO, SWORD, far, one)]), [vec![], vec![]] as [Vec<i32>; 2]);
        let there: &[(i32, f64)] = &[(70, 8.6)];
        assert_eq!(thrown(&[(SWORD, SWORD, far, &[]), (NO, SWORD, far, there)]), [vec![], vec![]] as [Vec<i32>; 2]);
        // Both could have thrown it; then only one of them could.
        assert_eq!(thrown(&[(SWORD, SWORD, 1.0, &[]), (NO, NO, 1.0, one)]), [vec![], vec![]] as [Vec<i32>; 2]);
        assert_eq!(thrown(&[(SWORD, SWORD, 1.0, &[]), (SWORD, NO, 1.0, one)]), [vec![], vec![3]]);
        // Long after the hand became empty it is somebody else's.
        let mut late = vec![(SWORD, SWORD, far, &[][..])];
        late.extend([(NO, SWORD, far, &[][..]); 12]);
        late.push((NO, SWORD, far, one));
        assert!(thrown(&late).iter().all(Vec::is_empty));
    }
}
