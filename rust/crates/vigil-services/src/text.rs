//! Text helpers of `src/utilities/utilities.cpp` and the C library classifications the services
//! use, in the `"C"` locale `Vigil.dll` runs in (static CRT; Vigil never calls `setlocale`).
//!
//! Every function works on bytes: chat lines arrive as UTF-8 (JNI modified UTF-8) and are never
//! validated by the C++ code. Bytes ≥ 0x80 are never letters, digits or spaces in the `"C"` locale,
//! and `std::regex` (MSVC, ECMAScript) classifies `\w`, `\s`, `\d` and `icase` the same way — both
//! measured on all 256 byte values (tests/fixtures/services/parsers.txt).

/// `std::isspace`: space, `\t`, `\n`, `\v`, `\f`, `\r` (Rust's `is_ascii_whitespace` lacks `\v`).
pub fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// `std::isalnum`.
pub fn is_alnum(c: u8) -> bool {
    c.is_ascii_alphanumeric()
}

/// `std::isdigit`.
pub fn is_digit(c: u8) -> bool {
    c.is_ascii_digit()
}

/// `std::isxdigit`.
pub fn is_xdigit(c: u8) -> bool {
    c.is_ascii_hexdigit()
}

/// `std::tolower`.
pub fn to_lower(c: u8) -> u8 {
    c.to_ascii_lowercase()
}

/// `utilities::lower`.
pub fn lower(s: &[u8]) -> Vec<u8> {
    s.iter().map(|&c| to_lower(c)).collect()
}

/// `utilities::trim`: `std::isspace` from both ends.
pub fn trim(s: &[u8]) -> &[u8] {
    let mut a = 0;
    let mut b = s.len();
    while a < b && is_space(s[a]) {
        a += 1;
    }
    while b > a && is_space(s[b - 1]) {
        b -= 1;
    }
    &s[a..b]
}

/// `utilities::stripFormatting`: removes `§x` codes (`§` is `C2 A7`); a `§` without a following
/// code byte is kept, as in C++ (`i + 2 < size`).
pub fn strip_formatting(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == 0xC2 && i + 2 < s.len() && s[i + 1] == 0xA7 {
            i += 3;
            continue;
        }
        out.push(s[i]);
        i += 1;
    }
    out
}

/// `std::string::find(needle)` (first occurrence; an empty needle is found at 0).
pub fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

/// `std::string::find(char)`.
pub fn find_byte(hay: &[u8], c: u8) -> Option<usize> {
    hay.iter().position(|&x| x == c)
}

/// `std::max(a, b)` on doubles: `(a < b) ? b : a` (NaN and signed zeros as in C++).
pub fn cpp_max(a: f64, b: f64) -> f64 {
    if a < b { b } else { a }
}

/// Lower-case hexadecimal of bytes (the script encoding).
pub fn hex(s: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(s.len() * 2);
    for &b in s {
        out.push(H[usize::from(b >> 4)] as char);
        out.push(H[usize::from(b & 15)] as char);
    }
    out
}

/// The bytes a [`hex`] string encodes, or `None`.
pub fn unhex(s: &[u8]) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let v = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    s.chunks(2).map(|p| Some(v(p[0])? << 4 | v(p[1])?)).collect()
}
