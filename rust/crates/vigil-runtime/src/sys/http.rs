//! Asks a web server: HTTPS only, no cookies, at most 1 MB of answer. Used by the identity tools on their worker thread.

#[cfg_attr(windows, path = "http/winhttp.rs")]
#[cfg_attr(not(windows), path = "http/java.rs")]
mod way;

pub use way::*;

/// `net::Response`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Response {
    /// The HTTP status; 0 when the request failed before a response.
    pub status: i32,
    pub body: Vec<u8>,
    pub error: String,
}

#[cfg(test)]
mod tests {
    #[test]
    fn refuses_what_cpp_refuses() {
        let e = super::get(b"http://example.com/x", b"t", 8000).unwrap_err();
        assert_eq!((e.status, e.error.as_str()), (0, "only HTTPS is allowed"));
        assert_eq!(super::get(b"not a url", b"t", 8000).unwrap_err().error, "invalid URL");
    }
}
