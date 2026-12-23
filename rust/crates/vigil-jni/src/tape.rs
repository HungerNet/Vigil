//! The runtime tape (`vigil-tape` format 1, P9_PLAN.md §4.2): a complete log of the runtime's boundary.
//!
//! Every crossing of the boundary is one **call**: a `Begin` record (its channel, operation and values)
//! and, after anything nested inside it, an `End` record (its values). Which side produced which values
//! depends on the direction of the channel:
//!
//! * **outward** channels (the runtime calls its environment: JNI, the JVM's invoke interface, the
//!   components' C ABI, the clock, the window, the platform, files, the log): the `Begin` values are the
//!   runtime's (compared on replay), the `End` values are the environment's answers (replayed);
//! * **inward** channels (the environment calls the runtime: an entry from Java or Win32, a component
//!   calling its host back): the `Begin` values are the environment's (replayed: the arguments the
//!   runtime is called with), the `End` values are the runtime's (compared: what it returned).
//!
//! Calls nest: a JNI call can run a scheduled task that enters a native, an interface frame calls its
//! host back. Every record carries the thread it was made on; replay compares each thread's stream on
//! its own (the bootstrap and client threads interleave without a reproducible order). Values are
//! typed; object handles are tape identities (`Obj`), never addresses (§4.2: "handles by tape identity").
//!
//! File: the magic `VTAPE1\r\n`, a little-endian u32 length and the header (JSON text), then records
//! until the end of the file. A recording that reached its cap ends with a `Mark` call `TRUNCATED`.

use std::fmt::Write as _;

pub const MAGIC: &[u8; 8] = b"VTAPE1\r\n";
pub const FORMAT: u32 = 1;

/// Channels.
pub mod tag {
    pub const JNI: u8 = 1;
    pub const VM: u8 = 2;
    pub const ABI: u8 = 3;
    pub const CALLBACK: u8 = 4;
    pub const ENTRY: u8 = 5;
    pub const CLOCK: u8 = 6;
    pub const WIN: u8 = 7;
    pub const PLATFORM: u8 = 8;
    pub const FILE: u8 = 9;
    pub const LOG: u8 = 10;
    pub const MARK: u8 = 11;

    /// Inward channels: the environment calls the runtime.
    pub fn inward(tag: u8) -> bool {
        tag == CALLBACK || tag == ENTRY
    }

    pub fn name(tag: u8) -> &'static str {
        match tag {
            JNI => "jni",
            VM => "vm",
            ABI => "abi",
            CALLBACK => "callback",
            ENTRY => "entry",
            CLOCK => "clock",
            WIN => "win",
            PLATFORM => "platform",
            FILE => "file",
            LOG => "log",
            MARK => "mark",
            _ => "?",
        }
    }
}

/// Threads (P9_PLAN.md §1.2): the bootstrap thread, Minecraft's client thread, and any other (the
/// identity service's worker, a launcher thread). Only the first two are replayed.
pub mod thread {
    pub const BOOTSTRAP: u8 = 0;
    pub const CLIENT: u8 = 1;
    pub const OTHER: u8 = 2;
}

/// `Mark` operations.
pub mod mark {
    /// The recording reached its cap (time or size); nothing follows.
    pub const TRUNCATED: u16 = 1;
    /// The recording was stopped (`record::stop`); nothing follows. A tape that ends with neither mark ended
    /// with the process and is read as truncated there: every tape up to 1.0-dev.36, and a game that was killed.
    pub const STOPPED: u16 = 2;
    /// STOPPED's reason when the game ended: calls may be open there, as in a truncated tape (the bootstrap's entry
    /// always is), and the tape is read as one.
    pub const GAME_CLOSED: &str = "the game closed";
}

/// One typed value. Floating point values are kept as bits, so comparisons are exact (tolerance 0).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Void,
    Bool(bool),
    Byte(i8),
    Char(u16),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(u32),
    Double(u64),
    /// An object reference by tape identity; 0 = null.
    Obj(u64),
    /// A method or field id by tape identity; 0 = null.
    Mid(u64),
    Fid(u64),
    Bytes(Vec<u8>),
    U64(u64),
}

