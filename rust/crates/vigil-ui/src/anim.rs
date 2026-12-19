//! `src/ui/anim.h` and `motion.h` (removed at the P8 completion): easing curves, the exponential approach, sub-stepped springs, and
//! the motion language's constants. The global motion level is `motionLevel()`.

use crate::cpp::{clampf, maxf, minf};
use std::sync::atomic::{AtomicU32, Ordering};

static MOTION: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0

/// 1 = full, ~0.35 = reduced (shorter, no travel), 0 = off.
pub fn motion_level() -> f32 {
    f32::from_bits(MOTION.load(Ordering::Relaxed))
}

pub fn set_motion_level(m: f32) {
    MOTION.store(clampf(m, 0.0, 1.0).to_bits(), Ordering::Relaxed);
}

pub mod ease {
    use crate::cpp::clampf;

    pub fn clamp01(t: f32) -> f32 {
        clampf(t, 0.0, 1.0)
    }
    pub fn out_cubic(t: f32) -> f32 {
        let t = clamp01(t);
        let u = 1.0 - t;
        1.0 - u * u * u
    }
    pub fn in_out_cubic(t: f32) -> f32 {
        let t = clamp01(t);
        if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powf(3.0) * 0.5 }
    }
    pub fn out_expo(t: f32) -> f32 {
        let t = clamp01(t);
        if t >= 1.0 { 1.0 } else { 1.0 - 2f32.powf(-10.0 * t) }
    }
    pub fn out_quint(t: f32) -> f32 {
        let t = clamp01(t);
        let u = 1.0 - t;
        1.0 - u * u * u * u * u
    }
    pub fn out_back(t: f32, s: f32) -> f32 {
        let t = clamp01(t) - 1.0;
        1.0 + (s + 1.0) * t * t * t + s * t * t
    }
    /// "Emphasized" decelerate, close to cubic-bezier(0.05, 0.7, 0.1, 1).
    pub fn emphasized(t: f32) -> f32 {
        out_quint(t) * 0.6 + out_expo(t) * 0.4
    }
}

/// Frame-rate independent exponential approach.
pub fn approach(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    let m = motion_level();
    if m <= 0.01 {
        return target;
    }
    let k = 1.0 - (-rate * dt / maxf(0.35, m)).exp();
    current + (target - current) * k
}

/// A damped spring integrated with sub-steps for stability at low frame rates.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
    pub initialized: bool,
}

impl Spring {
    pub fn snap(&mut self, value: f32) {
        self.x = value;
        self.v = 0.0;
        self.initialized = true;
    }

    pub fn step(&mut self, target: f32, dt: f32, stiffness: f32, damping: f32) -> f32 {
        if !self.initialized {
            self.snap(target);
        }
        let m = motion_level();
        if m <= 0.01 {
            self.snap(target);
            return self.x;
        }
        let (mut stiffness, mut damping) = (stiffness, damping);
        if m < 0.99 {
            stiffness *= 2.2;
            damping = 2.0 * stiffness.sqrt();
        }
        let dt = minf(dt, 0.1);
        let steps = ((dt / (1.0 / 240.0)).ceil() as i32).max(1);
        let h = dt / steps as f32;
        for _ in 0..steps {
            let a = stiffness * (target - self.x) - damping * self.v;
            self.v += a * h;
            self.x += self.v * h;
        }
        if (target - self.x).abs() < 1e-4 && self.v.abs() < 1e-3 {
            self.x = target;
            self.v = 0.0;
        }
        self.x
    }
}

/// `motion.h`: every duration, rate and spring the interface uses.
pub mod motion {
    use super::{ease, motion_level};

    pub const HOVER: f32 = 26.0;
    pub const SELECT: f32 = 20.0;
    pub const REVEAL: f32 = 14.0;
    pub const FADE: f32 = 10.0;
    pub const VALUE: f32 = 9.0;
    pub const CHART: f32 = 7.0;

    #[derive(Clone, Copy, Debug)]
    pub struct SpringSpec {
        pub stiffness: f32,
        pub damping: f32,
    }
    pub const PRESS: SpringSpec = SpringSpec { stiffness: 900.0, damping: 60.0 };
    pub const TOGGLE: SpringSpec = SpringSpec { stiffness: 560.0, damping: 25.0 };
    pub const INDICATOR: SpringSpec = SpringSpec { stiffness: 430.0, damping: 36.0 };
    pub const GROW: SpringSpec = SpringSpec { stiffness: 380.0, damping: 24.0 };
    pub const SCROLL: SpringSpec = SpringSpec { stiffness: 320.0, damping: 34.0 };
    pub const TOAST: SpringSpec = SpringSpec { stiffness: 320.0, damping: 27.0 };
    pub const REFLOW: SpringSpec = SpringSpec { stiffness: 380.0, damping: 32.0 };

    pub const MENU_OPEN: f32 = 0.26;
    pub const MENU_CLOSE: f32 = 0.15;
    pub const PAGE: f32 = 0.20;
    pub const TAB: f32 = 0.16;
    pub const MODAL_IN: f32 = 0.20;
    pub const MODAL_OUT: f32 = 0.12;
    pub const POPOVER: f32 = 0.14;
    pub const TOOLTIP_DELAY: f32 = 0.40;
    pub const TOOLTIP_IN: f32 = 0.12;
    pub const TOOLTIP_OUT: f32 = 0.07;
    pub const LIST_ITEM: f32 = 0.18;
    pub const STAGGER: f32 = 0.03;
    pub const STAGGER_MAX: i32 = 8;
    pub const TOAST_OUT: f32 = 0.18;
    pub const COUNT: f32 = 0.60;
    pub const PULSE: f32 = 0.90;

    pub const PAGE_TRAVEL: f32 = 12.0;
    pub const TAB_TRAVEL: f32 = 6.0;
    pub const MODAL_TRAVEL: f32 = 8.0;
    pub const POPOVER_TRAVEL: f32 = 4.0;
    pub const LIST_TRAVEL: f32 = 8.0;

    /// Normalized progress of a tween that started at `start` (seconds) and lasts `duration`.
    pub fn progress(now: f64, start: f64, duration: f32) -> f32 {
        let m = motion_level();
        if m <= 0.01 {
            return 1.0;
        }
        let d = duration * if m < 0.99 { 0.6 } else { 1.0 };
        if d <= 0.0 {
            return 1.0;
        }
        ease::clamp01(((now - start) / f64::from(d)) as f32)
    }

    /// Travel scaled by the motion level (no travel when reduced/off).
    pub fn travel(distance: f32) -> f32 {
        if motion_level() < 0.99 { 0.0 } else { distance }
    }

    pub fn stagger(now: f64, start: f64, index: i32) -> f32 {
        let i = index.clamp(0, STAGGER_MAX);
        // `start + i * kStagger`: the product is a float, then promoted.
        ease::out_cubic(progress(now, start + f64::from(i as f32 * STAGGER), LIST_ITEM))
    }

    /// One attention pulse: 0 → 1 → 0 over PULSE seconds after `start`.
    pub fn pulse(now: f64, start: f64) -> f32 {
        if motion_level() <= 0.01 {
            return 0.0;
        }
        let t = ((now - start) / f64::from(PULSE)) as f32;
        if !(0.0..=1.0).contains(&t) {
            return 0.0;
        }
        (t * 3.141_592_65).sin() * (1.0 - t * 0.35)
    }
}
