//! `checks/autoblock.cpp` — attacking while continuously blocking.

use super::prelude::*;
use crate::rules::Game;

/// Somebody whose connection holds things up can be so many ticks behind the server (there and back).
const BEHIND: Tick = 24;

/// Newer than 1.8.9: the server tells a player's own game that they let go, too. Whoever blocks again before that has come there and back
/// lets go once more, of the new block, and the server does not hear of that: for everybody else they hit while blocking.
fn told_to_let_go(now: Tick, t: &PlayerTrack) -> bool {
    let start = t.last_block_start_tick();
    let before = (0..t.size()).find(|&k| t.tick_at(k) < start && t.back(k).blocking);
    let behind = if t.held_up(now - 2 * BEHIND, now) { BEHIND } else { Tick::from(t.cur().ping_ms.max(0) / 50 + 1) };
    before.is_some_and(|k| start - t.tick_at(k) <= behind.min(BEHIND))
}

/// So long after a swing the position that belongs to it has arrived (ticks).
const WITH_IT: Tick = 2;

/// A connection does not know when somebody blocks. Where the last so many silences were all in a block, software makes them.
const SILENCES: usize = 10;

#[derive(Default)]
struct AutoBlockState {
    /// Newer than 1.8.9: a swing while blocking, and for how long that had been, and whether they can have let go meanwhile, until it is known
    /// whether their connection had held it up.
    swung: VecDeque<(Tick, Tick, bool)>,
    /// Whether they were blocking in the last silences.
    silences: VecDeque<bool>,
}

#[derive(Debug, Default)]
struct AutoBlock {
    i_swing: i32,
    min_block: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "autoblock",
        "AutoBlock",
        CheckCategory::Combat,
        "Attacking while holding a sword block",
        "In vanilla 1.8 a player cannot swing while their sword is raised: clicks are consumed until the block is released. Vigil counts new swings that begin while the player has been blocking continuously for several ticks and is still blocking afterwards.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 40.0;
    b.def_min_evidence = 4;
    Check::new(b, Box::new(AutoBlock::default()))
}

impl CheckImpl for AutoBlock {
    fn create_state(&self) -> Box<dyn Any> {
        Box::new(AutoBlockState::default())
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_swing =
            r.indicator("swing_block", "Swing while blocking", "A swing began during a continuous block.", 1.0);
        self.min_block = r.int(
            "minBlockTicks",
            "Block duration",
            3,
            range(1.0, 10.0, 1.0, 0, "ticks"),
            "How long the block must have been held before a swing counts. Fast legitimate block-hitting releases and re-raises the sword between swings.",
        );
        r.preset(self.min_block, 4.0, 3.0, 2.0);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<AutoBlockState>(s);
        if ctx.game() != Game::V1_8_9 && t.held_up(ctx.tick(), ctx.tick()) {
            st.silences.push_back(t.back(1).blocking);
            while st.silences.len() > SILENCES {
                st.silences.pop_front();
            }
        }
        let at_will = st.silences.len() == SILENCES && st.silences.iter().all(|x| *x);
        if let Some(&(at, held, let_go)) = st.swung.front()
            && ctx.tick() - at >= WITH_IT
        {
            st.swung.pop_front();
            if at_will || !let_go && !t.held_up(at - 1, at + WITH_IT) {
                self.swung(ctx, t, held);
            }
        }
        let cfg = ctx.config();
        if !t.swing_started() || !t.has(1) {
            return;
        }
        let f = t.cur();
        let p = t.back(1);
        if !f.blocking || !p.blocking || !mc::is_sword(f.held_item) {
            return;
        }
        let held = ctx.tick() - t.last_block_start_tick();
        if held < Tick::from(cfg.i(self.min_block)) {
            return;
        }
        // (Newer than 1.8.9: who lets go, hits and blocks again seems never to have let go where a connection brings it all at once.)
        if ctx.game() == Game::V1_8_9 {
            self.swung(ctx, t, held);
        } else {
            st.swung.push_back((ctx.tick(), held, told_to_let_go(ctx.tick(), t)));
        }
    }
}

impl AutoBlock {
    fn swung(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, held: Tick) {
        ctx.emit(
            t,
            self.i_swing,
            cpp::clamp(held as f32 / 10.0, 0.5, 1.0),
            fmt!("Swung after blocking for %lld ticks", held),
            fmt!(
                "Swung with the sword still raised after %lld ms. In vanilla the block has to be released before an attack.",
                held.wrapping_mul(50)
            ),
            vec![V::limited("Block held", held as f64, "ticks", f64::from(ctx.config().i(self.min_block)))],
            none(),
        );
    }
}
