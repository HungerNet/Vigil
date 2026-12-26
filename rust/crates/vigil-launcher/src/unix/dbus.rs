//! The desktop's message bus (D-Bus), as far as Vigil needs it: calls, answers and signals over the user's own socket. This program is one file
//! that needs nothing from the system, so it speaks to the bus itself (D-Bus Specification, version 1 of the protocol).

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// A value and its type.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Byte(u8),
    Bool(bool),
    Int(i32),
    Uint(u32),
    /// A number of a type that Vigil never sends, and only steps over.
    Other(char, Vec<u8>),
    Text(String),
    Path(String),
    Signature(String),
    Any(Box<Value>),
    /// The type of the elements, and they.
    List(String, Vec<Value>),
    Struct(Vec<Value>),
    Pair(Box<Value>, Box<Value>),
}

pub fn text(t: impl Into<String>) -> Value {
    Value::Text(t.into())
}

/// `a{sv}`
pub fn named(all: Vec<(&str, Value)>) -> Value {
    let pair = |(name, v): (&str, Value)| Value::Pair(Box::new(text(name)), Box::new(Value::Any(Box::new(v))));
    Value::List("{sv}".into(), all.into_iter().map(pair).collect())
}

impl Value {
    fn signature(&self) -> String {
        let all = |vs: &[Value]| vs.iter().map(Value::signature).collect::<String>();
        match self {
            Value::Byte(_) => "y".into(),
            Value::Bool(_) => "b".into(),
            Value::Int(_) => "i".into(),
            Value::Uint(_) => "u".into(),
            Value::Other(c, _) => c.to_string(),
            Value::Text(_) => "s".into(),
            Value::Path(_) => "o".into(),
            Value::Signature(_) => "g".into(),
            Value::Any(_) => "v".into(),
            Value::List(of, _) => format!("a{of}"),
            Value::Struct(vs) => format!("({})", all(vs)),
            Value::Pair(a, b) => format!("{{{}{}}}", a.signature(), b.signature()),
        }
    }

