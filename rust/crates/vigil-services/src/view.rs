//! The view of the identity service (P7_PLAN.md §3.4): what a host that shows the service's state —
//! `Vigil.dll`'s C++ UI, through the `identity::Service` façade — needs after each section to hold an
//! exact copy of it. Its C++ reader is `src/shadow/services_script.cpp` (`decodeView`).
//!
//! A section's view is the state its result digest covers ([`crate::digest::identity_event`]): the
//! globals, every profile it touched (in full, or "no such profile") and the name index entry of an
//! observed name; a reset's is everything ([`full`]). The host applies it and recomputes the same
//! digest over its copy, so the copy is checked on every section. The globals also carry the job the
//! worker has in flight (not part of the digested state) so that a host taking over from the Rust
//! service can queue it again.
//!
//! Lines, tokens as in the services script (`crate::script`):
//!
//! | Line | Fields |
//! |---|---|
//! | `vfull` | first line of a full view: the host replaces its copy |
//! | `vg` | requests, failures, last error, last request time, the queue (`n` then type, key, arg, kind each), the announcements (`n` then each), the job in flight (`0`, or `1` and its four fields), the number of profiles, the size of the name index |
//! | `vp <key> 0` | no profile under that key |
//! | `vp <key> 1 …` | the profile: its own key field, name, uuid, uuid version, nicked, the four texture fields, skin, skin lookup, real name, real uuid, skin note, number lookup, finals, beds, finals checked, beds checked, the candidates (`n` then each), number note, updated |
//! | `vn <name> 0` / `vn <name> 1 <key>` | a name index entry (absent / present) |

use crate::identity::{Lookup, SkinKind};
use crate::script::{tok_bool, tok_bytes, tok_num};
use crate::service::{Job, JobType, Profile, State};
use crate::text::unhex;

fn job_tokens(s: &mut String, j: &Job) {
    s.push_str(&format!(" {} {} {} {}", j.ty as i32, tok_bytes(&j.key), tok_bytes(&j.arg), tok_bytes(&j.kind)));
}

fn globals(s: &State, in_flight: Option<&Job>) -> String {
    let mut out = format!(
        "vg {} {} {} {} {}",
        s.stats.requests,
        s.stats.failures,
        tok_bytes(&s.stats.last_error),
        tok_num(s.stats.last_request_ms),
        s.jobs.len()
    );
    for j in &s.jobs {
        job_tokens(&mut out, j);
    }
    out.push_str(&format!(" {}", s.announcements.len()));
    for a in &s.announcements {
        out.push(' ');
        out.push_str(&tok_bytes(a));
    }
    match in_flight {
        Some(j) => {
            out.push_str(" 1");
            job_tokens(&mut out, j);
        }
        None => out.push_str(" 0"),
    }
    out.push_str(&format!(" {} {}", s.profiles.len(), s.by_name.len()));
    out
}

fn profile_line(key: &[u8], p: Option<&Profile>) -> String {
    let Some(p) = p else { return format!("vp {} 0", tok_bytes(key)) };
    let mut out = format!(
        "vp {} 1 {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
        tok_bytes(key),
        tok_bytes(&p.key),
        tok_bytes(&p.name),
        tok_bytes(&p.uuid),
        p.uuid_version,
        tok_bool(p.nicked),
        tok_bytes(&p.textures.skin_url),
        tok_bytes(&p.textures.skin_hash),
        tok_bytes(&p.textures.profile_id),
        tok_bytes(&p.textures.profile_name),
        p.skin as i32,
        p.skin_lookup as i32,
        tok_bytes(&p.real_name),
        tok_bytes(&p.real_uuid),
        tok_bytes(&p.skin_note),
        p.number_lookup as i32,
        tok_bytes(&p.finals_number),
        tok_bytes(&p.beds_number),
        tok_bool(p.finals_checked),
        tok_bool(p.beds_checked),
        p.candidates.len()
    );
    for c in &p.candidates {
        out.push(' ');
        out.push_str(&tok_bytes(c));
    }
    out.push_str(&format!(" {} {}", tok_bytes(&p.number_note), tok_num(p.updated_ms)));
    out
}

