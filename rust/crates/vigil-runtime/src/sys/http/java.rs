//! Through the Java that Vigil runs in (docs/plans/LINUX_MACOS.md, X4), which knows the computer's certificates and proxy.

use super::Response;
use std::sync::OnceLock;

/// Asks for an address (HTTPS), as the program named (`Vigil/1.0`), with a limit in milliseconds for each stage.
pub type Get = fn(url: &str, agent: &str, timeout_ms: i32) -> Result<Response, Response>;

static GET: OnceLock<Get> = OnceLock::new();

/// Once: a second one is not taken.
pub fn set_get(get: Get) -> bool {
    GET.set(get).is_ok()
}

/// Ok on a response (any status), Err on a transport failure (status 0). `version` is Vigil's.
pub fn get(url: &[u8], version: &[u8], timeout_ms: i32) -> Result<Response, Response> {
    let fail = |error: &str| Err(Response { status: 0, body: Vec::new(), error: error.into() });
    let Some((scheme, url)) = std::str::from_utf8(url).ok().and_then(|u| Some((u.split_once("://")?.0, u))) else {
        return fail("invalid URL");
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return fail("only HTTPS is allowed");
    }
    match GET.get() {
        Some(get) => get(url, &format!("Vigil/{}", String::from_utf8_lossy(version)), timeout_ms),
        None => fail("no network here"),
    }
}
