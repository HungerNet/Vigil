//! Vigil's places on macOS: the application `Vigil.app` among the applications, and what starts it with the login (a "launch agent").

use super::Named;
use crate::paths;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Places {
    /// `Vigil.app`
    pub program: PathBuf,
    /// The user's folder of what starts with the login.
    pub agents: PathBuf,
    pub data: PathBuf,
}

const APPLICATION: &str = "Vigil.app";
const INSIDE: &str = "Contents/MacOS/vigil-inject";
const NAME: &str = "io.github.hungernet.vigil";

/// The value of a key in an `Info.plist` as Vigil's is written.
fn value(plist: &str, key: &str) -> Option<String> {
    let rest = plist.split_once(&format!("<key>{key}</key>"))?.1.trim_start().strip_prefix("<string>")?;
    Some(rest.split_once("</string>")?.0.to_string())
}

/// The application that this program is in.
fn application_of(exe: &Path) -> Option<&Path> {
    let folder = exe.ancestors().nth(3)?;
    (exe.ends_with(INSIDE) && folder.extension().is_some_and(|e| e == "app")).then_some(folder)
}

/// Copies a folder. Only what is in the files: not macOS' note that they were downloaded, which the player has answered.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for one in fs::read_dir(from)? {
            let one = one?;
            copy(&one.path(), &to.join(one.file_name()))?;
        }
        return Ok(());
    }
    fs::write(to, fs::read(from)?)?;
    fs::set_permissions(to, fs::Permissions::from_mode(fs::metadata(from)?.permissions().mode() & 0o755 | 0o644))
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

impl Places {
    /// None: this user has no home folder. An administrator's applications are everybody's, as when an application is pulled there.
    pub fn product() -> Option<Places> {
        let home = paths::home()?;
        let (all, own) = (Path::new("/Applications").join(APPLICATION), home.join("Applications").join(APPLICATION));
        let may = || {
            let try_it = Path::new("/Applications").join(format!(".vigil-{}", std::process::id()));
            fs::write(&try_it, "").and_then(|()| fs::remove_file(&try_it)).is_ok()
        };
        let program = if own.exists() || !(all.exists() || may()) { own } else { all };
        Some(Places { program, agents: home.join("Library/LaunchAgents"), data: paths::data_directory() })
    }

    /// Everything in one folder: a test's, or a picture's.
    pub fn in_folder(root: &Path) -> Places {
        let [program, agents, data] = ["Applications/Vigil.app", "LaunchAgents", "Vigil"].map(|p| root.join(p));
        Places { program, agents, data }
    }

    pub fn exe(&self) -> PathBuf {
        self.program.join(INSIDE)
    }

    pub fn start_file(&self) -> PathBuf {
        self.agents.join(format!("{NAME}.plist"))
    }

    /// ("AbandonProcessGroup": otherwise macOS ends the windows that the waiting Vigil opened together with it, also the one that removes Vigil
    /// and ends the waiting one for it.)
    pub fn start_text(&self) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n\t<key>Label</key>\n\t<string>{NAME}</string>\n\t<key>ProgramArguments</key>\n\t<array>\n\
             \t\t<string>{}</string>\n\t\t<string>--background</string>\n\t</array>\n\t<key>RunAtLoad</key>\n\t<true/>\n\
             \t<key>ProcessType</key>\n\t<string>Interactive</string>\n\t<key>LimitLoadToSessionType</key>\n\t<string>Aqua</string>\n\
             \t<key>AbandonProcessGroup</key>\n\t<true/>\n</dict>\n</plist>\n",
            escaped(&self.exe().to_string_lossy())
        )
    }

    /// Whether this file starts this Vigil.
    pub fn starts(&self, text: &str) -> bool {
        text.contains(&format!("<string>{}</string>", escaped(&self.exe().to_string_lossy())))
    }

    pub fn named(&self) -> Option<Named> {
        let plist = fs::read_to_string(self.program.join("Contents/Info.plist")).ok()?;
        Some(Named { version: value(&plist, "VigilVersion")?, build: value(&plist, "VigilBuild")? })
    }

    pub fn put_program(&self, exe: &Path, _version: &str) -> Result<(), String> {
        if paths::same_file(exe, &self.exe()) {
            return Ok(());
        }
        let from = application_of(exe).ok_or("This copy of Vigil Inject is incomplete. Download it again.")?;
        let [new, old] = ["new", "old"].map(|n| self.program.with_extension(format!("app.{n}")));
        let folder = self.program.parent().unwrap_or(&self.program);
        let write = || {
            fs::create_dir_all(folder)?;
            for left in [&new, &old] {
                let _ = fs::remove_dir_all(left);
            }
            copy(from, &new)?;
            let had_one = self.program.exists();
            if had_one {
                fs::rename(&self.program, &old)?;
            }
            fs::rename(&new, &self.program).inspect_err(|_| {
                if had_one {
                    let _ = fs::rename(&old, &self.program);
                }
            })
        };
        let written = write();
        let _ = fs::remove_dir_all(&new);
        let _ = fs::remove_dir_all(&old);
        written.map_err(|e| {
            crate::logfile::launcher(&format!("{}: {e}", self.program.display()));
            format!("Vigil could not write to {}.", folder.display())
        })
    }

    /// What goes when Vigil goes.
    pub fn all(&self) -> Vec<PathBuf> {
        vec![self.program.clone()]
    }

    /// macOS sees by itself which applications there are.
    pub fn changed(&self) {}
}

#[cfg(test)]
pub fn program_for_tests(folder: &Path, bytes: &[u8], version: &str) -> PathBuf {
    let exe = folder.join("Vigil.app").join(INSIDE);
    let plist = format!(
        "<key>VigilVersion</key>\n\t<string>{version}</string>\n\t<key>VigilBuild</key>\n\t<string>{}</string>",
        crate::BUILD_ID
    );
    use super::put;
    put(&exe, bytes, 0o755).unwrap();
    put(&folder.join("Vigil.app/Contents/Info.plist"), plist.as_bytes(), 0o644).unwrap();
    exe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_application_and_its_start() {
        let p = Places::in_folder(Path::new("/Users/a & b"));
        assert!(p.starts(&p.start_text()) && p.start_text().contains("/Users/a &amp; b/Applications/Vigil.app/"));
        assert!(!p.starts("<string>/another/vigil-inject</string>"));
        assert_eq!(application_of(&p.exe()), Some(p.program.as_path()));
        assert_eq!(application_of(Path::new("/Users/me/Downloads/vigil-inject")), None);
        assert_eq!(value("<key>A</key>\n\t<string>1.0-dev.61</string>", "A").as_deref(), Some("1.0-dev.61"));
    }
}
