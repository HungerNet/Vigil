//! `checks/speed.cpp` — horizontal movement faster than the vanilla envelope.

use super::prelude::*;
use crate::rules::Game;
use crate::types::speed_multiplier_source;

struct SpeedState {
    last_sustained: Tick,
    last_ground: Tick,
    last_burst: Tick,
    last_run: Tick,
    /// The last tick in which something else than their own feet can have moved them.
    carried: Tick,
}

impl Default for SpeedState {
    fn default() -> Self {
        let never = -10000;
        SpeedState { last_sustained: never, last_ground: never, last_burst: never, last_run: never, carried: never }
    }
}

const CEILING_GRACE_TICKS: Tick = 20;
const STEP_UP_GRACE_TICKS: Tick = 20;
const STEP_UP_TOLERANCE: f64 = 1.12;
const MULTIPLIER_WINDOW: i32 = 30;
/// So often one of a player's runs is remembered, for the others to be compared with, and what is one: walking is not.
const RUN_EVERY: Tick = 40;
const RUN: f64 = 0.8;
/// Newer than 1.8.9: somebody too fast is so many ticks ahead of the limit, at the end of a way that took so many ticks at most.
const AHEAD: f64 = 3.0;
const LONGEST: Tick = 100;

/// What raises the limit where the others are faster than in Minecraft as well.
fn like_the_others(pace: f64) -> String {
    if pace > 1.0 { format!(" and the others here at {pace:.2}x") } else { String::new() }
}

#[derive(Debug, Default)]
struct Speed {
    i_sustained: i32,
    i_ground: i32,
    i_burst: i32,
    air_limit: ParamId,
    ground_limit: ParamId,
    burst_limit: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "speed",
        "Speed",
        CheckCategory::Movement,
        "Movement faster than vanilla allows",
        "Compares horizontal speed with the vanilla envelope: about 0.28 blocks per tick sprinting on the ground and 0.36 sprint-jumping, scaled by the player's movement-speed attribute and Speed effects. Speeds are measured between received positions, so lag catch-ups don't count. Knockback, teleports, ice, slime, liquids, ladders, cobwebs, riding, flight, low ceilings and server lag are skipped; stairs and slabs are tolerated.",
    );
    b.def_alert = 72.0;
    b.def_half_life = 25.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(Speed::default()))
}

impl CheckImpl for Speed {
    fn create_state(&self) -> Box<dyn Any> {
        Box::new(SpeedState::default())
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Server positions", "Movement attribute or potion effects", "Surface blocks"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_sustained = r.indicator(
            "sustained",
            "Sustained speed",
            "Average speed over one second exceeds the sprint-jump envelope.",
            1.0,
        );
        self.i_ground =
            r.indicator("ground", "Ground speed", "Speed while staying on the ground exceeds sprinting.", 1.2);
        self.i_burst =
            r.indicator("burst", "Burst", "A short movement far beyond any vanilla speed without a teleport.", 0.6);
        self.air_limit = r.float(
            "limit",
            "Sprint-jump limit",
            0.40,
            range(0.36, 0.7, 0.005, 3, "b/tick"),
            "One-second average speed above which movement counts as evidence. Vanilla sprint-jumping averages 0.356 b/tick. Movement modifiers raise this limit automatically.",
        );
        r.preset(self.air_limit, 0.43, 0.40, 0.385);
        self.ground_limit = r.float(
            "groundLimit",
            "Ground limit",
            0.31,
            range(0.28, 0.6, 0.005, 3, "b/tick"),
            "Average speed while on the ground above which movement counts as evidence. Vanilla sprinting is 0.281 b/tick.",
        );
        r.preset(self.ground_limit, 0.33, 0.31, 0.30);
        self.burst_limit = r.float_in(
            "burst",
            "Burst limit",
            1.0,
            range(0.6, 3.0, 0.05, 2, "b/tick"),
            "Four-tick average speed treated as a burst. Movement above 4 b/tick is treated as a teleport and ignored.",
            "Detection",
            true,
        );
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<SpeedState>(s);
        let cfg = ctx.config();
        let ex = ctx.exemptions(t);
        let now = ctx.tick();
        if ex.movement() || ex.ice || ex.slime {
            st.carried = now;
            return;
        }
        if t.size() < 24 {
            return;
        }
        let f = t.cur();
        // On a slow computer the averages reach farther back than a second: no flight may be in them.
        if ctx.game() != Game::V1_8_9 && t.last_launch_tick().max(t.last_throw_tick()) >= t.tick_at(20) {
            return;
        }
        let mult = t.max_speed_multiplier(MULTIPLIER_WINDOW);
        let under_ceiling = now - t.last_ceiling_tick() <= CEILING_GRACE_TICKS;
        let stepping_up = now - t.last_step_up_tick() <= STEP_UP_GRACE_TICKS;
        let terrain = if stepping_up { STEP_UP_TOLERANCE } else { 1.0 };
        let modifier = speed_multiplier_source(f);

        // Newer than 1.8.9: a position that comes late, or several that come at once, look like speed as well. Who is faster gets ahead of
        // everybody else, on their own feet, and farther than a connection can hold anything back.
        let game = ctx.game();
        let own_way = now - st.carried - 1;
        let gets_ahead = |least: Tick, most: Tick, last: Tick, limit: &dyn Fn(&PlayerFrame, &PlayerFrame) -> f64| {
            let most = most.min(own_way).min(now - last).min(LONGEST);
            game == Game::V1_8_9 || t.leads(most, limit).iter().any(|x| x.0 >= least && x.1 > AHEAD)
        };

