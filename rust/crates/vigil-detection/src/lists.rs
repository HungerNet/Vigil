//! Append-only lists (P5_PLAN.md §3.2): the engine's lists that have no ids of their own —
//! timelines, debug lines, recent speeds and reaches, confidence histories — wrapped so that the
//! only mutations are the ones the C++ engine performed on them.
//!
//! * [`Fifo`] offers only `push_back`, `pop_front` and `clear`.
//! * [`Series`] offers `push` and `replace` (the in-place compaction of a confidence history).
//!
//! Neither gives mutable access to its items (no `DerefMut`), so any other mutation is a compile
//! error. Until the P7D completion (RUST_PLAN.md) they also counted pushes and replacements so that
//! the engine view of P5 could be kept up to date incrementally; the view was removed with the C++
//! engine model and the counters with it.

use std::collections::VecDeque;
use std::ops::Deref;

/// A deque that only grows at the back and shrinks at the front (see the module documentation).
#[derive(Clone, Debug, PartialEq)]
pub struct Fifo<T> {
    items: VecDeque<T>,
}

impl<T> Default for Fifo<T> {
    fn default() -> Self {
        Fifo { items: VecDeque::new() }
    }
}

impl<T> Fifo<T> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push_back(&mut self, v: T) {
        self.items.push_back(v);
    }
    pub fn pop_front(&mut self) -> Option<T> {
        self.items.pop_front()
    }
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

impl<T> Deref for Fifo<T> {
    type Target = VecDeque<T>;
    fn deref(&self) -> &VecDeque<T> {
        &self.items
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

/// A vector that is pushed to or replaced whole (see the module documentation).
#[derive(Clone, Debug, PartialEq)]
pub struct Series<T> {
    items: Vec<T>,
}

impl<T> Default for Series<T> {
    fn default() -> Self {
        Series { items: Vec::new() }
    }
}

impl<T> Series<T> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push(&mut self, v: T) {
        self.items.push(v);
    }
    /// Replaces every item.
    pub fn replace(&mut self, items: Vec<T>) {
        self.items = items;
    }
}

impl<T> Deref for Series<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.items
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

    #[test]
    fn the_wrappers_are_their_items() {
        let mut a: Fifo<u8> = [1, 2, 3].into_iter().collect();
        a.push_back(4);
        assert_eq!(a.pop_front(), Some(1));
        assert_eq!(a.iter().copied().collect::<Vec<_>>(), vec![2, 3, 4]);
        let mut b = Fifo::new();
        for v in [2, 3, 4] {
            b.push_back(v);
        }
        assert_eq!(a, b);
        a.clear();
        assert!(a.is_empty());
        let mut s: Series<u8> = [1, 2].into_iter().collect();
        s.push(3);
        assert_eq!(&s[..], &[1, 2, 3]);
        s.replace(vec![9]);
        assert_eq!(s, [9].into_iter().collect());
    }
}
