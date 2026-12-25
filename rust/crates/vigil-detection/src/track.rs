//! `src/detection/track.{h,cpp}`: per-player history and derived signals.

use std::collections::VecDeque;
use std::sync::OnceLock;

use crate::body::{self, Body};
use crate::cpp;
use crate::rules::Game;
use crate::types::{PlayerFrame, Tick, Vec3, mc, pos, speed_multiplier};

/// A completed (or in-progress) airborne segment between two ground contacts.
#[derive(Clone, Debug, PartialEq)]
pub struct AirSegment {
    pub takeoff_tick: Tick,
    pub land_tick: Tick,
    pub takeoff_y: f64,
    pub land_y: f64,
    pub apex_y: f64,
    pub air_ticks: i32,
    pub horizontal_distance: f64,
    pub start_velocity: Vec3,
    pub end_velocity: Vec3,
    /// How many times faster the start can have been than it looked, and how many times slower the end (at most 1).
    pub start_doubt: f64,
    pub end_doubt: f64,
    pub max_gap: i32,
    /// How high above the ground they were when they were first seen in the air.
    pub first_seen: f64,
    /// For how many ticks before that nothing had come from them.
    pub silent_before: i32,
    pub ground_ticks_before: i32,
    pub jumped: bool,
    pub clean: bool,
    pub ceiling_at_takeoff: bool,
    pub jump_boost: i32,
    pub speed_amp: i32,
    pub data_gaps: i32,
}

impl Default for AirSegment {
    fn default() -> Self {
        AirSegment {
            takeoff_tick: 0,
            land_tick: 0,
            takeoff_y: 0.0,
            land_y: 0.0,
            apex_y: 0.0,
            air_ticks: 0,
            horizontal_distance: 0.0,
            start_velocity: Vec3::default(),
            end_velocity: Vec3::default(),
            start_doubt: 1.0,
            end_doubt: 1.0,
            max_gap: 0,
            first_seen: 0.0,
            silent_before: 0,
            ground_ticks_before: 0,
            jumped: false,
            clean: true,
            ceiling_at_takeoff: false,
            jump_boost: -1,
            speed_amp: -1,
            data_gaps: 0,
        }
    }
}

pub const CAPACITY: usize = 200;
/// Rises by so much in two ticks (blocks): a jump does 0.75, with Jump Boost II 1.15.
const THROWN: f64 = 1.2;

#[derive(Clone, Debug)]
pub struct PlayerTrack {
    entity_id: i32,
    frames: VecDeque<PlayerFrame>,
    bodies: VecDeque<Body>,
    ticks: VecDeque<Tick>,
    update_ticks: VecDeque<Tick>,
    swing_ticks: VecDeque<Tick>,
    air_segments: VecDeque<AirSegment>,
    current_air: AirSegment,
    airborne: bool,
    ground_ticks: i32,
    air_ticks: i32,
    /// See [`PlayerTrack::set_careful`].
    careful: bool,
    /// How far the last position that arrived was above the one before it.
    last_rise: f64,
    /// The ground was touched between the last two positions, at this height.
    touched: Option<f64>,
    swing_started: bool,
    hurt_started: bool,
    took_off: bool,
    landed: bool,
    teleported: bool,
    position_updated: bool,
    last_swing_tick: Tick,
    last_hurt_tick: Tick,
    last_teleport_tick: Tick,
    first_tick: Tick,
    last_ice_tick: Tick,
    last_slime_tick: Tick,
    last_liquid_tick: Tick,
    last_climb_tick: Tick,
    last_web_tick: Tick,
    last_ride_tick: Tick,
    last_launch_tick: Tick,
    last_throw_tick: Tick,
    last_ceiling_tick: Tick,
    last_step_up_tick: Tick,
    block_start_tick: Tick,
    use_start_tick: Tick,
}

