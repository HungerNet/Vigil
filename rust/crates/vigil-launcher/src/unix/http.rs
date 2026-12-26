//! One download over HTTPS, with the program that the system has for it: its certificates, its proxy settings.

use std::io::Read;
use std::process::{Command, Stdio};

/// Only HTTPS, but for this computer itself (tests).
fn is_secure(url: &str) -> bool {
    let plain = url.bytes().all(|b| b.is_ascii_graphic());
    plain && (url.starts_with("https://") || url.starts_with("http://127.0.0.1:"))
}

/// The two programs that a Linux may have; a Mac has the first.
fn programs(url: &str) -> [Command; 2] {
    let only = if url.starts_with("https:") { "=https" } else { "=http" };
    let mut curl = Command::new("curl");
    curl.args([
        "-q",
        "-sS",
        "-f",
        "-L",
        "--max-redirs",
        "5",
        "--proto",
        only,
        "--proto-redir",
        only,
        "--connect-timeout",
        "10",
    ]);
    curl.args(["--max-time", "300", "-A", "Vigil", "--", url]);
    let mut wget = Command::new("wget");
    wget.args(["-q", "-O", "-", "-T", "20", "-t", "1", "-U", "Vigil"]);
    // (The small one of BusyBox does not know this word, and then downloads nothing.)
    if only == "=https" {
        wget.arg("--https-only");
    }
    wget.args(["--", url]);
    [curl, wget]
}

/// The document at `url`, at most `limit` bytes. `progress` hears how much there is; false ends the download.
pub fn get(url: &str, limit: usize, progress: &mut dyn FnMut(usize) -> bool) -> Result<Vec<u8>, String> {
    if !is_secure(url) {
        return Err("not a secure address".into());
    }
    let start = |mut c: Command| c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok();
    let mut child = programs(url).into_iter().find_map(start).ok_or("this computer has neither curl nor wget")?;
    let mut out = child.stdout.take().ok_or("no answer")?;
    let (mut all, mut part) = (Vec::new(), vec![0; 64 * 1024]);
    let read = loop {
        match out.read(&mut part) {
            Ok(0) => break Ok(()),
            Ok(n) => all.extend_from_slice(&part[..n]),
            Err(e) => break Err(e.to_string()),
        }
        if all.len() > limit {
            break Err("more than was announced".to_string());
        }
        if !progress(all.len()) {
            break Err("ended".to_string());
        }
    };
    if read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string());
    read?;
    if status?.success() { Ok(all) } else { Err("no connection, or the server has no such file".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_secure_addresses() {
        for good in ["https://github.com/a/b", "http://127.0.0.1:8000/x"] {
            assert!(is_secure(good), "{good}");
        }
        for bad in ["http://github.com/a", "http://127.0.0.1.example.com/a", "ftp://x/y", "-o/tmp/x", "https://x/a b"] {
            assert!(!is_secure(bad) && get(bad, 1, &mut |_| true).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_download_from_this_computer() {
        use std::io::Write;
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/x", server.local_addr().unwrap().port());
        let serve = std::thread::spawn(move || {
            for answer in ["200 OK", "404 Not Found", "200 OK"] {
                let (mut one, _) = server.accept().unwrap();
                let _ = one.read(&mut [0; 2048]);
                let _ = write!(one, "HTTP/1.1 {answer}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nVigil");
            }
        });
        assert_eq!(get(&url, 5, &mut |_| true).as_deref(), Ok(&b"Vigil"[..]));
        assert!(get(&url, 5, &mut |_| true).is_err(), "404");
        assert_eq!(get(&url, 4, &mut |_| true), Err("more than was announced".into()));
        serve.join().unwrap();
    }
}
