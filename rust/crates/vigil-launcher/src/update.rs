//! A new version: looking for it, and putting it into its place (docs/plans/INSTALLING.md, I8–I11).
//!
//! A release carries, beside `Vigil-<version>.exe`, the file `Vigil.update` of two lines: what is offered, as JSON, and the signature of
//! exactly that line. Only the owner of the key can write one, and it names the program's bytes; so neither the page, nor the way
//! here, nor a stolen login can put another program into Vigil's place.
//!
//! Without a key (on Linux and macOS, and in a build whose `KEY` is empty) Vigil only tells of a new version: its name comes from the release's
//! `SHA256SUMS`, nothing is fetched, and the player opens the download page.

#[cfg(windows)]
use crate::sys::NoErrorBoxes;
use crate::sys::{crypto, http};
use crate::{install, logfile, sha256};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use vigil_formats::json::{self, Value};

/// The public key of who may sign updates, 128 hex digits from `tools/ci/sign_update.py public` (docs/RELEASE_PROCESS.md §7). It is no
/// secret. Empty: there is no such key, and Vigil says that there is a new version, but puts none into its place.
pub const KEY: &str = "6937e8339be06ca70f2bc23bb45d7366029b525927b1c06665e06e0f6d7461ae506162fb2e153fd911ebb7220092ac4d0aaff13e41e27cc1af5920b34e9dce44";
const RELEASES: &str = "https://github.com/HungerNet/Vigil/releases";
const MOST: usize = 64 << 20;

/// Where updates come from: the product's place, or a test's.
#[derive(Clone, Debug)]
pub struct Source {
    pub releases: String,
    /// None: nothing can be proven to be the owner's, so nothing is installed.
    pub key: Option<[u8; 64]>,
}

impl Source {
    pub fn product() -> Source {
        // Only the program for Windows is signed for: elsewhere the player gets a new version by hand.
        let key = if cfg!(windows) { from_hex(KEY) } else { None };
        Source { releases: RELEASES.to_string(), key }
    }

    /// Where a person gets that version.
    pub fn page_of(&self, offer: &Offer) -> String {
        format!("{}/tag/{}", self.releases, offer.version)
    }
}

/// A signed offer; without a key only the version, the rest is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    pub size: usize,
    pub sha256: String,
    /// What is new, in a few lines.
    pub news: Vec<String>,
}

pub fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut out = [0; N];
    if text.len() != 2 * N || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// The offer in the bytes of a `Vigil.update`. Nothing in it is looked at before its signature is.
pub fn read_offer(file: &[u8], key: &[u8; 64]) -> Result<Offer, String> {
    let not_signed = || "The offered version is not signed by Vigil's owner.".to_string();
    let text = std::str::from_utf8(file).map_err(|_| not_signed())?;
    let (line, rest) = text.split_once('\n').ok_or_else(not_signed)?;
    let signature = from_hex(rest.trim_end()).ok_or_else(not_signed)?;
    if !crypto::is_signed(key, &sha256::digest(line.as_bytes()), &signature) {
        return Err(not_signed());
    }
    let unreadable = || "The offered version cannot be read by this Vigil.".to_string();
    let doc = json::parse(line.as_bytes()).map_err(|_| unreadable())?;
    let text = |v: &Value| String::from_utf8_lossy(v.as_bytes()).into_owned();
    let offer = Offer {
        version: text(doc.get("version")),
        size: doc.get("size").as_number_or(0.0) as usize,
        sha256: text(doc.get("sha256")),
        news: doc.get("news").items().iter().map(text).collect(),
    };
    let good = text(doc.get("program")) == "Vigil" && is_plain(&offer.version) && (1..=MOST).contains(&offer.size);
    if good { Ok(offer) } else { Err(unreadable()) }
}

/// A version becomes part of an address and of texts.
fn is_plain(v: &str) -> bool {
    !v.is_empty() && v.len() < 40 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
}

/// The version that a release's `SHA256SUMS` names: `<hash>  Vigil-<version>.exe`.
pub fn version_in_sums(file: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(file).ok()?;
    let version =
        |l: &str| Some(l.split_whitespace().nth(1)?.strip_prefix("Vigil-")?.strip_suffix(".exe")?.to_string());
    text.lines().find_map(version).filter(|v| is_plain(v))
}

/// The newest version, if it is newer than `version`.
pub fn look(source: &Source, version: &str) -> Result<Option<Offer>, String> {
    let name = if source.key.is_some() { "Vigil.update" } else { "SHA256SUMS" };
    let url = format!("{}/latest/download/{name}", source.releases);
    let file = http::get(&url, 64 << 10, &mut |_| true).map_err(|e| format!("GitHub could not be asked: {e}."))?;
    let offer = match &source.key {
        Some(key) => read_offer(&file, key)?,
        None => {
            let version = version_in_sums(&file).ok_or("GitHub's answer does not name a version.")?;
            Offer { version, ..Offer::default() }
        }
    };
    // An old offer is signed too; whoever sends it again must not bring back an old fault.
    Ok((install::version_order(&offer.version) > install::version_order(version)).then_some(offer))
}

