//! The C++ standard library's `std::min`, `std::max` and `std::clamp` as the toolkit uses them: their
//! results differ from Rust's `f32::min`/`max`/`clamp` on −0, +0 and NaN, so the port keeps the C++
//! definitions (`max(a, b) = a < b ? b : a`, `min(a, b) = b < a ? b : a`,
//! `clamp(v, lo, hi) = v < lo ? lo : hi < v ? hi : v`).

#[inline]
pub fn maxf(a: f32, b: f32) -> f32 {
    if a < b { b } else { a }
}

#[inline]
pub fn minf(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}

#[inline]
pub fn clampf(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

#[inline]
pub fn maxd(a: f64, b: f64) -> f64 {
    if a < b { b } else { a }
}

#[inline]
pub fn clampd(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

#[inline]
pub fn clampi(v: i32, lo: i32, hi: i32) -> i32 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

/// `static_cast<int>(float)`: truncation toward zero.
#[inline]
pub fn trunc_i(v: f32) -> i32 {
    v as i32
}

#[inline]
pub fn mind(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// `static_cast<std::uint64_t>(float)` for the values the UI casts (ids from positions): truncation
/// toward zero; a negative value goes through `int64` as MSVC's conversion does for small magnitudes.
#[inline]
pub fn trunc_u64(v: f32) -> u64 {
    if v >= 0.0 { v as u64 } else { (v as i64) as u64 }
}

/// `std::lround(float)`.
#[inline]
pub fn lround(v: f32) -> i64 {
    v.round() as i64
}

/// `printf("%.*f", decimals, v)` as the UCRT prints it.
pub fn format_fixed(v: f64, decimals: i32) -> String {
    let fmt = format!("%.{}f", clampi(decimals, 0, 4));
    String::from_utf8_lossy(&vigil_detection::printf::format(&fmt, &[vigil_detection::printf::Arg::F(v)])).into_owned()
}