    pub fn as_text(&self) -> &str {
        match self {
            Value::Text(t) | Value::Path(t) | Value::Signature(t) => t,
            _ => "",
        }
    }
    pub fn as_int(&self) -> i32 {
        match self {
            Value::Int(n) => *n,
            Value::Uint(n) => *n as i32,
            _ => 0,
        }
    }
    pub fn items(&self) -> &[Value] {
        match self {
            Value::List(_, vs) | Value::Struct(vs) => vs,
            _ => &[],
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        let text = |out: &mut Vec<u8>, t: &str| {
            pad(out, 4);
            out.extend((t.len() as u32).to_le_bytes());
            out.extend(t.as_bytes());
            out.push(0);
        };
        let signature = |out: &mut Vec<u8>, t: &str| {
            out.push(t.len() as u8);
            out.extend(t.as_bytes());
            out.push(0);
        };
        match self {
            Value::Byte(b) => out.push(*b),
            Value::Bool(b) => Value::Uint((*b).into()).write(out),
            Value::Int(n) => Value::Uint(*n as u32).write(out),
            Value::Uint(n) => {
                pad(out, 4);
                out.extend(n.to_le_bytes());
            }
            Value::Other(c, bytes) => {
                pad(out, align(*c));
                out.extend(bytes);
            }
            Value::Text(t) | Value::Path(t) => text(out, t),
            Value::Signature(t) => signature(out, t),
            Value::Any(v) => {
                signature(out, &v.signature());
                v.write(out);
            }
            Value::List(of, vs) => {
                pad(out, 4);
                let at = out.len();
                out.extend([0; 4]);
                // (The space before the first element does not count.)
                pad(out, align(of.chars().next().unwrap_or('y')));
                let start = out.len();
                vs.iter().for_each(|v| v.write(out));
                let n = (out.len() - start) as u32;
                out[at..at + 4].copy_from_slice(&n.to_le_bytes());
            }
            Value::Struct(vs) => {
                pad(out, 8);
                vs.iter().for_each(|v| v.write(out));
            }
            Value::Pair(a, b) => {
                pad(out, 8);
                a.write(out);
                b.write(out);
            }
        }
    }
}

fn pad(out: &mut Vec<u8>, to: usize) {
    out.resize(out.len().next_multiple_of(to), 0);
}

fn align(kind: char) -> usize {
    match kind {
        'y' | 'g' | 'v' => 1,
        'n' | 'q' => 2,
        'x' | 't' | 'd' | '(' | '{' => 8,
        _ => 4,
    }
}

/// The first whole type of a signature, and the rest.
fn first_type(s: &str) -> Option<(&str, &str)> {
    let end = match s.as_bytes().first()? {
        b'a' => 1 + first_type(&s[1..])?.0.len(),
        b'(' | b'{' => {
            let mut open = 0;
            s.bytes().position(|c| {
                open += i32::from(matches!(c, b'(' | b'{')) - i32::from(matches!(c, b')' | b'}'));
                open == 0
            })? + 1
        }
        _ => 1,
    };
    Some((s.get(..end)?, s.get(end..)?))
}

/// Reads values out of a message; None at anything that is cut off or not allowed.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let out = self.bytes.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(out)
    }
    fn pad(&mut self, to: usize) {
        self.at = self.at.next_multiple_of(to);
    }
    fn number(&mut self) -> Option<u32> {
        self.pad(4);
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn letters(&mut self, n: usize) -> Option<String> {
        let out = String::from_utf8(self.take(n)?.to_vec()).ok()?;
        self.take(1)?;
        Some(out)
    }
    fn read(&mut self, kind: &str, deep: usize) -> Option<Value> {
        if deep > 32 {
            return None;
        }
        Some(match kind.chars().next()? {
            'y' => Value::Byte(self.take(1)?[0]),
            'b' => Value::Bool(self.number()? != 0),
            'i' => Value::Int(self.number()? as i32),
            'u' => Value::Uint(self.number()?),
            c @ ('n' | 'q' | 'x' | 't' | 'd' | 'h') => {
                self.pad(align(c));
                Value::Other(c, self.take(align(c))?.to_vec())
            }
            c @ ('s' | 'o') => {
                let n = self.number()? as usize;
                let t = self.letters(n)?;
                if c == 's' { Value::Text(t) } else { Value::Path(t) }
            }
            'g' => {
                let n = self.take(1)?[0].into();
                Value::Signature(self.letters(n)?)
            }
            'v' => {
                let n = self.take(1)?[0].into();
                let of = self.letters(n)?;
                Value::Any(Box::new(self.read(first_type(&of)?.0, deep + 1)?))
            }
            'a' => {
                let of = &kind[1..];
                let n = self.number()? as usize;
                self.pad(align(of.chars().next()?));
                let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len())?;
                let mut all = Vec::new();
                while self.at < end {
                    all.push(self.read(of, deep + 1)?);
                }
                Value::List(of.into(), all)
            }
            '(' => {
                self.pad(8);
                Value::Struct(self.all(&kind[1..kind.len() - 1], deep + 1)?)
            }
            '{' => {
                self.pad(8);
                let mut two = self.all(&kind[1..kind.len() - 1], deep + 1)?.into_iter();
                Value::Pair(Box::new(two.next()?), Box::new(two.next()?))
            }
            _ => return None,
        })
    }
    fn all(&mut self, mut signature: &str, deep: usize) -> Option<Vec<Value>> {
        let mut out = Vec::new();
        while !signature.is_empty() {
            let (kind, rest) = first_type(signature)?;
            out.push(self.read(kind, deep)?);
            signature = rest;
        }
        Some(out)
    }
}

pub const CALL: u8 = 1;
pub const ANSWER: u8 = 2;
pub const ERROR: u8 = 3;
pub const SIGNAL: u8 = 4;

/// A message. What it does not have is empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub kind: u8,
    pub serial: u32,
    /// The call that this answers.
    pub answers: u32,
    pub path: String,
    pub interface: String,
    pub member: String,
    pub error: String,
    pub to: String,
    pub from: String,
    pub body: Vec<Value>,
}

impl Message {
    pub fn call(to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
        let [to, path, interface, member] = [to, path, interface, member].map(str::to_string);
        Message { kind: CALL, to, path, interface, member, body, ..Message::default() }
    }
    pub fn signal(path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
        Message { kind: SIGNAL, ..Message::call("", path, interface, member, body) }
    }
    pub fn answer(&self, body: Vec<Value>) -> Message {
        Message { kind: ANSWER, answers: self.serial, to: self.from.clone(), body, ..Message::default() }
    }
    pub fn not_known(&self) -> Message {
        let error = "org.freedesktop.DBus.Error.UnknownMethod".to_string();
        Message { kind: ERROR, error, ..self.answer(vec![text("Vigil does not have this")]) }
    }