impl Value {
    pub fn f32(v: f32) -> Value {
        Value::Float(v.to_bits())
    }
    pub fn f64(v: f64) -> Value {
        Value::Double(v.to_bits())
    }
    pub fn str(s: &str) -> Value {
        Value::Bytes(s.as_bytes().to_vec())
    }
    pub fn bytes(b: &[u8]) -> Value {
        Value::Bytes(b.to_vec())
    }
    pub fn as_i64(&self) -> i64 {
        match *self {
            Value::Bool(b) => i64::from(b),
            Value::Byte(v) => i64::from(v),
            Value::Char(v) => i64::from(v),
            Value::Short(v) => i64::from(v),
            Value::Int(v) => i64::from(v),
            Value::Long(v) => v,
            Value::U64(v) => v as i64,
            Value::Obj(v) | Value::Mid(v) | Value::Fid(v) => v as i64,
            _ => 0,
        }
    }
    pub fn as_u64(&self) -> u64 {
        self.as_i64() as u64
    }
    pub fn as_f64(&self) -> f64 {
        match *self {
            Value::Double(b) => f64::from_bits(b),
            Value::Float(b) => f64::from(f32::from_bits(b)),
            _ => self.as_i64() as f64,
        }
    }
    pub fn as_f32(&self) -> f32 {
        match *self {
            Value::Float(b) => f32::from_bits(b),
            Value::Double(b) => f64::from_bits(b) as f32,
            _ => self.as_i64() as f32,
        }
    }
    pub fn as_bool(&self) -> bool {
        self.as_i64() != 0
    }
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Value::Bytes(b) => b,
            _ => &[],
        }
    }
    pub fn as_obj(&self) -> u64 {
        match *self {
            Value::Obj(v) => v,
            _ => 0,
        }
    }

    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Value::Void => out.push(0),
            Value::Bool(b) => {
                out.push(1);
                out.push(u8::from(*b));
            }
            Value::Byte(v) => {
                out.push(2);
                out.push(*v as u8);
            }
            Value::Char(v) => {
                out.push(3);
                put_varint(out, u64::from(*v));
            }
            Value::Short(v) => {
                out.push(4);
                put_varint(out, zigzag(i64::from(*v)));
            }
            Value::Int(v) => {
                out.push(5);
                put_varint(out, zigzag(i64::from(*v)));
            }
            Value::Long(v) => {
                out.push(6);
                put_varint(out, zigzag(*v));
            }
            Value::Float(b) => {
                out.push(7);
                out.extend_from_slice(&b.to_le_bytes());
            }
            Value::Double(b) => {
                out.push(8);
                out.extend_from_slice(&b.to_le_bytes());
            }
            Value::Obj(v) => {
                out.push(9);
                put_varint(out, *v);
            }
            Value::Mid(v) => {
                out.push(10);
                put_varint(out, *v);
            }
            Value::Fid(v) => {
                out.push(11);
                put_varint(out, *v);
            }
            Value::Bytes(b) => {
                out.push(12);
                put_varint(out, b.len() as u64);
                out.extend_from_slice(b);
            }
            Value::U64(v) => {
                out.push(13);
                put_varint(out, *v);
            }
        }
    }

    fn decode(r: &mut Reader<'_>) -> Option<Value> {
        Some(match r.u8()? {
            0 => Value::Void,
            1 => Value::Bool(r.u8()? != 0),
            2 => Value::Byte(r.u8()? as i8),
            3 => Value::Char(r.varint()? as u16),
            4 => Value::Short(unzigzag(r.varint()?) as i16),
            5 => Value::Int(unzigzag(r.varint()?) as i32),
            6 => Value::Long(unzigzag(r.varint()?)),
            7 => Value::Float(u32::from_le_bytes(r.take(4)?.try_into().ok()?)),
            8 => Value::Double(u64::from_le_bytes(r.take(8)?.try_into().ok()?)),
            9 => Value::Obj(r.varint()?),
            10 => Value::Mid(r.varint()?),
            11 => Value::Fid(r.varint()?),
            12 => {
                let n = r.varint()? as usize;
                Value::Bytes(r.take(n)?.to_vec())
            }
            13 => Value::U64(r.varint()?),
            _ => return None,
        })
    }

    /// One line for reports and dumps.
    pub fn show(&self) -> String {
        match self {
            Value::Void => "void".into(),
            Value::Bool(b) => format!("{b}"),
            Value::Byte(v) => format!("b{v}"),
            Value::Char(v) => format!("c{v}"),
            Value::Short(v) => format!("s{v}"),
            Value::Int(v) => format!("{v}"),
            Value::Long(v) => format!("{v}L"),
            Value::Float(b) => format!("{:?}f", f32::from_bits(*b)),
            Value::Double(b) => format!("{:?}", f64::from_bits(*b)),
            Value::Obj(0) => "null".into(),
            Value::Obj(v) => format!("@{v}"),
            Value::Mid(v) => format!("m{v}"),
            Value::Fid(v) => format!("f{v}"),
            Value::U64(v) => format!("#{v}"),
            Value::Bytes(b) => {
                let mut s = String::from("\"");
                for &c in b.iter().take(160) {
                    match c {
                        b'"' => s.push_str("\\\""),
                        b'\\' => s.push_str("\\\\"),
                        0x20..=0x7e => s.push(c as char),
                        _ => {
                            let _ = write!(s, "\\x{c:02x}");
                        }
                    }
                }
                if b.len() > 160 {
                    let _ = write!(s, "…({} bytes)", b.len());
                }
                s.push('"');
                s
            }
        }
    }
}

