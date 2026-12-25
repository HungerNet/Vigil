//! `checks/autoblock.cpp` — attacking while continuously blocking.

use super::latency::chance_of;
use super::prelude::*;

/// Who is this near can hit (blocks).
const NEAR: f64 = 6.0;
/// A sword that was raised at most so long before a hit was raised in time (ticks).
const IN_TIME: Tick = 4;
/// Who hits blocks right afterwards, by habit; where both hit in turn, that is always just as long before the next hit on them.
const HABIT: Tick = 5;
/// The own hits are known so much later (ticks).
const KNOWN: Tick = 8;
/// So many hits on them are remembered, and so many are needed.
const HITS: usize = 30;
const LEAST: usize = 10;

#[derive(Default)]
struct AutoBlockState {
    /// In a fight with a sword in hand: every tick, and those in which it was raised.
    fight: VecDeque<Tick>,
    raised: VecDeque<Tick>,
    /// Hits that they landed, and hits on them that wait to be looked at.
    landed: VecDeque<Tick>,
    waiting: VecDeque<Tick>,
    /// The hits on them, and whether they had raised the sword in time.
    taken: VecDeque<(Tick, bool)>,
}

#[derive(Debug, Default)]
struct AutoBlock {
    i_swing: i32,
    min_block: ParamId,
    /// What the C++ engine did not look at.
    newer: bool,
    i_timed: i32,
    min_timed: ParamId,
}

pub fn make(newer: bool) -> Check {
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
    Check::new(b, Box::new(AutoBlock { newer, ..AutoBlock::default() }))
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
        if !self.newer {
            return;
        }
        self.i_timed = r.indicator(
            "timed",
            "Raised just in time",
            "The sword goes up right before most hits on them and is down in between.",
            1.2,
        );
        self.min_timed = r.float(
            "minTimed",
            "Hits met in time",
            60.0,
            range(40.0, 95.0, 5.0, 0, "%"),
            "How many of the last hits must have met a sword that had just been raised. Blocks right after a hit of their own do not count.",
        );
        r.preset(self.min_timed, 75.0, 60.0, 50.0);
    }

    fn on_combat(&self, _: &mut Ctx<'_>, ev: &CombatEvent, _: &PlayerTrack, _: &PlayerTrack, s: &mut dyn Any) {
        state::<AutoBlockState>(s).landed.push_back(ev.tick);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        if self.newer {
            self.timing(ctx, t, state::<AutoBlockState>(s));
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
        ctx.emit(
            t,
            self.i_swing,
            cpp::clamp(held as f32 / 10.0, 0.5, 1.0),
            fmt!("Swung after blocking for %lld ticks", held),
            fmt!(
                "Swung with the sword still raised after %lld ms. In vanilla the block has to be released before an attack.",
                held.wrapping_mul(50)
            ),
            vec![V::limited("Block held", held as f64, "ticks", f64::from(cfg.i(self.min_block)))],
            none(),
        );
    }
}

impl AutoBlock {
    /// Whether the sword goes up when a hit is about to come: nobody sees that coming nearly every time.
    fn timing(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut AutoBlockState) {
        let (now, f) = (ctx.tick(), t.cur());
        let ex = ctx.exemptions(t);
        if !f.is_local && mc::is_sword(f.held_item) && ex.nearest_opponent <= NEAR && t.has(1) {
            st.fight.push_back(now);
            if f.blocking && !t.back(1).blocking {
                st.raised.push_back(now);
            }
            if t.hurt_started() {
                st.waiting.push_back(now);
            }
        }
        let Some(&hit) = st.waiting.front() else { return };
        if now - hit < KNOWN {
            return;
        }
        st.waiting.pop_front();
        let habit = |x: Tick| st.landed.iter().any(|&own| (0..=HABIT).contains(&(x - own)));
        let before = st.raised.iter().rev().find(|&&x| x <= hit && hit - x <= IN_TIME);
        if before.is_some_and(|&x| habit(x)) {
            return;
        }
        let in_time = before.is_some();
        st.taken.push_back((hit, in_time));
        while st.taken.len() > HITS {
            st.taken.pop_front();
        }
        let since = st.taken.front().map_or(hit, |x| x.0) - IN_TIME;
        for old in [&mut st.fight, &mut st.raised, &mut st.landed] {
            while old.front().is_some_and(|&x| x < since - HABIT) {
                old.pop_front();
            }
        }
        // How many it would be if they blocked as often, but whenever they like.
        let rate = (st.raised.len() as f64 / (st.fight.len() as f64).max(1.0)).min(1.0);
        let usual = 1.0 - (1.0 - rate).powi(IN_TIME as i32 + 1);
        let (all, such) = (st.taken.len() as i32, st.taken.iter().filter(|x| x.1).count() as i32);
        let likely = chance_of(such, all, usual);
        if ctx.debug_enabled() {
            ctx.debug(t, fmt!("raised in time for %d of %d hits, usual %.2f, chance %.6f", such, all, usual, likely));
        }
        let share = f64::from(such) / f64::from(all);
        let limit = ctx.config().value(self.min_timed) / 100.0;
        if !in_time || st.taken.len() < LEAST || share < limit || likely > 3e-4 {
            return;
        }
        ctx.emit(
            t,
            self.i_timed,
            if likely < 1e-5 { 0.9 } else { 0.6 },
            fmt!("Raised the sword just in time for %d of %d hits", such, all),
            fmt!(
                "The sword went up at most %d ms before each of these hits, and not after a hit of their own. Somebody who blocks as often without knowing when a hit comes meets %.0f%% of them.",
                IN_TIME as i32 * 50,
                usual * 100.0
            ),
            vec![
                V::limited("Met in time", share * 100.0, "%", limit * 100.0),
                V::plain("By chance", usual * 100.0, "%"),
                V::plain("Hits on them", f64::from(all), ""),
            ],
            none(),
        );
    }
}
