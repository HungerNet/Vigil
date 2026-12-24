//! Movements that are held back and then come all at once, in fights and nowhere else. Only from 1.21.11 on: 1.8.9 keeps the checks it has.

use super::prelude::*;

/// So near is somebody whom they fight (blocks).
const NEAR: f64 = 6.0;
/// The way before a pause that says how fast they were (ticks).
const BEFORE: i32 = 8;
/// Slower than this nobody's pause is told from standing still, and no jump ahead is seen (blocks a tick, blocks).
const SLOW: f64 = 0.12;
const SHORT: f64 = 0.8;
/// Faster than this it was a teleport, not a way that they went meanwhile.
const FAST: f64 = 1.2;
/// Honest connections do it this often for each tick on the move, at the least: 0.0003 were seen in a match with 26 players.
const USUAL: f64 = 0.002;
/// They must have been on the move for so long away from everybody (ticks), or nothing is known of their connection.
const KNOWN: i32 = 300;
/// What is longer ago than about this says nothing about now (ticks on the move): away from opponents, and near them.
const REMEMBERED: [i32; 2] = [6000, 1200];

#[derive(Default)]
struct FakeLagState {
    /// Ticks on the move and pauses in them: away from opponents, and near them.
    moved: [i32; 2],
    held: [i32; 2],
}

#[derive(Debug, Default)]
struct FakeLag {
    i_fights: i32,
    pause: ParamId,
    chance: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "fakelag",
        "FakeLag",
        CheckCategory::Combat,
        "Stands still and jumps ahead, but only in fights",
        "Software holds back what its owner does and sends it all at once, so that nobody hits them where they are. A bad connection looks the same, but it does not know when somebody fights. Vigil counts such jumps near opponents and away from them, and compares each player with themselves.",
    );
    b.def_alert = 80.0;
    b.def_half_life = 120.0;
    b.def_min_evidence = 4;
    Check::new(b, Box::new(FakeLag::default()))
}

/// How likely at least `n` pauses are where `expected` are usual (Poisson).
fn chance(n: i32, expected: f64) -> f64 {
    let (mut one, mut fewer) = ((-expected).exp(), 0.0);
    for k in 0..n {
        fewer += one;
        one *= expected / f64::from(k + 1);
    }
    (1.0 - fewer).max(0.0)
}

/// Whether everybody else who was on the move stood still with this one: then it was the server, or this computer, that paused. (With nobody
/// else in sight that is open; but such pauses come in fights as often as elsewhere.)
fn all_paused(ctx: &Ctx<'_>, t: &PlayerTrack, from: Tick, to: Tick) -> bool {
    let moved = |o: &PlayerTrack, when: std::ops::Range<Tick>| {
        (0..=40).any(|k| o.has(k) && when.contains(&o.update_tick_at(k)) && o.update_tick_at(k) > o.first_tick())
    };
    let others = ctx.everybody().filter(|o| o.entity_id() != t.entity_id() && !o.is_empty() && !o.cur().is_local);
    let mut on_the_move = others.filter(|o| moved(o, from - 4..from + 1)).peekable();
    on_the_move.peek().is_some() && !on_the_move.any(|o| moved(o, from + 1..to - 1))
}

impl CheckImpl for FakeLag {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(FakeLagState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Server positions"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_fights = r.indicator(
            "fights",
            "Only in fights",
            "Stood still and then was where they would have been, again and again near opponents and hardly ever elsewhere.",
            1.0,
        );
        self.pause = r.int(
            "minPause",
            "Shortest pause",
            5,
            range(4.0, 12.0, 1.0, 0, "ticks"),
            "Somebody on the move whose position does not change for this long was held back. Positions usually come every second tick.",
        );
        r.preset(self.pause, 7.0, 5.0, 4.0);
        self.chance = r.float_in(
            "maxChance",
            "Chance",
            0.2,
            range(0.05, 2.0, 0.05, 2, "%"),
            "How likely so many pauses in fights may be for somebody with this connection.",
            "Detection",
            true,
        );
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<FakeLagState>(s);
        if !t.position_updated() || !t.has(2) {
            return;
        }
        let ex = ctx.exemptions(t);
        if ex.teleport || ex.riding || ex.launched || ex.flying || ex.fresh || ex.dead || ex.stall || t.body(0).may_fly
        {
            return;
        }
        let (now, last) = (t.update_tick_at(0), t.update_tick_at(1));
        let pause = (now - last) as i32;
        let jump = (pos(t.cur()) - pos(t.back(1))).horizontal_length();
        if pause < 1 || jump / f64::from(pause) > FAST {
            return;
        }
        let near = usize::from(ex.nearest_opponent <= NEAR);
        let least = ctx.config().i(self.pause);
        if pause < least {
            if jump / f64::from(pause) > SLOW {
                st.moved[near] += pause;
            }
            if st.moved[near] > REMEMBERED[near] {
                st.moved[near] /= 2;
                st.held[near] /= 2;
            }
            return;
        }
        let Some(k) = t.exactly_at(last).filter(|k| t.has(k + BEFORE)) else { return };
        let before = (pos(t.back(k)) - pos(t.back(k + BEFORE))).horizontal_length()
            / (t.tick_at(k) - t.tick_at(k + BEFORE)).max(1) as f64;
        let went_on = jump > SHORT && jump > 0.7 * before * f64::from(pause);
        if before < SLOW || !went_on || all_paused(ctx, t, last, now) {
            return;
        }
        st.moved[near] += pause;
        st.held[near] += 1;
        let [away_moved, near_moved] = st.moved.map(f64::from);
        let [away, in_fights] = st.held;
        let usual = (f64::from(away + 1) / away_moved.max(1.0)).max(USUAL);
        let likely = chance(in_fights, usual * near_moved);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "held back for %d ticks, then %.2f blocks; %d in %d ticks near opponents, %d in %d away, chance %.4f",
                    pause,
                    jump,
                    in_fights,
                    st.moved[1],
                    away,
                    st.moved[0],
                    likely
                ),
            );
        }
        let limit = ctx.config().value(self.chance) / 100.0;
        if near == 0 || st.moved[0] < KNOWN || likely > limit {
            return;
        }
        let a_minute = |n: i32, ticks: f64| f64::from(n) * 1200.0 / ticks.max(1.0);
        ctx.emit(
            t,
            self.i_fights,
            if likely < limit / 50.0 { 0.9 } else { 0.6 },
            fmt!("Stood still for %d ms and jumped %.1f blocks in a fight", pause * 50, jump),
            fmt!(
                "That happened %d times within %d s on the move near opponents, and %d times within %d s elsewhere. A bad connection does it in both places.",
                in_fights,
                st.moved[1] / 20,
                away,
                st.moved[0] / 20
            ),
            vec![
                V::plain("In fights", a_minute(in_fights, near_moved), "a minute"),
                V::plain("Elsewhere", a_minute(away, away_moved), "a minute"),
            ],
            none(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::chance;

    #[test]
    fn how_likely_so_many_are() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-4, "{a} {b}");
        near(chance(0, 1.0), 1.0);
        near(chance(1, 1.0), 0.632_12);
        near(chance(4, 1.0), 0.018_99);
        near(chance(6, 12.0), 0.979_66);
        near(chance(9, 0.0), 0.0);
    }
}