fn zigzag(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

fn unzigzag(v: u64) -> i64 {
    ((v >> 1) as i64) ^ -((v & 1) as i64)
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// A cursor over encoded bytes.
#[derive(Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }
    pub fn pos(&self) -> usize {
        self.pos
    }
    pub fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }
    fn u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }
    fn varint(&mut self) -> Option<u64> {
        let mut v = 0u64;
        let mut shift = 0;
        loop {
            let b = self.u8()?;
            if shift >= 64 {
                return None;
            }
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
            shift += 7;
        }
    }
}

/// One record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub begin: bool,
    pub thread: u8,
    pub tag: u8,
    pub op: u16,
    pub values: Vec<Value>,
}

impl Record {
    pub fn encode(&self, out: &mut Vec<u8>) {
        out.push(if self.begin { 1 } else { 2 });
        out.push(self.thread);
        out.push(self.tag);
        out.extend_from_slice(&self.op.to_le_bytes());
        put_varint(out, self.values.len() as u64);
        for v in &self.values {
            v.encode(out);
        }
    }

    pub fn decode(r: &mut Reader<'_>) -> Option<Record> {
        let kind = r.u8()?;
        if kind != 1 && kind != 2 {
            return None;
        }
        let thread = r.u8()?;
        let tag = r.u8()?;
        let op = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
        let n = r.varint()? as usize;
        let mut values = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            values.push(Value::decode(r)?);
        }
        Some(Record { begin: kind == 1, thread, tag, op, values })
    }

    /// One line: `T1 > jni GetMethodID @3 "foo" "()V"` / `T1 < m7`.
    pub fn show(&self, op_name: &dyn Fn(u8, u16) -> String) -> String {
        let mut s = format!("T{} {} ", self.thread, if self.begin { '>' } else { '<' });
        if self.begin {
            let _ = write!(s, "{} {}", tag::name(self.tag), op_name(self.tag, self.op));
        } else {
            s.push_str(tag::name(self.tag));
        }
        for v in &self.values {
            s.push(' ');
            s.push_str(&v.show());
        }
        s
    }
}

/// Encodes a header and records into a tape file's bytes.
pub fn encode_header(header_json: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + header_json.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
    out.extend_from_slice(header_json.as_bytes());
    out
}

/// A tape read into memory: the header, and each thread's records (decoded lazily by offset).
#[derive(Debug)]
pub struct Tape {
    pub header: String,
    data: Vec<u8>,
    /// Offsets of every record, in file order.
    offsets: Vec<usize>,
    pub truncated: bool,
}

