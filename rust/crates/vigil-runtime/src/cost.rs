//! How long Vigil works in each frame, for the tests with a real game (`tests/real-game`): with `VIGIL_TIME_FRAMES` beside `VIGIL_DATA_DIR`,
//! `runtime.log` gets a line for every 1,200 frames. Otherwise nothing is measured. Only the game's thread is looked at.

use crate::log;
use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

/// What Vigil does in a frame.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    /// Reads the game and judges what it read.
    Game,
    /// Draws the interface.
    Picture,
    /// Marks players in the world.
    World,
}

const FRAMES: usize = 1200;

#[derive(Default)]
struct Cost {
    now: [f64; 3],
    frames: Vec<[f64; 3]>,
}

thread_local!(static COST: RefCell<Cost> = RefCell::default());

fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| ["VIGIL_DATA_DIR", "VIGIL_TIME_FRAMES"].iter().all(|v| std::env::var_os(v).is_some()))
}

/// Runs `work`, and counts its time to this frame.
pub fn during<T>(part: Part, work: impl FnOnce() -> T) -> T {
    if !wanted() {
        return work();
    }
    let start = Instant::now();
    let done = work();
    let took = start.elapsed().as_secs_f64() * 1000.0;
    COST.with_borrow_mut(|c| c.now[part as usize] += took);
    done
}

/// The frame is complete.
pub fn end_frame() {
    if !wanted() {
        return;
    }
    let full = COST.with_borrow_mut(|c| {
        let frame = std::mem::take(&mut c.now);
        c.frames.push(frame);
        (c.frames.len() == FRAMES).then(|| std::mem::take(&mut c.frames))
    });
    if let Some(frames) = full {
        log::write_line(b"runtime", summary(&frames).as_bytes()); // not on a tape: it is another one each time
    }
}

fn summary(frames: &[[f64; 3]]) -> String {
    let at = |mut all: Vec<f64>, share: f64| {
        all.sort_by(f64::total_cmp);
        all[((all.len() - 1) as f64 * share) as usize]
    };
    let whole = |share| at(frames.iter().map(|f| f.iter().sum()).collect(), share);
    let part = |p: Part| {
        let of = |share| at(frames.iter().map(|f| f[p as usize]).collect(), share);
        format!("{:.3} / {:.3}", of(0.5), of(0.95))
    };
    format!(
        "time per frame: {:.3} ms in the middle, {:.3} in 95 %, {:.3} at most, of {} frames (in the middle / in 95 %: game {}, picture {}, world {})",
        whole(0.5),
        whole(0.95),
        whole(1.0),
        frames.len(),
        part(Part::Game),
        part(Part::Picture),
        part(Part::World)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_adds_the_parts_of_each_frame() {
        let frames: Vec<[f64; 3]> = (1..=100).map(|i| [f64::from(i), 1.0, 0.5]).collect();
        assert_eq!(
            summary(&frames),
            "time per frame: 51.500 ms in the middle, 96.500 in 95 %, 101.500 at most, of 100 frames (in the middle / in 95 %: game 50.000 / 95.000, picture 1.000 / 1.000, world 0.500 / 0.500)"
        );
    }

    #[test]
    fn nothing_is_kept_unless_a_test_asks() {
        assert_eq!(during(Part::Game, || 7), 7);
        end_frame();
        COST.with_borrow(|c| assert!(c.frames.is_empty() && c.now == [0.0; 3]));
    }
}
