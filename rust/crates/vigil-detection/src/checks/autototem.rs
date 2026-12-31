//! The next totem of undying is in the hand as soon as one is used up. Only from 1.21.11 on: 1.8.9 has no totems.

use super::latency::chance_of;
use super::prelude::*;

/// So long after a totem is gone the next one still belongs to it.
const BELONGS_TO_IT: Tick = 100;
/// Totems whose replacement is remembered.
const REMEMBERED: usize = 6;
/// The same for how alike they are, and how many it takes.
const ALIKE: usize = 20;
const ENOUGH: usize = 6;
/// So long takes who opens the inventory, moves the mouse to a totem and presses a key (ticks). They never take equally long: at most so many
/// of them end in the same tick.
const BY_HAND: i32 = 9;
const SAME_TICK: f64 = 0.25;
/// Software has a quickest time, and takes just that whenever nothing is in its way. So many of a person's end in the tick of their quickest one.
const QUICKEST_TICK: f64 = 0.12;

/// Somebody with a totem in each hand uses up the one in the main hand first: each hand is looked at for itself.
#[derive(Default)]
struct TotemState {
    off_hand: HandState,
    main_hand: HandState,
}

/// What a hand held before, and what it holds now.
struct Hand {
    had: bool,
    has: bool,
    empty: bool,
    /// The totem went over to the other hand.
    moved: bool,
}

#[derive(Default)]
struct HandState {
    /// When the totem in this hand was used up, while the hand is still empty.
    used_up: Option<Tick>,
    /// How long the last replacements took (ticks).
    took: VecDeque<i32>,
    /// The last ones that took at least [`BY_HAND`].
    slow: VecDeque<i32>,
}

/// How long most of these took, how many did, and how likely so many are for a person.
fn most_alike(took: &VecDeque<i32>) -> (i32, i32, f64) {
    let alike = |ticks: i32| took.iter().filter(|x| **x == ticks).count() as i32;
    let ticks = took.iter().copied().max_by_key(|x| (alike(*x), -x)).unwrap_or(0);
    // (Any tick could have been the one: that makes it as many times as likely as there are different ones.)
    let mut each: Vec<i32> = took.iter().copied().collect();
    each.sort_unstable();
    each.dedup();
    let all = took.len() as i32;
    let at_random = chance_of(alike(ticks), all, SAME_TICK) * each.len() as f64;
    let quickest = if each.first() == Some(&ticks) { chance_of(alike(ticks), all, QUICKEST_TICK) } else { 1.0 };
    (ticks, alike(ticks), at_random.min(quickest))
}

#[derive(Debug, Default)]
struct AutoTotem {
    i_refill: i32,
    i_alike: i32,
    quickest: ParamId,
    share: ParamId,
    chance: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "autototem",
        "AutoTotem",
        CheckCategory::Combat,
        "The next totem is in the hand at once",
        "When a totem of undying saves somebody, the hand that held it is empty. A person has to notice that and to act; software puts the next totem there as soon as its connection allows, every time. Vigil measures how long that hand stays empty, and takes the connection into account.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 90.0;
    b.def_window = RARE;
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
        self.i_alike = r.indicator(
            "alike",
            "Always after the same time",
            "Nearly every used up totem was replaced after the same time to the tick. Hands take a different time each time.",
            2.0,
        );
        self.quickest = r.int(
            "maxTicks",
            "Refill time",
            3,
            range(1.0, 6.0, 1.0, 0, "ticks"),
            "A replacement within this time, after the player's own latency, is faster than a person reacts.",
        );
        r.warn(self.quickest, "Practiced players can refill within a quarter of a second.", |s| s.value > 4.0);
        r.preset(self.quickest, 2.0, 3.0, 4.0);
        self.share = r.float_in(
            "share",
            "Share of refills",
            0.75,
            range(0.5, 1.0, 0.05, 2, ""),
            "How many of the last refills must have been that fast. Somebody who expects the hit is fast once, not every time.",
            "Detection",
            true,
        );
        self.chance = r.float_in(
            "maxChance",
            "Chance",
            0.2,
            range(0.05, 2.0, 0.05, 2, "%"),
            "How likely it may be that a person takes the same time so often.",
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
        let off = Hand {
            had: before.off_hand,
            has: now.off_hand,
            empty: now.off_hand_empty,
            moved: now.main_hand && !before.main_hand,
        };
        let main = Hand {
            had: before.main_hand,
            has: now.main_hand,
            empty: t.cur().held_item <= 0,
            moved: now.off_hand && !before.off_hand,
        };
        self.look_at(ctx, t, &mut st.off_hand, &off);
        self.look_at(ctx, t, &mut st.main_hand, &main);
    }
}

impl AutoTotem {
    fn look_at(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut HandState, hand: &Hand) {
        if t.cur().dead {
            st.used_up = None;
            return;
        }
        // A totem that was put away leaves the hand too: used up is one that goes while its owner is hurt, and not into the other hand.
        if hand.had && hand.empty {
            let hurt = (0..4).any(|k| t.has(k) && t.back(k).hurt_time > 0);
            st.used_up = (hurt && !hand.moved).then(|| ctx.tick());
            return;
        }
        let Some(since) = st.used_up else { return };
        if hand.empty && ctx.tick() - since <= BELONGS_TO_IT {
            return;
        }
        st.used_up = None;
        if !hand.has {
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
        if took >= BY_HAND {
            st.slow.push_back(took);
            while st.slow.len() > ALIKE {
                st.slow.pop_front();
            }
            let (ticks, such, chance) = most_alike(&st.slow);
            let most = ctx.config().value(self.chance) / 100.0;
            if took == ticks && st.slow.len() >= ENOUGH && chance <= most {
                let all = st.slow.len() as i32;
                ctx.emit(
                    t,
                    self.i_alike,
                    if chance <= most / 50.0 { 0.9 } else { 0.6 },
                    fmt!("The next totem was there after %d ms, as nearly every time", ticks * 50),
                    fmt!(
                        "%d of the last %d used up totems were replaced after exactly %d ticks. Whoever does that by hand opens the inventory and finds a totem in it, which takes a different time each time.",
                        such,
                        all,
                        ticks
                    ),
                    vec![
                        V::plain("Refill time", f64::from(ticks) * 50.0, "ms"),
                        V::plain("Equally long", f64::from(such) / f64::from(all) * 100.0, "%"),
                    ],
                    none(),
                );
            }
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