    fn write(&self) -> Vec<u8> {
        let mut body = Vec::new();
        self.body.iter().for_each(|v| v.write(&mut body));
        let signature: String = self.body.iter().map(Value::signature).collect();
        let mut fields = Vec::new();
        let mut field = |number: u8, is_there: bool, v: Value| {
            if is_there {
                fields.push(Value::Struct(vec![Value::Byte(number), Value::Any(Box::new(v))]));
            }
        };
        field(1, !self.path.is_empty(), Value::Path(self.path.clone()));
        field(2, !self.interface.is_empty(), text(&self.interface));
        field(3, !self.member.is_empty(), text(&self.member));
        field(4, !self.error.is_empty(), text(&self.error));
        field(5, self.answers != 0, Value::Uint(self.answers));
        field(6, !self.to.is_empty(), text(&self.to));
        field(8, !signature.is_empty(), Value::Signature(signature.clone()));
        let mut out = vec![b'l', self.kind, 0, 1];
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(self.serial.to_le_bytes());
        Value::List("(yv)".into(), fields).write(&mut out);
        pad(&mut out, 8);
        out.extend(body);
        out
    }

    /// `whole`: exactly one message. None: it is not understood.
    fn read(whole: &[u8]) -> Option<Message> {
        let mut r = Reader { bytes: whole, at: 0 };
        let head = r.take(4)?;
        if head[0] != b'l' || head[3] != 1 {
            return None;
        }
        let mut m = Message { kind: head[1], ..Message::default() };
        r.number()?;
        m.serial = r.number()?;
        let mut signature = String::new();
        for field in r.read("a(yv)", 0)?.items() {
            let [Value::Byte(number), Value::Any(v)] = field.items() else { return None };
            match (number, &**v) {
                (5, v) => m.answers = v.as_int() as u32,
                (n, v) => {
                    let t = v.as_text().to_string();
                    match n {
                        1 => m.path = t,
                        2 => m.interface = t,
                        3 => m.member = t,
                        4 => m.error = t,
                        6 => m.to = t,
                        7 => m.from = t,
                        8 => signature = t,
                        _ => {}
                    }
                }
            }
        }
        r.pad(8);
        m.body = r.all(&signature, 0)?;
        Some(m)
    }
}

const LONGEST: usize = 16 << 20;

/// The next message. Ok(None): one that is not understood.
fn hear(from: &mut impl Read) -> io::Result<Option<Message>> {
    let mut whole = vec![0; 16];
    from.read_exact(&mut whole)?;
    let number = |at: usize| u32::from_le_bytes([whole[at], whole[at + 1], whole[at + 2], whole[at + 3]]) as usize;
    let (body, fields) = (number(4), number(12));
    if whole[0] != b'l' || body > LONGEST || fields > LONGEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    whole.resize((16 + fields).next_multiple_of(8) + body, 0);
    from.read_exact(&mut whole[16..])?;
    Ok(Message::read(&whole))
}

/// Where the bus is: `unix:path=/run/user/1000/bus,guid=…;…`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Address {
    Path(PathBuf),
    Hidden(String),
}

