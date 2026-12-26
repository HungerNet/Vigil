//! The HTTPS transport (`src/net/http.cpp`, P9_PLAN.md D9), ported call for call: WinHTTP, HTTPS only,
//! no cookies, the agent `Vigil/<version>`, one timeout for every stage, at most 1 MB of body (but for a file that is saved), and the
//! same failure texts. Used by the identity tools on their worker thread.

use super::Response;
use std::ffi::c_void;
use std::path::Path;

type Hinternet = *mut c_void;

#[repr(C)]
struct UrlComponents {
    struct_size: u32,
    scheme: *mut u16,
    scheme_len: u32,
    n_scheme: i32,
    host: *mut u16,
    host_len: u32,
    port: u16,
    user: *mut u16,
    user_len: u32,
    password: *mut u16,
    password_len: u32,
    path: *mut u16,
    path_len: u32,
    extra: *mut u16,
    extra_len: u32,
}

const INTERNET_SCHEME_HTTPS: i32 = 2;
const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_OPTION_DISABLE_FEATURE: u32 = 63;
const WINHTTP_DISABLE_COOKIES: u32 = 1;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const MAX_BODY: usize = 1 << 20;

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpCrackUrl(url: *const u16, len: u32, flags: u32, out: *mut UrlComponents) -> i32;
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> Hinternet;
    fn WinHttpSetTimeouts(h: Hinternet, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpConnect(h: Hinternet, host: *const u16, port: u16, reserved: u32) -> Hinternet;
    fn WinHttpOpenRequest(
        h: Hinternet,
        verb: *const u16,
        object: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept: *const *const u16,
        flags: u32,
    ) -> Hinternet;
    fn WinHttpSetOption(h: Hinternet, option: u32, buf: *const c_void, len: u32) -> i32;
    fn WinHttpSendRequest(
        h: Hinternet,
        headers: *const u16,
        headers_len: u32,
        optional: *const c_void,
        optional_len: u32,
        total: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(h: Hinternet, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        h: Hinternet,
        level: u32,
        name: *const u16,
        buf: *mut c_void,
        len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpQueryDataAvailable(h: Hinternet, avail: *mut u32) -> i32;
    fn WinHttpReadData(h: Hinternet, buf: *mut c_void, len: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(h: Hinternet) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
}

struct Handle(Hinternet);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a handle WinHTTP returned, closed once.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// `MultiByteToWideChar(CP_UTF8)`, NUL-terminated.
fn widen(s: &[u8]) -> Vec<u16> {
    let mut w: Vec<u16> = String::from_utf8_lossy(s).encode_utf16().collect();
    w.push(0);
    w
}

fn last_error(stage: &str) -> String {
    // SAFETY: no preconditions.
    format!("{stage} failed (error {})", unsafe { GetLastError() })
}

/// `net::get(url, out, timeoutMs)`: Ok on a response (any status), Err on a transport failure (status 0).
/// `version` is `VIGIL_VERSION_STRING`.
pub fn get(url: &[u8], version: &[u8], timeout_ms: i32) -> Result<Response, Response> {
    get_up_to(MAX_BODY, url, version, timeout_ms)
}

/// A file of up to `most` bytes, which is written to `to`. The answer comes without it.
pub fn save(url: &[u8], version: &[u8], timeout_ms: i32, most: usize, to: &Path) -> Result<Response, Response> {
    let mut answer = get_up_to(most, url, version, timeout_ms)?;
    match std::fs::write(to, std::mem::take(&mut answer.body)) {
        Ok(()) => Ok(answer),
        Err(why) => Err(Response { status: 0, body: Vec::new(), error: why.to_string() }),
    }
}

fn get_up_to(most: usize, url: &[u8], version: &[u8], timeout_ms: i32) -> Result<Response, Response> {
    let fail = |error: String| Err(Response { status: 0, body: Vec::new(), error });
    let wurl = widen(url);
    let mut host = [0u16; 256];
    let mut path = [0u16; 2048];
    let mut extra = [0u16; 2048];
    let mut uc = UrlComponents {
        struct_size: std::mem::size_of::<UrlComponents>() as u32,
        scheme: std::ptr::null_mut(),
        scheme_len: 0,
        n_scheme: 0,
        host: host.as_mut_ptr(),
        host_len: 255,
        port: 0,
        user: std::ptr::null_mut(),
        user_len: 0,
        password: std::ptr::null_mut(),
        password_len: 0,
        path: path.as_mut_ptr(),
        path_len: 2047,
        extra: extra.as_mut_ptr(),
        extra_len: 2047,
    };
    // SAFETY: `wurl` is NUL-terminated (length 0 = up to the NUL); the buffers outlive the call and their
    // lengths leave room for the terminator.
    if unsafe { WinHttpCrackUrl(wurl.as_ptr(), 0, 0, &mut uc) } == 0 {
        return fail("invalid URL".into());
    }
    if uc.n_scheme != INTERNET_SCHEME_HTTPS {
        return fail("only HTTPS is allowed".into());
    }
    let mut agent_text = b"Vigil/".to_vec();
    agent_text.extend_from_slice(version);
    let agent = widen(&agent_text);
    // SAFETY: `agent` is NUL-terminated; null proxy name and bypass.
    let session = Handle(unsafe {
        WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0)
    });
    if session.0.is_null() {
        return fail(last_error("WinHttpOpen"));
    }
    // SAFETY: a live session handle.
    unsafe { WinHttpSetTimeouts(session.0, timeout_ms, timeout_ms, timeout_ms, timeout_ms) };
    // SAFETY: `host` is NUL-terminated by the crack (zeroed, at most 255 units written).
    let connect = Handle(unsafe { WinHttpConnect(session.0, host.as_ptr(), uc.port, 0) });
    if connect.0.is_null() {
        return fail(last_error("connect"));
    }
    let end = |b: &[u16]| b.iter().position(|&c| c == 0).unwrap_or(b.len());
    let mut object: Vec<u16> = path[..end(&path)].to_vec();
    object.extend_from_slice(&extra[..end(&extra)]);
    object.push(0);
    let verb = widen(b"GET");
    // SAFETY: NUL-terminated verb and object; null version, referrer and accept types (the defaults).
    let request = Handle(unsafe {
        WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            object.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if request.0.is_null() {
        return fail(last_error("open request"));
    }
    let no_cookies = WINHTTP_DISABLE_COOKIES;
    // SAFETY: a live request handle and a u32 option value.
    unsafe {
        WinHttpSetOption(request.0, WINHTTP_OPTION_DISABLE_FEATURE, (&raw const no_cookies).cast(), 4);
    }
    let headers = widen(b"Accept: application/json\r\n");
    // SAFETY: NUL-terminated headers with length -1 (up to the NUL); no body.
    let sent = unsafe { WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, std::ptr::null(), 0, 0, 0) } != 0
        // SAFETY: a live request handle after a successful send.
        && unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) } != 0;
    if !sent {
        return fail(last_error("request"));
    }
    let mut status: u32 = 0;
    let mut size: u32 = 4;
    // SAFETY: a u32 buffer of `size` bytes; no header name or index.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&raw mut status).cast(),
            &mut size,
            std::ptr::null_mut(),
        )
    };
    let mut out = Response { status: status as i32, body: Vec::new(), error: String::new() };
    loop {
        let mut avail: u32 = 0;
        // SAFETY: a live request handle.
        if unsafe { WinHttpQueryDataAvailable(request.0, &mut avail) } == 0 || avail == 0 {
            break;
        }
        let mut buf = vec![0u8; avail as usize];
        let mut read: u32 = 0;
        // SAFETY: `buf` holds `avail` bytes.
        if unsafe { WinHttpReadData(request.0, buf.as_mut_ptr().cast(), avail, &mut read) } == 0 || read == 0 {
            break;
        }
        out.body.extend_from_slice(&buf[..read as usize]);
        if out.body.len() > most {
            break; // never buffer more than was expected
        }
    }
    Ok(out)
}