        // Sustained (20 ticks). Head-hitter jumping legitimately exceeds the envelope.
        let avg = t.horizontal_speed_fresh(20);
        let q20 = t.data_quality(20);
        let mut limit = cfg.value(self.air_limit) * mult * terrain;
        let in_the_air = limit;
        if ctx.game() != Game::V1_8_9 && !under_ceiling && q20 >= 0.3 && now - st.last_run >= RUN_EVERY {
            let pace = avg / (mc::SPRINT_JUMP_AVERAGE * mult * terrain);
            if pace >= RUN {
                st.last_run = now;
                ctx.ran(t, pace);
            }
        }
        // Where the others are faster than Minecraft allows as well, it is the server's doing, and this player may be, too.
        let mut pace = 1.0;
        let mut too_fast = !under_ceiling
            && q20 >= 0.3
            && avg > limit
            && now - st.last_sustained >= 20
            && gets_ahead(20, LONGEST, st.last_sustained, &|_, _| limit);
        if too_fast {
            pace = ctx.usual_pace(t);
            limit *= pace;
            too_fast = avg > limit && (pace <= 1.0 || gets_ahead(20, LONGEST, st.last_sustained, &|_, _| limit));
            st.last_sustained = now;
        }
        if too_fast {
            let sev = cpp::clamp((avg / limit - 1.0) / 0.25 + 0.3, 0.3, 1.0) as f32 * (0.6f32 + 0.4f32 * q20);
            ctx.emit(
                t,
                self.i_sustained,
                sev,
                fmt!("Averaged %.2f b/tick for a second", avg),
                fmt!(
                    "%.1f m/s over one second; the limit with %.2fx movement (%s)%s is %.1f m/s.",
                    avg * 20.0,
                    mult,
                    modifier,
                    (if stepping_up { " and stair tolerance" } else { "" }.to_string() + &like_the_others(pace))
                        .as_str(),
                    limit * 20.0
                ),
                vec![
                    V::limited("Average speed", avg, "b/tick", limit),
                    V::expected("Vanilla sprint-jump", mc::SPRINT_JUMP_AVERAGE * mult, "b/tick"),
                    V::plain("Movement multiplier", mult, "x"),
                    V::plain("Data quality", f64::from(q20) * 100.0, "%"),
                ],
                none(),
            );
        }

        // Ground (12 ticks continuously on ground, not sneaking).
        if let Some(g) = t.ground_speed(12).filter(|_| !under_ceiling && !f.sneaking) {
            let q12 = t.data_quality(12);
            let mut glimit = cfg.value(self.ground_limit) * mult;
            let mut pace = 1.0;
            let here = |glimit: f64| {
                let of = move |a: &PlayerFrame, b: &PlayerFrame| {
                    if a.on_ground && b.on_ground { glimit } else { in_the_air.max(glimit) }
                };
                gets_ahead(12, Tick::from(t.ground_ticks() - 4), st.last_ground, &of)
            };
            let mut too_fast = q12 >= 0.3 && g > glimit && now - st.last_ground >= 20 && here(glimit);
            if too_fast {
                pace = ctx.usual_pace(t);
                glimit *= pace;
                too_fast = g > glimit && (pace <= 1.0 || here(glimit));
                st.last_ground = now;
            }
            if too_fast {
                let sev = cpp::clamp((g / glimit - 1.0) / 0.25 + 0.35, 0.35, 1.0) as f32 * (0.6f32 + 0.4f32 * q12);
                ctx.emit(
                    t,
                    self.i_ground,
                    sev,
                    fmt!("%.2f b/tick without leaving the ground", g),
                    fmt!(
                        "Stayed on the ground for 12 ticks at %.2f b/tick. Sprinting tops out at 0.28; with %.2fx movement (%s)%s the limit is %.2f.",
                        g,
                        mult,
                        modifier,
                        like_the_others(pace).as_str(),
                        glimit
                    ),
                    vec![
                        V::limited("Ground speed", g, "b/tick", glimit),
                        V::expected("Vanilla sprint", mc::SPRINT_GROUND_SPEED * mult, "b/tick"),
                        V::plain("Movement multiplier", mult, "x"),
                        V::plain("Data quality", f64::from(q12) * 100.0, "%"),
                    ],
                    none(),
                );
            }
        }

        // Burst (4 ticks), only on regular data: a burst is exactly what a lag catch-up looks like.
        let b = t.horizontal_speed_fresh(4);
        let mut blimit = cfg.value(self.burst_limit) * mult;
        let mut too_far = t.data_quality(8) >= 0.9
            && b > blimit
            && b < 4.0
            && now - st.last_burst >= 40
            && gets_ahead(4, 12, st.last_burst, &|_, _| in_the_air);
        if too_far {
            st.last_burst = now;
            blimit *= ctx.usual_pace(t);
            too_far = b > blimit;
        }
        if too_far {
            ctx.emit(
                t,
                self.i_burst,
                cpp::clamp(b / (blimit * 2.0), 0.3, 1.0) as f32,
                fmt!("Moved %.2f b/tick for 4 ticks", b),
                text("A short burst beyond any vanilla speed, too small to be a teleport, with regular position updates."),
                vec![V::limited("Burst speed", b, "b/tick", blimit), V::plain("Movement multiplier", mult, "x")],
                none(),
            );
        }
    }
}
