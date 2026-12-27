//! What a tape never says: the user's key for Bordic, what gives access to their account, and what they type. A key is as many stars as it has
//! characters, so a replay runs as the recorded session did.

use vigil_app::host::{Action, Query};
use vigil_app::wire::Reader;
use vigil_formats::json::{self, Value};

/// The setting that holds the user's key.
pub const KEY: &str = "identity.bordicKey";

pub fn stars(text: &[u8]) -> Vec<u8> {
    vec![b'*'; text.len()]
}

/// config.json's text without the key. Without a key in it: the same bytes. What cannot be read could hold it anywhere: nothing of it.
pub fn config(text: &[u8]) -> Vec<u8> {
    fn hide(v: &mut Value) -> bool {
        match v {
            Value::Object(members) => members.iter_mut().fold(false, |any, (name, v)| {
                let secret = match v {
                    Value::String(s) if name.as_slice() == KEY.as_bytes() && !s.is_empty() => {
                        *s = stars(s);
                        true
                    }
                    _ => hide(v),
                };
                any | secret
            }),
            Value::Array(items) => items.iter_mut().fold(false, |any, v| any | hide(v)),
            _ => false,
        }
    }
    let Ok(mut root) = json::parse(text) else { return Vec::new() };
    if hide(&mut root) { json::write(&root, 2) } else { text.to_vec() }
}

/// An action's argument (`ui_host::perform`) without the key: a changed text comes last in it.
pub fn action(action: Action, arg: &[u8]) -> Vec<u8> {
    let mut out = arg.to_vec();
    let mut r = Reader::new(arg);
    if action == Action::SetText
        && let (Ok(_), Ok(key), Ok(text)) = (r.u64(), r.bytes(), r.bytes())
        && key == KEY.as_bytes()
    {
        let from = out.len() - text.len();
        out[from..].fill(b'*');
    }
    out
}

/// Whether the answer to this question holds the settings' texts.
pub fn is_in(query: Query) -> bool {
    query == Query::SettingsValues
}

/// The game's command line as far as it may be told: the program, what Java was told about its memory and its collector, and the version of
/// the game. Everything else is left out, whatever its name: launchers pass the token that signs the player in, and more about them.
pub fn command_line(line: &[u16]) -> Vec<u16> {
    let (mut words, mut word, mut quoted, mut any) = (Vec::new(), Vec::new(), false, false);
    for &c in line {
        if !quoted && (c == 32 || c == 9) {
            if any {
                words.push(std::mem::take(&mut word));
            }
            any = false;
            continue;
        }
        quoted ^= c == 34;
        any = true;
        word.push(c);
    }
    if any {
        words.push(word);
    }
    let is = |w: &[u16], text: &str| w.iter().copied().eq(text.encode_utf16());
    let starts = |w: &[u16], text: &str| w.len() >= text.len() && is(&w[..text.len()], text);
    let mut out: Vec<Vec<u16>> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let memory =
            ["-Xmx", "-Xms", "-Xmn", "-Xss", "-XX:+", "-XX:-", "-XX:G1", "-XX:Max"].iter().any(|k| starts(w, k));
        let version = i > 0 && is(&words[i - 1], "--version");
        if i == 0 || memory || version || is(w, "--version") {
            out.push(w.clone());
        }
    }
    out.join(&32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vigil_app::wire::Writer;

    #[test]
    fn a_configuration_loses_the_key_and_nothing_else() {
        let with = br#"{"settings":{"a":1,"identity.bordicKey":"se\"cret","b":"x"}}"#;
        let without = json::parse(&config(with)).unwrap();
        assert_eq!(without.get("settings").get(KEY).as_bytes(), b"*******", "as long as it was");
        assert_eq!(without.get("settings").get("b").as_bytes(), b"x");
        assert_eq!(config(&config(with)), config(with), "what a replay writes is what was recorded");
        // Named twice, or somewhere else.
        let twice =
            br#"[{"identity.bordicKey":"one1"},{"x":{"identity.bordicKey":"two2","identity.bordicKey":"two2"}}]"#;
        let text = String::from_utf8(config(twice)).unwrap();
        assert!(!text.contains("one1") && !text.contains("two2"), "{text}");
        for same in [&br#"{ "settings":{"identity.bordicKey":""}}"#[..], b"{}"] {
            assert_eq!(config(same), same, "without a key the bytes are the same");
        }
        assert_eq!(config(b"{\"identity.bordicKey\":\"secret"), b"");
    }

    #[test]
    fn a_typed_key_is_not_told_and_another_text_is() {
        let arg = |key: &str| {
            let mut w = Writer::new();
            w.u64(7).bytes(key.as_bytes()).bytes(b"secret");
            w.finish()
        };
        let hidden = action(Action::SetText, &arg(KEY));
        assert!(hidden.ends_with(b"******") && hidden.len() == arg(KEY).len());
        assert_eq!(action(Action::SetText, &arg("servers.smp")), arg("servers.smp"));
        assert_eq!(action(Action::SetText, b"bad"), b"bad");
    }

    #[test]
    fn of_the_command_line_only_what_is_known_to_be_harmless() {
        let short = |s: &str| String::from_utf16(&command_line(&s.encode_utf16().collect::<Vec<_>>())).unwrap();
        let line = concat!(
            r#""C:\Program Files\java.exe" -Xmx4G -XX:+UseG1GC -Dtoken=t0ken @args.txt net.Main --username Some.One "#,
            r#"--version 1.21.11 --accessToken eyJ.t0ken --uuid 12 "--session" "t0ken x" --accessToken=t0ken"#
        );
        assert_eq!(short(line), r#""C:\Program Files\java.exe" -Xmx4G -XX:+UseG1GC --version 1.21.11"#);
        assert_eq!((short(""), short("java"), short(" java  t0ken ")), (String::new(), "java".into(), "java".into()));
    }
}