fn name_line(s: &State, name: &[u8]) -> String {
    match s.by_name.get(name) {
        Some(k) => format!("vn {} 1 {}", tok_bytes(name), tok_bytes(k)),
        None => format!("vn {} 0", tok_bytes(name)),
    }
}

/// A section's view: the globals, the touched profiles in order, the name entry.
pub fn lines(s: &State, touched: &[Vec<u8>], name_entry: Option<&[u8]>, in_flight: Option<&Job>) -> String {
    let mut out = globals(s, in_flight);
    for k in touched {
        out.push('\n');
        out.push_str(&profile_line(k, s.profiles.get(k)));
    }
    if let Some(n) = name_entry {
        out.push('\n');
        out.push_str(&name_line(s, n));
    }
    out.push('\n');
    out
}

/// Everything: every profile in key order and the whole name index.
pub fn full(s: &State, in_flight: Option<&Job>) -> String {
    let mut out = String::from("vfull\n");
    out.push_str(&globals(s, in_flight));
    for (k, p) in &s.profiles {
        out.push('\n');
        out.push_str(&profile_line(k, Some(p)));
    }
    for n in s.by_name.keys() {
        out.push('\n');
        out.push_str(&name_line(s, n));
    }
    out.push('\n');
    out
}

// ── Reading a view (the Rust twin of the C++ reader: tests and tools) ────────────────────────

struct Toks<'a>(std::slice::Split<'a, u8, fn(&u8) -> bool>);

fn space(c: &u8) -> bool {
    *c == b' '
}

impl<'a> Toks<'a> {
    fn new(l: &'a [u8]) -> Toks<'a> {
        Toks(l.split(space as fn(&u8) -> bool))
    }
    fn next(&mut self) -> Result<&'a [u8], String> {
        self.0.next().ok_or_else(|| "view: missing field".to_string())
    }
    fn int(&mut self) -> Result<i64, String> {
        let t = self.next()?;
        std::str::from_utf8(t).ok().and_then(|s| s.parse().ok()).ok_or_else(|| "view: not an integer".into())
    }
    fn count(&mut self) -> Result<usize, String> {
        usize::try_from(self.int()?).map_err(|_| "view: bad count".into())
    }
    fn flag(&mut self) -> Result<bool, String> {
        match self.next()? {
            b"0" => Ok(false),
            b"1" => Ok(true),
            _ => Err("view: not a boolean".into()),
        }
    }
    fn bytes(&mut self) -> Result<Vec<u8>, String> {
        let t = self.next()?;
        if t == b"-" {
            return Ok(Vec::new());
        }
        unhex(t).ok_or_else(|| "view: not hex".into())
    }
    fn num(&mut self) -> Result<f64, String> {
        let t = self.next()?;
        let h = t.strip_prefix(b"x").filter(|h| h.len() == 16).ok_or("view: not a number")?;
        let s = std::str::from_utf8(h).map_err(|_| "view: not a number")?;
        u64::from_str_radix(s, 16).map(f64::from_bits).map_err(|_| "view: not a number".into())
    }
    fn job(&mut self) -> Result<Job, String> {
        let ty = match self.int()? {
            0 => JobType::SkinOwner,
            1 => JobType::Number,
            _ => return Err("view: bad job type".into()),
        };
        Ok(Job { ty, key: self.bytes()?, arg: self.bytes()?, kind: self.bytes()? })
    }
    fn end(&mut self) -> Result<(), String> {
        if self.0.next().is_some() { Err("view: extra fields".into()) } else { Ok(()) }
    }
}

