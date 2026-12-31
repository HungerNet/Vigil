//! The replays on the disk: what they are called, which ones stay, and what makes room for new ones.
//!
//! A replay that was never touched is named after its server, mode, and time ([`title`], [`called`]). The user can give it a name of their own, or
//! say that it stays. Both are kept by when it began ([`Kept`]), so they hold wherever the file goes.

use crate::clock;
use crate::match_recorder::digits;
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use vigil_app::matches::mode_name;
use vigil_formats::film::{self, Head};
use vigil_formats::json::{self, Value};
use vigil_formats::servers::{self, Kind, Profile, Profiles};

pub const ENDING: &str = "vreplay";
/// How much of a file its first lines take at the most (bytes).
const HEAD: u64 = 4096;
/// So many letters a name has at the most.
const LONGEST: usize = 80;
const MOST_KEPT: usize = 5000;

/// The beginning of a replay; `None` for any other file.
pub fn head(file: &Path) -> Option<Head> {
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case(ENDING)) {
        return None;
    }
    let mut start = Vec::new();
    std::fs::File::open(file).ok()?.take(HEAD).read_to_end(&mut start).ok()?;
    film::head(&start)
}

/// The name of a replay as it is shown: the file's, without its ending.
pub fn stem(file: &Path) -> String {
    file.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Server and mode in a few words: "Hypixel Bed Wars".
pub fn title(server: &str, mode: &str, known: &Profiles) -> String {
    let host = servers::host_of(server.as_bytes()).unwrap_or_default();
    let is_number = host.contains(':') || host.chars().all(|c| c.is_ascii_digit() || c == '.');
    let in_a_list = |p: &Profile| p.name == p.kind.name() && p.kind != Kind::Hypixel;
    // (Whoever typed an address that Vigil knows anyway did not take its name away.)
    let usual = Profiles::new(&[], b"", b"");
    let here = known.of(server.as_bytes());
    let here = here.filter(|p| !in_a_list(p)).or_else(|| usual.of(server.as_bytes())).or(here);
    let name = match here {
        _ if server.is_empty() => "Singleplayer".to_string(),
        // (Only in one of the two lists: it has no name of its own.)
        Some(p) if in_a_list(p) => {
            if is_number {
                p.name.clone()
            } else {
                host
            }
        }
        Some(p) => p.name.clone(),
        None if host == "localhost" || server == "Singleplayer" => "Singleplayer".into(),
        // (A file's name goes to others with the file: no number of a computer.)
        None if is_number && !host.is_empty() => "Server".into(),
        // (A profile's name, or an address that nobody has said anything about.)
        None if host.contains('.') => host,
        None => server.to_string(),
    };
    let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    // ("CATPVP - DUELS" on Cat PvP: the server is said already.)
    let parts = mode.split(" - ").map(str::trim).filter(|p| !p.is_empty() && plain(p) != plain(&name));
    let mode = parts.map(mode_name).collect::<Vec<_>>().join(" ");
    plain_name(&format!("{name} {mode}")).unwrap_or_else(|| "Match".into())
}

/// The name of a replay that began then (ms): "Hypixel Bed Wars 12-30 20.24". (Windows takes no colon in a name.)
pub fn called(title: &str, began_ms: f64) -> String {
    let t = clock::local_time((began_ms / 1000.0) as i64);
    format!("{title} {:02}-{:02} {:02}.{:02}", t.mon + 1, t.mday, t.hour, t.min)
}

/// Whether a name is one that [`called`] gives, perhaps with a number after it.
pub fn is_automatic(stem: &str) -> bool {
    let numbered =
        stem.strip_suffix(')').and_then(|s| s.rsplit_once(" (")).filter(|(_, n)| digits(n, &"0".repeat(n.len())));
    let stem = numbered.map_or(stem, |(before, _)| before);
    let last = stem.char_indices().rev().nth(11).map_or("", |(i, _)| &stem[i..]);
    digits(last, " 00-00 00.00")
}

/// What somebody typed as a name that every system takes; `None` if nothing is left of it.
pub fn plain_name(typed: &str) -> Option<String> {
    let fits = |c: &char| !c.is_control() && !"\\/:*?\"<>|".contains(*c);
    let name: String =
        typed.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(fits).take(LONGEST).collect();
    let name = name.trim().trim_end_matches(['.', ' ']).trim_start_matches('.').trim();
    // (Windows keeps these for itself, whatever follows the first dot.)
    let first = name.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let device = matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || first.len() == 4
            && (first.starts_with("COM") || first.starts_with("LPT"))
            && first.ends_with(|c: char| c.is_ascii_digit());
    (!name.is_empty() && !device).then(|| name.to_string())
}

/// The first of "name", "name (2)", "name (3)", … that no file in `folder` has.
pub fn free(folder: &Path, stem: &str) -> PathBuf {
    let of = |n: u32| folder.join(if n == 1 { format!("{stem}.{ENDING}") } else { format!("{stem} ({n}).{ENDING}") });
    (1..10_000).map(of).find(|f| !f.exists()).unwrap_or_else(|| of(10_000))
}

/// Gives a file its new name in the same folder, unless something has it. Where it is then.
pub fn rename(file: &Path, stem: &str) -> io::Result<PathBuf> {
    if self::stem(file) == stem {
        return Ok(file.to_owned());
    }
    let folder = file.parent().unwrap_or(Path::new(""));
    let to = folder.join(format!("{stem}.{ENDING}"));
    // (Only other capitals: for Windows that is the same file.)
    let same = self::stem(file).to_lowercase() == stem.to_lowercase();
    let to = if same { to } else { free(folder, stem) };
    std::fs::rename(file, &to)?;
    Ok(to)
}

/// Which replays stay, by when they began (ms): what the user said. The others stay if they have a name of their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept(BTreeMap<u64, bool>);

impl Kept {
    pub fn read(file: &Path) -> Kept {
        let v = std::fs::read(file).ok().and_then(|t| json::parse(&t).ok()).unwrap_or_else(Value::object);
        let one =
            |(when, stays): &(Vec<u8>, Value)| Some((std::str::from_utf8(when).ok()?.parse().ok()?, stays.as_bool()));
        Kept(v.get("replays").members().iter().take(MOST_KEPT).filter_map(one).collect())
    }

    pub fn write(&self, file: &Path) -> io::Result<()> {
        let mut all = Value::object();
        for (when, stays) in &self.0 {
            all.set(when.to_string(), Value::Bool(*stays));
        }
        let mut v = Value::object();
        v.set("format", Value::num(1));
        v.set("replays", all);
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let part = file.with_extension("json.tmp");
        std::fs::write(&part, json::write(&v, 1))?;
        std::fs::rename(part, file)
    }

    pub fn has(&self, began_ms: u64, stem: &str) -> bool {
        self.0.get(&began_ms).copied().unwrap_or_else(|| !is_automatic(stem))
    }

    /// `None`: as if the user had said nothing.
    pub fn set(&mut self, began_ms: u64, stays: Option<bool>) {
        match stays {
            Some(stays) => self.0.insert(began_ms, stays),
            None => self.0.remove(&began_ms),
        };
        while self.0.len() > MOST_KEPT {
            self.0.pop_first();
        }
    }
}

/// Which of these are to go, so that the rest and another one have `room` bytes: the oldest first.
fn too_many(mut files: Vec<(u64, PathBuf, u64)>, room: u64) -> Vec<PathBuf> {
    files.sort();
    let mut all: u64 = files.iter().map(|(_, _, bytes)| bytes).sum();
    let mut go = Vec::new();
    for (_, file, bytes) in files {
        if all + room / 4 <= room {
            break;
        }
        all -= bytes;
        go.push(file);
    }
    go
}

/// Deletes the oldest replays in `folder` when they take more than `room` bytes, or nearly. Those that stay do not count, and nor does what is no
/// replay.
pub fn make_room(folder: &Path, room: u64, kept: &Kept) {
    let Ok(all) = std::fs::read_dir(folder) else { return };
    let files = all.flatten().filter_map(|f| {
        let about = f.metadata().ok().filter(std::fs::Metadata::is_file)?;
        let began = head(&f.path())?.started_epoch_ms;
        (!kept.has(began, &stem(&f.path()))).then(|| (began, f.path(), about.len()))
    });
    for file in too_many(files.collect(), room) {
        let _ = std::fs::remove_file(file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vigil_formats::film::Writer;

    /// 30 December 2026, 20:24:34 where the test runs, or nearly: only what does not depend on the place is compared.
    const THEN: u64 = 1_798_683_874_551;

    fn replay(began: u64, ticks: u32) -> Vec<u8> {
        let head = Head { game: "26.3".into(), started_epoch_ms: began, ..Head::default() };
        let mut w = Writer::new(Vec::new(), &head).unwrap();
        w.tick(ticks).unwrap();
        w.end().unwrap()
    }

    #[test]
    fn server_and_mode_in_a_few_words() {
        let own = servers::from_text(br#"{"profiles":[{"name":"Friends","kind":"smp","addresses":["f.net"]}]}"#);
        let known = Profiles::new(&own, b"smp.example.org, 10.0.0.7", b"catpvp.com");
        let of = |server: &str, mode: &str| title(server, mode, &known);
        assert_eq!(of("Hypixel", "BED WARS"), "Hypixel Bed Wars");
        assert_eq!(of("mc.hypixel.net", "SKYWARS"), "Hypixel Skywars");
        assert_eq!(of("catpvp.com", "CATPVP - DUELS"), "Cat PvP Duels");
        assert_eq!(of("eu.mcpvp.club:25565", "PVP CLUB"), "PvP Club");
        assert_eq!(of("play.f.net", "Survival"), "Friends Survival");
        assert_eq!(of("Friends", "Survival"), "Friends Survival");
        assert_eq!(of("smp.example.org", "Survival"), "smp.example.org Survival");
        assert_eq!((of("10.0.0.7", "Survival"), of("10.0.0.8:25570", "")), ("SMP Survival".into(), "Server".into()));
        assert_eq!((of("", ""), of("play.other.net", "")), ("Singleplayer".into(), "play.other.net".into()));
        assert_eq!(of("play.other.net", "A/B: \"test\""), "play.other.net AB test");
    }

    #[test]
    fn automatic_names_and_others() {
        let name = called("Hypixel Bed Wars", THEN as f64);
        assert!(name.starts_with("Hypixel Bed Wars 12-3") && name.len() == 28, "{name}");
        assert!(is_automatic(&name) && is_automatic(&format!("{name} (2)")));
        for own in ["The best match", "", "x", "Match 12-30", "é 1", "12-30 20.24x", "Lost ()"] {
            assert!(!is_automatic(own), "{own}");
        }
        assert_eq!(plain_name("  my   best: game? ").as_deref(), Some("my best game"));
        assert_eq!(plain_name("a.b...").as_deref(), Some("a.b"));
        assert_eq!(plain_name("../../x").as_deref(), Some("x"));
        assert_eq!(["", " . ", "???", "con", "LPT1.txt"].map(plain_name), [const { None }; 5]);
        assert_eq!(plain_name(&"é".repeat(200)).unwrap().chars().count(), LONGEST);
    }

    #[test]
    fn names_that_stay_free() {
        let folder = std::env::temp_dir().join(format!("vigil-replay-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let put = |name: &str, began| std::fs::write(folder.join(format!("{name}.vreplay")), replay(began, 5)).unwrap();
        put("A 12-30 20.24", 1);
        put("A 12-30 20.25", 2);
        put("Best", 3);
        assert_eq!(stem(&free(&folder, "A 12-30 20.24")), "A 12-30 20.24 (2)");
        let first = folder.join("A 12-30 20.24.vreplay");
        assert_eq!(stem(&rename(&first, "Best").unwrap()), "Best (2)", "nothing is written over");
        assert_eq!(stem(&rename(&folder.join("Best (2).vreplay"), "best (2)").unwrap()), "best (2)");
        // What the user said holds after they say it, and is read again.
        let file = folder.join("history").join("kept.json");
        let mut kept = Kept::read(&file);
        assert_eq!((kept.has(2, "A 12-30 20.25"), kept.has(3, "Best")), (false, true));
        kept.set(2, Some(true));
        kept.set(3, Some(false));
        kept.write(&file).unwrap();
        assert_eq!(Kept::read(&file), kept);
        assert_eq!((kept.has(2, "A 12-30 20.25"), kept.has(3, "Best")), (true, false));
        // Room is made by those that do not stay, and by nothing that is no replay.
        std::fs::write(folder.join("mine.vreplay"), b"else").unwrap();
        make_room(&folder, 10, &kept);
        let there = |name: &str| folder.join(format!("{name}.vreplay")).exists();
        assert_eq!(["A 12-30 20.25", "Best", "best (2)", "mine"].map(there), [true, false, true, true]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_oldest_go_first() {
        let some =
            |n: u64, mb: u64| (1..=n).rev().map(|i| (i, PathBuf::from(i.to_string()), mb << 20)).collect::<Vec<_>>();
        let too_many = |files| too_many(files, 512 << 20);
        assert_eq!(too_many(some(6, 64)), Vec::<PathBuf>::new());
        assert_eq!(too_many(some(8, 64)), ["1", "2"].map(PathBuf::from));
        assert_eq!(too_many(some(1, 600)), [PathBuf::from("1")]);
    }
}
