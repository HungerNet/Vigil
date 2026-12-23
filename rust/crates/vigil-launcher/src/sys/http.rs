//! One download over HTTPS with Windows' own client (WinHTTP): its certificates, its proxy settings.

use super::{GetLastError, Handle, wide};
use std::ffi::c_void;

const AUTOMATIC_PROXY: u32 = 4;
const FLAG_SECURE: u32 = 0x0080_0000;
const QUERY_STATUS: u32 = 19 | 0x2000_0000; // as a number
const DISABLE_FEATURE: u32 = 63;
static COOKIES: u32 = 1;

// SAFETY: the documented winhttp.dll exports with their C signatures.
#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> Handle;
    safe fn WinHttpSetTimeouts(h: Handle, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpConnect(session: Handle, host: *const u16, port: u16, zero: u32) -> Handle;
    fn WinHttpOpenRequest(
        connection: Handle,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSetOption(h: Handle, option: u32, value: *const c_void, n: u32) -> i32;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        n: u32,
        body: *const c_void,
        m: u32,
        total: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: Handle,
        what: u32,
        name: *const u16,
        out: *mut c_void,
        n: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(request: Handle, out: *mut c_void, n: u32, read: *mut u32) -> i32;
    safe fn WinHttpCloseHandle(h: Handle) -> i32;
}

struct Net(Handle);

impl Drop for Net {
    fn drop(&mut self) {
        WinHttpCloseHandle(self.0);
    }
}

fn opened(h: Handle) -> Result<Net, String> {
    if h == 0 { Err(failure()) } else { Ok(Net(h)) }
}

fn failure() -> String {
    match GetLastError() {
        12002 => "no answer in time".to_string(),
        12007 => "the address was not found".to_string(),
        12029 | 12030 => "no connection".to_string(),
        12175 => "the connection is not secure".to_string(),
        e => format!("error {e}"),
    }
}

/// Host, port, path and whether it is secure. Only HTTPS, but for this computer itself (tests).
fn parts(url: &str) -> Option<(&str, u16, &str, bool)> {
    let (rest, secure) = match url.strip_prefix("https://") {
        Some(rest) => (rest, true),
        None => (url.strip_prefix("http://").filter(|r| r.starts_with("127.0.0.1:"))?, false),
    };
    let slash = rest.find('/')?;
    let (host, port) = match rest[..slash].split_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (&rest[..slash], if secure { 443 } else { 80 }),
    };
    Some((host, port, &rest[slash..], secure))
}

/// The document at `url`, at most `limit` bytes. `progress` hears how much there is; false ends the download.
pub fn get(url: &str, limit: usize, progress: &mut dyn FnMut(usize) -> bool) -> Result<Vec<u8>, String> {
    let (host, port, path, secure) = parts(url).ok_or("not a secure address")?;
    let (agent, host, path, verb) = (wide("Vigil"), wide(host), wide(path), wide("GET"));
    let (null, none) = (std::ptr::null(), std::ptr::null());
    // SAFETY: NUL-terminated names that outlive the calls, handles that the calls before returned.
    let (_session, _connection, request) = unsafe {
        let session = opened(WinHttpOpen(agent.as_ptr(), AUTOMATIC_PROXY, null, null, 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 20_000, 20_000);
        let connection = opened(WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
        let flags = if secure { FLAG_SECURE } else { 0 };
        let request = opened(WinHttpOpenRequest(connection.0, verb.as_ptr(), path.as_ptr(), null, null, none, flags))?;
        (session, connection, request)
    };
    // SAFETY: the open request; the value has the four bytes that are announced.
    if unsafe { WinHttpSetOption(request.0, DISABLE_FEATURE, (&raw const COOKIES).cast(), 4) } == 0 {
        return Err(failure());
    }
    let (mut status, mut n) = (0u32, 4u32);
    // SAFETY: the open request without headers or a body; `status` takes the four bytes that `n` announces.
    unsafe {
        if WinHttpSendRequest(request.0, null, 0, std::ptr::null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0
        {
            return Err(failure());
        }
        WinHttpQueryHeaders(request.0, QUERY_STATUS, null, (&raw mut status).cast(), &mut n, std::ptr::null_mut());
    }
    if status != 200 {
        return Err(format!("the server answered {status}"));
    }
    let (mut all, mut part) = (Vec::new(), vec![0u8; 64 * 1024]);
    loop {
        let mut read = 0;
        // SAFETY: `part` has the length that is announced.
        if unsafe { WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read) } == 0 {
            return Err(failure());
        }
        if read == 0 {
            return Ok(all);
        }
        all.extend_from_slice(&part[..read as usize]);
        if all.len() > limit {
            return Err("more than was announced".to_string());
        }
        if !progress(all.len()) {
            return Err("ended".to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parts;

    #[test]
    fn only_secure_addresses() {
        assert_eq!(parts("https://github.com/a/b"), Some(("github.com", 443, "/a/b", true)));
        assert_eq!(parts("http://127.0.0.1:8000/x"), Some(("127.0.0.1", 8000, "/x", false)));
        for bad in
            ["http://github.com/a", "http://127.0.0.1.example.com/a", "http://127.0.0.1/a", "ftp://x/y", "https://x"]
        {
            assert_eq!(parts(bad), None, "{bad}");
        }
    }
}