fn addresses(text: &str) -> Vec<Address> {
    // "%20" for a space, as in web addresses.
    let plain = |v: &str| {
        let mut parts = v.split('%');
        let mut out = parts.next().unwrap_or_default().as_bytes().to_vec();
        for p in parts {
            let byte = p.get(..2).and_then(|h| u8::from_str_radix(h, 16).ok());
            out.extend(byte);
            out.extend(p.get(2..).unwrap_or_default().bytes());
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    let one = |a: &str| {
        a.strip_prefix("unix:")?.split(',').find_map(|kv| match kv.split_once('=')? {
            ("path", v) => Some(Address::Path(plain(v).into())),
            ("abstract", v) => Some(Address::Hidden(plain(v))),
            _ => None,
        })
    };
    text.split(';').filter_map(one).collect()
}

fn reach(user: u32) -> Option<UnixStream> {
    let named = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
    let usual = Address::Path(format!("/run/user/{user}/bus").into());
    addresses(&named).into_iter().chain([usual]).find_map(|a| match a {
        Address::Path(p) => UnixStream::connect(p).ok(),
        #[cfg(target_os = "linux")]
        Address::Hidden(name) => {
            use std::os::linux::net::SocketAddrExt;
            UnixStream::connect_addr(&std::os::unix::net::SocketAddr::from_abstract_name(name).ok()?).ok()
        }
        #[cfg(not(target_os = "linux"))]
        Address::Hidden(_) => None,
    })
}

/// The user's bus, once it knows Vigil.
#[derive(Debug)]
pub struct Bus {
    to: UnixStream,
    /// What comes in. It ends when the bus ends, which is when the user logs out.
    pub from: Receiver<Message>,
    serial: u32,
}

impl Bus {
    /// None: there is no bus, or it does not let Vigil in.
    pub fn open() -> Option<Bus> {
        let user = vigil_handshake::unix::user();
        let mut to = reach(user)?;
        to.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        let name: String = user.to_string().bytes().map(|b| format!("{b:02x}")).collect();
        to.write_all(format!("\0AUTH EXTERNAL {name}\r\n").as_bytes()).ok()?;
        let mut from = BufReader::new(to.try_clone().ok()?);
        let mut line = String::new();
        from.read_line(&mut line).ok()?;
        if !line.starts_with("OK ") {
            return None;
        }
        to.write_all(b"BEGIN\r\n").ok()?;
        to.set_read_timeout(None).ok()?;
        let (tell, heard) = channel();
        std::thread::spawn(move || {
            while let Ok(one) = hear(&mut from) {
                if let Some(one) = one
                    && tell.send(one).is_err()
                {
                    break;
                }
            }
        });
        let mut bus = Bus { to, from: heard, serial: 0 };
        bus.ask("Hello", vec![])?;
        Some(bus)
    }

    /// Sends it, and says its number.
    pub fn send(&mut self, mut m: Message) -> u32 {
        self.serial += 1;
        m.serial = self.serial;
        let _ = self.to.write_all(&m.write()); // When the bus is gone, `from` says so.
        self.serial
    }

    /// Asks the bus itself something. Its answer comes like everything else, and nobody waits for it.
    pub fn ask(&mut self, what: &str, body: Vec<Value>) -> Option<u32> {
        let bus = "org.freedesktop.DBus";
        Some(self.send(Message::call(bus, "/org/freedesktop/DBus", bus, what, body)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_there_and_back() {
        let body = vec![
            text("Vigil"),
            Value::Uint(7),
            Value::List("s".into(), vec![text("default"), text("Open")]),
            named(vec![("urgency", Value::Byte(1)), ("label", text("ä_b")), ("on", Value::Bool(true))]),
            Value::Int(-1),
            Value::List(
                "(iiay)".into(),
                vec![Value::Struct(vec![
                    Value::Int(1),
                    Value::Int(1),
                    Value::List("y".into(), [255u8, 1, 2, 3].map(Value::Byte).to_vec()),
                ])],
            ),
            Value::List("{sv}".into(), vec![]),
        ];
        let mut m = Message::call("org.a.B", "/org/a/B", "org.a.B", "Notify", body);
        m.serial = 9;
        let bytes = m.write();
        assert_eq!(Message::read(&bytes).as_ref(), Some(&m));
        assert_eq!(hear(&mut &bytes[..]).unwrap(), Some(m.clone()));
        for n in 0..bytes.len() {
            let _ = Message::read(&bytes[..n]); // Cut off: nothing, and no harm.
        }
        let answer = Message { from: ":1.7".into(), ..m }.answer(vec![]);
        assert_eq!((answer.kind, answer.answers, answer.to.as_str()), (ANSWER, 9, ":1.7"));
    }

    /// The bytes of the specification's own way of writing: `Hello`, as every library sends it.
    #[test]
    fn hello_is_what_the_bus_expects() {
        let mut m =
            Message::call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", vec![]);
        m.serial = 1;
        let bytes = m.write();
        assert_eq!(&bytes[..16], [b'l', 1, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0x6d, 0, 0, 0]);
        assert_eq!(&bytes[16..24], [1, 1, b'o', 0, 21, 0, 0, 0]);
        assert_eq!(bytes.len() % 8, 0);
    }

    #[test]
    fn types_and_addresses() {
        assert_eq!(first_type("a{sv}(ia{sv}av)u"), Some(("a{sv}", "(ia{sv}av)u")));
        assert_eq!(first_type("(ia{sv}av)u"), Some(("(ia{sv}av)", "u")));
        assert_eq!((first_type(""), first_type("a"), first_type("(ii")), (None, None, None));
        let all = addresses("tcp:host=a;unix:path=/run/user/1000/bus,guid=1;unix:abstract=/tmp/a%20b");
        assert_eq!(all, [Address::Path("/run/user/1000/bus".into()), Address::Hidden("/tmp/a b".into())]);
    }
}
