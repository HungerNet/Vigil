//! What somebody does again and again, more often than a hand manages it.

use super::latency::chance_of;
use super::prelude::*;

/// How many times are told of, how many of them the next word needs anew, how often a very good hand does it, and how unlikely it has to be that
/// it was one.
pub struct Limits {
    pub told: usize,
    pub anew: usize,
    pub by_hand: f64,
    pub unlikely: f64,
}

/// So many of the last ones were like this, and how likely that is by hand.
pub struct Again {
    pub such: i32,
    pub all: i32,
    likely: f64,
    unlikely: f64,
}

impl Again {
    pub fn severity(&self) -> f32 {
        if self.likely <= self.unlikely / 10.0 { 1.0 } else { 0.85 }
    }
}

/// The last times, and whether each was like software's.
#[derive(Default)]
pub struct Habit(VecDeque<bool>);

impl Habit {
    /// One more. Says something when it is one of too many.
    pub fn again(&mut self, so: bool, limits: &Limits) -> Option<Again> {
        self.0.push_back(so);
        while self.0.len() > limits.told {
            self.0.pop_front();
        }
        let (such, all) = (self.0.iter().filter(|x| **x).count() as i32, self.0.len() as i32);
        let likely = chance_of(such, all, limits.by_hand);
        if !so || likely > limits.unlikely {
            return None;
        }
        self.0.drain(..limits.anew.min(self.0.len()));
        Some(Again { such, all, likely, unlikely: limits.unlikely })
    }

    /// For the lines of the debug log.
    pub fn told(&self) -> (i32, i32) {
        (self.0.iter().filter(|x| **x).count() as i32, self.0.len() as i32)
    }
}
