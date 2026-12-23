//! Installing, replacing and removing Vigil (docs/plans/INSTALLING.md). Everything belongs to the user: a folder of its own, a shortcut in the
//! Start menu, an entry in Windows' list of apps, and, if wanted, the start with Windows.

use crate::guard::{RuntimeInfo, read_module_version};
use crate::{logfile, paths, sha256, sys};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

pub const PROGRAM: &str = "Vigil.exe";
/// The version before the last update.
pub const PREVIOUS: &str = "Vigil.previous.exe";
const NEW: &str = "Vigil.new.exe";
/// What Vigil keeps in its data folder (docs/ARCHITECTURE.md §4). Removing the data deletes these and the folder, if nothing else is in it.
const DATA: [&str; 14] = [
    "config.json",
    "config.json.tmp",
    "diagnostics",
    "exports",
    "history",
    "launcher.json",
    "logs",
    "mod",
    "profiles",
    "runtime",
    "sessions",
    "shadow",
    "tapes",
    "traces",
];
/// Goes only when it is empty: what is in it, the player put there.
const IMPORTS: &str = "imports";

/// The user's part of the registry, below one key. Tests have one in memory and never touch the real one.
#[derive(Clone, Debug)]
pub enum Registry {
    /// Below this key of `HKEY_CURRENT_USER`.
    User(&'static str),
    /// Key, name and value.
    Memory(Arc<Mutex<Vec<(String, String, String)>>>),
}

impl Registry {
    fn set(&self, key: &str, name: &str, value: &str) -> Result<(), u32> {
        match self {
            Registry::User(root) => match value.strip_prefix('#').and_then(|n| n.parse().ok()) {
                Some(number) => sys::registry::set_number(&format!(r"{root}\{key}"), name, number),
                None => sys::registry::set_text(&format!(r"{root}\{key}"), name, value),
            },
            Registry::Memory(all) => {
                let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
                all.retain(|(k, n, _)| (k.as_str(), n.as_str()) != (key, name));
                all.push((key.into(), name.into(), value.into()));
                Ok(())
            }
        }
    }
    /// A text.
    fn get(&self, key: &str, name: &str) -> Option<String> {
        match self {
            Registry::User(root) => sys::registry::text(&format!(r"{root}\{key}"), name),
            Registry::Memory(all) => {
                let all = all.lock().unwrap_or_else(PoisonError::into_inner);
                all.iter().find(|(k, n, _)| (k.as_str(), n.as_str()) == (key, name)).map(|(_, _, v)| v.clone())
            }
        }
    }
    fn delete_value(&self, key: &str, name: &str) -> Result<(), u32> {
        match self {
            Registry::User(root) => sys::registry::delete_value(&format!(r"{root}\{key}"), name),
            Registry::Memory(all) => {
                let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
                all.retain(|(k, n, _)| (k.as_str(), n.as_str()) != (key, name));
                Ok(())
            }
        }
    }
    fn delete_key(&self, key: &str) -> Result<(), u32> {
        match self {
            Registry::User(root) => sys::registry::delete_key(&format!(r"{root}\{key}")),
            Registry::Memory(all) => {
                all.lock().unwrap_or_else(PoisonError::into_inner).retain(|(k, _, _)| k != key);
                Ok(())
            }
        }
    }
}

const RUN: &str = "Run";
const APP: &str = r"Uninstall\Vigil";

/// Where Vigil is installed: the product's places, or a test's.
#[derive(Clone, Debug)]
pub struct Places {
    pub program: PathBuf,
    /// The user's folder of Start menu programs.
    pub start_menu: PathBuf,
    /// The key with `Run` and `Uninstall`.
    pub registry: Registry,
    pub data: PathBuf,
}

impl Places {
    /// None: Windows does not say where the user's folders are.
    pub fn product() -> Option<Places> {
        let local = sys::local_app_data()?;
        let (hr, roaming) = sys::roaming_app_data();
        (hr >= 0).then(|| Places {
            program: local.join("Programs").join("Vigil"),
            start_menu: roaming.join("Microsoft/Windows/Start Menu/Programs"),
            registry: Registry::User(r"Software\Microsoft\Windows\CurrentVersion"),
            data: paths::data_directory(),
        })
    }

    pub fn exe(&self) -> PathBuf {
        self.program.join(PROGRAM)
    }
    fn shortcut(&self) -> PathBuf {
        self.start_menu.join("Vigil.lnk")
    }
}

/// A version in the order of releases: 1.0-dev.9 < 1.0-dev.36 < 1.0 < 1.0.1.
pub fn version_order(v: &str) -> (Vec<u64>, bool, Vec<u64>) {
    let numbers = |s: &str| -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .map(|p| p.parse().unwrap_or(u64::MAX))
            .collect()
    };
    let (main, before) = v.split_once('-').map_or((v, None), |(m, b)| (m, Some(b)));
    let mut main = numbers(main);
    while main.last() == Some(&0) {
        main.pop();
    }
    (main, before.is_none(), numbers(before.unwrap_or("")))
}

