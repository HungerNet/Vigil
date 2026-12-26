//! `vigil-inject` and its flags. Without one it opens Vigil's window and connects to the game; without a screen it does the same in words.
//!
//!   --background [--refused PID]  waits and connects by itself, but not to this game
//!   --ask PID                     asks whether to connect to this game
//!   --update                      looks for a new version
//!   --uninstall                   asks whether to remove Vigil
//!   --quit                        ends the waiting Vigil
//!
//! In words, for a terminal:
//!
//!   --list                        shows the games that are open
//!   --pid PID                     connects to this game
//!   --file FILE                   uses this file of Vigil's, not the one that the program brings
//!   --install                     puts Vigil's file where it stays, and shows the line with which a launcher starts it
//!   --version

use std::time::Duration;
use vigil_attach::attach::{self, Game};
use vigil_attach::{file, protocol};
use vigil_launcher::screen::Screen;
use vigil_launcher::window::{self, What};
use vigil_launcher::{background, flow};

pub fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|a| a == name);
    let after = |name: &str| arguments.iter().position(|a| a == name).and_then(|i| arguments.get(i + 1));
    let pid = |name: &str| after(name).and_then(|n| n.parse::<u32>().ok()).filter(|n| *n != 0);
    let what = if has("--version") {
        println!("Vigil Inject {} (build {})", vigil_launcher::VERSION, vigil_launcher::BUILD_ID);
        return;
    } else if has("--quit") {
        std::process::exit(i32::from(!background::stop(background::NAME)));
    } else if has("--background") {
        std::process::exit(flow::run_window_guarded(|| background::run(pid("--refused"))));
    } else if ["--list", "--pid", "--file", "--install"].into_iter().any(has) {
        return in_words(&arguments);
    } else if has("--ask") {
        let Some(pid) = pid("--ask") else { return };
        What::Ask(pid)
    } else if has("--uninstall") {
        What::Remove
    } else if has("--update") {
        What::Update
    } else {
        What::Connect
    };
    let mut no_screen = None;
    let code = flow::run_window_guarded(|| no_screen = window::run(what, Screen::open).err());
    match no_screen {
        None => std::process::exit(code),
        Some(why) if what == What::Connect => {
            eprintln!("Vigil's window cannot be shown: {why}");
            in_words(&arguments);
        }
        Some(why) => {
            eprintln!("Vigil's window cannot be shown: {why}");
            std::process::exit(1);
        }
    }
}

/// Ends the program when it does not work.
fn in_words(arguments: &[String]) {
    if let Err(why) = connect(arguments) {
        eprintln!("{why}");
        show(&why);
        std::process::exit(1);
    }
}

fn say(text: &str) {
    println!("{text}");
    show(text);
}

/// Started with a double click on Linux the program has no terminal: then the desktop shows what it says, if it can.
fn show(text: &str) {
    use std::io::IsTerminal;
    if cfg!(target_os = "linux") && !std::io::stdout().is_terminal() && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let mut desktop = std::process::Command::new("notify-send");
        // (Without that program there is nothing to show it with.)
        let _ = desktop.args(["-a", "Vigil", "--", "Vigil Inject", text]).stderr(std::process::Stdio::null()).status();
    }
}

fn connect(arguments: &[String]) -> Result<(), String> {
    let has = |name: &str| arguments.iter().any(|a| a == name);
    let after = |name: &str| arguments.iter().position(|a| a == name).and_then(|i| arguments.get(i + 1));
    if has("--list") {
        attach::games().iter().for_each(|g| println!("{} Minecraft {}", g.pid, g.said.version));
        return Ok(());
    }
    let file = after("--file").map_or_else(file::bring, |f| Ok(f.into()))?;
    let line = format!(
        "Write this into your launcher's JVM arguments, behind what is there already, and start the game again:\n-javaagent:{}",
        file.display()
    );
    if has("--install") {
        println!("{line}");
        return Ok(());
    }
    let pid = match after("--pid") {
        Some(pid) => pid.parse().map_err(|_| "--pid needs a number")?,
        None => only_game()?.pid,
    };
    if attach::games().iter().any(|g| g.pid == pid && g.said.closed) {
        return Err(format!("{}. {line}", protocol::NOT_LET_IN));
    }
    if let Some(there) = attach::vigil_in(pid).filter(|t| !t.runtime.failed) {
        say(&format!("Vigil {} is in this game already.", there.runtime.version));
        return Ok(());
    }
    // ("always": that it is a game was looked at here, or the player chose it.)
    attach::start(pid, &file, "always")
        .map_err(|why| if why == protocol::NOT_LET_IN { format!("{why}. {line}") } else { why })?;
    say("Vigil is in the game: Right Shift opens it, or /vigil in the chat.");
    Ok(())
}

/// The one game that is open, or that opens next.
fn only_game() -> Result<Game, String> {
    let mut said = false;
    loop {
        match &attach::games()[..] {
            [one] => {
                if said {
                    std::thread::sleep(Duration::from_secs(3)); // It has just begun: its Java is not ready for tools at once.
                }
                return Ok(one.clone());
            }
            [] if !said => say("Waiting for Minecraft …"),
            [] => {}
            _ => return Err("More than one Minecraft is open: choose one with --pid (--list shows them).".into()),
        }
        said = true;
        std::thread::sleep(Duration::from_secs(1));
    }
}