impl Default for PlayerTrack {
    fn default() -> Self {
        PlayerTrack {
            entity_id: -1,
            frames: VecDeque::new(),
            bodies: VecDeque::new(),
            ticks: VecDeque::new(),
            update_ticks: VecDeque::new(),
            swing_ticks: VecDeque::new(),
            air_segments: VecDeque::new(),
            current_air: AirSegment::default(),
            airborne: false,
            ground_ticks: 0,
            air_ticks: 0,
            careful: false,
            last_rise: 0.0,
            touched: None,
            swing_started: false,
            hurt_started: false,
            took_off: false,
            landed: false,
            teleported: false,
            position_updated: false,
            last_swing_tick: -1000,
            last_hurt_tick: -1000,
            last_teleport_tick: -1000,
            first_tick: 0,
            last_ice_tick: -1000,
            last_slime_tick: -1000,
            last_liquid_tick: -1000,
            last_climb_tick: -1000,
            last_web_tick: -1000,
            last_ride_tick: -1000,
            last_launch_tick: -1000,
            last_throw_tick: -1000,
            last_ceiling_tick: -1000,
            last_step_up_tick: -1000,
            block_start_tick: -1000,
            use_start_tick: -1000,
        }
    }
}

fn empty_frame() -> &'static PlayerFrame {
    static EMPTY: OnceLock<PlayerFrame> = OnceLock::new();
    EMPTY.get_or_init(PlayerFrame::default)
}

/// Somebody can catch up so many ticks at once whom their connection held back, and it is looked for in so many ticks before (`leads`).
const CATCH_UP: f64 = 10.0;
const FELL_BEHIND: Tick = 60;
/// Positions come every second tick, or a tick later; after a longer silence (ticks) with a way in it (blocks a tick) a connection held them up.
/// Who stood still and was pushed then comes less far.
const HELD_UP: Tick = 4;
const MEANWHILE: f64 = 0.12;

impl PlayerTrack {
    pub fn entity_id(&self) -> i32 {
        self.entity_id
    }
    pub fn uuid(&self) -> &[u8] {
        &self.cur().uuid
    }
    pub fn name(&self) -> &[u8] {
        &self.cur().name
    }
    pub fn size(&self) -> i32 {
        self.frames.len() as i32
    }
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
    pub fn has(&self, k: i32) -> bool {
        k < self.size()
    }

    fn at(&self, k: i32) -> usize {
        let k = cpp::clamp(k, 0, self.size() - 1);
        self.frames.len() - 1 - k as usize
    }

    /// `back(k)`: k ticks back (clamped), 0 = current.
    pub fn back(&self, k: i32) -> &PlayerFrame {
        if self.frames.is_empty() {
            return empty_frame();
        }
        &self.frames[self.at(k)]
    }
    pub fn cur(&self) -> &PlayerFrame {
        self.back(0)
    }
    /// The body that belongs to `back(k)`.
    pub fn body(&self, k: i32) -> Body {
        if self.bodies.is_empty() {
            return body::of_1_8_9(empty_frame());
        }
        self.bodies[self.at(k)]
    }
    pub fn tick_at(&self, k: i32) -> Tick {
        if self.ticks.is_empty() {
            return 0;
        }
        self.ticks[self.at(k)]
    }
    /// The `k` of `back(k)` for what was seen at `tick`, or last before it; `size()` when nothing is that old. A computer that is too slow shows
    /// Vigil not every tick, so there are fewer frames than ticks. 1.8.9 counts one frame for each tick, as it always did.
    pub fn back_to(&self, game: Game, tick: Tick) -> i32 {
        if game == Game::V1_8_9 {
            return (self.tick_at(0) - tick) as i32;
        }
        (0..self.size()).find(|&k| self.tick_at(k) <= tick).unwrap_or(self.size())
    }

    /// The same for exactly this tick.
    pub fn exactly_at(&self, tick: Tick) -> Option<i32> {
        let k = self.back_to(Game::V1_21_11, tick);
        (self.has(k) && self.tick_at(k) == tick).then_some(k)
    }

    pub fn update_tick_at(&self, k: i32) -> Tick {
        if self.update_ticks.is_empty() {
            return 0;
        }
        self.update_ticks[self.at(k)]
    }

    pub fn horizontal_speed(&self, window: i32) -> f64 {
        if self.size() < 2 {
            return 0.0;
        }
        let window = cpp::clamp(window, 1, self.size() - 1);
        let ticks = (self.tick_at(0) - self.tick_at(window)) as f64;
        if ticks <= 0.0 {
            return 0.0;
        }
        (pos(self.back(0)) - pos(self.back(window))).horizontal_length() / ticks
    }

