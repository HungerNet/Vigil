//! What kind of server somebody plays on: Hypixel, an SMP, a server for PvP, or one of which nobody has said anything. The addresses that Vigil
//! knows are here; the user adds those of their own, and makes profiles of their own.

use crate::json::{Text, Value};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Lobbies, matches, `/who`, nicks and everything else that Vigil knows of it.
    Hypixel,
    /// One world to live in. There is no lobby and no match: whoever is on the server is in the game.
    Smp,
    /// Fights, with or without lobbies: a match goes from the server's word, or the first hit between two players, to its end (`context.rs`).
    Pvp,
    /// As a server for PvP, until somebody says what it is.
    #[default]
    Unknown,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Hypixel => "Hypixel",
            Kind::Smp => "SMP",
            Kind::Pvp => "PvP",
            Kind::Unknown => "Unknown",
        }
    }
}

/// How people fight there, where the profile says it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Combat {
    #[default]
    Automatic,
    OneEight,
    Modern,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub kind: Kind,
    pub addresses: Vec<String>,
    pub combat: Combat,
    /// The command that reports a player there, with [`PLAYER`] and perhaps [`REASON`] in it; empty: the usual one.
    pub report: String,
}

pub const PLAYER: &str = "<player>";
pub const REASON: &str = "<reason>";
/// The server asks for the reason itself, or knows it.
pub const REPORT: &str = "/report <player>";
pub const REPORT_WITH_REASON: &str = "/report <player> <reason>";
pub const REPORT_HYPIXEL: &str = "/wdr <player>";
/// So long a line may be that Minecraft 1.8.9 sends to a server.
const LONGEST_LINE: usize = 100;

/// A report command as somebody types it: with its slash, and with the player in it. Empty when it is none.
pub fn report_command(typed: &str) -> String {
    let mut text: String = typed.chars().filter(|c| !c.is_control() && *c != '\u{a7}').collect();
    for (as_typed, meant) in [("{player}", PLAYER), ("<name>", PLAYER), ("{name}", PLAYER), ("{reason}", REASON)] {
        text = text.replace(as_typed, meant);
    }
    let words: Vec<&str> = text.trim().trim_start_matches('/').split_whitespace().collect();
    if words.first().is_none_or(|w| w.starts_with('<')) {
        return String::new();
    }
    let mut out = format!("/{}", words.join(" "));
    if !out.contains(PLAYER) {
        let at = out.find(REASON).unwrap_or(out.len());
        let (before, after) = out.split_at(at);
        out = format!("{} {PLAYER} {after}", before.trim_end()).trim_end().to_string();
    }
    if out.chars().count() > LONGEST_LINE { String::new() } else { out }
}

/// What is sent to the server.
pub fn report_line(command: &str, player: &[u8], reason: &[u8]) -> Text {
    let (player, reason) = (String::from_utf8_lossy(player), String::from_utf8_lossy(reason));
    // (The reason first: a player's name can hold no other place to fill.)
    let clean: String = reason.chars().filter(|c| !c.is_control() && *c != '\u{a7}').collect();
    let line = command.replace(REASON, &clean).replace(PLAYER, &player);
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(LONGEST_LINE).collect::<String>().into_bytes()
}

/// A check's name as a reason: without what tells its variants apart.
pub fn reason_of(check: &str) -> &str {
    check.split(" (").next().unwrap_or(check)
}

/// The report command of a server's profile, or of a server without one.
pub fn report_of(profile: Option<&Profile>) -> &str {
    match profile {
        Some(p) if p.kind == Kind::Hypixel => REPORT_HYPIXEL,
        Some(p) if !p.report.is_empty() => &p.report,
        _ => REPORT,
    }
}

/// So many profiles and addresses a file may hold.
const MOST: usize = 200;

