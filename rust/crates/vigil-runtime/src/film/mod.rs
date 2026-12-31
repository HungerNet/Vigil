//! A recorded match, played in the game itself: a server on this computer that the player joins like any other one.
//!
//! It takes connections of this computer only (127.0.0.1), needs nothing from the internet, and has no world but the one in the film
//! ([`vigil_formats::film`]). What the player does there changes nothing: they fly about, and the items in their hands are the controls.

mod new;
mod numbers;
mod old;
mod session;
mod voice;
pub(crate) mod wire;

use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;
use vigil_formats::film::Film;

/// Not Minecraft's own port, on which somebody may have a server; a free one where this is taken.
pub const PORT: u16 = 25_589;

#[derive(Debug)]
pub struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    pub fn start(film: Film, port: u16) -> io::Result<Server> {
        let on = |port| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
        let listener = on(port).or_else(|_| on(0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let asked = Arc::clone(&stop);
        let voice = voice::of(&film.head).ok_or_else(|| {
            io::Error::other(format!("films of {} are not played", String::from_utf8_lossy(&film.head.game)))
        })?;
        let film = Arc::new((film, voice));
        let thread = std::thread::Builder::new().name("vigil-film".into()).spawn(move || {
            // Whoever only asks for the list of servers does not wait for somebody who watches.
            let mut watching: Vec<JoinHandle<()>> = Vec::new();
            while !asked.load(Ordering::Relaxed) {
                watching.retain(|w| !w.is_finished());
                match listener.accept() {
                    Ok((stream, _)) if watching.len() < 4 => {
                        let (film, asked) = (Arc::clone(&film), Arc::clone(&asked));
                        let one = std::thread::Builder::new().name("vigil-film-viewer".into());
                        watching.extend(one.spawn(move || {
                            let _ = session::serve(stream, &film.0, &*film.1, &asked);
                        }));
                    }
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
            for w in watching {
                let _ = w.join();
            }
        })?;
        Ok(Server { port, stop, thread: Some(thread) })
    }

    /// What to type as the server's address.
    pub fn address(&self) -> String {
        format!("localhost:{}", self.port)
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
