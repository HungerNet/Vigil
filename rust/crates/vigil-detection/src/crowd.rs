//! What hits did to everybody in this world: a server that pushes people less than Minecraft does pushes all of them less, and nobody there is
//! suspicious for that. Only for newer versions; 1.8.9 judges as it always did.

use std::collections::VecDeque;

/// Players whose hits count, and hits of each one.
const HITS_EACH: usize = 6;
const REMEMBERED: usize = 96;
/// So many others must have been hit, each so often, before they say something.
const OTHERS: usize = 3;
const OFTEN: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    /// How far the hit lifted them (blocks).
    pub rise: f64,
    /// How far it pushed them, as a part of what Minecraft would.
    pub push: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Crowd {
    hits: VecDeque<(i32, Moved)>,
}

fn median(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}

impl Crowd {
    pub fn clear(&mut self) {
        self.hits.clear();
    }

    pub fn add(&mut self, who: i32, moved: Moved) {
        self.hits.push_back((who, moved));
        while self.hits.len() > REMEMBERED {
            self.hits.pop_front();
        }
    }

    /// What a hit usually does to the others than `who`; none while too few of them were hit. Each of them counts once, however often they
    /// were hit, so that it takes most of them to change it.
    pub fn others(&self, who: i32) -> Option<Moved> {
        let mut each: Vec<(i32, Vec<Moved>)> = Vec::new();
        for &(id, moved) in self.hits.iter().rev().filter(|h| h.0 != who) {
            match each.iter_mut().find(|e| e.0 == id) {
                Some((_, hits)) if hits.len() < HITS_EACH => hits.push(moved),
                Some(_) => {}
                None => each.push((id, vec![moved])),
            }
        }
        each.retain(|e| e.1.len() >= OFTEN);
        if each.len() < OTHERS {
            return None;
        }
        let of = |what: fn(&Moved) -> f64| {
            median(each.iter().map(|(_, hits)| median(hits.iter().map(what).collect())).collect())
        };
        Some(Moved { rise: of(|m| m.rise), push: of(|m| m.push) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_of_the_others_say_what_is_usual() {
        let mut c = Crowd::default();
        let hits = |c: &mut Crowd, who: i32, n: i32, rise: f64| {
            (0..n).for_each(|_| c.add(who, Moved { rise, push: rise * 2.0 }));
        };
        hits(&mut c, 1, 9, 0.0);
        hits(&mut c, 2, 2, 0.6);
        hits(&mut c, 3, 20, 0.0);
        hits(&mut c, 4, 1, 0.6);
        assert_eq!(c.others(1), None, "somebody hit once says nothing");
        hits(&mut c, 4, 1, 0.6);
        assert_eq!(
            c.others(1),
            Some(Moved { rise: 0.6, push: 1.2 }),
            "one of them does not count for more by many hits"
        );
        assert_eq!(c.others(2), Some(Moved { rise: 0.0, push: 0.0 }));
        hits(&mut c, 5, 200, 0.1);
        assert_eq!(c.others(5), None, "long ago");
        c.clear();
        assert_eq!(c.others(9), None);
    }
}
