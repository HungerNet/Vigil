//! The host's answers (P7C_PLAN.md §2.5): a record is a sequence of fields, each a little-endian
//! `u32` length and that many bytes. Numbers are fields of fixed size (`f64`, `u64`: 8 bytes; `i32`:
//! 4; `bool`: 1). The C++ writer is `src/shadow/rust_ui.cpp` (`Wire`).
//!
//! The reader is bounded and never panics: a record that ends early, holds a field of the wrong size or
//! a count beyond [`MAX_ITEMS`] is refused ([`Bad`]), and the caller uses its default.

/// At most this many items in any list a record carries (players, settings, signals, activity).
pub const MAX_ITEMS: usize = 65_536;

/// A record that cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bad;

/// Reads one record field by field.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Reader<'a> {
        Reader { data, at: 0 }
    }

    /// No field is left.
    pub fn done(&self) -> bool {
        self.at >= self.data.len()
    }

    pub fn bytes(&mut self) -> Result<&'a [u8], Bad> {
        let rest = &self.data[self.at.min(self.data.len())..];
        if rest.len() < 4 {
            return Err(Bad);
        }
        let n = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        if rest.len() - 4 < n {
            return Err(Bad);
        }
        self.at += 4 + n;
        Ok(&rest[4..4 + n])
    }

    pub fn text(&mut self) -> Result<Vec<u8>, Bad> {
        self.bytes().map(<[u8]>::to_vec)
    }

    /// A field as UTF-8 text (invalid sequences replaced, as the toolkit draws them).
    pub fn string(&mut self) -> Result<String, Bad> {
        self.bytes().map(|b| String::from_utf8_lossy(b).into_owned())
    }

    fn fixed<const N: usize>(&mut self) -> Result<[u8; N], Bad> {
        let b = self.bytes()?;
        b.try_into().map_err(|_| Bad)
    }

    pub fn f64(&mut self) -> Result<f64, Bad> {
        self.fixed::<8>().map(f64::from_le_bytes)
    }

    pub fn u64(&mut self) -> Result<u64, Bad> {
        self.fixed::<8>().map(u64::from_le_bytes)
    }

    pub fn i32(&mut self) -> Result<i32, Bad> {
        self.fixed::<4>().map(i32::from_le_bytes)
    }

    pub fn bool(&mut self) -> Result<bool, Bad> {
        self.fixed::<1>().map(|b| b[0] != 0)
    }

    /// A count of items that follow (refused above [`MAX_ITEMS`]).
    pub fn count(&mut self) -> Result<usize, Bad> {
        let n = self.u64()?;
        if n > MAX_ITEMS as u64 {
            return Err(Bad);
        }
        Ok(n as usize)
    }
}

/// Writes a record (the Rust side writes requests' arguments, and the tests write host answers).
#[derive(Clone, Debug, Default)]
pub struct Writer {
    pub data: Vec<u8>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer::default()
    }
    pub fn bytes(&mut self, b: &[u8]) -> &mut Writer {
        self.data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        self.data.extend_from_slice(b);
        self
    }
    pub fn f64(&mut self, v: f64) -> &mut Writer {
        self.bytes(&v.to_le_bytes())
    }
    pub fn u64(&mut self, v: u64) -> &mut Writer {
        self.bytes(&v.to_le_bytes())
    }
    pub fn i32(&mut self, v: i32) -> &mut Writer {
        self.bytes(&v.to_le_bytes())
    }
    pub fn bool(&mut self, v: bool) -> &mut Writer {
        self.bytes(&[u8::from(v)])
    }
    pub fn count(&mut self, n: usize) -> &mut Writer {
        self.u64(n as u64)
    }
    pub fn finish(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_hostile_records() {
        let mut w = Writer::new();
        w.bytes(b"abc").f64(1.5).u64(7).i32(-3).bool(true).count(2);
        let rec = w.finish();
        let mut r = Reader::new(&rec);
        assert_eq!(r.bytes().unwrap(), b"abc");
        assert_eq!(r.f64().unwrap(), 1.5);
        assert_eq!(r.u64().unwrap(), 7);
        assert_eq!(r.i32().unwrap(), -3);
        assert!(r.bool().unwrap());
        assert_eq!(r.count().unwrap(), 2);
        assert!(r.done());
        assert_eq!(r.bytes(), Err(Bad));
        // Truncated length, truncated body, a number of the wrong size, a count too large.
        assert_eq!(Reader::new(&rec[..2]).bytes(), Err(Bad));
        assert_eq!(Reader::new(&rec[..5]).bytes(), Err(Bad));
        assert_eq!(Reader::new(&Writer::new().bytes(b"1234").finish()).f64(), Err(Bad));
        assert_eq!(Reader::new(&Writer::new().u64(u64::MAX).finish()).count(), Err(Bad));
        // A length that claims more than there is.
        let mut huge = (u32::MAX).to_le_bytes().to_vec();
        huge.extend_from_slice(b"xy");
        assert_eq!(Reader::new(&huge).bytes(), Err(Bad));
    }
}
