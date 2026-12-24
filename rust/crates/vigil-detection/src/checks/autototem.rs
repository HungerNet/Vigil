//! The next totem of undying is in the hand as soon as one is used up. Only from 1.21.11 on: 1.8.9 has no totems.

use super::prelude::*;

/// So long after a totem is gone the next one still belongs to it.
const BELONGS_TO_IT: Tick = 100;
/// Totems whose replacement is remembered.
const REMEMBERED: usize = 6;

#[derive(Default)]
struct TotemState {
    /// When the totem in the other hand was used up, while that hand is still empty.
    used_up: Option<Tick>,
    /// How long the last replacements took (ticks).
    took: VecDeque<i32>,
}

#[derive(Debug, Default)]
struct AutoTotem {
    i_refill: i32,
    quickest: ParamId,
    share: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "autototem",
        "AutoTotem",
        CheckCategory::Combat,
        "The next totem is in the hand at once",
        "When a totem of undying saves somebody, the hand that held it is empty. A person has to notice that and to act; software puts the next totem there as soon as its connection allows, every time. Vigil measures how long the other hand stays empty, and takes the connection into account.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 90.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(AutoTotem::default()))
}

impl CheckImpl for AutoTotem {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(TotemState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Held items", "Hurt animations"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_refill = r.indicator(
            "refill",
            "Instant refill",
            "A used up totem was replaced faster than anyone reacts, like most of the ones before it.",
            1.0,
        );
        self.quickest = r.int(
            "maxTicks",
            "Refill time",
            2,
            range(1.0, 6.0, 1.0, 0, "ticks"),
            "A replacement within this time, after the player's own latency, is faster than a person reacts.",
        );
        r.warn(self.quickest, "Practiced players can refill within a quarter of a second.", |s| s.value > 4.0);
        r.preset(self.quickest, 1.0, 2.0, 3.0);
        self.share = r.float_in(
            "share",
            "Share of refills",
            0.75,
            range(0.5, 1.0, 0.05, 2, ""),
            "How many of the last refills must have been that fast. Somebody who expects the hit is fast once, not every time.",
            "Detection",
            true,
        );
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<TotemState>(s);
        if !t.has(1) {
            return;
        }
        let (now, before) = (t.body(0).totems, t.body(1).totems);
        if t.cur().dead {
            st.used_up = None;
            return;
        }
        // A totem that was put away leaves the hand too: used up is one that goes while its owner is hurt, and not into the main hand.
        if before.off_hand && now.off_hand_empty {
            let hurt = (0..4).any(|k| t.has(k) && t.back(k).hurt_time > 0);
            st.used_up = (hurt && !(now.main_hand && !before.main_hand)).then(|| ctx.tick());
            return;
        }
        let Some(since) = st.used_up else { return };
        if now.off_hand_empty && ctx.tick() - since <= BELONGS_TO_IT {
            return;
        }
        st.used_up = None;
        if !now.off_hand {
            return;
        }
        let took = (ctx.tick() - since) as i32;
        // A totem leaves its owner with half a heart. Whoever has more was not saved by it (or their health is hidden: then nothing is said).
        let saved = (0..=took + 3).any(|k| t.has(k) && t.back(k).health > 0.0 && t.back(k).health <= 4.0);
        if !saved {
            return;
        }
        // What the player sees and does travels to the server and back. Nobody's latency excuses more than a fifth of a second.
        let latency = cpp::clamp(t.cur().ping_ms, 0, 200);
        let limit = ctx.config().i(self.quickest) + (latency + 49) / 50;
        st.took.push_back(took);
        while st.took.len() > REMEMBERED {
            st.took.pop_front();
        }
        if ctx.debug_enabled() {
            ctx.debug(t, fmt!("totem replaced after %d ticks (limit %d)", took, limit));
        }
        let fast = st.took.iter().filter(|n| **n <= limit).count() as i32;
        let all = st.took.len() as i32;
        let share = f64::from(fast) / f64::from(all);
        if took > limit || all < 3 || share < ctx.config().value(self.share) {
            return;
        }
        ctx.emit(
            t,
            self.i_refill,
            cpp::clamp(1.0 - (took - 1) as f32 / (2 * limit) as f32, 0.5, 1.0),
            fmt!("The next totem was there after %d ticks", took),
            fmt!(
                "%d of the last %d used up totems were replaced within %d ms, which includes the time that the connection takes. A person needs that long only to see that the totem is gone.",
                fast,
                all,
                limit * 50
            ),
            vec![
                V::limited("Refill time", f64::from(took) * 50.0, "ms", f64::from(limit) * 50.0),
                V::plain("Latency allowed for", f64::from(latency), "ms"),
                V::limited("Fast refills", share * 100.0, "%", ctx.config().value(self.share) * 100.0),
            ],
            none(),
        );
    }
}
