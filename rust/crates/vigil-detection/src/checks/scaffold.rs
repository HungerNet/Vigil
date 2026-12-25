//! `checks/scaffold.cpp` — Keep-Y, flat scaffold and LegitScaff (automated edge sneaking).

use super::prelude::*;
use crate::types::speed_multiplier;

pub fn placement_swing(t: &PlayerTrack, min_pitch: f64) -> bool {
    let f = t.cur();
    t.swing_started() && mc::is_block_item(f.held_item) && f64::from(f.pitch) >= min_pitch
}

// ── Keep-Y ───────────────────────────────────────────────────────────────────────────────────

#[derive(Default)]
struct KeepYState {
    active: bool,
    placements: i32,
    start_y: f64,
    start: Tick,
}

#[derive(Debug, Default)]
struct KeepY {
    i_jump: i32,
    pitch: ParamId,
    placed: ParamId,
    speed: ParamId,
    max_gain: ParamId,
}

pub fn make_keep_y() -> Check {
    let mut b = CheckBase::new(
        "keepy",
        "Scaffold (Keep-Y)",
        CheckCategory::World,
        "Bridging while jumping without gaining height",
        "Watches jumps taken while looking down with blocks in hand. Placing several blocks during one jump and landing back at the starting height, at sprinting speed, is the signature of scaffolds that keep the player's Y level fixed. Legitimate jump-bridging is slower; the speed requirement and the evidence gate separate the two.",
    );
    b.def_alert = 72.0;
    b.def_half_life = 30.0;
    b.def_min_evidence = 4;
    Check::new(b, Box::new(KeepY::default()))
}

impl CheckImpl for KeepY {
    fn create_state(&self) -> Box<dyn Any> {
        Box::new(KeepYState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_jump = r.indicator(
            "flat_jump",
            "Flat jump bridge",
            "Several placements in one jump that landed at the takeoff height.",
            1.0,
        );
        self.pitch = r.float(
            "pitch",
            "Look-down angle",
            55.0,
            range(30.0, 90.0, 1.0, 0, "°"),
            "Minimum pitch (looking down) for a jump to be considered a bridging jump.",
        );
        self.placed = r.int(
            "placements",
            "Placements per jump",
            3,
            range(2.0, 8.0, 1.0, 0, "blocks"),
            "Blocks that must be placed during one jump.",
        );
        r.preset(self.placed, 4.0, 3.0, 2.0);
        self.speed = r.float(
            "minSpeed",
            "Minimum speed",
            0.24,
            range(0.1, 0.5, 0.01, 2, "b/tick"),
            "Average horizontal speed during the jump. Separates scaffolds from legitimate jump-bridging.",
        );
        self.max_gain = r.float_in(
            "maxGain",
            "Height tolerance",
            0.3,
            range(0.05, 1.0, 0.05, 2, "blocks"),
            "Maximum height difference between takeoff and landing.",
            "Detection",
            true,
        );
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<KeepYState>(s);
        let cfg = ctx.config();
        let f = t.cur();
        let ex = ctx.exemptions(t);
        if ex.movement() {
            st.active = false;
            return;
        }
        if t.took_off()
            && t.current_air().jumped
            && mc::is_block_item(f.held_item)
            && f64::from(f.pitch) >= cfg.value(self.pitch)
        {
            st.active = true;
            st.placements = 0;
            st.start_y = t.current_air().takeoff_y;
            st.start = ctx.tick();
        }
        if !st.active {
            return;
        }
        if placement_swing(t, cfg.value(self.pitch)) {
            st.placements += 1;
        }
        if ctx.tick() - st.start > 40 {
            st.active = false;
            return;
        }
        if !t.landed() {
            return;
        }
        st.active = false;
        let seg = t.air_segments().back().expect("landed");
        let gain = seg.land_y - st.start_y;
        let speed = if seg.air_ticks > 0 { seg.horizontal_distance / f64::from(seg.air_ticks) } else { 0.0 };
        if ctx.debug_enabled() {
            let line = fmt!("keepy placed=%d gain=%.2f speed=%.3f air=%d", st.placements, gain, speed, seg.air_ticks);
            ctx.debug(t, line);
        }
        if st.placements >= cfg.i(self.placed)
            && gain.abs() <= cfg.value(self.max_gain)
            && speed >= cfg.value(self.speed)
        {
            ctx.emit(
                t,
                self.i_jump,
                cpp::clamp(f64::from(st.placements) / (cfg.value(self.placed) * 1.6), 0.4, 1.0) as f32,
                fmt!("Placed %d blocks in one jump at %.2f b/tick", st.placements, speed),
                fmt!(
                    "Placed %d blocks during one jump and landed level (%+.2f), moving %.2f b/tick while looking %.0f° down. Keeping height and pace while placing mid-jump needs instant, perfect aim.",
                    st.placements,
                    gain,
                    speed,
                    f.pitch
                ),
                vec![
                    V::limited("Placements", f64::from(st.placements), "", f64::from(cfg.i(self.placed))),
                    V::limited("Speed", speed, "b/tick", cfg.value(self.speed)),
                    V::plain("Height change", gain, "blocks"),
                ],
                none(),
            );
        }
    }
}

// ── Flat scaffold ────────────────────────────────────────────────────────────────────────────

struct FlatState {
    placements: VecDeque<Tick>,
    last_evidence: Tick,
}

impl Default for FlatState {
    fn default() -> Self {
        FlatState { placements: VecDeque::new(), last_evidence: -10000 }
    }
}

#[derive(Debug, Default)]
struct FlatScaffold {
    i_fast: i32,
    pitch: ParamId,
    speed: ParamId,
    placements: ParamId,
}

pub fn make_flat() -> Check {
    let mut b = CheckBase::new(
        "flatscaff",
        "Scaffold (Flat)",
        CheckCategory::World,
        "Fast bridging without sneaking or jumping",
        "Looks for players placing blocks under themselves while looking steeply down, without sneaking or jumping, at a speed only reachable while sprinting forward. Legitimate bridging is done backwards, which caps speed at walking pace.",
    );
    b.def_alert = 72.0;
    b.def_half_life = 30.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(FlatScaffold::default()))
}

