//! `vigil-inject`: waits for Minecraft and starts Vigil in it. `--list` shows the games that are open, `--pid NUMBER` chooses one, `--file FILE` is
//! Vigil's file (otherwise the one beside this program).

#[cfg(unix)]
fn main() {
    if let Err(why) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{why}");
        std::process::exit(1);
    }
}

#[cfg(unix)]
fn run(arguments: &[String]) -> Result<(), String> {
    use vigil_attach::{attach, protocol};
    let after = |name: &str| arguments.iter().position(|a| a == name).and_then(|i| arguments.get(i + 1));
    if arguments.iter().any(|a| a == "--list") {
        attach::games().iter().for_each(|g| println!("{} Minecraft {}", g.pid, g.version));
        return Ok(());
    }
    let file = after("--file")
        .map(Into::into)
        .or_else(beside)
        .ok_or("Vigil-Mod-<version>.jar has to be in the same folder as this program")?;
    // (A program that the player names is not asked whether it is a game: Agent.java is told the same.)
    let (pid, options) = match after("--pid") {
        Some(pid) => (pid.parse().map_err(|_| "--pid needs a number")?, "always"),
        None => (only_game()?, ""),
    };
    attach::start(pid, &file, options).map_err(|why| {
        if why != protocol::NOT_LET_IN {
            return why;
        }
        format!(
            "{why}. Write this into your launcher's JVM arguments and start the game again:\n-javaagent:{}",
            file.display()
        )
    })?;
    println!("Vigil starts in the game: Right Shift opens it, or /vigil in the chat.");
    Ok(())
}

/// The one game that is open, or that opens next.
#[cfg(unix)]
fn only_game() -> Result<u32, String> {
    let mut said = false;
    loop {
        match &vigil_attach::attach::games()[..] {
            [one] => return Ok(one.pid),
            [] if !said => println!("Waiting for Minecraft …"),
            [] => {}
            _ => return Err("more than one Minecraft is open: choose with --pid (--list shows them)".into()),
        }
        said = true;
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// Vigil's file in this program's folder; of several, the one that was put there last.
#[cfg(unix)]
fn beside() -> Option<std::path::PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let all = std::fs::read_dir(folder).ok()?.flatten();
    all.filter(|f| f.file_name().to_str().is_some_and(|n| n.starts_with("Vigil-") && n.ends_with(".jar")))
        .max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())
        .map(|f| f.path())
}

#[cfg(not(unix))]
fn main() {
    eprintln!("On Windows it is Vigil.exe that connects to the game.");
}