/// The offered program's bytes, which are exactly those that were signed for.
pub fn fetch(source: &Source, offer: &Offer, progress: &mut dyn FnMut(usize) -> bool) -> Result<Vec<u8>, String> {
    if source.key.is_none() {
        return Err("Without a key, Vigil installs no new version by itself.".to_string());
    }
    let url = format!("{0}/download/{1}/Vigil-{1}.exe", source.releases, offer.version);
    let bytes = http::get(&url, offer.size, progress).map_err(|e| format!("The download failed: {e}."))?;
    if bytes.len() != offer.size || !sha256::hex(&bytes).eq_ignore_ascii_case(&offer.sha256) {
        return Err("The download is not the version that was signed.".to_string());
    }
    Ok(bytes)
}

/// Whether the program in `file` finds itself complete, and is `version`.
#[cfg(windows)]
pub fn passes_its_own_check(file: &Path, version: &str) -> Result<(), String> {
    let failed = || "The new version does not work on this computer.".to_string();
    let report = std::env::temp_dir().join(format!("Vigil-update-check-{}.json", std::process::id()));
    let _quiet = NoErrorBoxes::new();
    let mut child = std::process::Command::new(file).arg("--self-check").arg(&report).spawn().map_err(|_| failed())?;
    let start = Instant::now();
    let passed = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if start.elapsed() < Duration::from_secs(60) => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let names = std::fs::read(&report).ok().and_then(|b| json::parse(&b).ok());
    let _ = std::fs::remove_file(&report);
    let same = names.is_some_and(|r| r.get("exeVersion").as_bytes() == version.as_bytes());
    if passed && same { Ok(()) } else { Err(failed()) }
}

/// What the Vigil beside the clock remembers (`launcher.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// The player wants to hear of new versions.
    pub looks: bool,
    /// When it last looked, in seconds since 1970.
    pub looked_at: u64,
    /// The version that was told; each is told once.
    pub told: String,
    /// Vigil asks before it connects to a game (docs/plans/ASK_FIRST.md).
    pub asks: bool,
}

/// How often the Vigil beside the clock looks. New versions come several times a day, and the question is one small file.
const PAUSE: u64 = 4 * 60 * 60;

impl Memory {
    fn file(data: &Path) -> PathBuf {
        data.join("launcher.json")
    }
    pub fn read(data: &Path) -> Memory {
        let doc =
            std::fs::read(Memory::file(data)).ok().and_then(|b| json::parse(&b).ok()).unwrap_or_else(Value::object);
        Memory {
            looks: doc.get("looksForUpdates").as_bool(),
            looked_at: doc.get("lookedAt").as_number_or(0.0) as u64,
            told: String::from_utf8_lossy(doc.get("told").as_bytes()).into_owned(),
            asks: doc.get("asksFirst").as_bool(),
        }
    }
    pub fn write(&self, data: &Path) -> std::io::Result<()> {
        let mut doc = Value::object();
        doc.set("looksForUpdates", Value::Bool(self.looks));
        doc.set("lookedAt", Value::num(self.looked_at as f64));
        doc.set("told", Value::str(&self.told));
        doc.set("asksFirst", Value::Bool(self.asks));
        std::fs::create_dir_all(data)?;
        std::fs::write(Memory::file(data), json::write(&doc, 2))
    }
    /// Every few hours; also when the clock was turned back.
    pub fn is_due(&self, now: u64) -> bool {
        self.looks && (now < self.looked_at || now - self.looked_at >= PAUSE)
    }
}

/// The look every few hours, by the Vigil beside the clock.
#[derive(Debug)]
pub struct Regular {
    source: Source,
    version: String,
    data: PathBuf,
    next: Instant,
    job: Option<JoinHandle<Result<Option<Offer>, String>>>,
}

impl Regular {
    /// First after `delay`: the computer has other things to do when it has just started.
    pub fn new(source: Source, version: &str, data: &Path, delay: Duration) -> Regular {
        Regular {
            source,
            version: version.to_string(),
            data: data.to_path_buf(),
            next: Instant::now() + delay,
            job: None,
        }
    }

