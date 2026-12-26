//! `checks/autoblock.cpp` — attacking while continuously blocking.

use super::latency::chance_of;
use super::memory::{LONG, Stretches, forget, remember};
use super::prelude::*;
use crate::body::{AXE, MACE, SPEAR};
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

/// A swing while blocking: when, for how long that had been, whether they can have let go meanwhile, and what was in the hand.
struct Swung {
    at: Tick,
    held: Tick,
    let_go: bool,
    item: i32,
}

/// Newer than 1.8.9 a shield is up beside these, and nobody can hit with them then either.
fn beside_a_shield(item: i32) -> bool {
    [AXE, MACE, SPEAR].contains(&item)
}

/// Whether they had the same in the hand ever since. Who drops what they hold swings the arm, with the shield up too, and is without it at once.
fn kept(t: &PlayerTrack, swung: &Swung) -> bool {
    (0..t.size()).take_while(|&k| t.tick_at(k) >= swung.at).all(|k| t.back(k).held_item == swung.item)
}

/// A connection does not know when somebody blocks. Where the last so many silences were all in a block, software makes them.
const SILENCES: usize = 10;

/// Who is this near can hit (blocks).
const NEAR: f64 = 6.0;
/// A sword that was raised at most so long before a hit was raised in time (ticks).
const IN_TIME: Tick = 4;
/// Who hits blocks right afterwards, by habit; where both hit in turn, that is always just as long before the next hit on them.
const HABIT: Tick = 5;
/// The own hits are known so much later (ticks), and of no use after so long.
const KNOWN: Tick = 8;
const OLD: Tick = 40;
/// So many hits on them are remembered, and so many are needed.
const HITS: usize = 30;
const LEAST: usize = 10;
/// So many blocks that met a hit show how the sword goes down again. It is always just as long after the hit, when software does it; people let go
/// after about as long a block, or whenever they like, and the same tick by chance this often at the least.
const LET_GO: usize = 8;
const SAME_BY_CHANCE: f64 = 0.45;
/// Blocks from this length on (ticks) were held on purpose: a mere click is one or two, and always the same. Of so many of them at the most, that no
/// hit cut short, those of equal length are counted. A steady hand is off by a fiftieth of a second, and ticks fall anywhere: not even this share of
/// its blocks look equally long. So unlikely it must be, and so many must be new since it was said last.
const HELD: Tick = 3;
const LENGTHS: usize = 40;
const EQUAL_BY_HAND: f64 = 0.7;
const NOT_BY_HAND: f64 = 1e-3;
const NEW: usize = 3;

#[derive(Default)]
struct AutoBlockState {
    /// Newer than 1.8.9: swings while blocking, until it is known whether their connection had held them up.
    swung: VecDeque<Swung>,
    /// Whether they were blocking in the last silences.
    silences: VecDeque<bool>,
    /// In a fight with a sword in hand: every tick, and those in which it was raised.
    fight: Stretches,
    raised: VecDeque<Tick>,
    /// Hits that they landed, and hits on them that wait to be looked at.
    landed: VecDeque<Tick>,
    waiting: VecDeque<Tick>,
    /// The hits on them, and whether they had raised the sword in time.
    taken: VecDeque<(Tick, bool)>,
    /// Of those that met a raised sword: how long after the hit it went down, and how long it had been up (ticks).
    let_go: VecDeque<(Tick, Tick)>,
    /// Since when the sword is up, as long as nothing hit them meanwhile; how long it was the last times, and how many of these are new.
    up: Option<Tick>,
    lengths: VecDeque<Tick>,
    new: usize,
}