/// The part of an address that says which server it is: small letters, without the port and a last dot. None when it is no address.
pub fn host_of(address: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(address).ok()?.trim().to_ascii_lowercase();
    let host = match text.strip_prefix('[') {
        Some(rest) => rest.split_once(']')?.0,
        // (More than one colon: a number of the sixth version of the protocol, without a port.)
        None if text.matches(':').count() == 1 => {
            let (host, port) = text.split_once(':')?;
            port.bytes().all(|b| b.is_ascii_digit()).then_some(host)?
        }
        None => &text,
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    let plain = |c: char| c.is_alphanumeric() || ".-_:".contains(c);
    (!host.is_empty() && host.len() <= 253 && !host.starts_with('.') && host.chars().all(plain))
        .then(|| host.to_string())
}

/// Several addresses as somebody types them: with commas, spaces or line ends between them. Each once; what is none is left out.
pub fn addresses(typed: &[u8]) -> Vec<String> {
    let mut all = Vec::new();
    for one in typed.split(|c| b", ;\t\r\n".contains(c)).filter_map(host_of) {
        if !all.contains(&one) && all.len() < MOST {
            all.push(one);
        }
    }
    all
}

/// Whether a host is the address, or a part of it: `eu.example.net` of `example.net`. (A number has no parts.)
pub fn is_of(host: &str, address: &str) -> bool {
    let is_number = |s: &str| s.contains(':') || s.chars().all(|c| c.is_ascii_digit() || c == '.');
    host == address
        || !is_number(address)
            && host.strip_suffix(address).is_some_and(|before| before.len() > 1 && before.ends_with('.'))
}

fn built_in() -> Vec<Profile> {
    let of = |name: &str, kind, addresses: &[&str]| Profile {
        name: name.into(),
        kind,
        addresses: addresses.iter().map(|a| a.to_string()).collect(),
        ..Profile::default()
    };
    vec![
        of("Hypixel", Kind::Hypixel, &["hypixel.net"]),
        of("PvP Club", Kind::Pvp, &["mcpvp.club"]),
        of("Minemen Club", Kind::Pvp, &["minemen.club"]),
        of("Cat PvP", Kind::Pvp, &["catpvp.com", "catpvp.net"]),
        of("PvPHQ", Kind::Pvp, &["pvphq.com", "pvphq.club"]),
    ]
}

/// The name of a server that Vigil itself knows, whatever the user calls it: one that may be told to others.
pub fn well_known(address: &[u8]) -> Option<String> {
    Profiles(built_in()).of(address).map(|p| p.name.clone())
}

/// Every profile, in the order in which they are asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profiles(Vec<Profile>);

impl Profiles {
    /// The user's own come before the two lists, and Vigil's own last; only Hypixel is always Hypixel.
    pub fn new(own: &[Profile], smps: &[u8], pvp: &[u8]) -> Profiles {
        let mut all = built_in();
        let rest = all.split_off(1);
        all.extend(own.iter().cloned());
        for (kind, typed) in [(Kind::Smp, smps), (Kind::Pvp, pvp)] {
            all.push(Profile { name: kind.name().into(), kind, addresses: addresses(typed), ..Profile::default() });
        }
        all.extend(rest);
        Profiles(all)
    }

    pub fn of(&self, address: &[u8]) -> Option<&Profile> {
        let host = host_of(address)?;
        self.0.iter().find(|p| p.addresses.iter().any(|a| is_of(&host, a)))
    }
}

/// The user's own profiles from the text of the setting that keeps them.
pub fn from_text(text: &[u8]) -> Vec<Profile> {
    crate::json::parse(text).map(|v| from_value(&v)).unwrap_or_default()
}

/// What cannot be read is left out, one by one.
fn from_value(v: &Value) -> Vec<Profile> {
    let mut all: Vec<Profile> = Vec::new();
    for one in v.get("profiles").items().iter().take(MOST) {
        let name = String::from_utf8_lossy(one.get("name").as_bytes()).trim().chars().take(40).collect::<String>();
        let kind = match one.get("kind").as_bytes() {
            b"smp" => Kind::Smp,
            _ => Kind::Pvp,
        };
        let combat = match one.get("combat").as_bytes() {
            b"1.8" => Combat::OneEight,
            b"modern" => Combat::Modern,
            _ => Combat::Automatic,
        };
        let typed: Vec<u8> = one.get("addresses").items().iter().map(Value::as_bytes).collect::<Vec<_>>().join(&b' ');
        if !name.is_empty() && !all.iter().any(|p| p.name == name) {
            let report = report_command(&String::from_utf8_lossy(one.get("report").as_bytes()));
            all.push(Profile { name, kind, addresses: addresses(&typed), combat, report });
        }
    }
    all
}

fn to_value(own: &[Profile]) -> Value {
    let mut list = Value::array();
    for p in own {
        let mut one = Value::object();
        one.set("name", Value::str(&p.name));
        one.set("kind", Value::str(if p.kind == Kind::Smp { "smp" } else { "pvp" }));
        let combat = match p.combat {
            Combat::Automatic => "automatic",
            Combat::OneEight => "1.8",
            Combat::Modern => "modern",
        };
        one.set("combat", Value::str(combat));
        let mut addresses = Value::array();
        p.addresses.iter().for_each(|a| addresses.push(Value::str(a)));
        one.set("addresses", addresses);
        if !p.report.is_empty() {
            one.set("report", Value::str(&p.report));
        }
        list.push(one);
    }
    let mut v = Value::object();
    v.set("profiles", list);
    v
}

/// The text that [`from_text`] reads; none without a profile.
pub fn to_text(own: &[Profile]) -> Text {
    if own.is_empty() { Text::new() } else { crate::json::write(&to_value(own), -1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_as_people_type_it() {
        let host = |s: &str| host_of(s.as_bytes());
        for same in ["play.example.net", " Play.Example.NET:25565 ", "play.example.net."] {
            assert_eq!(host(same).as_deref(), Some("play.example.net"), "{same}");
        }
        assert_eq!(host("[2001:db8::1]:25565").as_deref(), Some("2001:db8::1"));
        assert_eq!(host("2001:db8::1").as_deref(), Some("2001:db8::1"));
        for none in ["", " ", ".", ":25565", ".example.net", "http://example.net/a", "a/b", "[::1"] {
            assert_eq!(host(none), None, "{none:?}");
        }
        assert_eq!(addresses(b"a.net, B.net;a.net:1\n c d/e"), ["a.net", "b.net", "c"]);
        assert!(addresses(b", ;").is_empty());
    }

    #[test]
    fn a_report_as_the_server_wants_it() {
        for (typed, meant) in [
            ("/report <player>", REPORT),
            (" report ", REPORT),
            ("/report <reason>", REPORT_WITH_REASON),
            ("/report {player} {reason}", REPORT_WITH_REASON),
            ("/ac  report <name> cheating", "/ac report <player> cheating"),
            ("", ""),
            ("/", ""),
            ("<player>", ""),
        ] {
            assert_eq!(report_command(typed), meant, "{typed:?}");
            assert_eq!(report_command(meant), meant, "said twice");
        }
        assert_eq!(report_command(&"x".repeat(200)), "");
        let line = |c: &str, reason: &str| String::from_utf8(report_line(c, b"Quill", reason.as_bytes())).unwrap();
        assert_eq!(line(REPORT, "Reach"), "/report Quill");
        assert_eq!(line(REPORT_WITH_REASON, reason_of("Scaffold (Flat)")), "/report Quill Scaffold");
        assert_eq!(line(REPORT_WITH_REASON, ""), "/report Quill");
        assert_eq!(
            line(REPORT_WITH_REASON, "a\n/op <player>\u{a7}"),
            "/report Quill a/op Quill",
            "one line, whatever it holds"
        );
        assert_eq!(line(REPORT_WITH_REASON, &"long ".repeat(50)).len(), 100);
        let own = from_text(
            br#"{"profiles":[{"name":"A","addresses":["a.net","hypixel.net"],"report":"/ticket <player>"}]}"#,
        );
        assert_eq!(from_text(&to_text(&own)), own);
        let all = Profiles::new(&own, b"b.net", b"");
        let of = |s: &str| report_of(all.of(s.as_bytes()));
        assert_eq!([of("a.net"), of("b.net"), of("c.net")], ["/ticket <player>", REPORT, REPORT]);
        assert_eq!(of("mc.hypixel.net"), "/wdr <player>", "Hypixel is always Hypixel");
    }

    #[test]
    fn which_profile_a_server_has() {
        let own = [
            Profile {
                name: "Friends".into(),
                kind: Kind::Smp,
                addresses: addresses(b"10.0.0.7 pvp.example.net"),
                combat: Combat::Modern,
                ..Profile::default()
            },
            Profile {
                name: "Not Hypixel".into(),
                kind: Kind::Pvp,
                addresses: addresses(b"hypixel.net"),
                combat: Combat::Modern,
                ..Profile::default()
            },
        ];
        let all = Profiles::new(&own, b"smp.example.org", b"example.net, mcpvp.club.example");
        let name = |s: &str| all.of(s.as_bytes()).map(|p| (p.name.as_str(), p.kind));
        assert_eq!(name("mc.hypixel.net:25565"), Some(("Hypixel", Kind::Hypixel)));
        assert_eq!(name("eu.mcpvp.club"), Some(("PvP Club", Kind::Pvp)));
        assert_eq!(name("eu.catpvp.net"), Some(("Cat PvP", Kind::Pvp)));
        assert_eq!(name("NA.minemen.club"), Some(("Minemen Club", Kind::Pvp)));
        assert_eq!(name("play.pvphq.com:25565"), Some(("PvPHQ", Kind::Pvp)));
        assert_eq!(name("pvp.example.net"), Some(("Friends", Kind::Smp)), "the user's own come first");
        assert_eq!(name("eu.example.net"), Some(("PvP", Kind::Pvp)));
        assert_eq!(name("SMP.example.org"), Some(("SMP", Kind::Smp)));
        assert_eq!(name("10.0.0.7"), Some(("Friends", Kind::Smp)));
        for none in ["nothypixel.net", "example.org", "110.0.0.7", "1.10.0.0.7", "", "localhost"] {
            assert_eq!(name(none), None, "{none}");
        }
    }

    #[test]
    fn they_are_kept_and_read_again() {
        let own = vec![
            Profile {
                name: "Friends \u{e9}".into(),
                kind: Kind::Smp,
                addresses: addresses(b"a.net b.net"),
                combat: Combat::OneEight,
                ..Profile::default()
            },
            Profile { name: "Arena".into(), kind: Kind::Pvp, ..Profile::default() },
        ];
        assert_eq!(from_text(&to_text(&own)), own);
        assert!(to_text(&[]).is_empty() && from_text(b"").is_empty() && from_text(b"{\"profiles\":").is_empty());
        let of = |s: &str| from_text(s.as_bytes());
        for nothing in ["{}", "[]", "1", r#"{"profiles":7}"#, r#"{"profiles":[1,{},{"name":" "}]}"#] {
            assert!(of(nothing).is_empty(), "{nothing}");
        }
        let odd = of(r#"{"profiles":[{"name":"A","kind":"x","addresses":["b.net",3,"c d"]},{"name":"A"}]}"#);
        assert_eq!((odd.len(), odd[0].kind, odd[0].addresses.len()), (1, Kind::Pvp, 3));
    }
}
