//! What hits did to everybody in this world, and how fast everybody runs: a server that pushes people less than Minecraft does, or makes them
//! faster, does so to all of them, and nobody there is suspicious for that. Only for newer versions; 1.8.9 judges as it always did.

use std::collections::VecDeque;

/// Players whose hits count, and hits of each one.
const HITS_EACH: usize = 6;
const REMEMBERED: usize = 96;
/// Runs of a second that count, which are of each player, and how many each one needs. One in a few seconds is remembered.
const RUNS_EACH: usize = 6;
const RUNS_REMEMBERED: usize = 1024;
const RUNS_OFTEN: usize = 3;
/// Less than this is what honest runs differ by.
const FASTER: f64 = 1.05;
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
    /// How fast a player ran, as a part of what Minecraft allows them.
    runs: VecDeque<(i32, f64)>,
    /// Critical hits, and whether their owner stayed on the ground.
    criticals: VecDeque<(i32, bool)>,
}

fn remember<T>(all: &mut VecDeque<T>, one: T, most: usize) {
    all.push_back(one);
    while all.len() > most {
        all.pop_front();
    }
}

/// The last ones of each other than `who`, the newest first, of everybody who has enough of them.
fn of_each<T: Copy>(all: &VecDeque<(i32, T)>, who: i32, most: usize, least: usize) -> Vec<Vec<T>> {
    let mut each: Vec<(i32, Vec<T>)> = Vec::new();
    for &(id, one) in all.iter().rev().filter(|h| h.0 != who) {
        match each.iter_mut().find(|e| e.0 == id) {
            Some((_, of)) if of.len() < most => of.push(one),
            Some(_) => {}
            None => each.push((id, vec![one])),
        }
    }
    each.into_iter().map(|e| e.1).filter(|of| of.len() >= least).collect()
}

fn median(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}

impl Crowd {
    pub fn clear(&mut self) {
        self.hits.clear();
        self.runs.clear();
        self.criticals.clear();
    }

    pub fn add(&mut self, who: i32, moved: Moved) {
        remember(&mut self.hits, (who, moved), REMEMBERED);
    }

    pub fn ran(&mut self, who: i32, pace: f64) {
        remember(&mut self.runs, (who, pace), RUNS_REMEMBERED);
    }

    pub fn critical(&mut self, who: i32, flat: bool) {
        remember(&mut self.criticals, (who, flat), REMEMBERED);
    }

    /// Whether most of the others than `who` land critical hits from the ground: then it is the server that makes them so.
    pub fn criticals_from_the_ground(&self, who: i32) -> bool {
        let each = of_each(&self.criticals, who, HITS_EACH, OFTEN);
        let flat = each.iter().filter(|of| of.iter().filter(|flat| **flat).count() * 2 > of.len()).count();
        each.len() >= OTHERS && flat * 2 > each.len()
    }

    /// How fast the others than `who` usually are when they are fast, as a part of what Minecraft allows; 1 while too few of them ran, and
    /// never less. The second fastest run of each counts: the fastest may have been a chance, most of them are not at full speed.
    pub fn pace(&self, who: i32) -> f64 {
        let each = of_each(&self.runs, who, RUNS_EACH, RUNS_OFTEN);
        if each.len() < OTHERS {
            return 1.0;
        }
        let second = |mut of: Vec<f64>| {
            of.sort_by(|a, b| b.total_cmp(a));
            of[1]
        };
        let pace = median(each.into_iter().map(second).collect());
        if pace < FASTER { 1.0 } else { pace }
    }

    /// What a hit usually does to the others than `who`; none while too few of them were hit. Each of them counts once, however often they
    /// were hit, so that it takes most of them to change it.
    pub fn others(&self, who: i32) -> Option<Moved> {
        let each = of_each(&self.hits, who, HITS_EACH, OFTEN);
        if each.len() < OTHERS {
            return None;
        }
        let of =
            |what: fn(&Moved) -> f64| median(each.iter().map(|hits| median(hits.iter().map(what).collect())).collect());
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

    #[test]
    fn a_server_may_make_every_hit_critical() {
        let mut c = Crowd::default();
        let hits = |c: &mut Crowd, who: i32, flat: &[bool]| flat.iter().for_each(|f| c.critical(who, *f));
        hits(&mut c, 1, &[true; 9]);
        hits(&mut c, 2, &[true; 9]);
        assert!(!c.criticals_from_the_ground(9), "two of them say nothing");
        hits(&mut c, 3, &[false, true]);
        assert!(c.criticals_from_the_ground(9));
        assert!(!c.criticals_from_the_ground(1), "nobody is compared with themselves");
        hits(&mut c, 4, &[false; 3]);
        assert!(!c.criticals_from_the_ground(9), "half of them");
    }

    #[test]
    fn the_pace_is_that_of_most_of_the_others() {
        let mut c = Crowd::default();
        let run = |c: &mut Crowd, who: i32, all: &[f64]| all.iter().for_each(|p| c.ran(who, *p));
        run(&mut c, 1, &[1.3, 1.31, 1.3]);
        run(&mut c, 2, &[0.8, 1.29, 1.3, 2.0]);
        run(&mut c, 3, &[1.3, 1.0]);
        assert_eq!(c.pace(9), 1.0, "two of them say nothing");
        run(&mut c, 3, &[1.28]);
        assert_eq!(c.pace(9), 1.3);
        assert_eq!(c.pace(1), 1.0, "nobody is compared with themselves");
        // One who is faster than the others changes nothing, and slow ones ask nobody to be slower.
        run(&mut c, 4, &[3.0; 9]);
        run(&mut c, 5, &[0.9; 9]);
        assert_eq!(c.pace(9), 1.3);
        c.clear();
        (1..5).for_each(|who| run(&mut c, who, &[0.9, 1.04, 1.03]));
        assert_eq!(c.pace(9), 1.0);
    }
}
