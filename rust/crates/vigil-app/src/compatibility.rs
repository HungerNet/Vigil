//! Which Vigil runs in which game, and what `compatibility.json` says about that (docs/COMPATIBILITY.md). The file comes with this version; the
//! runtime may put a newer one in its place ([`replace`]). It is only shown: nothing in Vigil depends on what it says.

use std::sync::{Arc, OnceLock, PoisonError, RwLock};
use vigil_formats::json::{self, Value};

/// The project's file as it was when this version was built.
static BUILT_IN: &[u8] = include_bytes!("../../../../compatibility.json");
/// Larger than it will ever be.
pub const SIZE_LIMIT: usize = 512 * 1024;
const TEXT_LIMIT: usize = 200;
const ISSUES_SHOWN: usize = 5;

/// Where Vigil runs. The default is where it always ran: Vigil Inject in Lunar Client 1.8.9.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The game loaded Vigil as a mod; otherwise `Vigil.exe` did.
    pub by_mod: bool,
    pub lunar: bool,
    pub loader: Loader,
    pub minecraft: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Loader {
    #[default]
    None,
    Fabric,
    Forge,
    NeoForge,
}

impl Loader {
    pub const ALL: [Loader; 4] = [Loader::None, Loader::Fabric, Loader::Forge, Loader::NeoForge];

    /// Its name in the file.
    pub fn id(self) -> &'static str {
        match self {
            Loader::None => "none",
            Loader::Fabric => "fabric",
            Loader::Forge => "forge",
            Loader::NeoForge => "neoforge",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Loader::None => "",
            Loader::Fabric => "Fabric",
            Loader::Forge => "Forge",
            Loader::NeoForge => "NeoForge",
        }
    }
}

impl Default for Place {
    fn default() -> Place {
        Place { by_mod: false, lunar: true, loader: Loader::None, minecraft: "1.8.9".into() }
    }
}

impl Place {
    /// "Vigil Inject" or "Vigil Mod".
    pub fn edition(&self) -> &'static str {
        if self.by_mod { "Vigil Mod" } else { "Vigil Inject" }
    }

    /// "Minecraft 26.4.1 with Fabric", "Lunar Client 1.8.9".
    pub fn game(&self) -> String {
        let client = if self.lunar { "Lunar Client" } else { "Minecraft" };
        let with = if self.loader == Loader::None { "" } else { " with " };
        format!("{client} {}{with}{}", self.minecraft, self.loader.name())
    }

    /// The same where there is little room: "Fabric 26.4.1", "Lunar + Fabric 1.21.11".
    pub fn game_in_short(&self) -> String {
        match (self.lunar, self.loader) {
            (_, Loader::None) => self.game(),
            (true, with) => format!("Lunar + {} {}", with.name(), self.minecraft),
            (false, with) => format!("{} {}", with.name(), self.minecraft),
        }
    }
}

/// What the file says about one [`Place`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tested {
    /// "Verified", "Untested".
    pub name: String,
    /// What that means.
    pub text: String,
    /// A person tried it.
    pub good: bool,
    /// It is known not to work properly.
    pub broken: bool,
    /// With which Vigil, when, and what was noted.
    pub details: String,
    /// What is known to go wrong with this version of Vigil there.
    pub issues: Vec<String>,
}

impl Tested {
    fn unknown() -> Tested {
        Tested {
            name: "Untested".into(),
            text: "Nobody has tried this combination.".into(),
            good: false,
            broken: false,
            details: String::new(),
            issues: Vec::new(),
        }
    }

    /// Everything in sentences.
    pub fn in_full(&self) -> String {
        let mut s = self.text.clone();
        if !self.details.is_empty() {
            s += &format!(" {}.", self.details);
        }
        for issue in &self.issues {
            s += &format!(" Known problem: {issue}.");
        }
        s
    }
}

/// One line of plain text, not too long: the file may be newer than this Vigil, and comes from the internet.
fn text(v: &Value) -> String {
    let s = String::from_utf8_lossy(v.as_bytes());
    s.chars().filter(|c| !c.is_control()).take(TEXT_LIMIT).collect()
}

/// "1.0-dev.45" in an order. A version without `-dev` comes after all of its dev versions.
fn order(version: &str) -> Option<([u32; 3], u32)> {
    let (numbers, dev) = match version.split_once("-dev.") {
        Some((numbers, dev)) => (numbers, dev.parse().ok()?),
        None => (version, u32::MAX),
    };
    let mut out = [0; 3];
    let parts: Vec<&str> = numbers.split('.').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    for (to, part) in out.iter_mut().zip(parts) {
        *to = part.parse().ok()?;
    }
    Some((out, dev))
}

/// The file, once it was found to be one that this Vigil can read.
#[derive(Debug)]
pub struct File(Value);