impl CheckImpl for FlatScaffold {
    fn create_state(&self) -> Box<dyn Any> {
        Box::new(FlatState::default())
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_fast = r.indicator(
            "fast_bridge",
            "Fast flat bridge",
            "Placing blocks underfoot faster than backward walking allows.",
            1.0,
        );
        self.pitch =
            r.float("pitch", "Look-down angle", 65.0, range(40.0, 90.0, 1.0, 0, "°"), "Minimum pitch while bridging.");
        self.speed = r.float(
            "minSpeed",
            "Speed limit",
            0.25,
            range(0.15, 0.5, 0.005, 3, "b/tick"),
            "Average speed above which flat bridging counts. Walking backwards tops out at 0.216 b/tick.",
        );
        r.preset(self.speed, 0.27, 0.25, 0.235);
        self.placements = r.int(
            "placements",
            "Placements",
            3,
            range(2.0, 10.0, 1.0, 0, "blocks"),
            "Blocks placed within one second.",
        );
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<FlatState>(s);
        let cfg = ctx.config();
        let f = t.cur();
        if placement_swing(t, cfg.value(self.pitch)) {
            st.placements.push_back(ctx.tick());
        }
        while st.placements.front().is_some_and(|&p| ctx.tick() - p > 20) {
            st.placements.pop_front();
        }
        let ex = ctx.exemptions(t);
        if ex.movement() || ex.ice || f.sneaking || !f.on_ground || t.ground_ticks() < 16 {
            return;
        }
        if (st.placements.len() as i32) < cfg.i(self.placements) || ctx.tick() - st.last_evidence < 20 {
            return;
        }
        let mut pitch_sum = 0.0;
        for k in 0..16 {
            if t.back(k).sneaking {
                return;
            }
            pitch_sum += f64::from(t.back(k).pitch);
        }
        let pitch = pitch_sum / 16.0;
        if pitch < cfg.value(self.pitch) {
            return;
        }
        let sp = t.horizontal_speed(16);
        if sp <= cfg.value(self.speed) * speed_multiplier(f) {
            return;
        }
        st.last_evidence = ctx.tick();
        let count = st.placements.len() as i32;
        ctx.emit(
            t,
            self.i_fast,
            cpp::clamp((sp / cfg.value(self.speed) - 1.0) / 0.3 + 0.4, 0.4, 1.0) as f32,
            fmt!("Bridged %d blocks at %.2f b/tick", count, sp),
            fmt!(
                "%d blocks in one second at %.2f b/tick, on the ground and never sneaking, looking %.0f° down. Bridging this fast by hand needs sneaking or jump timing at the edge.",
                count,
                sp,
                pitch
            ),
            vec![
                V::limited("Speed", sp, "b/tick", cfg.value(self.speed)),
                V::plain("Placements per second", st.placements.len() as f64, ""),
                V::plain("Average pitch", pitch, "°"),
            ],
            none(),
        );
    }
}

