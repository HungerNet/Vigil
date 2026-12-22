//! The pure helpers of `src/identity/identity.{h,cpp}`: nick detection (UUID versions), the signed
//! `textures` property, the pool of Hypixel's nick skins, and the Bed Wars lifetime counters.
//!
//! The two counter parsers replace `std::regex` (MSVC, ECMAScript, `icase`) with matchers that walk
//! the line in the order MSVC's backtracking engine does for those two patterns (P6_PLAN.md §3.2).
//! What the engine does for every byte value — `.` stops at `\n` and `\r`; `\w`, `\s`, `\d` and
//! case folding are ASCII; `\s` includes `\v` — was measured on the C++ side and is checked by the
//! parser fixture (tests/fixtures/services/parsers.txt).

use std::collections::HashSet;
use std::sync::OnceLock;

use vigil_formats::json;

use crate::text::{is_alnum, is_digit, is_space, is_xdigit, lower, to_lower};

/// `stripDashes`.
fn strip_dashes(s: &[u8]) -> Vec<u8> {
    s.iter().copied().filter(|&c| c != b'-').collect()
}

/// `identity::normalizeUuid`: dashed lower case, empty when invalid.
pub fn normalize_uuid(any: &[u8]) -> Vec<u8> {
    let c = lower(&strip_dashes(any));
    if c.len() != 32 || !c.iter().all(|&ch| is_xdigit(ch)) {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(36);
    for (i, part) in [&c[0..8], &c[8..12], &c[12..16], &c[16..20], &c[20..32]].iter().enumerate() {
        if i > 0 {
            out.push(b'-');
        }
        out.extend_from_slice(part);
    }
    out
}

/// `identity::uuidVersion`: 0 when malformed (or when the version digit is a letter).
pub fn uuid_version(uuid: &[u8]) -> i32 {
    let n = normalize_uuid(uuid);
    if n.is_empty() {
        return 0;
    }
    let v = n[14];
    if is_digit(v) { i32::from(v - b'0') } else { 0 }
}

/// `identity::base64Decode` (standard and URL alphabets; `=`, `\n`, `\r`, space skipped). `None`
/// where C++ returns false: an invalid character, or nothing decoded.
pub fn base64_decode(input: &[u8]) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::new();
    // C++ shifts a signed int left without bound; only its low 14 bits are ever read, which are
    // the same in a wrapping u32.
    let mut buf: u32 = 0;
    let mut bits = 0;
    for &c in input {
        if matches!(c, b'=' | b'\n' | b'\r' | b' ') {
            continue;
        }
        let v = val(c)?;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// `identity::Textures`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Textures {
    pub skin_url: Vec<u8>,
    /// Last path segment of the skin URL, lower case.
    pub skin_hash: Vec<u8>,
    /// Owner of the skin (dashed uuid).
    pub profile_id: Vec<u8>,
    /// Owner's name when the texture was signed.
    pub profile_name: Vec<u8>,
}

/// `identity::decodeTextures`: the result C++ returns and what it leaves in `out` (reset first, so
/// a failure leaves it empty).
pub fn decode_textures(base64_value: &[u8]) -> (bool, Textures) {
    let mut out = Textures::default();
    let Some(decoded) = base64_decode(base64_value) else { return (false, out) };
    let Ok(root) = json::parse(&decoded) else { return (false, out) };
    if !root.is_object() {
        return (false, out);
    }
    out.profile_id = normalize_uuid(root.get("profileId").as_bytes());
    out.profile_name = root.get("profileName").as_text();
    let skin = root.get("textures").get("SKIN");
    out.skin_url = skin.get("url").as_text();
    if !out.skin_url.is_empty() {
        // substr(find_last_of('/') + 1): npos + 1 == 0 keeps the whole URL.
        let start = out.skin_url.iter().rposition(|&c| c == b'/').map_or(0, |p| p + 1);
        let mut tail = &out.skin_url[start..];
        if let Some(q) = tail.iter().position(|&c| c == b'?') {
            tail = &tail[..q];
        }
        out.skin_hash = lower(tail);
    }
    let ok = !out.profile_id.is_empty() || !out.skin_hash.is_empty();
    (ok, out)
}

/// The pool of Hypixel's nick skins (the C++ code includes a copy, `src/identity/nick_skins.inc`).
const NICK_SKINS: &str = include_str!("nick_skins.inc");

fn nick_pool() -> &'static HashSet<Vec<u8>> {
    static POOL: OnceLock<HashSet<Vec<u8>>> = OnceLock::new();
    POOL.get_or_init(|| {
        let mut set = HashSet::new();
        for line in NICK_SKINS.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix('"') {
                if let Some(end) = rest.find('"') {
                    set.insert(rest.as_bytes()[..end].to_vec());
                }
            }
        }
        set
    })
}