impl File {
    pub fn read(bytes: &[u8]) -> Result<File, &'static str> {
        if bytes.len() > SIZE_LIMIT {
            return Err("it is too large");
        }
        let v = json::parse(bytes).map_err(|_| "it is not valid JSON")?;
        if v.get("schema").as_number() != 1.0 {
            return Err("it is made for another version of Vigil");
        }
        if v.get("combinations").size() == 0 || !v.get("testing").is_object() || text(v.get("updated")).len() != 10 {
            return Err("something is missing in it");
        }
        Ok(File(v))
    }

    /// The day it was changed last, as "2026-12-24".
    pub fn updated(&self) -> String {
        text(self.0.get("updated"))
    }

    /// What it says about `place` for Vigil `version`.
    pub fn about(&self, place: &Place, version: &str) -> Tested {
        let system = if cfg!(windows) {
            "windows"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else {
            "linux"
        };
        let edition = if place.by_mod { "mod" } else { "inject" };
        let client = if place.lunar { "lunar" } else { "vanilla" };
        let here =
            [("edition", edition), ("client", client), ("loader", place.loader.id()), ("minecraft", &place.minecraft)];
        let is = |v: &Value, wanted: &str| v.as_bytes() == wanted.as_bytes();
        let mut out = Tested::unknown();
        let entry = self.0.get("combinations").items().iter().find(|c| here.iter().all(|(k, v)| is(c.get(k), v)));
        let test = entry.map_or(&Value::Null, |c| c.get("testing").get(system));
        let level = self.0.get("testing").get(&text(test.get("level")));
        if level.is_object() {
            let rank = level.get("rank").as_number();
            (out.name, out.text) = (text(level.get("name")), text(level.get("text")));
            (out.good, out.broken) = (rank >= 3.0, rank < 1.0);
            let (vigil, date, note) = (text(test.get("vigil")), text(test.get("date")), text(test.get("note")));
            out.details = match (vigil.is_empty(), date.is_empty()) {
                (_, true) => String::new(),
                (true, false) => format!("Last on {date}"),
                (false, false) => format!("Last with Vigil {vigil} on {date}"),
            };
            if !note.is_empty() {
                out.details += if out.details.is_empty() { "" } else { ". " };
                out.details += &note;
            }
        }
        let now = order(version);
        for issue in self.0.get("issues").items() {
            // What is left out means all of them.
            let among = |list: &str, one: &str| {
                let list = issue.get(list);
                list.is_null() || list.items().iter().any(|v| is(v, one))
            };
            let concerns = among("editions", edition)
                && among("systems", system)
                && among("clients", client)
                && among("loaders", place.loader.id())
                && among("minecraft", &place.minecraft);
            let begun = order(&text(issue.get("since"))).is_none_or(|v| now.is_none_or(|now| now >= v));
            let fixed = order(&text(issue.get("fixedIn"))).is_some_and(|v| now.is_some_and(|now| now >= v));
            if concerns && begun && !fixed && out.issues.len() < ISSUES_SHOWN {
                out.issues.push(text(issue.get("text")));
            }
        }
        out
    }
}

fn file() -> &'static RwLock<Arc<File>> {
    static FILE: OnceLock<RwLock<Arc<File>>> = OnceLock::new();
    FILE.get_or_init(|| RwLock::new(Arc::new(File::read(BUILT_IN).expect("the file that this version was built with"))))
}