    pub fn displacement(&self, window: i32) -> Vec3 {
        if self.size() < 2 {
            return Vec3::default();
        }
        let window = cpp::clamp(window, 1, self.size() - 1);
        pos(self.back(0)) - pos(self.back(window))
    }

    pub fn velocity(&self, k: i32, span: i32) -> Vec3 {
        if self.size() < 2 {
            return Vec3::default();
        }
        let span = cpp::max(1, span);
        let a = cpp::clamp(k, 0, self.size() - 1);
        let b = cpp::clamp(k + span, 0, self.size() - 1);
        let ticks = (self.tick_at(a) - self.tick_at(b)) as f64;
        if ticks <= 0.0 {
            return Vec3::default();
        }
        (pos(self.back(a)) - pos(self.back(b))) * (1.0 / ticks)
    }

    pub fn horizontal_speed_fresh(&self, window: i32) -> f64 {
        if self.size() < 2 {
            return 0.0;
        }
        let window = cpp::clamp(window, 1, self.size() - 1);
        let ue = self.update_tick_at(0);
        let us = self.update_tick_at(window);
        let elapsed = (ue - us) as f64;
        if elapsed <= 0.0 {
            return 0.0;
        }
        (pos(self.back(0)) - pos(self.back(window))).horizontal_length() / elapsed
    }

    /// The speed over so many ticks on the ground. A position that comes a tick late makes the way after it look faster than it was; where
    /// that counts, it is the lowest speed of several ways, which begin at different positions. `None`: not on the ground for long enough.
    pub fn ground_speed(&self, window: i32) -> Option<f64> {
        let windows = window..=if self.careful { window + 4 } else { window };
        (self.ground_ticks >= *windows.end())
            .then(|| windows.map(|w| self.horizontal_speed_fresh(w)).fold(f64::INFINITY, f64::min))
    }

    /// Newer than 1.8.9: how many ticks somebody is ahead of the fastest that anybody can go, at the end of each way that began in the last
    /// `most` ticks; with how long that way took, the shortest first. `limit` is how fast that is (blocks a tick) between two positions, the
    /// older one first. What a connection does is not counted: one leap in the way, and what they fell behind before it.
    pub fn leads(&self, most: Tick, limit: impl Fn(&PlayerFrame, &PlayerFrame) -> f64) -> Vec<(Tick, f64)> {
        let (mut leads, mut k, mut ahead, mut leap) = (Vec::new(), 0, 0.0, 0.0f64);
        let arrived = |k: i32| self.update_tick_at(k);
        while let Some(before) = (k + 1..self.size()).find(|&b| arrived(b) != arrived(k)) {
            let (from, to) = (self.back(before), self.back(k));
            let gained =
                (pos(to) - pos(from)).horizontal_length() / limit(from, to) - (arrived(k) - arrived(before)) as f64;
            (ahead, leap, k) = (ahead + gained, leap.max(gained), before);
            let took = arrived(0) - arrived(k);
            if took > most + FELL_BEHIND {
                break;
            }
            leads.push((took, ahead - leap));
        }
        let without = |i: usize| {
            let (took, ahead) = leads[i];
            let before = leads[i..].iter().take_while(|x| x.0 <= took + FELL_BEHIND).map(|x| x.1);
            (took, before.fold(f64::INFINITY, f64::min).max(ahead - CATCH_UP))
        };
        (0..leads.len()).map(without).take_while(|x| x.0 <= most).collect()
    }

    /// How far they came since all of this has been so, but for what is unusual about the greatest step, and in how many ticks.
    pub fn way_while(&self, so: impl Fn(&PlayerFrame) -> bool) -> (f64, Tick) {
        let since = (0..self.size()).take_while(|&k| so(self.back(k))).last().unwrap_or(0);
        let mut steps: Vec<f64> =
            (0..since).map(|k| (pos(self.back(k)) - pos(self.back(k + 1))).horizontal_length()).collect();
        steps.sort_by(f64::total_cmp);
        if let [.., usual, last] = &mut steps[..] {
            *last = *usual;
        }
        (steps.iter().sum(), self.tick_at(0) - self.tick_at(since))
    }