/// `identity::isNickPoolSkin` (the hash is lower-cased first; the pool is lower case).
pub fn is_nick_pool_skin(skin_hash: &[u8]) -> bool {
    !skin_hash.is_empty() && nick_pool().contains(&lower(skin_hash))
}

/// `identity::nickPoolSize`.
pub fn nick_pool_size() -> i32 {
    nick_pool().len() as i32
}

/// The pool, sorted (the fixture's order).
pub fn nick_pool_sorted() -> Vec<Vec<u8>> {
    let mut v: Vec<Vec<u8>> = nick_pool().iter().cloned().collect();
    v.sort();
    v
}

// ── The counter parsers ──────────────────────────────────────────────────────────────────────

/// `[\w-]` (ASCII letters, digits, `_`, `-`).
fn is_word_or_dash(c: u8) -> bool {
    is_alnum(c) || c == b'_' || c == b'-'
}

/// `[\d,]`.
fn is_digit_or_comma(c: u8) -> bool {
    is_digit(c) || c == b','
}

/// What MSVC's ECMAScript `.` refuses (measured: only `\n` and `\r`).
fn dot_refuses(c: u8) -> bool {
    c == b'\n' || c == b'\r'
}

/// A cursor over a line, with the pattern pieces the two expressions use.
struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl Cursor<'_> {
    /// A literal, case-insensitively (`icase`: ASCII `tolower` on both sides).
    fn lit(&mut self, t: &[u8]) -> bool {
        if self.s.len() - self.i < t.len() {
            return false;
        }
        if self.s[self.i..self.i + t.len()].iter().zip(t).all(|(&a, &b)| to_lower(a) == to_lower(b)) {
            self.i += t.len();
            true
        } else {
            false
        }
    }
    /// A greedy run of `class`, at least `min` long; the run (or `None`).
    fn run(&mut self, class: fn(u8) -> bool, min: usize) -> Option<&[u8]> {
        let start = self.i;
        while self.i < self.s.len() && class(self.s[self.i]) {
            self.i += 1;
        }
        if self.i - start < min {
            self.i = start;
            return None;
        }
        Some(&self.s[start..self.i])
    }
}

/// `[\d,]+` without its commas.
fn digits(n: &[u8]) -> Vec<u8> {
    n.iter().copied().filter(|&c| c != b',').collect()
}

/// Replaces every `pat` with `'`, scanning from the start each time (as the C++ loop does).
fn replace_all(line: &mut Vec<u8>, pat: &[u8]) {
    while let Some(p) = crate::text::find(line, pat) {
        line.splice(p..p + pat.len(), *b"'");
    }
}

/// `identity::parseFinalKill`: `"Octa117 was itzalex's final #23,835. FINAL KILL!"` →
/// `(killer, number)` with the commas removed.
///
/// The expression `^[\w-]+\s+was\s+([\w-]+)'s\s+final\s*#([\d,]+)\.\s*FINAL\s+KILL!$` (`regex_match`,
/// `icase`): every quantifier is followed by a character its class excludes, so the only possible
/// match is the greedy one and a sequential scan finds it.
pub fn parse_final_kill(clean_line: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut line = clean_line.to_vec();
    // Typographic apostrophes, in the C++ order.
    replace_all(&mut line, b"\xE2\x80\x99");
    replace_all(&mut line, b"\xC2\xB4");
    let mut c = Cursor { s: &line, i: 0 };
    c.run(is_word_or_dash, 1)?;
    c.run(is_space, 1)?;
    if !c.lit(b"was") {
        return None;
    }
    c.run(is_space, 1)?;
    let killer = c.run(is_word_or_dash, 1)?.to_vec();
    if !c.lit(b"'s") {
        return None;
    }
    c.run(is_space, 1)?;
    if !c.lit(b"final") {
        return None;
    }
    c.run(is_space, 0);
    if !c.lit(b"#") {
        return None;
    }
    let number = digits(c.run(is_digit_or_comma, 1)?);
    if !c.lit(b".") {
        return None;
    }
    c.run(is_space, 0);
    if !c.lit(b"FINAL") {
        return None;
    }
    c.run(is_space, 1)?;
    if !c.lit(b"KILL!") || c.i != line.len() {
        return None;
    }
    (!killer.is_empty() && !number.is_empty()).then_some((killer, number))
}

/// `bed\s*#([\d,]+)` at `i`: the number and where it ends.
fn bed_number(s: &[u8], i: usize) -> Option<(&[u8], usize)> {
    let mut c = Cursor { s, i };
    if !c.lit(b"bed") {
        return None;
    }
    c.run(is_space, 0);
    if !c.lit(b"#") {
        return None;
    }
    let start = c.i;
    c.run(is_digit_or_comma, 1)?;
    Some((&s[start..c.i], c.i))
}