/// The file in use.
pub fn current() -> Arc<File> {
    file().read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Uses `new` from now on, unless it is older than the one in use. Whether it does.
pub fn replace(new: File) -> bool {
    let mut file = file().write().unwrap_or_else(PoisonError::into_inner);
    let newer = new.updated() >= file.updated();
    if newer {
        *file = Arc::new(new);
    }
    newer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(by_mod: bool, lunar: bool, loader: Loader, minecraft: &str) -> Place {
        Place { by_mod, lunar, loader, minecraft: minecraft.into() }
    }

    const FILE: &str = r#"{"schema": 1, "updated": "2030-01-02",
        "testing": {"verified": {"name": "Verified", "rank": 4, "text": "A person played."}, "broken": {"name": "Known problem", "rank": 0, "text": "No."}},
        "issues": [{"text": "one", "since": "1.0-dev.10", "fixedIn": "1.0-dev.12"}, {"text": "two", "editions": ["mod"]}, {"text": "three", "minecraft": ["26.4"], "loaders": ["fabric"]}],
        "combinations": [
          {"edition": "inject", "client": "vanilla", "loader": "fabric", "minecraft": "26.4", "testing": {
             "windows": {"level": "verified", "vigil": "1.0-dev.9", "date": "2029-12-31", "note": "With\nSodium"},
             "linux": {"level": "verified", "vigil": "1.0-dev.9", "date": "2029-12-31", "note": "With\nSodium"},
             "macos": {"level": "verified", "vigil": "1.0-dev.9", "date": "2029-12-31", "note": "With\nSodium"}}},
          {"edition": "mod", "client": "vanilla", "loader": "fabric", "minecraft": "26.4", "testing": {
             "windows": {"level": "of the future"}, "linux": {"level": "broken"}, "macos": {"level": "broken"}}}]}"#;

    #[test]
    fn it_says_what_the_file_says() {
        let file = File::read(FILE.as_bytes()).unwrap();
        let fabric = place(false, false, Loader::Fabric, "26.4");
        let t = file.about(&fabric, "1.0-dev.11");
        assert_eq!((t.name.as_str(), t.good, t.broken), ("Verified", true, false));
        assert_eq!(t.details, "Last with Vigil 1.0-dev.9 on 2029-12-31. WithSodium");
        assert_eq!(t.issues, ["one", "three"]);
        assert!(t.in_full().ends_with("Known problem: one. Known problem: three."), "{}", t.in_full());
        // An issue counts from its beginning until it is corrected.
        for (version, issues) in
            [("1.0-dev.9", 1), ("1.0-dev.10", 2), ("1.0-dev.12", 1), ("1.0", 1), ("0.9", 1), ("unknown", 2)]
        {
            assert_eq!(file.about(&fabric, version).issues.len(), issues, "{version}");
        }
        // A level or a combination that this Vigil does not know.
        let other = file.about(&place(true, false, Loader::Fabric, "26.4"), "1.0-dev.11");
        assert_eq!(
            (other.name.as_str(), other.broken),
            if cfg!(windows) { ("Untested", false) } else { ("Known problem", true) }
        );
        assert_eq!(file.about(&place(false, true, Loader::Forge, "1.8.9"), "1.0-dev.12"), Tested::unknown());
    }

    #[test]
    fn only_a_file_that_it_understands_is_taken() {
        for (bad, why) in [
            (FILE.replace("\"schema\": 1", "\"schema\": 2"), "made for another"),
            (FILE.replace("combinations", "other"), "missing"),
            (FILE.replace("2030-01-02", ""), "missing"),
            (FILE.replace("]}", ""), "JSON"),
            ("<html>404</html>".into(), "JSON"),
            (FILE.to_string() + &" ".repeat(SIZE_LIMIT), "large"),
        ] {
            assert!(File::read(bad.as_bytes()).unwrap_err().contains(why), "{why}");
        }
        // Numbers where texts should be, and the other way round, say nothing and break nothing.
        let odd = FILE.replace("\"level\": \"verified\"", "\"level\": 7").replace("[\"26.4\"]", "\"26.4\"");
        assert_eq!(
            File::read(odd.as_bytes()).unwrap().about(&place(false, false, Loader::Fabric, "26.4"), "1.0-dev.11").name,
            "Untested"
        );
        let long = FILE.replace("With\\nSodium", &"x".repeat(1000));
        assert!(
            File::read(long.as_bytes())
                .unwrap()
                .about(&place(false, false, Loader::Fabric, "26.4"), "1.0-dev.9")
                .details
                .len()
                < 300
        );
    }

    /// The project's own file knows every place where Vigil can be.
    #[test]
    fn the_built_in_file_knows_every_place() {
        let file = File::read(BUILT_IN).unwrap();
        for minecraft in vigil_detection::rules::Game::ALL.map(|g| g.version()) {
            for (loader, by_mod) in Loader::ALL.into_iter().flat_map(|l| [(l, false), (l, true)]) {
                for lunar in [false, true] {
                    let p = place(by_mod, lunar, loader, minecraft);
                    let known = file.0.get("combinations").items().iter().any(|c| {
                        [
                            ("minecraft", minecraft),
                            ("loader", loader.id()),
                            ("client", if lunar { "lunar" } else { "vanilla" }),
                            ("edition", if by_mod { "mod" } else { "inject" }),
                        ]
                        .iter()
                        .all(|(k, v)| c.get(k).as_bytes() == v.as_bytes())
                    });
                    assert!(known, "{p:?}");
                }
            }
        }
        if cfg!(windows) {
            assert!(file.about(&Place::default(), "1.0-dev.46").good, "where it always ran");
        }
    }

    #[test]
    fn names_for_the_user() {
        assert_eq!(Place::default().game(), "Lunar Client 1.8.9");
        assert_eq!(place(true, false, Loader::NeoForge, "26.4.1").game(), "Minecraft 26.4.1 with NeoForge");
        assert_eq!(Place::default().game_in_short(), "Lunar Client 1.8.9");
        assert_eq!(place(true, false, Loader::NeoForge, "26.4.1").game_in_short(), "NeoForge 26.4.1");
        assert_eq!(place(false, true, Loader::Fabric, "1.21.11").game_in_short(), "Lunar + Fabric 1.21.11");
        assert_eq!(
            (Place::default().edition(), place(true, false, Loader::Forge, "1.8.9").edition()),
            ("Vigil Inject", "Vigil Mod")
        );
    }

    #[test]
    fn a_newer_file_takes_the_place_and_an_older_one_does_not() {
        assert!(!replace(File::read(FILE.replace("2030-01-02", "2020-01-02").as_bytes()).unwrap()));
        assert_ne!(current().updated(), "2020-01-02");
    }
}
