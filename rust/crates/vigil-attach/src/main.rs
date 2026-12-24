//! `vigil-inject`: waits for Minecraft and starts Vigil in it. `--list` shows the games that are open, `--pid NUMBER` chooses one, `--file FILE` is
//! Vigil's file (otherwise the one inside this program, or beside it).

#[cfg(unix)]
fn main() {
    if let Err(why) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{why}");
        std::process::exit(1);
    }
}

#[cfg(unix)]
fn run(arguments: &[String]) -> Result<(), String> {
    use vigil_attach::{attach, file, protocol};
    let after = |name: &str| arguments.iter().position(|a| a == name).and_then(|i| arguments.get(i + 1));
    if arguments.iter().any(|a| a == "--version") {
        println!("Vigil Inject {}", env!("VIGIL_VERSION"));
        return Ok(());
    }
    if arguments.iter().any(|a| a == "--list") {
        attach::games().iter().for_each(|g| println!("{} Minecraft {}", g.pid, g.version));
        return Ok(());
    }
    let file = after("--file").map_or_else(file::bring, |f| Ok(f.into()))?;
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
            [one] => {
                if said {
                    std::thread::sleep(std::time::Duration::from_secs(3)); // it has just begun: its Java is not ready for tools at once
                }
                return Ok(one.pid);
            }
            [] if !said => println!("Waiting for Minecraft …"),
            [] => {}
            _ => return Err("more than one Minecraft is open: choose with --pid (--list shows them)".into()),
        }
        said = true;
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

#[cfg(not(unix))]
fn main() {
    eprintln!("On Windows it is Vigil.exe that connects to the game.");
}
