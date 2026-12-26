//! What Java does for Vigil where there is no Windows (docs/plans/LINUX_MACOS.md, X4): it asks web servers and plays sounds, and the game's
//! own code has the clipboard. Java is spoken to through whatever [`Jni`] the caller has; `sys::java` gives any thread one.
//!
//! 1.8.9 runs on Java 8: only what that has can be asked for here.

use crate::game::jvm;
use crate::names;
use crate::sys::http::Response;
use std::ffi::CStr;
use std::path::Path;
use vigil_jni::jni::{Arg, Jni, Mid, Obj, jstring_to_utf8};

/// What Java answered, or what it threw, in its own words.
pub type Answer<T> = Result<T, String>;

/// An answer of a web server is read up to here; Vigil's are small.
const MAX_BODY: i32 = 1024 * 1024;

struct Java<'a>(&'a dyn Jni);

/// A method: the class that has it, its name and its type.
type Method = (&'static CStr, &'static CStr, &'static CStr);

impl Java<'_> {
    /// `value`, unless Java threw meanwhile.
    fn checked<T>(&self, value: T) -> Answer<T> {
        let thrown = self.0.exception_occurred();
        if thrown.is_null() {
            return Ok(value);
        }
        self.0.exception_clear();
        let class = self.0.get_object_class(thrown);
        let words = self.0.get_method_id(class, c"toString", c"()Ljava/lang/String;");
        let words = if words.is_null() { Obj::NULL } else { self.0.call_object_method(thrown, words, &[]) };
        let broken = self.0.exception_check();
        self.0.exception_clear();
        let said = if broken { String::new() } else { self.text(words) };
        Err(if said.is_empty() { "Java failed".into() } else { said })
    }

    fn class(&self, name: &CStr) -> Answer<Obj> {
        self.checked(self.0.find_class(name))
    }

    fn text(&self, string: Obj) -> String {
        String::from_utf16_lossy(&units(&jstring_to_utf8(self.0, string)))
    }

    fn string(&self, text: &str) -> Answer<Obj> {
        self.checked(self.0.new_string_utf(&in_javas_utf8(text.encode_utf16())))
    }

    /// Java's array of these bytes: the text whose characters have those numbers, in the encoding that keeps them.
    fn bytes(&self, bytes: &[u8]) -> Answer<Obj> {
        let text = self.checked(self.0.new_string_utf(&in_javas_utf8(bytes.iter().map(|&b| u16::from(b)))))?;
        let get = (c"java/lang/String", c"getBytes", c"(Ljava/lang/String;)[B");
        self.object(text, get, &[Arg::L(self.string("ISO-8859-1")?)])
    }

    fn make(&self, class: &CStr, kind: &CStr, args: &[Arg]) -> Answer<Obj> {
        let class = self.class(class)?;
        let id = self.checked(self.0.get_method_id(class, c"<init>", kind))?;
        self.checked(self.0.new_object(class, id, args))
    }

    fn method(&self, on: Obj, (class, name, kind): Method) -> Answer<Mid> {
        if on.is_null() {
            return Err(format!("nothing to call {} on", name.to_string_lossy()));
        }
        let class = self.class(class)?;
        self.checked(self.0.get_method_id(class, name, kind))
    }

    fn object(&self, on: Obj, method: Method, args: &[Arg]) -> Answer<Obj> {
        let id = self.method(on, method)?;
        self.checked(self.0.call_object_method(on, id, args))
    }

    fn int(&self, on: Obj, method: Method, args: &[Arg]) -> Answer<i32> {
        let id = self.method(on, method)?;
        self.checked(self.0.call_int_method(on, id, args))
    }

    fn void(&self, on: Obj, method: Method, args: &[Arg]) -> Answer<()> {
        let id = self.method(on, method)?;
        self.0.call_void_method(on, id, args);
        self.checked(())
    }

    fn static_object(&self, (class, name, kind): Method, args: &[Arg]) -> Answer<Obj> {
        let class = self.class(class)?;
        let id = self.checked(self.0.get_static_method_id(class, name, kind))?;
        self.checked(self.0.call_static_object_method(class, id, args))
    }
}

