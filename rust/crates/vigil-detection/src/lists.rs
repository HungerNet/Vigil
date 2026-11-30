//! Counted lists (P5_PLAN.md §3.2): the engine's lists that have no ids of their own, wrapped so
//! that a view of the engine can be kept up to date incrementally and *exactly*.
//!
//! The view of P5 (`view.rs`) sends only what changed. For a list whose items carry an increasing
//! id (evidence, detections, alerts) the id says which items are new. For the others — timelines,
//! debug lines, recent speeds and reaches, confidence histories — these wrappers count:
//!
//! * [`Fifo`] offers only `push_back`, `pop_front` and `clear` and counts pushes. For any sequence of
//!   those operations, the last `pushed − sent` items followed by trimming the front to the current
//!   length reproduces the list from what was sent before.
//! * [`Series`] offers `push` (counted) and `replace` (the in-place compaction of a confidence
//!   history), which bumps a generation: after a replacement the whole series is sent again.
//!
//! Neither gives mutable access to its items (no `DerefMut`), so any other mutation is a compile
//! error, not a silent hole in the view. Equality compares the items only: two lists with the same
//! items are equal whatever their counters say. Nothing the engine computes reads a counter.

use std::collections::VecDeque;
use std::ops::Deref;

/// A deque with a push counter (see the module documentation).
#[derive(Clone, Debug)]
pub struct Fifo<T> {
    items: VecDeque<T>,
    pushed: u64,
}

impl<T> Default for Fifo<T> {
    fn default() -> Self {
        Fifo { items: VecDeque::new(), pushed: 0 }
    }
}

impl<T> Fifo<T> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push_back(&mut self, v: T) {
        self.items.push_back(v);
        self.pushed = self.pushed.wrapping_add(1);
    }
    pub fn pop_front(&mut self) -> Option<T> {
        self.items.pop_front()
    }
    pub fn clear(&mut self) {
        self.items.clear();
    }
    /// How many items were ever pushed.
    pub fn pushed(&self) -> u64 {
        self.pushed
    }
}

impl<T> Deref for Fifo<T> {
    type Target = VecDeque<T>;
    fn deref(&self) -> &VecDeque<T> {
        &self.items
    }
}

impl<T: PartialEq> PartialEq for Fifo<T> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl<'a, T> IntoIterator for &'a Fifo<T> {
    type Item = &'a T;
    type IntoIter = std::collections::vec_deque::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

impl<T> FromIterator<T> for Fifo<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut f = Fifo::new();
        for v in iter {
            f.push_back(v);
        }
        f
    }
}

/// A vector with a push counter and a replacement generation (see the module documentation).
#[derive(Clone, Debug)]
pub struct Series<T> {
    items: Vec<T>,
    pushed: u64,
    generation: u64,
}

impl<T> Default for Series<T> {
    fn default() -> Self {
        Series { items: Vec::new(), pushed: 0, generation: 0 }
    }
}

impl<T> Series<T> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push(&mut self, v: T) {
        self.items.push(v);
        self.pushed = self.pushed.wrapping_add(1);
    }
    /// Replaces every item (a new generation: a view sends the whole series again).
    pub fn replace(&mut self, items: Vec<T>) {
        self.items = items;
        self.generation = self.generation.wrapping_add(1);
    }
    pub fn pushed(&self) -> u64 {
        self.pushed
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

impl<T> Deref for Series<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.items
    }
}

impl<T: PartialEq> PartialEq for Series<T> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl<'a, T> IntoIterator for &'a Series<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

impl<T> FromIterator<T> for Series<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut s = Series::new();
        for v in iter {
            s.push(v);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The replay a view performs: append the last `pushed − sent` items, then trim the front.
    fn replay(view: &mut VecDeque<u32>, list: &Fifo<u32>, sent: u64) {
        let n = (list.pushed() - sent) as usize;
        if n > list.len() {
            *view = list.iter().copied().collect();
            return;
        }
        view.extend(list.iter().skip(list.len() - n).copied());
        while view.len() > list.len() {
            view.pop_front();
        }
    }

    #[test]
    fn fifo_deltas_reproduce_any_push_pop_clear_sequence() {
        // A deterministic random walk over the three operations, synchronized at random points.
        let mut s = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        for _ in 0..200 {
            let mut list = Fifo::new();
            let mut view = VecDeque::new();
            let mut sent = 0u64;
            let mut value = 0u32;
            for _ in 0..400 {
                match next() % 10 {
                    0..=5 => {
                        list.push_back(value);
                        value += 1;
                    }
                    6..=8 => {
                        list.pop_front();
                    }
                    _ => list.clear(),
                }
                // A bounded list, as the engine keeps them.
                while list.len() > 7 {
                    list.pop_front();
                }
                if next() % 3 == 0 {
                    replay(&mut view, &list, sent);
                    sent = list.pushed();
                    assert_eq!(view.iter().collect::<Vec<_>>(), list.iter().collect::<Vec<_>>());
                }
            }
        }
    }

    #[test]
    fn equality_ignores_counters() {
        let a: Fifo<u8> = [1, 2, 3].into_iter().collect();
        let mut b = Fifo::new();
        b.push_back(0);
        b.pop_front();
        for v in [1, 2, 3] {
            b.push_back(v);
        }
        assert_eq!(a, b);
        assert_ne!(a.pushed(), b.pushed());
        let mut s: Series<u8> = [1, 2].into_iter().collect();
        let t: Series<u8> = [1, 2].into_iter().collect();
        assert_eq!(s, t);
        s.replace(vec![1, 2]);
        assert_eq!(s, t);
        assert_eq!(s.generation(), 1);
    }
}