    /// Newer than 1.8.9: whether something arrived from tick `from` to tick `to` that the connection had held up. What they did meanwhile came
    /// at once, and of the things that were changed twice in that time only the last is seen.
    pub fn held_up(&self, from: Tick, to: Tick) -> bool {
        (0..self.size() - 1).take_while(|&k| self.tick_at(k) >= from).any(|k| {
            let (at, last) = (self.update_tick_at(k), self.update_tick_at(k + 1));
            at <= to
                && at - last >= HELD_UP
                && (pos(self.back(k)) - pos(self.back(k + 1))).horizontal_length() > MEANWHILE * (at - last) as f64
        })
    }

    pub fn velocity_fresh(&self, k: i32, span: i32) -> Vec3 {
        self.moved(k, span).map_or(Vec3::default(), |(way, ticks)| way * (1.0 / ticks as f64))
    }

    /// How far they came between two positions, and in how many ticks.
    fn moved(&self, k: i32, span: i32) -> Option<(Vec3, Tick)> {
        if self.size() < 2 {
            return None;
        }
        let a = cpp::clamp(k, 0, self.size() - 1);
        let mut b = cpp::clamp(k + cpp::max(1, span), 0, self.size() - 1);
        let ua = self.update_tick_at(a);
        while b < self.size() - 1 && b < k + span + 4 && self.update_tick_at(b) == ua {
            b += 1;
        }
        let ub = self.update_tick_at(b);
        (ua > ub).then(|| (pos(self.back(a)) - pos(self.back(b)), ua - ub))
    }

    /// The speed at one end of a jump, and by how much it can be wrong: positions come every second tick, and each can come a tick late, so
    /// over four ticks an even run can seem to speed up by half. `late` is -1 for the fastest it can have been, 1 for the slowest.
    fn speed_in_the_air(&self, k: i32, late: Tick) -> (Vec3, f64) {
        let Some((way, ticks)) = self.moved(k, 4) else { return (Vec3::default(), 1.0) };
        let doubt = if self.careful { ticks as f64 / (ticks + late).max(1) as f64 } else { 1.0 };
        ((way * (1.0 / ticks as f64)).horizontal(), doubt)
    }

    pub fn max_update_gap(&self, window: i32) -> i32 {
        if self.size() < 2 {
            return 0;
        }
        let window = cpp::clamp(window, 1, self.size() - 1);
        let mut prev = self.update_tick_at(0);
        let mut gap = (self.tick_at(0) - prev) as i32;
        for k in 1..=window {
            let u = self.update_tick_at(k);
            if u != prev {
                gap = cpp::max(gap, (prev - u) as i32);
                prev = u;
            }
        }
        gap
    }

    pub fn data_quality(&self, window: i32) -> f32 {
        let g = self.max_update_gap(window);
        if g <= 3 {
            return 1.0;
        }
        cpp::clamp(1.0f32 - (g - 3) as f32 / 9.0, 0.0, 1.0)
    }

    pub fn max_speed_multiplier(&self, window: i32) -> f64 {
        let mut m = 1.0;
        let n = cpp::min(window, self.size() - 1);
        let mut k = 0;
        while k <= n {
            m = cpp::max(m, speed_multiplier(self.back(k)));
            k += 1;
        }
        m
    }