/// UTF-16 in the encoding that Java's C interface has: UTF-8 but for the zero, which takes two bytes, and characters beyond 0xFFFF, whose
/// halves are written one by one.
fn in_javas_utf8(units: impl Iterator<Item = u16>) -> Vec<u8> {
    let mut out = Vec::new();
    for u in units {
        match u {
            1..=0x7F => out.push(u as u8),
            0 | 0x80..=0x7FF => out.extend([0xC0 | (u >> 6) as u8, 0x80 | (u & 0x3F) as u8]),
            _ => out.extend([0xE0 | (u >> 12) as u8, 0x80 | (u >> 6 & 0x3F) as u8, 0x80 | (u & 0x3F) as u8]),
        }
    }
    out
}

/// The way back. Java writes nothing else, so nothing else is looked for.
fn units(bytes: &[u8]) -> Vec<u16> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes.iter().map(|&b| u16::from(b));
    while let Some(b) = rest.next() {
        let mut more = |high: u16| high << 6 | rest.next().unwrap_or(0) & 0x3F;
        out.push(match b {
            0..=0x7F => b,
            0x80..=0xDF => more(b & 0x1F),
            _ => {
                let high = more(b & 0x0F);
                more(high)
            }
        });
    }
    out
}

/// Asks a web server, as `http/winhttp.rs` does on Windows. A limit in milliseconds for connecting and for each wait after that.
pub fn get(
    env: &dyn Jni,
    url: &str,
    agent: &str,
    timeout_ms: i32,
    to: Option<(usize, &Path)>,
) -> Result<Response, Response> {
    ask(&Java(env), url, agent, timeout_ms, to).map_err(|why| Response {
        status: 0,
        body: Vec::new(),
        error: format!("request failed ({why})"),
    })
}

/// `to`: a file for what comes, and how much of it; else it is in the answer.
fn ask(java: &Java<'_>, url: &str, agent: &str, timeout_ms: i32, to: Option<(usize, &Path)>) -> Answer<Response> {
    const ASKING: &CStr = c"java/net/HttpURLConnection";
    const ANSWER: &CStr = c"()Ljava/io/InputStream;";
    let address = java.static_object(
        (c"java/net/URI", c"create", c"(Ljava/lang/String;)Ljava/net/URI;"),
        &[Arg::L(java.string(url)?)],
    )?;
    let address = java.object(address, (c"java/net/URI", c"toURL", c"()Ljava/net/URL;"), &[])?;
    let asking = java.object(address, (c"java/net/URL", c"openConnection", c"()Ljava/net/URLConnection;"), &[])?;
    for limit in [c"setConnectTimeout", c"setReadTimeout"] {
        java.void(asking, (ASKING, limit, c"(I)V"), &[Arg::I(timeout_ms)])?;
    }
    for (name, value) in [("User-Agent", agent), ("Accept", "application/json")] {
        let set = (ASKING, c"setRequestProperty", c"(Ljava/lang/String;Ljava/lang/String;)V");
        java.void(asking, set, &[Arg::L(java.string(name)?), Arg::L(java.string(value)?)])?;
    }
    let status = java.int(asking, (ASKING, c"getResponseCode", c"()I"), &[])?;
    let way = if status >= 400 { c"getErrorStream" } else { c"getInputStream" };
    let stream = java.object(asking, (ASKING, way, ANSWER), &[])?;
    let (mut body, mut size, mut most) = (Vec::new(), 0, MAX_BODY);
    if !stream.is_null() {
        // (No stream: a refusal without a word.)
        if let Some((up_to, file)) = to {
            const FILE: &CStr = c"java/io/FileOutputStream";
            most = i32::try_from(up_to).unwrap_or(i32::MAX);
            let name = file.to_str().ok_or("the folder's name is no text")?;
            let file = java.make(FILE, c"(Ljava/lang/String;)V", &[Arg::L(java.string(name)?)])?;
            let copied = pour(java, stream, file, most);
            java.void(file, (FILE, c"close", c"()V"), &[])?;
            size = copied?;
        } else {
            body = read(java, stream)?;
            size = body.len() as i32;
        }
    }
    if size == most {
        java.void(asking, (ASKING, c"disconnect", c"()V"), &[])?; // the rest need not come
    } else if !stream.is_null() {
        java.void(stream, (c"java/io/InputStream", c"close", c"()V"), &[])?;
    }
    Ok(Response { status, body, error: String::new() })
}

