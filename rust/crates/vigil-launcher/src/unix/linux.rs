//! Vigil's places on Linux, by the desktops' common rules (XDG): the program in `~/.local/lib/vigil`, an entry among the applications, and one
//! that starts it with the login.

use super::{Named, put};
use crate::paths;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

/// The picture of Vigil that the desktop shows.
pub const ICON: &[u8] = include_bytes!("../../../../../assets/brand/vigil-app-icon.png");

#[derive(Clone, Debug)]
pub struct Places {
    pub program: PathBuf,
    /// The user's applications.
    pub applications: PathBuf,
    /// What starts with the login.
    pub autostart: PathBuf,
    pub data: PathBuf,
}

/// A word of an `Exec` line: quoted, and what the desktop would read as its own sign twice.
fn word(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '`' | '$' => out.extend(['\\', '\\', c]),
            '\\' => out.push_str("\\\\\\\\"),
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Places {
    /// None: this user has no home folder.
    pub fn product() -> Option<Places> {
        let home = paths::home()?;
        let given = |name: &str, usual: &str| {
            std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(usual))
        };
        Some(Places {
            program: home.join(".local/lib/vigil"),
            applications: given("XDG_DATA_HOME", ".local/share").join("applications"),
            autostart: given("XDG_CONFIG_HOME", ".config").join("autostart"),
            data: paths::data_directory(),
        })
    }

    /// Everything in one folder: a test's, or a picture's.
    pub fn in_folder(root: &Path) -> Places {
        let [program, applications, autostart, data] =
            ["lib/vigil", "applications", "autostart", "Vigil"].map(|p| root.join(p));
        Places { program, applications, autostart, data }
    }

    pub fn exe(&self) -> PathBuf {
        self.program.join("vigil-inject")
    }

    pub fn start_file(&self) -> PathBuf {
        self.autostart.join("vigil.desktop")
    }

    fn exec(&self, argument: &str) -> String {
        format!("Exec={} {argument}", word(&self.exe().to_string_lossy())).trim_end().to_string()
    }

    fn entry(&self, exec: &str, more: &str) -> String {
        let icon = self.program.join("vigil.png").display().to_string().replace('\\', "\\\\");
        format!(
            "[Desktop Entry]\nType=Application\nName=Vigil\nComment=Cheat detection for Minecraft\n{exec}\nIcon={icon}\nTerminal=false\n{more}"
        )
    }

    pub fn start_text(&self) -> String {
        self.entry(&self.exec("--background"), "X-GNOME-Autostart-enabled=true\nNoDisplay=true\n")
    }

    /// Whether this entry starts this Vigil. (Desktops switch an entry off by writing into it.)
    pub fn starts(&self, entry: &str) -> bool {
        let has = |line: &str| entry.lines().any(|l| l.trim_end() == line);
        has(&self.exec("--background")) && !has("Hidden=true") && !has("X-GNOME-Autostart-enabled=false")
    }

    /// For a desktop that shows no icons beside its clock, the entry can do what the icon's menu does.
    fn application(&self) -> String {
        let mut more =
            String::from("Categories=Game;\nKeywords=Minecraft;\nStartupWMClass=vigil\nActions=update;quit;remove;\n");
        for (name, says, argument) in [
            ("update", "Look for a new version", "--update"),
            ("quit", "Quit the waiting Vigil", "--quit"),
            ("remove", "Remove Vigil…", "--uninstall"),
        ] {
            more += &format!("\n[Desktop Action {name}]\nName={says}\n{}\n", self.exec(argument));
        }
        self.entry(&self.exec(""), &more)
    }

    pub fn named(&self) -> Option<Named> {
        let text = fs::read_to_string(self.program.join("version")).ok()?;
        let mut lines = text.lines();
        Some(Named { version: lines.next()?.into(), build: lines.next()?.into() })
    }

    pub fn put_program(&self, exe: &Path, version: &str) -> Result<(), String> {
        let bytes = fs::read(exe).map_err(|e| format!("Vigil could not read its own file ({e})."))?;
        put(&self.exe(), &bytes, 0o755)?;
        put(&self.program.join("vigil.png"), ICON, 0o644)?;
        put(&self.program.join("version"), format!("{version}\n{}\n", crate::BUILD_ID).as_bytes(), 0o644)?;
        put(&self.applications.join("vigil.desktop"), self.application().as_bytes(), 0o644)?;
        self.changed();
        Ok(())
    }

    /// What goes when Vigil goes.
    pub fn all(&self) -> Vec<PathBuf> {
        vec![self.applications.join("vigil.desktop"), self.program.clone()]
    }

    /// Tells the desktop that the applications have changed. Most see it by themselves.
    pub fn changed(&self) {
        if cfg!(not(test)) {
            crate::sys::start("update-desktop-database", &[OsStr::new("-q"), self.applications.as_os_str()]);
        }
    }
}

#[cfg(test)]
pub fn program_for_tests(folder: &Path, bytes: &[u8], _version: &str) -> PathBuf {
    fs::create_dir_all(folder).unwrap();
    let file = folder.join("Vigil-Inject-linux");
    fs::write(&file, bytes).unwrap();
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktops_entries() {
        let p = Places::in_folder(Path::new("/home/a b"));
        assert_eq!(p.exec("--update"), "Exec=\"/home/a b/lib/vigil/vigil-inject\" --update");
        assert_eq!(word(r#"100% "$x\"#), r#""100%% \\"\\$x\\\\""#);
        let entry = p.start_text();
        assert!(p.starts(&entry));
        assert!(!p.starts(&entry.replace("enabled=true", "enabled=false")) && !p.starts(&(entry + "Hidden=true\n")));
        let application = p.application();
        assert!(application.starts_with("[Desktop Entry]\nType=Application\nName=Vigil\n"));
        assert_eq!(application.matches("\nExec=").count(), 4);
        assert!(!p.starts(&application));
    }

    /// No password and no other user is concerned.
    #[test]
    fn everything_is_the_users() {
        if let (Some(p), Some(home)) = (Places::product(), paths::home()) {
            assert!(p.exe().starts_with(&home));
        }
    }
}