/// `destroyed\s+by\s+([\w-]+)\s*!` at `i`: the name.
fn destroyed_by(s: &[u8], i: usize) -> Option<&[u8]> {
    let mut c = Cursor { s, i };
    if !c.lit(b"destroyed") {
        return None;
    }
    c.run(is_space, 1)?;
    if !c.lit(b"by") {
        return None;
    }
    c.run(is_space, 1)?;
    let start = c.i;
    c.run(is_word_or_dash, 1)?;
    let end = c.i;
    c.run(is_space, 0);
    c.lit(b"!").then_some(&s[start..end])
}

/// `identity::parseBedBreak`: `"BED DESTRUCTION > Your Bed was bed #21,362 destroyed by Aiden!"` →
/// `(breaker, number)` with the commas removed.
///
/// The expression `BED\s+DESTRUCTION\s*>.*?bed\s*#([\d,]+).*?destroyed\s+by\s+([\w-]+)\s*!`
/// (`regex_search`, `icase`), in MSVC's order: the leftmost start; then the first position the lazy
/// `.*?` reaches where the number matches; then the first position after it where the name matches
/// (a lazy `.*?` advances one byte at a time and cannot cross `\n` or `\r`). The greedy number never
/// needs to back off: a shorter one leaves digits that the next `.*?` would have to cross before
/// `destroyed`, which cannot start with a digit.
///
/// The search is linear: "the first position a lazy `.*?` reaches from `p`" is precomputed from the
/// right for both lazy steps, so a hostile line costs no more than its length. Unlike `std::regex`,
/// it never throws: MSVC gives up with `error_complexity` on a line with about a thousand unmatched
/// `bed #` candidates (P6_PLAN.md A10).
pub fn parse_bed_break(clean_line: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let s = clean_line;
    let n = s.len();
    let header = |start: usize| -> Option<usize> {
        let mut c = Cursor { s, i: start };
        if !c.lit(b"BED") || c.run(is_space, 1).is_none() || !c.lit(b"DESTRUCTION") {
            return None;
        }
        c.run(is_space, 0);
        c.lit(b">").then_some(c.i)
    };
    // The leftmost start whose header matches; most lines have none.
    let first = (0..=n).find(|&st| header(st).is_some())?;
    // next_name[r]: the first position >= r that `.*?` reaches from r where the name matches.
    let mut next_name: Vec<Option<usize>> = vec![None; n + 1];
    for r in (0..=n).rev() {
        next_name[r] = if destroyed_by(s, r).is_some() {
            Some(r)
        } else if r == n || dot_refuses(s[r]) {
            None
        } else {
            next_name[r + 1]
        };
    }
    // next_number[p]: the first position >= p that `.*?` reaches from p where the number matches
    // and a name follows it.
    let mut next_number: Vec<Option<usize>> = vec![None; n + 1];
    for p in (0..=n).rev() {
        let here = bed_number(s, p).is_some_and(|(_, after)| next_name[after].is_some());
        next_number[p] = if here {
            Some(p)
        } else if p == n || dot_refuses(s[p]) {
            None
        } else {
            next_number[p + 1]
        };
    }
    for start in first..=n {
        let Some(end) = header(start) else { continue };
        let Some(p) = next_number[end] else { continue };
        let (number, after) = bed_number(s, p)?;
        let name = destroyed_by(s, next_name[after]?)?;
        let number = digits(number);
        let breaker = name.to_vec();
        return (!breaker.is_empty() && !number.is_empty()).then_some((breaker, number));
    }
    None
}

/// `identity::Lookup`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lookup {
    #[default]
    Idle = 0,
    Pending = 1,
    Done = 2,
    Failed = 3,
    Disabled = 4,
}

/// `identity::lookupName`.
pub fn lookup_name(l: Lookup) -> &'static str {
    match l {
        Lookup::Idle => "Not looked up",
        Lookup::Pending => "Looking up",
        Lookup::Done => "Done",
        Lookup::Failed => "Failed",
        Lookup::Disabled => "Off",
    }
}

/// `identity::SkinKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SkinKind {
    #[default]
    Unknown = 0,
    Own = 1,
    NickPool = 2,
    Foreign = 3,
}

#[cfg(test)]
mod tests {
    /// While the C++ code exists (P9_COMPLETION_PLAN.md A2), both lists are the same file.
    #[test]
    fn nick_skins_are_the_cpp_codes() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src/identity/nick_skins.inc");
        let cpp = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        assert!(super::NICK_SKINS.replace("\r\n", "\n") == cpp, "nick_skins.inc: the two copies differ");
        assert_eq!(super::nick_pool_size(), 228);
    }
}