// ── LegitScaff (automated edge sneaking) ─────────────────────────────────────────────────────

/// Where the sneaking begins, from the edge of the block on (blocks): right when the middle of the player has left it, as far as others see it,
/// up to where they would fall. (At the least it is 0.147: they slide on. 1.8.9 rounds that down to four steps of 32.)
const AT_THE_EDGE: std::ops::RangeInclusive<f64> = 0.12..=0.32;
/// So many of these are looked at together, so many may be elsewhere, and so many must be new.
const EDGES: usize = 16;
const ELSEWHERE: usize = 1;
const NEW_EDGES: i32 = 8;
/// All of them in a strip as narrow as this (blocks): software measures where it is, and only its clock and the connection blur that. (Vape v4
/// stays within 0.12; people are spread over half a block.)
const STRIP: f64 = 0.13;
/// Software also stands up again just as long after each block it placed. Where both are always the same, fewer blocks say more: so many, so many of
/// them new, in a strip as narrow as this (blocks), and all but one within so many ticks of each other.
const EXACT_EDGES: usize = 10;
const NEW_EXACT: i32 = 5;
const EXACT_STRIP: f64 = 0.16;
const SAME_TICKS: Tick = 1;

struct EagleState {
    sneak_start: Tick,
    taps: VecDeque<Tick>,
    durations: VecDeque<i32>,
    last_placement: Tick,
    /// Where the sneaking that goes on began, and where it did the last times.
    began: Option<f64>,
    edges: VecDeque<f64>,
    new_edges: i32,
    /// How long after the block was placed they stood up again (ticks).
    stood_up: VecDeque<Tick>,
}

impl Default for EagleState {
    fn default() -> Self {
        EagleState {
            sneak_start: -1,
            taps: VecDeque::new(),
            durations: VecDeque::new(),
            last_placement: -10000,
            began: None,
            edges: VecDeque::new(),
            new_edges: 0,
            stood_up: VecDeque::new(),
        }
    }
}

#[derive(Debug, Default)]
struct LegitScaff {
    /// What the C++ engine did not look at.
    newer: bool,
    i_edge: i32,
    i_taps: i32,
    taps: ParamId,
    max_tap: ParamId,
    max_cv: ParamId,
    pitch: ParamId,
}

/// How far behind the edge of a block somebody is who goes straight along one axis; `None`: they do not.
pub fn past_edge(t: &PlayerTrack, back: i32) -> Option<f64> {
    if !t.has(back) {
        return None;
    }
    let way = pos(t.cur()) - pos(t.back(back));
    let (along, across, at) =
        if way.x.abs() > way.z.abs() { (way.x, way.z, t.cur().pos[0]) } else { (way.z, way.x, t.cur().pos[2]) };
    let straight = along.abs() > 0.2 && across.abs() < 0.35 * along.abs();
    straight.then(|| (at * along.signum()).rem_euclid(1.0))
}