    pub fn swing_started(&self) -> bool {
        self.swing_started
    }
    pub fn hurt_started(&self) -> bool {
        self.hurt_started
    }
    pub fn took_off(&self) -> bool {
        self.took_off
    }
    pub fn landed(&self) -> bool {
        self.landed
    }
    pub fn teleported(&self) -> bool {
        self.teleported
    }
    pub fn position_updated(&self) -> bool {
        self.position_updated
    }
    pub fn last_swing_tick(&self) -> Tick {
        self.last_swing_tick
    }
    pub fn last_hurt_tick(&self) -> Tick {
        self.last_hurt_tick
    }
    pub fn last_teleport_tick(&self) -> Tick {
        self.last_teleport_tick
    }
    pub fn first_tick(&self) -> Tick {
        self.first_tick
    }
    pub fn last_ice_tick(&self) -> Tick {
        self.last_ice_tick
    }
    pub fn last_slime_tick(&self) -> Tick {
        self.last_slime_tick
    }
    pub fn last_liquid_tick(&self) -> Tick {
        self.last_liquid_tick
    }
    pub fn last_climb_tick(&self) -> Tick {
        self.last_climb_tick
    }
    pub fn last_web_tick(&self) -> Tick {
        self.last_web_tick
    }
    pub fn last_ride_tick(&self) -> Tick {
        self.last_ride_tick
    }
    /// The last tick in which something other than the legs moved the player, or in which they had not landed since.
    pub fn last_launch_tick(&self) -> Tick {
        self.last_launch_tick
    }
    /// The last tick of a flight that began with a throw no jump explains: a wind charge, a mace with Wind Burst.
    /// Something beside them has just burst that can lift them.
    pub fn beside_a_burst(&mut self) {
        self.last_throw_tick = self.ticks.back().copied().unwrap_or(self.last_throw_tick);
    }
    pub fn last_throw_tick(&self) -> Tick {
        self.last_throw_tick
    }
    pub fn last_ceiling_tick(&self) -> Tick {
        self.last_ceiling_tick
    }
    pub fn last_step_up_tick(&self) -> Tick {
        self.last_step_up_tick
    }
    pub fn last_block_start_tick(&self) -> Tick {
        self.block_start_tick
    }
    pub fn last_use_start_tick(&self) -> Tick {
        self.use_start_tick
    }
    pub fn swing_ticks(&self) -> &VecDeque<Tick> {
        &self.swing_ticks
    }
    pub fn air_segments(&self) -> &VecDeque<AirSegment> {
        &self.air_segments
    }
    pub fn airborne(&self) -> bool {
        self.airborne
    }
    pub fn current_air(&self) -> &AirSegment {
        &self.current_air
    }
    pub fn ground_ticks(&self) -> i32 {
        self.ground_ticks
    }
    pub fn air_ticks(&self) -> i32 {
        self.air_ticks
    }

    /// Whether the track allows for what positions leave out. A server passes on where somebody is every second tick, with whether they stood
    /// on the ground at that moment. Who jumps without a pause does so for one tick of twelve: the server's rhythm either shows every one of
    /// these ticks or none, and then ten jumps look like a single one of 120 ticks. And a position can come a tick late, which looks like speed.
    /// The C++ engine knew neither, and what it found is still compared without.
    pub fn set_careful(&mut self, on: bool) {
        self.careful = on;
    }