/// What a stream has, up to [`MAX_BODY`] bytes.
fn read(java: &Java<'_>, stream: Obj) -> Answer<Vec<u8>> {
    const KEPT: &CStr = c"java/io/ByteArrayOutputStream";
    let kept = java.make(KEPT, c"()V", &[])?;
    pour(java, stream, kept, MAX_BODY)?;
    let text = (KEPT, c"toString", c"(Ljava/lang/String;)Ljava/lang/String;");
    let text = java.object(kept, text, &[Arg::L(java.string("ISO-8859-1")?)])?;
    Ok(units(&jstring_to_utf8(java.0, text)).into_iter().map(|u| u as u8).collect())
}

/// Up to `most` bytes from Java's one stream into the other, and how many there were.
fn pour(java: &Java<'_>, from: Obj, to: Obj, most: i32) -> Answer<i32> {
    const PART: i32 = 8192;
    let part = java.bytes(&[0; PART as usize])?;
    let next = java.method(from, (c"java/io/InputStream", c"read", c"([BII)I"))?;
    let keep = java.method(to, (c"java/io/OutputStream", c"write", c"([BII)V"))?;
    let mut size = 0;
    while size < most {
        let room = Arg::I(PART.min(most - size));
        let came = java.checked(java.0.call_int_method(from, next, &[Arg::L(part), Arg::I(0), room]))?;
        if came < 0 {
            break;
        }
        java.0.call_void_method(to, keep, &[Arg::L(part), Arg::I(0), Arg::I(came)]);
        java.checked(())?;
        size += came;
    }
    Ok(size)
}

/// The game, on its own thread.
fn game(java: &Java<'_>) -> Answer<(Obj, Obj)> {
    let class = jvm::globals().mc_class;
    let game = jvm::minecraft(java.0);
    if class.is_null() || game.is_null() { Err("no game".into()) } else { Ok((class, game)) }
}

const CLIPBOARD: &CStr = c"java/awt/datatransfer/Clipboard";

/// Java's own clipboard, which is the one that 1.8.9 uses itself.
fn javas_clipboard(java: &Java<'_>) -> Answer<Obj> {
    const TOOLKIT: &CStr = c"java/awt/Toolkit";
    let toolkit = java.static_object((TOOLKIT, c"getDefaultToolkit", c"()Ljava/awt/Toolkit;"), &[])?;
    java.object(toolkit, (TOOLKIT, c"getSystemClipboard", c"()Ljava/awt/datatransfer/Clipboard;"), &[])
}

/// What has the clipboard in 1.21.11 and later.
fn keyboard(java: &Java<'_>) -> Answer<Obj> {
    let (class, game) = game(java)?;
    let id = java.0.get_field_id(class, c"keyboardHandler", c"Lnet/minecraft/client/KeyboardHandler;");
    let id = java.checked(id)?;
    java.checked(java.0.get_object_field(game, id))
}

/// The class is the object's own: Java's loader, which a name alone is looked up with, does not know the game's classes.
fn keyboards_method(java: &Java<'_>, keyboard: Obj, name: &CStr, kind: &CStr) -> Answer<Mid> {
    if keyboard.is_null() {
        return Err("no keyboard".into());
    }
    let class = java.0.get_object_class(keyboard);
    java.checked(java.0.get_method_id(class, name, kind))
}

