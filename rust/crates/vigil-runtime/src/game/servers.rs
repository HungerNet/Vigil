//! What kind of server this is (`vigil_formats::servers`), by its address, what the user typed in Settings, and the profiles they made.

use crate::declarations::{OWN_SERVERS, PVP_SERVERS, SMPS};
use crate::registry::Settings;
use vigil_detection::rules::Combat;
use vigil_formats::servers::{self, Kind, Profile, Profiles};

#[derive(Debug, Default)]
pub struct Servers {
    here: Option<Profile>,
    /// What `here` was found by: the address, both lists and the user's own profiles.
    by: Option<[Vec<u8>; 4]>,
}

impl Servers {
    /// Whether the profile is another one now.
    pub fn follow(&mut self, settings: &Settings, address: &[u8]) -> bool {
        let typed = |key: &str| settings.find(key).map_or(&b""[..], |s| s.text.as_slice());
        let by = [address, typed(SMPS), typed(PVP_SERVERS), typed(OWN_SERVERS)];
        if self.by.as_ref().is_some_and(|old| old.iter().zip(by).all(|(a, b)| a == b)) {
            return false;
        }
        let here = Profiles::new(&servers::from_text(by[3]), by[1], by[2]).of(address).cloned();
        self.by = Some(by.map(<[u8]>::to_vec));
        let other = here != self.here;
        self.here = here;
        other
    }

    pub fn kind(&self) -> Kind {
        self.here.as_ref().map_or(Kind::Unknown, |p| p.kind)
    }

    /// Whether Vigil observes here whatever "Run outside Hypixel" says.
    pub fn are_wanted(&self) -> bool {
        matches!(self.kind(), Kind::Smp | Kind::Pvp)
    }

    pub fn name(&self) -> &str {
        self.here.as_ref().map_or("none", |p| &p.name)
    }

    /// The address with the profile's name, for Status. (Hypixel's address says it already.)
    pub fn shown(&self, address: &str) -> String {
        match &self.here {
            Some(p) if p.kind != Kind::Hypixel && !address.is_empty() => format!("{address} \u{b7} {}", p.name),
            _ => address.to_string(),
        }
    }

    /// The command that reports a player here.
    pub fn report(&self) -> &str {
        servers::report_of(self.here.as_ref())
    }

    pub fn combat(&self) -> Option<Combat> {
        match self.here.as_ref()?.combat {
            servers::Combat::Automatic => None,
            servers::Combat::OneEight => Some(Combat::OneEight),
            servers::Combat::Modern => Some(Combat::Modern),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declarations::register_runtime_settings;

    #[test]
    fn the_profile_follows_the_address_and_the_lists() {
        let mut s = Servers::default();
        let mut settings = Settings::new(b"1.0");
        register_runtime_settings(&mut settings);
        let own = settings.index(OWN_SERVERS).unwrap();
        settings
            .set_text(own, br#"{"profiles":[{"name":"Friends","kind":"smp","combat":"1.8","addresses":["f.net"]}]}"#);
        assert!(!s.follow(&settings, b"") && s.kind() == Kind::Unknown);
        assert!(s.follow(&settings, b"play.f.net:25565") && !s.follow(&settings, b"play.f.net:25565"));
        assert_eq!((s.kind(), s.name(), s.combat()), (Kind::Smp, "Friends", Some(Combat::OneEight)));
        assert_eq!((s.shown("play.f.net"), s.shown("")), ("play.f.net \u{b7} Friends".to_string(), String::new()));
        assert!(s.follow(&settings, b"a.org") && s.kind() == Kind::Unknown);
        let i = settings.index(PVP_SERVERS).unwrap();
        settings.set_text(i, b"b.org, a.org");
        assert!(s.follow(&settings, b"a.org"));
        assert_eq!((s.kind(), s.combat()), (Kind::Pvp, None));
        assert!(s.follow(&settings, b"mc.hypixel.net") && s.kind() == Kind::Hypixel);
        assert!(s.follow(&settings, b"play.f.net"));
        settings.set_text(own, b"");
        assert!(s.follow(&settings, b"play.f.net") && s.kind() == Kind::Unknown);
    }
}
