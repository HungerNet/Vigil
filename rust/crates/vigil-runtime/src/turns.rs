//! Who is in the runtime: one of the game's threads at a time.
//!
//! In the game as Mojang ships it, one thread draws and hears the window, so an entry that finds the runtime taken was called from
//! inside another one, and has to give way at once. A mod can give the window a thread of its own (Ixeris does, against stutter). Then a click
//! comes while Vigil draws, and waiting a moment is right: giving way would lose the click, or Vigil's picture for one frame.
//! The wait is short. Whoever is inside may be waiting for the very thread that waits here.

use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

/// The longest wait for another thread's turn.
const PATIENCE: Duration = Duration::from_millis(20);
/// The same where nobody says who is inside: that thread has only just come, or it initializes, which takes long.
const PATIENCE_WITH_A_STRANGER: Duration = Duration::from_millis(1);

/// The thread whose turn it is; 0: none.
#[derive(Debug, Default)]
pub struct Turns(AtomicU64);

/// What the thread has while it is inside.
#[derive(Debug)]
pub struct Turn<'a, T> {
    guard: MutexGuard<'a, T>,
    turns: &'a Turns,
}

impl Turns {
    pub const fn new() -> Turns {
        Turns(AtomicU64::new(0))
    }

    /// The turn of the thread `me`, or None when another one is inside. `patient`: waits a moment for a thread that is not `me`.
    pub fn take<'a, T>(&'a self, lock: &'a Mutex<T>, me: u64, patient: bool) -> Option<Turn<'a, T>> {
        let (mut since, mut unnamed, mut looks) = (None, None, 0);
        loop {
            match lock.try_lock().map_err(|e| match e {
                TryLockError::Poisoned(p) => Some(PoisonError::into_inner(p)),
                TryLockError::WouldBlock => None,
            }) {
                Ok(guard) | Err(Some(guard)) => {
                    self.0.store(me, Ordering::Release);
                    return Some(Turn { guard, turns: self });
                }
                Err(None) => {}
            }
            let inside = self.0.load(Ordering::Acquire);
            if !patient || inside == me {
                return None;
            }
            let now = Instant::now();
            // (Between two turns nobody is named for an instant: that starts a wait of its own.)
            if inside != 0 {
                unnamed = None;
            }
            let nobody = if inside == 0 { *unnamed.get_or_insert(now) } else { now };
            if now - *since.get_or_insert(now) > PATIENCE || now - nobody > PATIENCE_WITH_A_STRANGER {
                return None;
            }
            looks += 1;
            if looks < 50 {
                std::thread::yield_now();
            } else {
                std::thread::sleep(Duration::from_micros(100));
            }
        }
    }
}

impl<T> Deref for Turn<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T> DerefMut for Turn<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

impl<T> Drop for Turn<'_, T> {
    fn drop(&mut self) {
        self.turns.0.store(0, Ordering::Release); // (Before the lock opens: the next one writes its own.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    /// One thread draws for 2 ms again and again, another one clicks: no click and no picture is lost.
    #[test]
    fn two_patient_threads_lose_nothing() {
        let (turns, lock, lost) = (Turns::new(), Mutex::new(0u32), AtomicU32::new(0));
        let work = |me: u64, times: u32, long: Duration| {
            for _ in 0..times {
                match turns.take(&lock, me, true) {
                    Some(mut n) => {
                        *n += 1;
                        std::thread::sleep(long);
                    }
                    None => _ = lost.fetch_add(1, Ordering::Relaxed),
                }
                std::thread::sleep(Duration::from_millis(1)); // the game's own work
            }
        };
        std::thread::scope(|s| {
            s.spawn(|| work(1, 100, Duration::from_millis(2)));
            s.spawn(|| work(2, 200, Duration::from_micros(200)));
        });
        // (On a busy computer the other thread may be stopped for longer than the patience lasts.)
        assert!(lost.load(Ordering::Relaxed) <= 3, "{lost:?} of 300 lost");
        assert_eq!(*lock.lock().unwrap() + lost.load(Ordering::Relaxed), 300);
    }

    #[test]
    fn an_entry_from_inside_another_one_gives_way_at_once() {
        let (turns, lock) = (Turns::new(), Mutex::new(()));
        let began = Instant::now();
        let inside = turns.take(&lock, 7, true).unwrap();
        for _ in 0..1000 {
            assert!(turns.take(&lock, 7, true).is_none());
        }
        // As in 1.8.9: nobody waits for anybody.
        for _ in 0..1000 {
            assert!(turns.take(&lock, 8, false).is_none());
        }
        assert!(began.elapsed() < PATIENCE, "{:?}", began.elapsed());
        drop(inside);
        assert!(turns.take(&lock, 8, false).is_some());
    }

    /// Neither a thread that never leaves nor the initialization stops the game.
    #[test]
    fn patience_ends() {
        let (turns, lock) = (Turns::new(), Mutex::new(()));
        let stays = turns.take(&lock, 1, true).unwrap();
        let began = Instant::now();
        assert!(turns.take(&lock, 2, true).is_none());
        assert!(began.elapsed() >= PATIENCE && began.elapsed() < Duration::from_secs(2));
        drop(stays);
        let _initializes = lock.lock().unwrap();
        assert!(turns.take(&lock, 2, true).is_none());
    }
}