impl Tape {
    pub fn parse(data: Vec<u8>) -> Result<Tape, String> {
        if data.len() < 12 || &data[..8] != MAGIC {
            return Err("not a vigil-tape file (bad magic)".into());
        }
        let hlen = u32::from_le_bytes(data[8..12].try_into().unwrap_or([0; 4])) as usize;
        let hend = 12usize.checked_add(hlen).ok_or("bad header length")?;
        let header = String::from_utf8(data.get(12..hend).ok_or("header past the end")?.to_vec())
            .map_err(|_| "header is not UTF-8".to_string())?;
        let mut offsets = Vec::new();
        let mut truncated = false;
        let mut last_is_mark = false;
        {
            let mut r = Reader::new(&data);
            r.pos = hend;
            while !r.at_end() {
                let at = r.pos();
                match Record::decode(&mut r) {
                    Some(rec) => {
                        let closed =
                            || rec.values.first().is_some_and(|v| v.as_bytes() == mark::GAME_CLOSED.as_bytes());
                        if rec.begin
                            && rec.tag == tag::MARK
                            && (rec.op == mark::TRUNCATED || rec.op == mark::STOPPED && closed())
                        {
                            truncated = true;
                        }
                        last_is_mark = rec.tag == tag::MARK;
                        offsets.push(at);
                    }
                    None => {
                        // A torn final record (the game closed mid-write): the tape ends before it.
                        truncated = true;
                        break;
                    }
                }
            }
        }
        // No closing mark: the process ended while recording.
        if !last_is_mark {
            truncated = true;
        }
        Ok(Tape { header, data, offsets, truncated })
    }

    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }

    pub fn record(&self, i: usize) -> Record {
        let mut r = Reader::new(&self.data);
        r.pos = self.offsets[i];
        Record::decode(&mut r).unwrap_or(Record { begin: false, thread: 255, tag: 0, op: 0, values: Vec::new() })
    }

    /// Checks the tape's structure: on every thread each END closes a BEGIN of the same channel, and
    /// every BEGIN is closed (a truncated tape may leave calls open at its cut). Returns the number of
    /// calls per thread.
    pub fn check(&self) -> Result<[usize; 3], String> {
        let mut open: [Vec<(usize, u8)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut calls = [0usize; 3];
        for i in 0..self.len() {
            let r = self.record(i);
            let t = r.thread as usize;
            if t > 2 {
                return Err(format!("record {i}: unknown thread {}", r.thread));
            }
            if r.tag == tag::MARK {
                continue;
            }
            if r.begin {
                open[t].push((i, r.tag));
                calls[t] += 1;
            } else {
                match open[t].pop() {
                    Some((_, b)) if b == r.tag => {}
                    Some((j, b)) => {
                        return Err(format!(
                            "record {i}: the end of a {} call closes the {} call of record {j}",
                            tag::name(r.tag),
                            tag::name(b)
                        ));
                    }
                    None => return Err(format!("record {i}: an end with no call open on thread {t}")),
                }
            }
        }
        if !self.truncated
            && let Some((t, (j, _))) = open.iter().enumerate().find_map(|(t, v)| v.first().map(|x| (t, *x)))
        {
            return Err(format!("thread {t}: the call of record {j} is never closed"));
        }
        Ok(calls)
    }

    /// The tape as text: the header, then one line per record (`Record::show`).
    pub fn dump(&self) -> String {
        let mut s = format!("header {}\n", self.header);
        for i in 0..self.len() {
            s.push_str(&self.record(i).show(&crate::ops::op_name));
            s.push('\n');
        }
        if self.truncated {
            s.push_str("truncated\n");
        }
        s
    }

    /// The indices of one thread's records, in order.
    pub fn thread_indices(&self, thread: u8) -> Vec<usize> {
        (0..self.offsets.len()).filter(|&i| self.data.get(self.offsets[i] + 1).copied() == Some(thread)).collect()
    }

    /// A header field (`"key": "value"` or a number), naive but enough for the fields Vigil writes.
    pub fn header_field(&self, key: &str) -> Option<String> {
        header_field(&self.header, key)
    }
}

