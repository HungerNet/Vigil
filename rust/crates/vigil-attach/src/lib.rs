//! Vigil's way into a running game where there is no Windows (docs/plans/INJECT_LINUX_MACOS.md): Java's own "attach", which its tools use
//! (`jcmd`, `jstack`). Java is asked through a socket to start Vigil's file, and does it itself (`java/mod/src/vigil/mod/Agent.java`). No other program's memory is touched, and no
//! right is needed that the player does not have.

pub mod file;
pub mod game;
pub mod protocol;

#[cfg(unix)]
pub mod attach;
#[cfg(unix)]
pub mod sys;
