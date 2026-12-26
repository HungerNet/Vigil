//! Numbers, times and keys as text, and numbers read from text: pure functions.

use super::vk;
use crate::cpp::{clampd, format_fixed, maxd};

/// The longest prefix `strtod` reads from `s` (MSVC's: decimal and hexadecimal floating point,
/// infinities and NaNs, an optional sign), its value and its length; None when there is no number.
fn strtod_prefix(s: &[u8]) -> Option<(f64, usize)> {
    let mut i = 0usize;
    let neg = match s.first() {
        Some(b'+') => {
            i = 1;
            false
        }
        Some(b'-') => {
            i = 1;
            true
        }
        _ => false,
    };
    let rest = &s[i..];
    let lower: Vec<u8> = rest.iter().take(8).map(|c| c.to_ascii_lowercase()).collect();
    let sign = if neg { -1.0 } else { 1.0 };
    if lower.starts_with(b"infinity") {
        return Some((sign * f64::INFINITY, i + 8));
    }
    if lower.starts_with(b"inf") {
        return Some((sign * f64::INFINITY, i + 3));
    }
    if lower.starts_with(b"nan") {
        let mut n = i + 3;
        if s.get(n) == Some(&b'(') {
            let mut k = n + 1;
            while k < s.len() && (s[k].is_ascii_alphanumeric() || s[k] == b'_') {
                k += 1;
            }
            if s.get(k) == Some(&b')') {
                n = k + 1;
            }
        }
        return Some((f64::NAN, n));
    }
    // Hexadecimal: 0x digits [. digits] [p exponent].
    if lower.len() >= 2 && lower[0] == b'0' && lower[1] == b'x' {
        let mut k = i + 2;
        let mut mant = 0f64;
        let mut digits = 0;
        let mut exp = 0i32;
        while k < s.len() && s[k].is_ascii_hexdigit() {
            mant = mant * 16.0 + f64::from((s[k] as char).to_digit(16).expect("hex digit"));
            digits += 1;
            k += 1;
        }
        if k < s.len() && s[k] == b'.' {
            k += 1;
            while k < s.len() && s[k].is_ascii_hexdigit() {
                mant = mant * 16.0 + f64::from((s[k] as char).to_digit(16).expect("hex digit"));
                exp -= 4;
                digits += 1;
                k += 1;
            }
        }
        if digits == 0 {
            // "0x" with no digits: strtod reads the "0".
            return Some((sign * 0.0, i + 1));
        }
        if k < s.len() && (s[k] == b'p' || s[k] == b'P') {
            let mut e = k + 1;
            let eneg = s.get(e) == Some(&b'-');
            if s.get(e) == Some(&b'+') || eneg {
                e += 1;
            }
            let start = e;
            let mut ev = 0i32;
            while e < s.len() && s[e].is_ascii_digit() {
                ev = ev.saturating_mul(10).saturating_add(i32::from(s[e] - b'0'));
                e += 1;
            }
            if e > start {
                exp = exp.saturating_add(if eneg { -ev } else { ev });
                k = e;
            }
        }
        return Some((sign * mant * 2f64.powi(exp), k));
    }
    // Decimal: digits [. digits] [e exponent], at least one digit.
    let mut k = i;
    let mut digits = 0;
    while k < s.len() && s[k].is_ascii_digit() {
        k += 1;
        digits += 1;
    }
    if k < s.len() && s[k] == b'.' {
        k += 1;
        while k < s.len() && s[k].is_ascii_digit() {
            k += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if k < s.len() && (s[k] == b'e' || s[k] == b'E') {
        let mut e = k + 1;
        if e < s.len() && (s[e] == b'+' || s[e] == b'-') {
            e += 1;
        }
        let start = e;
        while e < s.len() && s[e].is_ascii_digit() {
            e += 1;
        }
        if e > start {
            k = e;
        }
    }
    let text = std::str::from_utf8(&s[..k]).ok()?;
    let v: f64 = text.parse().ok()?;
    Some((v, k))
}

/// Parses a typed number ("1.25", "1,25", "0.40 b/tick", "75%", "1.2x"), clamps it to [min, max] and
/// snaps it to `step` (0 = continuous). None when the text holds no number.
pub fn parse_number_input(text: &str, min: f64, max: f64, step: f64) -> Option<f64> {
    let mut s: Vec<u8> = text.bytes().map(|c| if c == b',' { b'.' } else { c }).collect();
    let b = s.iter().position(|&c| c != b' ' && c != b'\t').unwrap_or(s.len());
    s.drain(..b);
    if s.is_empty() {
        return None;
    }
    let (v, end) = strtod_prefix(&s)?;
    if !v.is_finite() {
        return None;
    }
    // Anything after the number may be a unit ("b/tick", "%", "x"), but not more digits.
    if s[end..].iter().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut x = v;
    if step > 0.0 {
        x = min + ((x - min) / step).round() * step;
    }
    Some(clampd(x, min, max))
}

/// Index of the control that receives focus moving `direction` from `current` through `count`
/// controls (wraps; −1 current = start from the edge). −1 when `count` is 0.
pub fn next_focus_index(current: i32, count: i32, direction: i32) -> i32 {
    if count <= 0 {
        return -1;
    }
    if current < 0 || current >= count {
        return if direction >= 0 { 0 } else { count - 1 };
    }
    ((current + if direction >= 0 { 1 } else { -1 }) % count + count) % count
}

pub fn format_number(v: f64, decimals: i32) -> String {
    format_fixed(v, decimals)
}

pub fn format_duration(seconds: f64) -> String {
    let s = maxd(0.0, seconds) as i64;
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{}h {:02}m", s / 3600, (s / 60) % 60)
    }
}

pub fn format_clock(seconds: f64) -> String {
    let s = maxd(0.0, seconds) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn key_name(k: i32) -> String {
    let fixed = match k {
        vk::RSHIFT => "Right Shift",
        vk::LSHIFT => "Left Shift",
        vk::RCONTROL => "Right Ctrl",
        vk::LCONTROL => "Left Ctrl",
        vk::RMENU => "Right Alt",
        vk::LMENU => "Left Alt",
        vk::INSERT => "Insert",
        vk::DELETE => "Delete",
        vk::HOME => "Home",
        vk::END => "End",
        vk::PRIOR => "Page Up",
        vk::NEXT => "Page Down",
        vk::UP => "Up",
        vk::DOWN => "Down",
        vk::LEFT => "Left",
        vk::RIGHT => "Right",
        vk::XBUTTON1 => "Mouse 4",
        vk::XBUTTON2 => "Mouse 5",
        0 => "None",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_string();
    }
    if (vk::F1..=vk::F24).contains(&k) {
        return format!("F{}", k - vk::F1 + 1);
    }
    crate::sys::key_name_text(k).unwrap_or_else(|| format!("Key {k}"))
}

pub(super) fn decimals_of(s: f64) -> i32 {
    if s <= 0.0 {
        return 2;
    }
    let mut d = 0;
    while d < 4 && (s * 10f64.powf(f64::from(d)) - (s * 10f64.powf(f64::from(d))).round()).abs() > 1e-6 {
        d += 1;
    }
    d
}