#[derive(Debug, Default)]
struct AutoBlock {
    i_swing: i32,
    min_block: ParamId,
    /// What the C++ engine did not look at.
    newer: bool,
    i_timed: i32,
    min_timed: ParamId,
    i_length: i32,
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
        self.i_length = r.indicator(
            "length",
            "Every block equally long",
            "The sword is held up for the same time again and again, to the tick. Only Minecraft 1.8.9 is judged by it.",
            1.2,
        );
    }

    fn on_combat(&self, _: &mut Ctx<'_>, ev: &CombatEvent, _: &PlayerTrack, _: &PlayerTrack, s: &mut dyn Any) {
        if self.newer {
            remember(&mut state::<AutoBlockState>(s).landed, ev.tick, OLD);
        }
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        if self.newer {
            self.timing(ctx, t, state::<AutoBlockState>(s));
            self.lengths(ctx, t, state::<AutoBlockState>(s));
        }
        let st = state::<AutoBlockState>(s);
        if ctx.game() != Game::V1_8_9 && t.held_up(ctx.tick(), ctx.tick()) {
            st.silences.push_back(t.back(1).blocking);
            while st.silences.len() > SILENCES {
                st.silences.pop_front();
            }
        }
        let at_will = st.silences.len() == SILENCES && st.silences.iter().all(|x| *x);
        if st.swung.front().is_some_and(|s| ctx.tick() - s.at >= WITH_IT)
            && let Some(s) = st.swung.pop_front()
            && (mc::is_sword(s.item) || kept(t, &s))
            && (at_will || !s.let_go && !t.held_up(s.at - 1, s.at + WITH_IT))
        {
            self.swung(ctx, t, s.held, s.item);
        }
        let cfg = ctx.config();
        if !t.swing_started() || !t.has(1) {
            return;
        }
        let f = t.cur();
        let p = t.back(1);
        let shield = ctx.game() != Game::V1_8_9 && beside_a_shield(f.held_item) && f.held_item == p.held_item;
        if !f.blocking || !p.blocking || !(shield || mc::is_sword(f.held_item)) {
            return;
        }
        let held = ctx.tick() - t.last_block_start_tick();
        if held < Tick::from(cfg.i(self.min_block)) {
            return;
        }
        // (Newer than 1.8.9: who lets go, hits and blocks again seems never to have let go where a connection brings it all at once.)
        if ctx.game() == Game::V1_8_9 {
            self.swung(ctx, t, held, f.held_item);
        } else {
            let (at, let_go, item) = (ctx.tick(), told_to_let_go(ctx.tick(), t), f.held_item);
            st.swung.push_back(Swung { at, held, let_go, item });
        }
    }
}

/// When a sword that was up at a hit went down after it.
fn let_go(t: &PlayerTrack, hit: Tick) -> Option<Tick> {
    let after = (0..t.size() - 1).take_while(|&k| t.tick_at(k) >= hit);
    after.filter(|&k| !t.back(k).blocking && t.back(k + 1).blocking).map(|k| t.tick_at(k)).last()
}

/// How likely it is that the sword goes down in the same tick after the hit so often, for somebody who lets go when they like or after about as long
/// a block as always.
fn same_again(let_go: &VecDeque<(Tick, Tick)>) -> f64 {
    if let_go.len() < LET_GO {
        return 1.0;
    }
    let most = |of: fn(&(Tick, Tick)) -> Tick| {
        let_go.iter().map(|x| let_go.iter().filter(|y| of(y) == of(x)).count()).max().unwrap_or(0)
    };
    let as_long = most(|x| x.1) as f64 / let_go.len() as f64;
    chance_of(most(|x| x.0) as i32, let_go.len() as i32, as_long.clamp(SAME_BY_CHANCE, 0.99))
}