fn skin_kind(v: i64) -> Result<SkinKind, String> {
    Ok(match v {
        0 => SkinKind::Unknown,
        1 => SkinKind::Own,
        2 => SkinKind::NickPool,
        3 => SkinKind::Foreign,
        _ => return Err("view: bad skin kind".into()),
    })
}

fn lookup(v: i64) -> Result<Lookup, String> {
    Ok(match v {
        0 => Lookup::Idle,
        1 => Lookup::Pending,
        2 => Lookup::Done,
        3 => Lookup::Failed,
        4 => Lookup::Disabled,
        _ => return Err("view: bad lookup state".into()),
    })
}

/// Applies a view to `s` (and the job in flight): what the C++ façade does with it. Returns the
/// touched keys in order and the name entry (the scope of the section's digest) and whether it was
/// a full view.
#[allow(clippy::type_complexity)]
pub fn apply(
    view: &[u8],
    s: &mut State,
    in_flight: &mut Option<Job>,
) -> Result<(Vec<Vec<u8>>, Option<Vec<u8>>, bool), String> {
    let mut touched = Vec::new();
    let mut name_entry = None;
    let mut full = false;
    for line in view.split(|&c| c == b'\n').filter(|l| !l.is_empty()) {
        let mut t = Toks::new(line);
        match t.next()? {
            b"vfull" => {
                full = true;
                s.profiles.clear();
                s.by_name.clear();
            }
            b"vg" => {
                s.stats.requests = i32::try_from(t.int()?).map_err(|_| "view: requests")?;
                s.stats.failures = i32::try_from(t.int()?).map_err(|_| "view: failures")?;
                s.stats.last_error = t.bytes()?;
                s.stats.last_request_ms = t.num()?;
                let n = t.count()?;
                s.jobs.clear();
                for _ in 0..n {
                    s.jobs.push_back(t.job()?);
                }
                let n = t.count()?;
                s.announcements.clear();
                for _ in 0..n {
                    s.announcements.push(t.bytes()?);
                }
                *in_flight = if t.flag()? { Some(t.job()?) } else { None };
                let _profiles = t.count()?;
                let _names = t.count()?;
                t.end()?;
            }
            b"vp" => {
                let key = t.bytes()?;
                if t.flag()? {
                    let mut p = Profile {
                        key: t.bytes()?,
                        name: t.bytes()?,
                        uuid: t.bytes()?,
                        uuid_version: i32::try_from(t.int()?).map_err(|_| "view: version")?,
                        nicked: t.flag()?,
                        ..Profile::default()
                    };
                    p.textures.skin_url = t.bytes()?;
                    p.textures.skin_hash = t.bytes()?;
                    p.textures.profile_id = t.bytes()?;
                    p.textures.profile_name = t.bytes()?;
                    p.skin = skin_kind(t.int()?)?;
                    p.skin_lookup = lookup(t.int()?)?;
                    p.real_name = t.bytes()?;
                    p.real_uuid = t.bytes()?;
                    p.skin_note = t.bytes()?;
                    p.number_lookup = lookup(t.int()?)?;
                    p.finals_number = t.bytes()?;
                    p.beds_number = t.bytes()?;
                    p.finals_checked = t.flag()?;
                    p.beds_checked = t.flag()?;
                    let n = t.count()?;
                    for _ in 0..n {
                        p.candidates.push(t.bytes()?);
                    }
                    p.number_note = t.bytes()?;
                    p.updated_ms = t.num()?;
                    t.end()?;
                    s.profiles.insert(key.clone(), p);
                } else {
                    t.end()?;
                }
                if !full {
                    touched.push(key);
                }
            }
            b"vn" => {
                let name = t.bytes()?;
                if t.flag()? {
                    let key = t.bytes()?;
                    s.by_name.insert(name.clone(), key);
                } else {
                    s.by_name.remove(&name);
                }
                t.end()?;
                if !full {
                    name_entry = Some(name);
                }
            }
            _ => return Err("view: unknown line".into()),
        }
    }
    Ok((touched, name_entry, full))
}
