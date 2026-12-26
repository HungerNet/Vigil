//! Through the Java that Vigil runs in (docs/plans/LINUX_MACOS.md, X4), which knows the computer's certificates and proxy.

use super::Response;
use crate::{java, sys};
use std::path::Path;

/// Ok on a response (any status), Err on a transport failure (status 0). `version` is Vigil's.
pub fn get(url: &[u8], version: &[u8], timeout_ms: i32) -> Result<Response, Response> {
    ask(url, version, timeout_ms, None)
}

/// A file of up to `most` bytes, which is written to `to`. The answer comes without it.
pub fn save(url: &[u8], version: &[u8], timeout_ms: i32, most: usize, to: &Path) -> Result<Response, Response> {
    ask(url, version, timeout_ms, Some((most, to)))
}

fn ask(url: &[u8], version: &[u8], timeout_ms: i32, to: Option<(usize, &Path)>) -> Result<Response, Response> {
    let fail = |error: &str| Err(Response { status: 0, body: Vec::new(), error: error.into() });
    let Some((scheme, url)) = std::str::from_utf8(url).ok().and_then(|u| Some((u.split_once("://")?.0, u))) else {
        return fail("invalid URL");
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return fail("only HTTPS is allowed");
    }
    let agent = format!("Vigil/{}", String::from_utf8_lossy(version));
    sys::java::in_java(|env| java::get(env, url, &agent, timeout_ms, to)).unwrap_or_else(|| fail("no Java here"))
}