impl AutoBlock {
    /// Whether the sword is up for equally long each time.
    fn lengths(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut AutoBlockState) {
        let now = ctx.tick();
        if ctx.game() != Game::V1_8_9 || t.cur().is_local || !t.has(1) || !mc::is_sword(t.cur().held_item) {
            st.up = None;
            return;
        }
        let (blocks, before) = (t.cur().blocking, t.back(1).blocking);
        if blocks && !before {
            st.up = Some(now);
        }
        if t.hurt_started() {
            // (Many let go when they are hit, and software that waits for a hit does.)
            st.up = None;
        }
        let Some(held) = st.up.filter(|_| !blocks).map(|up| now - up) else { return };
        st.up = None;
        if held < HELD {
            return;
        }
        st.lengths.push_back(held);
        st.new += 1;
        while st.lengths.len() > LENGTHS {
            st.lengths.pop_front();
        }
        let (all, such) = (st.lengths.len(), st.lengths.iter().filter(|x| **x == held).count());
        let likely = chance_of(such as i32, all as i32, EQUAL_BY_HAND);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!("held up for %lld ticks, %d of %d such, chance %.6f", held, such as i32, all as i32, likely),
            );
        }
        if likely > NOT_BY_HAND || st.new < NEW {
            return;
        }
        st.new = 0;
        ctx.emit(
            t,
            self.i_length,
            if likely < NOT_BY_HAND / 30.0 { 0.9 } else { 0.6 },
            fmt!("Held the sword up for %lld ms, %d of %d times", held.wrapping_mul(50), such as i32, all as i32),
            fmt!(
                "Of their last %d blocks that no hit cut short, %d were up for exactly %lld ticks. A hand is a little faster or slower each time.",
                all as i32,
                such as i32,
                held
            ),
            vec![
                V::plain("Held up for", held as f64 * 50.0, "ms"),
                V::plain("Equally long", such as f64 / all as f64 * 100.0, "%"),
                V::plain("Blocks", all as f64, ""),
            ],
            none(),
        );
    }

    fn swung(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, held: Tick, item: i32) {
        ctx.emit(
            t,
            self.i_swing,
            cpp::clamp(held as f32 / 10.0, 0.5, 1.0),
            fmt!("Swung after blocking for %lld ticks", held),
            fmt!(
                "Swung with the %s still raised after %lld ms. In vanilla the block has to be released before an attack.",
                if mc::is_sword(item) { "sword" } else { "shield" },
                held.wrapping_mul(50)
            ),
            vec![V::limited("Block held", held as f64, "ticks", f64::from(ctx.config().i(self.min_block)))],
            none(),
        );
    }

    /// Whether the sword goes up when a hit is about to come: nobody sees that coming nearly every time.
    fn timing(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut AutoBlockState) {
        let (now, f) = (ctx.tick(), t.cur());
        let ex = ctx.exemptions(t);
        if !f.is_local && mc::is_sword(f.held_item) && ex.nearest_opponent <= NEAR && t.has(1) {
            st.fight.remember(now);
            if f.blocking && !t.back(1).blocking {
                remember(&mut st.raised, now, LONG);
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
        if let Some(&up) = before
            && let Some(down) = let_go(t, hit)
        {
            st.let_go.push_back((down - hit, down - up));
            while st.let_go.len() > HITS {
                st.let_go.pop_front();
            }
        }
        while st.taken.len() > HITS {
            st.taken.pop_front();
        }
        let since = st.taken.front().map_or(hit, |x| x.0) - IN_TIME - HABIT;
        st.fight.forget(since);
        forget(&mut st.raised, since);
        // How many it would be if they blocked as often, but whenever they like.
        let rate = (st.raised.len() as f64 / st.fight.ticks().max(1.0)).min(1.0);
        let usual = 1.0 - (1.0 - rate).powi(IN_TIME as i32 + 1);
        let (all, such) = (st.taken.len() as i32, st.taken.iter().filter(|x| x.1).count() as i32);
        let same = same_again(&st.let_go);
        let likely = chance_of(such, all, usual) * same;
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "raised in time for %d of %d hits, usual %.2f, let go alike %.4f, chance %.6f",
                    such,
                    all,
                    usual,
                    same,
                    likely
                ),
            );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_remembered_does_not_grow_with_the_match() {
        let of = |ticks: Tick| {
            let fight = crate::checks::memory::tests::an_endless_fight(ticks);
            let st: &AutoBlockState = fight.remembered(2, "autoblock");
            (st.fight.ticks(), st.fight.kept(), st.raised.len(), st.landed.len())
        };
        let (fight, stretches, raised, landed) = of(LONG);
        assert!(fight > 0.9 * LONG as f64 && stretches < 5, "{fight} {stretches}");
        assert!(raised > 1500 && (1..=5).contains(&landed), "{raised} {landed}");
        let (longer, stretches, more, landed) = of(3 * LONG);
        assert!(longer <= LONG as f64 + 1.0 && stretches < 5, "{longer} {stretches}");
        assert!(more <= raised + 5 && landed <= 5, "{more} {landed}");
    }
}