pub fn make_legit(newer: bool) -> Check {
    let mut b = CheckBase::new(
        "legitscaff",
        "LegitScaff",
        CheckCategory::World,
        "Automated edge sneaking while bridging (eagle)",
        "Edge-sneaking scaffolds tap sneak for a tick or two exactly at each block edge. Vigil records the sneak taps a bridging player makes next to block placements and looks for taps that are both minimal in duration and metronome-regular, which skilled humans approach but do not sustain.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 40.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(LegitScaff { newer, ..LegitScaff::default() }))
}

impl CheckImpl for LegitScaff {
    fn create_state(&self) -> Box<dyn Any> {
        Box::new(EagleState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_taps = r.indicator(
            "edge_taps",
            "Edge-perfect taps",
            "Minimal, perfectly regular sneak taps at each placement.",
            1.0,
        );
        self.taps =
            r.int("taps", "Taps analyzed", 6, range(4.0, 20.0, 1.0, 0, "taps"), "Consecutive taps analyzed together.");
        r.preset(self.taps, 8.0, 6.0, 5.0);
        self.max_tap = r.int(
            "maxTapTicks",
            "Tap duration",
            2,
            range(1.0, 5.0, 1.0, 0, "ticks"),
            "Sneak taps no longer than this are considered minimal.",
        );
        self.max_cv = r.float_in(
            "maxCv",
            "Regularity limit",
            0.10,
            range(0.02, 0.4, 0.01, 2, ""),
            "Coefficient of variation of the interval between taps below which tapping is considered machine-regular.",
            "Detection",
            true,
        );
        self.pitch = r.float_in(
            "pitch",
            "Look-down angle",
            70.0,
            range(40.0, 90.0, 1.0, 0, "°"),
            "Minimum pitch while bridging.",
            "Detection",
            true,
        );
        if self.newer {
            self.i_edge = r.indicator(
                "edge",
                "Always right at the edge",
                "Sneaks in the very moment in which they leave the block, never a little early, block after block.",
                2.2,
            );
        }
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<EagleState>(s);
        let cfg = ctx.config();
        if !t.has(1) {
            return;
        }
        let f = t.cur();
        let p = t.back(1);
        let now = ctx.tick();
        if placement_swing(t, cfg.value(self.pitch)) {
            st.last_placement = now;
        }
        if ctx.exemptions(t).movement() {
            st.taps.clear();
            st.durations.clear();
            return;
        }

        if f.sneaking && !p.sneaking {
            st.sneak_start = now;
        }
        if self.newer {
            self.edges(ctx, t, st);
        }
        if !f.sneaking && p.sneaking && st.sneak_start >= 0 {
            let dur = (now - st.sneak_start) as i32;
            let bridging = mc::is_block_item(f.held_item)
                && f64::from(f.pitch) >= cfg.value(self.pitch)
                && (now - st.last_placement).wrapping_abs() <= 4;
            if !bridging || dur > cfg.i(self.max_tap) {
                st.taps.clear();
                st.durations.clear();
            } else {
                if st.taps.back().is_some_and(|&b| st.sneak_start - b > 30) {
                    st.taps.clear();
                    st.durations.clear();
                }
                st.taps.push_back(st.sneak_start);
                st.durations.push_back(dur);
            }
            st.sneak_start = -1;
        }

        let n = cfg.i(self.taps);
        if (st.taps.len() as i32) < n {
            return;
        }
        let mut mean = 0.0;
        let mut iv: Vec<f64> = Vec::new();
        // `taps.size() - n + 1` in size_t arithmetic.
        let start = st.taps.len().wrapping_sub(n as usize).wrapping_add(1);
        let mut i = start;
        while i < st.taps.len() {
            iv.push((st.taps[i] - st.taps[i - 1]) as f64);
            mean += *iv.last().expect("pushed");
            i += 1;
        }
        mean /= iv.len() as f64;
        let mut var = 0.0;
        for &v in &iv {
            var += (v - mean) * (v - mean);
        }
        let cv = if mean > 0.0 { (var / iv.len() as f64).sqrt() / mean } else { 1.0 };
        if ctx.debug_enabled() {
            let line = fmt!("eagle taps=%d mean=%.2f cv=%.3f", n, mean, cv);
            ctx.debug(t, line);
        }
        if cv <= cfg.value(self.max_cv) {
            ctx.emit(
                t,
                self.i_taps,
                cpp::clamp(1.0 - cv / (cfg.value(self.max_cv) * 2.0), 0.4, 1.0) as f32,
                fmt!("%d minimal sneak taps, %.1f%% timing variation", n, cv * 100.0),
                fmt!(
                    "%d sneak taps of at most %d ticks, each right at a placement, with timing varying only %.1f%%. Human sneak-bridging varies far more.",
                    n,
                    cfg.i(self.max_tap),
                    cv * 100.0
                ),
                vec![
                    V::limited("Interval variation", cv * 100.0, "%", cfg.value(self.max_cv) * 100.0),
                    V::plain("Mean interval", mean, "ticks"),
                    V::plain("Taps", f64::from(n), ""),
                ],
                none(),
            );
            st.taps.clear();
            st.durations.clear();
        }
    }
}

/// Whether the last blocks were all the same: how long after each of them they stood up again (ticks).
fn exact(edges: &VecDeque<f64>, stood_up: &VecDeque<Tick>) -> Option<Tick> {
    let last = edges.len().checked_sub(EXACT_EDGES)?;
    let edges = || edges.iter().skip(last);
    let (from, to) = edges().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
    if to - from > EXACT_STRIP || !edges().all(|x| AT_THE_EDGE.contains(x)) {
        return None;
    }
    let after = || stood_up.iter().skip(last);
    let same = |from: Tick| after().filter(|x| (from..=from + SAME_TICKS).contains(*x)).count();
    after().copied().find(|&x| same(x) + 1 >= EXACT_EDGES)
}

impl LegitScaff {
    /// Looks where the sneaking begins. Hands begin too early now and then, for who begins too late falls down.
    fn edges(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut EagleState) {
        let (f, now) = (t.cur(), ctx.tick());
        if f.sneaking && !t.back(1).sneaking {
            let bridging =
                f.on_ground && mc::is_block_item(f.held_item) && f64::from(f.pitch) >= ctx.config().value(self.pitch);
            st.began = if bridging { past_edge(t, 6) } else { None };
        }
        if f.sneaking || !t.back(1).sneaking {
            return;
        }
        let Some(began) = st.began.take() else { return };
        if now - st.last_placement > 6 {
            return;
        }
        st.edges.push_back(began);
        st.new_edges += 1;
        st.stood_up.push_back(now - st.last_placement);
        while st.edges.len() > EDGES {
            st.edges.pop_front();
            st.stood_up.pop_front();
        }
        let elsewhere = st.edges.iter().filter(|x| !AT_THE_EDGE.contains(x)).count();
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!("sneaked %.2f past the edge, %d of %d elsewhere", began, elsewhere as i32, st.edges.len() as i32),
            );
        }
        if st.new_edges >= NEW_EXACT
            && let Some(after) = exact(&st.edges, &st.stood_up)
        {
            st.new_edges = 0;
            ctx.emit(
                t,
                self.i_edge,
                1.0,
                fmt!("%d blocks in a row sneaked and stood up at the same moment", EXACT_EDGES as i32),
                fmt!(
                    "Each time they began to sneak at the same spot behind the edge, within one tick of walking, and stood up again %d to %d ms after the block was placed. Hands are not that even, block after block.",
                    after * 50,
                    (after + SAME_TICKS) * 50
                ),
                vec![
                    V::plain("Blocks in a row", EXACT_EDGES as f64, ""),
                    V::plain("Stood up after", after as f64 * 50.0, "ms"),
                ],
                none(),
            );
            return;
        }
        if st.edges.len() < EDGES || st.new_edges < NEW_EDGES || elsewhere > ELSEWHERE {
            return;
        }
        st.new_edges = 0;
        let (first, last) = st.edges.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        let severity = if last - first <= STRIP { 0.7 } else { 0.3 };
        ctx.emit(
            t,
            self.i_edge,
            if elsewhere == 0 { severity } else { 0.22 },
            fmt!("Sneaked right at the edge of %d of %d blocks", (EDGES - elsewhere) as i32, EDGES as i32),
            text(
                "Each time it began just after they had left the block and just before they would have fallen, which is less than a tenth of a second. People who bridge begin too early every few blocks.",
            ),
            vec![
                V::plain("Right at the edge", (EDGES - elsewhere) as f64, "blocks"),
                V::plain("Of the last", EDGES as f64, "blocks"),
                V::plain("All within", last - first, "blocks"),
            ],
            none(),
        );
    }
}