/// What is installed, seen from this executable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    Nothing,
    /// This very file runs.
    This,
    /// Another file with this version and build.
    Same,
    Older(String),
    /// A newer one, or another build of the same version.
    Other(String),
}

pub fn installed(places: &Places, exe: &Path, version: &str, build: &str) -> Installed {
    let target = places.exe();
    let mut there = RuntimeInfo::default();
    if !target.is_file() || !read_module_version(&target, &mut there) {
        return Installed::Nothing;
    }
    if paths::same_file(exe, &target) {
        Installed::This
    } else if (there.version.as_str(), there.build.as_str()) == (version, build) {
        Installed::Same
    } else if version_order(&there.version) < version_order(version) {
        Installed::Older(there.version)
    } else {
        Installed::Other(there.version)
    }
}

/// Puts `bytes` into the program's place; what was there becomes `Vigil.previous.exe`. `check` sees the new file before that. After a failure
/// everything is as before.
pub fn put_program(places: &Places, bytes: &[u8], check: impl Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    let target = places.exe();
    if std::fs::read(&target).is_ok_and(|b| b == bytes) {
        return Ok(());
    }
    let cannot_write = || format!("Vigil could not write to {}.", places.program.display());
    std::fs::create_dir_all(&places.program).map_err(|_| cannot_write())?;
    let (new, previous) = (places.program.join(NEW), places.program.join(PREVIOUS));
    let undo = |message: String| {
        let _ = std::fs::remove_file(&new);
        message
    };
    write_through(&new, bytes).map_err(|_| undo(cannot_write()))?;
    // What the disk holds, not what was meant to be written: a virus scanner may have taken it away.
    if std::fs::read(&new).map(|b| sha256::hex(&b)).ok() != Some(sha256::hex(bytes)) {
        return Err(undo(
            "Vigil was written, but is not there unchanged. Your antivirus may have blocked it.".to_string(),
        ));
    }
    check(&new).map_err(undo)?;
    let had_one = target.exists();
    if had_one && !sys::move_file_replace(&target, &previous) {
        return Err(undo(
            "The installed Vigil could not be replaced. Quit Vigil beside the clock and try again.".to_string(),
        ));
    }
    if !sys::move_file_replace(&new, &target) {
        if had_one {
            sys::move_file_replace(&previous, &target);
        }
        return Err(undo(cannot_write()));
    }
    Ok(())
}

