//! What kind of server somebody plays on: Hypixel, an SMP, a server for PvP, or one of which nobody has said anything. The addresses that Vigil
//! knows are here; the user adds those of their own, and makes profiles of their own.

use crate::json::{Text, Value};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Lobbies, matches, `/who`, nicks and everything else that Vigil knows of it.
    Hypixel,
    /// One world to live in. There is no lobby and no match: whoever is on the server is in the game.
    Smp,
    /// Fights, with or without lobbies: a match goes from the first hit between two players to the change of the world.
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
fn is_of(host: &str, address: &str) -> bool {
    let is_number = |s: &str| s.contains(':') || s.chars().all(|c| c.is_ascii_digit() || c == '.');
    host == address
        || !is_number(address)
            && host.strip_suffix(address).is_some_and(|before| before.len() > 1 && before.ends_with('.'))
}

fn built_in() -> Vec<Profile> {
    let of = |name: &str, kind, address: &str| Profile {
        name: name.into(),
        kind,
        addresses: vec![address.into()],
        combat: Combat::Automatic,
    };
    vec![of("Hypixel", Kind::Hypixel, "hypixel.net"), of("PvP Club", Kind::Pvp, "mcpvp.club")]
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
            all.push(Profile { name, kind, addresses: addresses(&typed), combat });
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
    fn which_profile_a_server_has() {
        let own = [
            Profile {
                name: "Friends".into(),
                kind: Kind::Smp,
                addresses: addresses(b"10.0.0.7 pvp.example.net"),
                combat: Combat::Modern,
            },
            Profile {
                name: "Not Hypixel".into(),
                kind: Kind::Pvp,
                addresses: addresses(b"hypixel.net"),
                combat: Combat::Modern,
            },
        ];
        let all = Profiles::new(&own, b"smp.example.org", b"example.net, mcpvp.club.example");
        let name = |s: &str| all.of(s.as_bytes()).map(|p| (p.name.as_str(), p.kind));
        assert_eq!(name("mc.hypixel.net:25565"), Some(("Hypixel", Kind::Hypixel)));
        assert_eq!(name("eu.mcpvp.club"), Some(("PvP Club", Kind::Pvp)));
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
            },
            Profile { name: "Arena".into(), kind: Kind::Pvp, addresses: Vec::new(), combat: Combat::Automatic },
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