    /// A version that the player was not told of yet. Asked every few seconds.
    pub fn tick(&mut self) -> Option<Offer> {
        if let Some(job) = self.job.take_if(|j| j.is_finished()) {
            let mut memory = Memory::read(&self.data);
            match job.join() {
                Ok(Ok(Some(offer))) if offer.version != memory.told => {
                    memory.told = offer.version.clone();
                    let _ = memory.write(&self.data);
                    return Some(offer);
                }
                Ok(Err(why)) => logfile::launcher(&format!("looking for a new version: {why}")),
                _ => {}
            }
        }
        if self.job.is_some() || Instant::now() < self.next {
            return None;
        }
        self.next = Instant::now() + Duration::from_secs(600);
        let memory = Memory::read(&self.data);
        if memory.is_due(now()) {
            // Written first: a failure is not tried again before the next time.
            let _ = Memory { looked_at: now(), ..memory }.write(&self.data);
            let (source, version) = (self.source.clone(), self.version.clone());
            self.job = Some(std::thread::spawn(move || look(&source, &version)));
        }
        None
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 6979, A.2.5: P-256, SHA-256, the message "sample".
    #[cfg(windows)]
    const X: &str = "60fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6";
    #[cfg(windows)]
    const Y: &str = "7903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299";
    #[cfg(windows)]
    const R: &str = "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716";
    #[cfg(windows)]
    const S: &str = "f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8";

    #[cfg(windows)]
    #[test]
    fn signatures() {
        let key = from_hex(&[X, Y].concat()).unwrap();
        let signature: [u8; 64] = from_hex(&[R, S].concat()).unwrap();
        let hash = sha256::digest(b"sample");
        assert!(crypto::is_signed(&key, &hash, &signature));
        assert!(!crypto::is_signed(&key, &sha256::digest(b"samplf"), &signature));
        for i in [0, 31, 32, 63] {
            let (mut key, mut signature) = (key, signature);
            signature[i] ^= 1;
            assert!(!crypto::is_signed(&key, &hash, &signature));
            signature[i] ^= 1;
            key[i] ^= 1; // Not a point of the curve.
            assert!(!crypto::is_signed(&key, &hash, &signature));
        }
        assert!(!crypto::is_signed(&key, &hash, &[0; 64]));
        assert!(!crypto::is_signed(&[0; 64], &hash, &signature));
    }

    #[test]
    fn hex() {
        assert_eq!(from_hex::<2>("0aFf"), Some([10, 255]));
        for bad in ["", "0a", "0aff0", "0afff0", "0agg", "+1+1", "é12"] {
            assert_eq!(from_hex::<2>(bad), None, "{bad}");
        }
        assert!(
            KEY.is_empty() || cfg!(unix) || Source::product().key.is_some(),
            "a mistyped key would switch updates off without a word"
        );
    }

    #[test]
    fn without_a_key_a_version_is_named_and_never_fetched() {
        let hash = "0".repeat(64);
        let named = |name: &str| version_in_sums(format!("{hash}  {name}\n").as_bytes());
        assert_eq!(named("Vigil-1.0-dev.39.exe").as_deref(), Some("1.0-dev.39"));
        let two = format!("{hash}  Vigil.jar\r\n{hash}  Vigil-2.0.exe\r\n");
        assert_eq!(version_in_sums(two.as_bytes()).as_deref(), Some("2.0"));
        for bad in ["Vigil-.exe", "Vigil-2.0/../../x.exe", "Vigil-2.0", "Other-2.0.exe", "Vigil-2.0?a=b.exe"] {
            assert_eq!(named(bad), None, "{bad}");
        }
        assert_eq!(version_in_sums(b"<html>Sign in to the wireless network</html>"), None);
        assert_eq!(version_in_sums(&[0xff, 0xfe]), None);

        let source = Source { releases: "http://127.0.0.1:1".into(), key: None };
        let offer = Offer { version: "2.0".into(), ..Offer::default() };
        assert_eq!(source.page_of(&offer), "http://127.0.0.1:1/tag/2.0");
        let fetched = fetch(&source, &offer, &mut |_| panic!("nothing is fetched"));
        assert_eq!(fetched, Err("Without a key, Vigil installs no new version by itself.".to_string()));
    }

    #[test]
    fn every_few_hours_and_only_if_wanted() {
        let m = Memory { looks: true, looked_at: 1_000_000, told: "1.0".into(), asks: true };
        assert!(!m.is_due(1_000_000 + PAUSE - 1));
        assert!(m.is_due(1_000_000 + PAUSE));
        assert!(m.is_due(999_999), "the clock was turned back");
        assert!(!Memory { looks: false, ..m.clone() }.is_due(u64::MAX));
        let dir = std::env::temp_dir().join(format!("vigil-update-test-{}", std::process::id()));
        assert_eq!(Memory::read(&dir), Memory::default());
        m.write(&dir).unwrap();
        assert_eq!(Memory::read(&dir), m);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