    pub fn push(&mut self, f: &PlayerFrame, body: Body, tick: Tick) {
        let had_prev = !self.frames.is_empty();
        let prev_tick = self.ticks.back().copied().unwrap_or(tick);
        if self.frames.is_empty() {
            self.first_tick = tick;
        }
        self.entity_id = f.entity_id;

        // `prev` is the previous frame; it stays valid in C++ across the push (deque references
        // survive push_back and the front pop). Here the fields it is read for are copied first.
        let (prev_swing, prev_progress, prev_hurt, prev_pos, prev_blocking, prev_using) = match self.frames.back() {
            Some(p) => (p.swing_in_progress, p.swing_progress, p.hurt_time, pos(p), p.blocking, p.using_item),
            None => (false, 0, 0, Vec3::default(), false, false),
        };

        self.swing_started = false;
        if had_prev {
            let began = f.swing_in_progress && !prev_swing;
            let restarted = f.swing_in_progress && prev_swing && f.swing_progress < prev_progress;
            self.swing_started = began || restarted;
        }
        if self.swing_started {
            self.last_swing_tick = tick;
            self.swing_ticks.push_back(tick);
            while self.swing_ticks.len() > 120 {
                self.swing_ticks.pop_front();
            }
        }

        self.hurt_started = had_prev && f.hurt_time > prev_hurt && f.hurt_time >= mc::HURT_TIME_MAX - 2;
        if self.hurt_started {
            self.last_hurt_tick = tick;
        }

        let fp = pos(f);
        self.position_updated = had_prev
            && ((fp.x - prev_pos.x).abs() > 1e-9
                || (fp.y - prev_pos.y).abs() > 1e-9
                || (fp.z - prev_pos.z).abs() > 1e-9);

        self.teleported = false;
        if had_prev {
            let jump = (fp - prev_pos).length();
            let per_tick = jump / cpp::max::<Tick>(1, tick - prev_tick) as f64;
            if jump > 8.0 || per_tick > 4.0 {
                self.teleported = true;
                self.last_teleport_tick = tick;
            }
        }

        if mc::is_ice(f.block_below) {
            self.last_ice_tick = tick;
        }
        if mc::is_slime(f.block_below) {
            self.last_slime_tick = tick;
        }
        if f.in_water || f.in_lava {
            self.last_liquid_tick = tick;
        }
        if f.on_ladder {
            self.last_climb_tick = tick;
        }
        if f.in_web {
            self.last_web_tick = tick;
        }
        if f.riding {
            self.last_ride_tick = tick;
        }
        if body.launched || (self.last_launch_tick == prev_tick && !f.on_ground) {
            self.last_launch_tick = tick;
        }
        let two_ago = self.frames.len().checked_sub(2).filter(|i| self.ticks[*i] >= tick - 2);
        if two_ago.is_some_and(|i| f.pos[1] - self.frames[i].pos[1] > THROWN && !self.teleported)
            || (self.last_throw_tick == prev_tick && !f.on_ground)
        {
            self.last_throw_tick = tick;
        }
        if mc::is_solidish(f.block_above_head) {
            self.last_ceiling_tick = tick;
        }
        if f.blocking && (!had_prev || !prev_blocking) {
            self.block_start_tick = tick;
        }
        if f.using_item && (!had_prev || !prev_using) {
            self.use_start_tick = tick;
        }

        let received = if !had_prev || self.position_updated || self.update_ticks.is_empty() {
            tick
        } else {
            *self.update_ticks.back().expect("non-empty")
        };
        // updateAir reads only prev->pos and prev->blockAboveHead.
        let prev = self.frames.back().map(|p| (pos(p), p.block_above_head));
        self.frames.push_back(f.clone());
        self.bodies.push_back(body);
        self.ticks.push_back(tick);
        self.update_ticks.push_back(received);
        while self.frames.len() > CAPACITY {
            self.frames.pop_front();
            self.bodies.pop_front();
            self.ticks.pop_front();
            self.update_ticks.pop_front();
        }

        self.update_air(f, prev, tick);
    }

    /// The height of the ground that somebody touched between the last two positions, neither of which showed it: they were falling and now
    /// they rise, and nothing but a jump explains it.
    fn unseen_touch(&mut self, f: &PlayerFrame, low: Vec3, tick: Tick) -> Option<f64> {
        if !self.position_updated {
            return None;
        }
        let rise = pos(f).y - low.y;
        let fell = std::mem::replace(&mut self.last_rise, rise);
        let lately = |t: Tick| tick - t <= 10;
        let otherwise = self.teleported
            || lately(self.last_hurt_tick)
            || lately(self.last_launch_tick)
            || lately(self.last_ride_tick)
            || lately(self.last_liquid_tick)
            || lately(self.last_climb_tick)
            || lately(self.last_web_tick);
        if !self.airborne || f.on_ground || otherwise || fell > -0.15 || rise < 0.15 {
            return None;
        }
        // The next tick of the fall would have been half a block at most. The ground they left lies in there: they are back on it.
        let ground = self.current_air.takeoff_y;
        Some(if (low.y - 0.5..=low.y + 0.001).contains(&ground) { ground } else { low.y })
    }

