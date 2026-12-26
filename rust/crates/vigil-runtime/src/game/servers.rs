//! What kind of server this is (`vigil_formats::servers`), by its address, what the user typed in Settings, and the profiles they made.

use crate::declarations::{PVP_SERVERS, SMPS};
use crate::registry::Settings;
use std::path::Path;
use vigil_detection::rules::Combat;
use vigil_formats::servers::{self, Kind, Profile, Profiles};

/// The user's own profiles, in Vigil's folder.
pub const FILE: &str = "servers.json";

#[derive(Debug, Default)]
pub struct Servers {
    own: Vec<Profile>,
    all: Profiles,
    here: Option<Profile>,
    /// What `here` was found by: the address and both lists.
    by: Option<[Vec<u8>; 3]>,
}

impl Servers {
    pub fn load(data_dir: &Path) -> Servers {
        let read = std::fs::read(data_dir.join(FILE)).ok().and_then(|b| vigil_formats::json::parse(&b).ok());
        Servers { own: read.map(|v| servers::from_value(&v)).unwrap_or_default(), ..Servers::default() }
    }

    /// Whether the profile is another one now.
    pub fn follow(&mut self, settings: &Settings, address: &[u8]) -> bool {
        let typed = |key: &str| settings.find(key).map_or(&b""[..], |s| s.text.as_slice());
        let by = [address, typed(SMPS), typed(PVP_SERVERS)];
        if self.by.as_ref().is_some_and(|old| old.iter().zip(by).all(|(a, b)| a == b)) {
            return false;
        }
        self.all = Profiles::new(&self.own, by[1], by[2]);
        self.by = Some(by.map(<[u8]>::to_vec));
        let here = self.all.of(address).cloned();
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
        let folder = std::env::temp_dir().join(format!("vigil-servers-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join(FILE),
            br#"{"profiles":[{"name":"Friends","kind":"smp","combat":"1.8","addresses":["f.net"]}]}"#,
        )
        .unwrap();
        let mut s = Servers::load(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        let mut settings = Settings::new(b"1.0");
        register_runtime_settings(&mut settings);
        assert!(!s.follow(&settings, b"") && s.kind() == Kind::Unknown);
        assert!(s.follow(&settings, b"play.f.net:25565") && !s.follow(&settings, b"play.f.net:25565"));
        assert_eq!((s.kind(), s.name(), s.combat()), (Kind::Smp, "Friends", Some(Combat::OneEight)));
        assert!(s.follow(&settings, b"a.org") && s.kind() == Kind::Unknown);
        let i = settings.index(PVP_SERVERS).unwrap();
        settings.set_text(i, b"b.org, a.org");
        assert!(s.follow(&settings, b"a.org"));
        assert_eq!((s.kind(), s.combat()), (Kind::Pvp, None));
        assert!(s.follow(&settings, b"mc.hypixel.net") && s.kind() == Kind::Hypixel);
        assert_eq!(Servers::load(&folder).own, []);
    }
}