/// Reads `"key": value` from a flat JSON object (the tape header).
pub fn header_field(header: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":");
    let at = header.find(&pat)? + pat.len();
    let rest = header[at..].trim_start();
    if let Some(s) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('b') => out.push('\u{8}'),
                    Some('f') => out.push('\u{c}'),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        out.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}'));
                    }
                    Some(n) => out.push(n),
                    None => {}
                },
                _ => out.push(c),
            }
        }
        None
    } else {
        let end = rest.find([',', '}']).unwrap_or(rest.len());
        Some(rest[..end].trim().to_string())
    }
}

/// Builds a flat JSON object from string pairs (the tape header).
pub fn header_json(fields: &[(&str, String)]) -> String {
    let mut s = String::from("{");
    for (i, (k, v)) in fields.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        let _ = write!(s, "\"{k}\": \"");
        for c in v.chars() {
            match c {
                '"' => s.push_str("\\\""),
                '\\' => s.push_str("\\\\"),
                c if (c as u32) < 0x20 => {
                    let _ = write!(s, "\\u{:04x}", c as u32);
                }
                c => s.push(c),
            }
        }
        s.push('"');
    }
    s.push('}');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_round_trip() {
        let values = vec![
            Value::Void,
            Value::Bool(true),
            Value::Byte(-3),
            Value::Char(0xFFFF),
            Value::Short(-32768),
            Value::Int(i32::MIN),
            Value::Long(i64::MAX),
            Value::f32(-0.0),
            Value::f64(f64::NAN),
            Value::Obj(0),
            Value::Obj(u64::MAX),
            Value::Mid(7),
            Value::Fid(9),
            Value::Bytes(vec![0, 0xC0, 0x80, 0xFF]),
            Value::U64(1 << 40),
        ];
        let rec = Record { begin: true, thread: 1, tag: tag::JNI, op: 513, values };
        let mut buf = Vec::new();
        rec.encode(&mut buf);
        let back = Record::decode(&mut Reader::new(&buf)).unwrap();
        assert_eq!(back, rec);
    }

    #[test]
    fn tape_parses_and_splits_threads() {
        let mut data = encode_header(&header_json(&[("vigil", "1.0-dev.33".into()), ("runtime", "cpp".into())]));
        for (i, t) in [thread::BOOTSTRAP, thread::CLIENT, thread::CLIENT, thread::OTHER].iter().enumerate() {
            Record { begin: i % 2 == 0, thread: *t, tag: tag::LOG, op: 0, values: vec![Value::Int(i as i32)] }
                .encode(&mut data);
        }
        // Without a closing mark the process ended while recording (G4): read as truncated.
        assert!(Tape::parse(data.clone()).unwrap().truncated);
        Record { begin: true, thread: thread::OTHER, tag: tag::MARK, op: mark::STOPPED, values: vec![] }
            .encode(&mut data);
        let tape = Tape::parse(data).unwrap();
        assert_eq!(tape.len(), 5);
        assert_eq!(tape.thread_indices(thread::CLIENT), vec![1, 2]);
        assert_eq!(tape.header_field("runtime").as_deref(), Some("cpp"));
        assert!(!tape.truncated);
    }

    #[test]
    fn a_call_may_be_open_where_the_game_closed_and_nowhere_else() {
        let tape = |reason: &str| {
            let mut data = encode_header(&header_json(&[("vigil", "1.0-dev.37".into())]));
            Record { begin: true, thread: thread::BOOTSTRAP, tag: tag::ENTRY, op: 1, values: vec![] }.encode(&mut data);
            let values = vec![Value::str(reason)];
            Record { begin: true, thread: thread::OTHER, tag: tag::MARK, op: mark::STOPPED, values }.encode(&mut data);
            Tape::parse(data).unwrap()
        };
        assert!(tape(mark::GAME_CLOSED).truncated && tape(mark::GAME_CLOSED).check().is_ok());
        assert!(!tape("done").truncated && tape("done").check().is_err());
    }
}
