//! `vigil-inject`: waits for Minecraft and starts Vigil in it. `--list` shows the games that are open, `--pid NUMBER` chooses one, `--file FILE` is
//! Vigil's file (otherwise the one inside this program, or beside it), `--install` only puts the file where it stays and shows the launcher's line.

#[cfg(unix)]
fn main() {
    if let Err(why) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{why}");
        show(&why);
        std::process::exit(1);
    }
}

#[cfg(unix)]
fn say(text: &str) {
    println!("{text}");
    show(text);
}

/// Started with a double click on Linux the program has no window: then the desktop shows what it says. (macOS opens a terminal for it.)
#[cfg(unix)]
fn show(text: &str) {
    use std::io::IsTerminal;
    if cfg!(target_os = "linux") && !std::io::stdout().is_terminal() && std::env::var_os("DISPLAY").is_some() {
        let mut desktop = std::process::Command::new("notify-send");
        // (Without that program there is nothing to show it with.)
        let _ = desktop.args(["-a", "Vigil", "--", "Vigil Inject", text]).stderr(std::process::Stdio::null()).status();
    }
}

#[cfg(unix)]
fn run(arguments: &[String]) -> Result<(), String> {
    use vigil_attach::{attach, file, protocol};
    let has = |name: &str| arguments.iter().any(|a| a == name);
    let after = |name: &str| arguments.iter().position(|a| a == name).and_then(|i| arguments.get(i + 1));
    if has("--version") {
        println!("Vigil Inject {}", env!("VIGIL_VERSION"));
        return Ok(());
    }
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
    // ("always": that it is a game was looked at here, or the player chose it.)
    attach::start(pid, &file, "always")
        .map_err(|why| if why == protocol::NOT_LET_IN { format!("{why}. {line}") } else { why })?;
    say("Vigil is in the game: Right Shift opens it, or /vigil in the chat.");
    Ok(())
}

/// The one game that is open, or that opens next.
#[cfg(unix)]
fn only_game() -> Result<vigil_attach::attach::Game, String> {
    let mut said = false;
    loop {
        match &vigil_attach::attach::games()[..] {
            [one] => {
                if said {
                    std::thread::sleep(std::time::Duration::from_secs(3)); // it has just begun: its Java is not ready for tools at once
                }
                return Ok(one.clone());
            }
            [] if !said => say("Waiting for Minecraft …"),
            [] => {}
            _ => return Err("More than one Minecraft is open: choose one with --pid (--list shows them).".into()),
        }
        said = true;
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

#[cfg(not(unix))]
fn main() {
    eprintln!("On Windows it is Vigil.exe that connects to the game.");
}