    /// `prev`: the previous frame's position and block above the head.
    fn update_air(&mut self, f: &PlayerFrame, prev: Option<(Vec3, i32)>, tick: Tick) {
        self.took_off = false;
        self.landed = false;
        let Some((pp, prev_above)) = prev else {
            self.airborne = !f.on_ground;
            return;
        };
        let touch = if self.careful { self.unseen_touch(f, pp, tick) } else { None };
        let touched = self.touched.take();
        if self.teleported || self.hurt_started || f.riding || f.in_water || f.in_lava || f.on_ladder || f.in_web {
            self.current_air.clean = false;
        }
        let fp = pos(f);

        if self.airborne {
            self.air_ticks += 1;
            self.current_air.air_ticks = (tick - self.current_air.takeoff_tick) as i32;
            self.current_air.apex_y = cpp::max(self.current_air.apex_y, fp.y);
            self.current_air.horizontal_distance += (fp - pp).horizontal_length();
            if !self.position_updated {
                self.current_air.data_gaps += 1;
            }
            let last_update = *self.update_ticks.back().expect("pushed");
            self.current_air.max_gap = cpp::max(self.current_air.max_gap, (tick - last_update) as i32);
            if self.current_air.air_ticks == 5 {
                (self.current_air.start_velocity, self.current_air.start_doubt) = self.speed_in_the_air(0, -1);
            }
            if f.potions.jump_boost > self.current_air.jump_boost {
                self.current_air.jump_boost = f.potions.jump_boost;
            }
            if mc::is_solidish(f.block_above_head) && fp.y - self.current_air.takeoff_y < 0.6 {
                self.current_air.ceiling_at_takeoff = true;
            }
            if f.on_ground || touch.is_some() {
                if touch.is_some() {
                    // The moment and the speeds at both ends are not known well enough to judge the jump itself.
                    self.current_air.clean = false;
                    self.touched = touch;
                }
                self.airborne = false;
                self.landed = true;
                self.current_air.land_tick = tick;
                self.current_air.land_y = touch.unwrap_or(fp.y);
                (self.current_air.end_velocity, self.current_air.end_doubt) =
                    if self.current_air.air_ticks >= 9 { self.speed_in_the_air(1, 1) } else { (Vec3::default(), 1.0) };
                if self.current_air.land_y > self.current_air.takeoff_y + 0.4 {
                    self.last_step_up_tick = tick;
                }
                self.air_segments.push_back(self.current_air.clone());
                while self.air_segments.len() > 24 {
                    self.air_segments.pop_front();
                }
                self.ground_ticks = 1;
                self.air_ticks = 0;
            }
        } else if !f.on_ground {
            self.airborne = true;
            self.took_off = true;
            self.air_ticks = 1;
            self.current_air = AirSegment {
                takeoff_tick: tick - 1,
                takeoff_y: touched.unwrap_or(pp.y),
                apex_y: cpp::max(pp.y, fp.y),
                first_seen: fp.y - touched.unwrap_or(pp.y),
                silent_before: (tick - self.update_tick_at(1)) as i32,
                ground_ticks_before: self.ground_ticks,
                jumped: touched.is_some() || fp.y > pp.y + 0.1,
                ceiling_at_takeoff: mc::is_solidish(prev_above),
                jump_boost: f.potions.jump_boost,
                speed_amp: f.potions.speed,
                clean: !(self.hurt_started || self.teleported || touched.is_some()),
                ..AirSegment::default()
            };
            self.ground_ticks = 0;
        } else {
            self.ground_ticks += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How high each tick of a jump on flat ground is, from the ground to the ground.
    const JUMP: [f64; 12] = [0.0, 0.42, 0.7532, 1.0013, 1.1661, 1.2492, 1.2522, 1.1768, 1.0244, 0.7967, 0.4952, 0.1213];

    /// Somebody who jumps ten times without a pause, as others see it: every second tick, beginning with `phase`.
    fn hopping(phase: usize, careful: bool, change: impl Fn(usize, &mut PlayerFrame)) -> PlayerTrack {
        let mut t = PlayerTrack::default();
        t.set_careful(careful);
        let mut f = PlayerFrame { entity_id: 7, on_ground: true, pos: [0.0, 64.0, 0.0], ..PlayerFrame::default() };
        for tick in 0..120 {
            if tick % 2 == phase {
                f.pos = [0.3 * tick as f64, 64.0 + JUMP[tick % 12], 0.0];
                f.on_ground = tick % 12 == 0;
            }
            f.hurt_time = 0;
            change(tick, &mut f);
            t.push(&f, body::of_1_8_9(&f), tick as Tick);
        }
        t
    }

    #[test]
    fn jumps_whose_landings_nobody_shows_are_still_jumps() {
        let unseen = hopping(1, true, |_, _| {});
        let all = unseen.air_segments();
        assert_eq!(all.len(), 9);
        for jump in all {
            assert!((11..=13).contains(&jump.air_ticks) && jump.jumped, "{jump:?}");
            assert!(jump.land_y == jump.takeoff_y && !jump.clean, "{jump:?}");
            let speed = jump.horizontal_distance / f64::from(jump.air_ticks);
            assert!((speed - 0.3).abs() < 0.03, "{speed}");
        }
        assert!(unseen.air_ticks() < 12);
        assert_eq!(hopping(1, false, |_, _| {}).air_segments().len(), 0, "as it was in C++");
    }

    #[test]
    fn a_position_that_comes_a_tick_late_is_no_speed_gained() {
        // Seen in 26.3: an even sprint-jump, whose second position in the air came a tick late.
        let way = [0.0, 0.914, 0.914, 0.914, 1.62, 1.62, 2.3, 2.3, 2.96, 2.96, 3.6, 3.6, 4.23];
        let high = [0.0, 0.42, 0.42, 0.42, 1.0, 1.0, 1.25, 1.25, 1.18, 1.18, 0.8, 0.8, 0.0];
        let gained = |careful: bool| {
            let mut t = PlayerTrack::default();
            t.set_careful(careful);
            for tick in 0..way.len() {
                let f = PlayerFrame {
                    entity_id: 7,
                    on_ground: high[tick] == 0.0,
                    pos: [way[tick], 64.0 + high[tick], 0.0],
                    ..PlayerFrame::default()
                };
                t.push(&f, body::of_1_8_9(&f), tick as Tick);
            }
            let jump = t.air_segments().back().expect("a jump").clone();
            jump.end_velocity.horizontal_length() * jump.end_doubt
                - jump.start_velocity.horizontal_length() * jump.start_doubt
        };
        assert!(gained(true) < 0.0 && gained(false) > 0.08, "{} {}", gained(true), gained(false));
    }

    #[test]
    fn landings_that_are_shown_stay_as_they_are() {
        // Only how sure the speeds at both ends are is new, see `speed_in_the_air`.
        let shown = |careful: bool| {
            let still = |s: &AirSegment| AirSegment { start_doubt: 1.0, end_doubt: 1.0, ..s.clone() };
            hopping(0, careful, |_, _| {}).air_segments().iter().map(still).collect::<Vec<_>>()
        };
        assert_eq!(shown(true), shown(false));
        let with = hopping(0, true, |_, _| {});
        assert!(with.air_segments().len() == 9 && with.air_segments().iter().all(|s| s.clean));
    }

    #[test]
    fn a_hit_or_a_ride_lifts_somebody_without_the_ground() {
        let hit = hopping(1, true, |tick, f| f.hurt_time = if tick % 12 == 1 { 10 } else { 0 });
        assert_eq!(hit.air_segments().len(), 0);
        assert_eq!(hopping(1, true, |_, f| f.riding = true).air_segments().len(), 0);
        assert_eq!(hopping(1, true, |_, f| f.in_water = true).air_segments().len(), 0);
    }

    #[test]
    fn a_position_that_comes_a_tick_late_is_no_speed_on_the_ground() {
        // An even sprint of 0.281 blocks a tick. The position of tick 30 comes a tick later than the others do.
        let fastest = |careful: bool, speed: f64| {
            let mut t = PlayerTrack::default();
            t.set_careful(careful);
            let mut f = PlayerFrame { entity_id: 7, on_ground: true, pos: [0.0, 64.0, 0.0], ..PlayerFrame::default() };
            let mut fastest = 0.0f64;
            for tick in 0..60 {
                let sent = if tick == 31 { 30 } else { tick };
                if sent % 2 == 0 && tick != 30 {
                    f.pos[0] = speed * f64::from(sent);
                }
                t.push(&f, body::of_1_8_9(&f), Tick::from(tick));
                fastest = fastest.max(t.ground_speed(12).unwrap_or(0.0));
            }
            fastest
        };
        assert!(
            fastest(false, 0.281) > 0.30 && fastest(true, 0.281) < 0.29,
            "{} {}",
            fastest(false, 0.281),
            fastest(true, 0.281)
        );
        assert!(fastest(true, 0.36) > 0.35, "who is faster still is: {}", fastest(true, 0.36));
    }
}