pub fn clipboard(env: &dyn Jni) -> Answer<String> {
    let java = Java(env);
    if !names::is_modern() {
        game(&java)?;
        let clipboard = javas_clipboard(&java)?;
        let class = java.class(c"java/awt/datatransfer/DataFlavor")?;
        let id = env.get_static_field_id(class, c"stringFlavor", c"Ljava/awt/datatransfer/DataFlavor;");
        let id = java.checked(id)?;
        let words = Arg::L(java.checked(env.get_static_object_field(class, id))?);
        let get = c"(Ljava/awt/datatransfer/DataFlavor;)Ljava/lang/Object;";
        return Ok(java.text(java.object(clipboard, (CLIPBOARD, c"getData", get), &[words])?));
    }
    let keyboard = keyboard(&java)?;
    let get = keyboards_method(&java, keyboard, c"getClipboard", c"()Ljava/lang/String;")?;
    let text = java.checked(env.call_object_method(keyboard, get, &[]))?;
    Ok(java.text(text))
}

pub fn copy(env: &dyn Jni, text: &str) -> Answer<()> {
    let java = Java(env);
    if !names::is_modern() {
        game(&java)?;
        let words = &[Arg::L(java.string(text)?)];
        let words = java.make(c"java/awt/datatransfer/StringSelection", c"(Ljava/lang/String;)V", words)?;
        let set = c"(Ljava/awt/datatransfer/Transferable;Ljava/awt/datatransfer/ClipboardOwner;)V";
        let nobody = Arg::L(Obj::NULL);
        return java.void(javas_clipboard(&java)?, (CLIPBOARD, c"setContents", set), &[Arg::L(words), nobody]);
    }
    let keyboard = keyboard(&java)?;
    let set = keyboards_method(&java, keyboard, c"setClipboard", c"(Ljava/lang/String;)V")?;
    env.call_void_method(keyboard, set, &[Arg::L(java.string(text)?)]);
    java.checked(())
}

const CLIP: &CStr = c"javax/sound/sampled/Clip";

/// Java's stream of a WAV file in memory.
fn sound(java: &Java<'_>, wav: &[u8]) -> Answer<Obj> {
    let bytes = java.make(c"java/io/ByteArrayInputStream", c"([B)V", &[Arg::L(java.bytes(wav)?)])?;
    let kind = c"(Ljava/io/InputStream;)Ljavax/sound/sampled/AudioInputStream;";
    java.static_object((c"javax/sound/sampled/AudioSystem", c"getAudioInputStream", kind), &[Arg::L(bytes)])
}

/// Begins to play a WAV file: what plays, a global reference for [`silence`].
pub fn play(env: &dyn Jni, wav: &[u8]) -> Answer<Obj> {
    let java = Java(env);
    let sound = sound(&java, wav)?;
    let get = (c"javax/sound/sampled/AudioSystem", c"getClip", c"()Ljavax/sound/sampled/Clip;");
    let clip = java.static_object(get, &[])?;
    java.void(clip, (CLIP, c"open", c"(Ljavax/sound/sampled/AudioInputStream;)V"), &[Arg::L(sound)])?;
    java.void(clip, (CLIP, c"start", c"()V"), &[])?;
    Ok(env.new_global_ref(clip))
}

/// Ends what [`play`] began and gives the reference back.
pub fn silence(env: &dyn Jni, clip: Obj) {
    if !clip.is_null() {
        let _ = Java(env).void(clip, (CLIP, c"close", c"()V"), &[]);
        env.delete_global_ref(clip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_goes_to_java_and_back() {
        for text in ["", "a", "é ß ü", "漢字", "a\0b", "\u{1F600} and \u{10FFFF}"] {
            let bytes = in_javas_utf8(text.encode_utf16());
            assert!(!bytes.contains(&0) && bytes.iter().all(|b| *b < 0xF0), "{text}");
            assert_eq!(String::from_utf16(&units(&bytes)).unwrap(), text);
        }
        assert_eq!(in_javas_utf8("é漢".encode_utf16()), "é漢".as_bytes());
        assert_eq!(units(&[0xE6, 0xBC]).len(), 1, "half a character is no reason to fail");
    }
}