fn write_through(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Installs the running `exe`, or replaces an installed one with it. What fails after the program is in its place (the shortcut, the entry in
/// the list of apps) is logged: Vigil runs without it.
pub fn install(places: &Places, exe: &Path, version: &str, with_windows: bool) -> Result<(), String> {
    let bytes = std::fs::read(exe).map_err(|e| format!("Vigil could not read its own file ({e})."))?;
    put_program(places, &bytes, |_| Ok(()))?;
    register(places, version, bytes.len());
    set_start_with_windows(places, with_windows)?;
    logfile::launcher(&format!("installed Vigil {version} in {}", places.program.display()));
    Ok(())
}

/// Puts a newer program into the installed one's place, if it finds itself complete.
pub fn update(places: &Places, bytes: &[u8], version: &str) -> Result<(), String> {
    put_program(places, bytes, |new| crate::update::passes_its_own_check(new, version))?;
    register(places, version, bytes.len());
    logfile::launcher(&format!("updated to Vigil {version}"));
    Ok(())
}

/// The shortcut and the entry in the list of apps, also after an update.
pub fn register(places: &Places, version: &str, size: usize) {
    if let Err(hr) = make_shortcut(places) {
        logfile::launcher(&format!("could not make the shortcut in the Start menu (error 0x{:08x})", hr as u32));
    }
    let exe = places.exe().display().to_string();
    let values = [
        ("DisplayName", "Vigil".to_string()),
        ("DisplayVersion", version.to_string()),
        ("Publisher", "Vigil contributors".to_string()),
        ("DisplayIcon", format!("{exe},0")),
        ("InstallLocation", places.program.display().to_string()),
        ("UninstallString", format!("\"{exe}\" --uninstall")),
        ("URLInfoAbout", "https://github.com/HungerNet/Vigil".to_string()),
        // Numbers.
        ("NoModify", "#1".to_string()),
        ("NoRepair", "#1".to_string()),
        ("EstimatedSize", format!("#{}", size / 1024)),
    ];
    if let Err(e) = values.iter().try_for_each(|(name, value)| places.registry.set(APP, name, value)) {
        logfile::launcher(&format!("could not write the entry in the list of apps (error {e})"));
    }
}

fn make_shortcut(places: &Places) -> Result<(), i32> {
    let _ = std::fs::create_dir_all(&places.start_menu);
    let init = sys::co_initialize();
    if init < 0 {
        return Err(init);
    }
    let made = sys::ShellLink::new().and_then(|mut link| {
        link.set_path(&places.exe())?;
        link.set_description(&"Cheat detection for Minecraft".encode_utf16().collect::<Vec<u16>>())?;
        link.save(&places.shortcut())
    });
    sys::CoUninitialize();
    made
}

fn run_command(places: &Places) -> String {
    format!("\"{}\" --background", places.exe().display())
}

pub fn starts_with_windows(places: &Places) -> bool {
    places.registry.get(RUN, "Vigil").is_some_and(|v| v.eq_ignore_ascii_case(&run_command(places)))
}

pub fn set_start_with_windows(places: &Places, on: bool) -> Result<(), String> {
    if on {
        places.registry.set(RUN, "Vigil", &run_command(places))
    } else {
        places.registry.delete_value(RUN, "Vigil")
    }
    .map_err(|e| format!("Windows did not let Vigil change its start with Windows (error {e})."))
}

/// Removes Vigil; its data only `with_data`. What could not be removed is returned: files that a running game uses.
/// The running program cannot be deleted: it is moved to the Temp folder, which Windows empties.
pub fn uninstall(places: &Places, exe: &Path, with_data: bool) -> Vec<PathBuf> {
    let mut left = Vec::new();
    let mut remove = |p: PathBuf| {
        let gone = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        if gone.is_err() && p.exists() {
            left.push(p);
        }
    };
    if starts_with_windows(places) {
        let _ = places.registry.delete_value(RUN, "Vigil");
    }
    remove(places.shortcut());
    if with_data {
        for name in DATA {
            remove(places.data.join(name));
        }
        for folder in [places.data.join(IMPORTS), places.data.clone()] {
            let _ = std::fs::remove_dir(folder); // Only when it is empty.
        }
    } else {
        remove(places.data.join("runtime"));
    }
    let target = places.exe();
    if paths::same_file(exe, &target) {
        let away = std::env::temp_dir().join(format!("Vigil-removed-{}.exe", std::process::id()));
        if std::fs::rename(&target, &away).is_err() {
            remove(target);
        }
    } else {
        remove(target);
    }
    remove(places.program.join(PREVIOUS));
    remove(places.program.join(NEW));
    let _ = std::fs::remove_dir(&places.program);
    let _ = places.registry.delete_key(APP);
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Places in a folder that the test makes, with a registry in memory.
    fn places(root: &Path) -> Places {
        let [program, start_menu, data] = ["Programs/Vigil", "Start Menu", "Vigil"].map(|p| root.join(p));
        Places { program, start_menu, registry: Registry::Memory(Arc::default()), data }
    }

    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("vigil-install-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn file(root: &Path, path: &str, bytes: &[u8]) -> PathBuf {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn files(root: &Path) -> Vec<String> {
        let (mut out, mut open) = (Vec::new(), vec![root.to_path_buf()]);
        while let Some(dir) = open.pop() {
            for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
                if p.is_dir() {
                    open.push(p);
                } else {
                    out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn versions_in_the_order_of_releases() {
        for order in [
            &["", "1.0-dev.9", "1.0-dev.36", "1.0-dev.37", "1.0", "1.0.1", "1.1-dev.1", "1.1", "2.0", "10.0"][..],
            &["2.0", "99999999999999999999.0"][..],
        ] {
            for pair in order.windows(2) {
                assert!(version_order(pair[0]) < version_order(pair[1]), "{pair:?}");
            }
        }
        assert_eq!(version_order("1.0"), version_order("1.0.0"));
    }

    #[test]
    fn everything_that_vigil_keeps_can_be_removed() {
        let doc = include_str!("../../../../docs/ARCHITECTURE.md");
        let table = doc.split("## 4. Persistence").nth(1).unwrap().split("\n## ").next().unwrap();
        let mut named: Vec<&str> = table
            .lines()
            .filter_map(|l| l.strip_prefix("| ")?.split_once(" |"))
            .flat_map(|(first, _)| first.split('`').skip(1).step_by(2))
            .map(|path| path.split('/').next().unwrap())
            .collect();
        named.dedup();
        assert!(named.len() > 10, "{named:?}");
        for name in named {
            assert!(name == IMPORTS || DATA.contains(&name), "{name} would stay after Vigil and its data are removed");
        }
    }

    #[test]
    fn install_replace_remove() {
        let root = folder("whole");
        let p = &places(&root);
        let one = file(&root, "downloads/Vigil.exe", b"the first Vigil");
        let two = file(&root, "downloads/Vigil (1).exe", b"the second Vigil, longer");
        file(&root, "Vigil/config.json", b"{}");
        file(&root, "Vigil/history/marks.json", b"{}");
        file(&root, "Vigil/runtime/Vigil-1.dll", b"dll");
        file(&root, "Vigil/something of the user.txt", b"mine");
        file(&root, "Vigil/exports/a player.json", b"{}");
        std::fs::create_dir_all(p.data.join(IMPORTS)).unwrap();

        install(p, &one, "1.0-dev.40", true).unwrap();
        assert_eq!(std::fs::read(p.exe()).unwrap(), b"the first Vigil");
        assert!(starts_with_windows(p));
        let app = |name: &str| p.registry.get(APP, name);
        assert_eq!(app("DisplayVersion").as_deref(), Some("1.0-dev.40"));
        assert_eq!(app("UninstallString"), Some(format!("\"{}\" --uninstall", p.exe().display())));
        assert!(p.shortcut().is_file());

        // The same again changes nothing; another one keeps the first as the previous.
        install(p, &one, "1.0-dev.40", true).unwrap();
        assert!(!p.program.join(PREVIOUS).exists());
        install(p, &two, "1.0-dev.41", false).unwrap();
        assert_eq!(std::fs::read(p.exe()).unwrap(), b"the second Vigil, longer");
        assert_eq!(std::fs::read(p.program.join(PREVIOUS)).unwrap(), b"the first Vigil");
        assert!(!starts_with_windows(p));
        assert_eq!(app("DisplayVersion").as_deref(), Some("1.0-dev.41"));

        // Removed from the installed copy itself, without the data.
        let mine = [
            "Vigil/config.json",
            "Vigil/exports/a player.json",
            "Vigil/history/marks.json",
            "Vigil/something of the user.txt",
        ];
        let downloads = ["downloads/Vigil (1).exe", "downloads/Vigil.exe"];
        assert_eq!(uninstall(p, &p.exe(), false), Vec::<PathBuf>::new());
        assert_eq!(files(&root), [&mine[..], &downloads[..]].concat());
        assert!(!p.program.exists());
        assert_eq!(app("DisplayName"), None);
        let away = std::env::temp_dir().join(format!("Vigil-removed-{}.exe", std::process::id()));
        assert_eq!(std::fs::read(&away).unwrap(), b"the second Vigil, longer", "moved, as a running program must be");
        std::fs::remove_file(away).unwrap();

        // With the data: what is not Vigil's stays, and its folder with it.
        install(p, &one, "1.0-dev.40", true).unwrap();
        assert_eq!(uninstall(p, &one, true), Vec::<PathBuf>::new());
        assert_eq!(files(&root), [&["Vigil/something of the user.txt"], &downloads[..]].concat());
        assert!(!p.data.join(IMPORTS).exists());
        assert_eq!(p.registry.get(RUN, "Vigil"), None);
        // Once more: nothing there, nothing wrong.
        assert_eq!(uninstall(p, &one, true), Vec::<PathBuf>::new());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn another_programs_start_with_windows_stays() {
        let root = folder("other");
        let p = &places(&root);
        p.registry.set(RUN, "Vigil", r"C:\Another\Vigil.exe").unwrap();
        assert!(!starts_with_windows(p));
        uninstall(p, &p.exe(), false);
        assert_eq!(p.registry.get(RUN, "Vigil").as_deref(), Some(r"C:\Another\Vigil.exe"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_failure_leaves_the_old_program() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = folder("failure");
        let p = &places(&root);
        let one = file(&root, "downloads/one.exe", b"one");
        install(p, &one, "1", false).unwrap();

        // The program's file cannot be moved: open, and not shared for that.
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(p.exe()).unwrap();
        assert!(put_program(p, b"two", |_| Ok(())).unwrap_err().contains("Quit Vigil"));
        drop(held);
        // The new program does not work.
        let sees = |new: &Path| if std::fs::read(new).unwrap() == b"two" { Err("bad".to_string()) } else { Ok(()) };
        assert_eq!(put_program(p, b"two", sees).unwrap_err(), "bad");
        assert_eq!(files(&root), ["Programs/Vigil/Vigil.exe", "Start Menu/Vigil.lnk", "downloads/one.exe"]);
        assert_eq!(std::fs::read(p.exe()).unwrap(), b"one");

        // The way is blocked: a file where the folder goes.
        let blocked = Places { program: one.join("Vigil"), ..p.clone() };
        assert!(put_program(&blocked, b"two", |_| Ok(())).unwrap_err().starts_with("Vigil could not write to"));

        // What a running game uses stays, and is named.
        let dll = file(&root, "Vigil/runtime/Vigil-1.dll", b"dll");
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&dll).unwrap();
        assert_eq!(uninstall(p, &one, false), [p.data.join("runtime")]);
        drop(held);
        assert!(dll.exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
