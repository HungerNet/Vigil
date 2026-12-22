//! The pinned-taskbar label (the C++ `updatePinnedTaskbarLabel`): a taskbar shortcut pinned to this
//! executable is described and named "Vigil <version>", so the pinned button says which version it starts.
//! The space at the end is meant: without one Windows can take the version's last part for a file extension
//! and show "Vigil 1.0-dev". The executable's description, Windows' own name for a new pin, has it too
//! (`version.h.in`).

use crate::flow::Env;
use crate::paths::lexically_normal;
use crate::{logfile, sys};
use std::path::{Path, PathBuf};

/// An HRESULT as `%08lx` prints it (the "0x" is in the messages, as in the C++ format strings).
fn hr_text(hr: i32) -> String {
    format!("{:08x}", hr as u32)
}

fn os_error(e: &std::io::Error) -> i32 {
    e.raw_os_error().unwrap_or(0)
}

fn wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn wide_of(p: &Path) -> Vec<u16> {
    let mut w = sys::wide_path(p);
    w.pop();
    w
}

/// Whether the shortcut at `lnk` targets `executable` (already `lexically_normal`).
fn targets(lnk: &Path, executable: &str) -> Result<bool, i32> {
    let mut link = sys::ShellLink::new().inspect_err(|&hr| {
        logfile::launcher(&format!("could not read pinned taskbar shortcut (error 0x{})", hr_text(hr)));
    })?;
    let target = link.load(lnk, sys::STGM_READ).and_then(|()| link.path());
    Ok(match target {
        Ok(t) => {
            let normal = lexically_normal(&String::from_utf16_lossy(&t));
            sys::equal_ordinal_ignore_case(&wide_str(executable), &wide_str(&normal))
        }
        Err(_) => false,
    })
}

pub fn update_pinned_label(env: &Env) {
    let exe = if env.exe_path.as_os_str().is_empty() {
        let (n, p) = sys::exe_path();
        if n == 0 || n >= 260 {
            logfile::launcher(&format!(
                "could not resolve executable path for taskbar shortcut update (error {})",
                sys::GetLastError()
            ));
            return;
        }
        p
    } else {
        env.exe_path.clone()
    };

    let pinned_dir = if env.pinned_dir.as_os_str().is_empty() {
        let (hr, app_data) = sys::roaming_app_data();
        if hr < 0 {
            logfile::launcher(&format!(
                "could not resolve app data path for taskbar shortcut update (error 0x{})",
                hr_text(hr)
            ));
            return;
        }
        app_data.join("Microsoft/Internet Explorer/Quick Launch/User Pinned/TaskBar")
    } else {
        env.pinned_dir.clone()
    };
    // `fs::is_directory(p, ec)` as MSVC implements it: a folder that does not exist is an error too
    // (ERROR_FILE_NOT_FOUND / ERROR_PATH_NOT_FOUND), and the C++ launcher logged it.
    match std::fs::metadata(&pinned_dir) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return,
        Err(e) => {
            logfile::launcher(&format!("could not inspect pinned taskbar shortcuts (error {})", os_error(&e)));
            return;
        }
    }

    let init = sys::co_initialize();
    if init < 0 {
        logfile::launcher(&format!("could not initialize COM for taskbar shortcut update (error 0x{})", hr_text(init)));
        return;
    }

    let title = format!("Vigil {} ", env.version);
    let desired_name = format!("{title}.lnk");
    let executable = lexically_normal(&exe.to_string_lossy());

    let mut matching: Vec<PathBuf> = Vec::new();
    match std::fs::read_dir(&pinned_dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = match entry {
                    Ok(e) => e,
                    Err(e) => {
                        logfile::launcher(&format!(
                            "could not enumerate pinned taskbar shortcuts (error {})",
                            os_error(&e)
                        ));
                        break;
                    }
                };
                let path = entry.path();
                let is_lnk = path.extension().is_some_and(|x| x.to_string_lossy().eq_ignore_ascii_case("lnk"));
                if !is_lnk {
                    continue;
                }
                match targets(&path, &executable) {
                    Ok(true) => matching.push(path),
                    Ok(false) => {}
                    Err(_) => break,
                }
            }
        }
        Err(e) => logfile::launcher(&format!("could not enumerate pinned taskbar shortcuts (error {})", os_error(&e))),
    }

    let title_w = wide_str(&title);
    for shortcut in &matching {
        let mut link = match sys::ShellLink::new() {
            Ok(l) => l,
            Err(hr) => {
                logfile::launcher(&format!("could not update pinned taskbar shortcut (error 0x{})", hr_text(hr)));
                continue;
            }
        };
        let saved = link
            .load(shortcut, sys::STGM_READWRITE)
            .and_then(|()| link.set_description(&title_w))
            .and_then(|()| link.save(shortcut));
        drop(link);
        if let Err(hr) = saved {
            logfile::launcher(&format!("could not update pinned taskbar description (error 0x{})", hr_text(hr)));
        }

        let parent = shortcut.parent().map(Path::to_path_buf).unwrap_or_default();
        let file_name = wide_of(Path::new(shortcut.file_name().unwrap_or_default()));
        let mut renamed = parent.join(&desired_name);
        if !sys::equal_ordinal_ignore_case(&file_name, &wide_str(&desired_name)) {
            let mut duplicate = 2u32;
            let mut exists_error = None;
            loop {
                match renamed.try_exists() {
                    Ok(true) => {
                        renamed = parent.join(format!("{title}({duplicate}).lnk"));
                        duplicate += 1;
                    }
                    Ok(false) => break,
                    Err(e) => {
                        exists_error = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = exists_error {
                logfile::launcher(&format!(
                    "could not check pinned taskbar label destination (error {})",
                    os_error(&e)
                ));
                continue;
            }
        } else {
            renamed = shortcut.clone();
        }

        let moved = renamed != *shortcut;
        if moved && !sys::move_file_write_through(shortcut, &renamed) {
            logfile::launcher(&format!("could not update pinned taskbar label (error {})", sys::GetLastError()));
            continue;
        }
        if moved {
            sys::notify_renamed(shortcut, &renamed);
        }
        sys::notify_updated(&renamed);
        logfile::launcher(&format!("updated a pinned taskbar label to Vigil {}", env.version));
    }

    sys::CoUninitialize();
}
