//! The kernel objects: what the launcher makes and asks, and what the runtime claims and says.

use crate::sys::{self, OwnedHandle};
use crate::{INFO_SIZE, REASON_SIZE, RuntimeInfo, block, info_block, object_name, parse_info, text, until_nul};

/// What a runtime in the process `pid` published about itself.
pub fn published_by(pid: u32) -> Option<RuntimeInfo> {
    let info = sys::open_mapping(&object_name("RuntimeInfo", pid), false);
    let mut out = RuntimeInfo::default();
    let known = info.is_valid() && sys::read_mapping(info.get(), INFO_SIZE).is_some_and(|b| parse_info(&b, &mut out));
    known.then_some(out)
}

// ── The launcher's half ──────────────────────────────────────────────────────────────────────

/// The block the runtime writes why it failed into, emptied.
pub fn create_failure_channel(pid: u32) -> OwnedHandle {
    let h = sys::create_mapping(&object_name("FailReason", pid), REASON_SIZE as u32);
    if h.is_valid() {
        sys::write_mapping(h.get(), &[0]);
    }
    h
}

/// The reason the runtime gave, empty when none.
pub fn read_failure_reason(channel: &OwnedHandle) -> String {
    if !channel.is_valid() {
        return String::new();
    }
    sys::read_mapping(channel.get(), REASON_SIZE).map(|b| text(until_nul(&b))).unwrap_or_default()
}

// ── The runtime's half ───────────────────────────────────────────────────────────────────────

/// This process's claim to be the game with a Vigil runtime. Windows gives the two objects back when the process
/// ends, not before: a second runtime would hook the same window twice.
#[derive(Debug)]
pub struct Claim {
    info: OwnedHandle,
    version: String,
    build: String,
    by_mod: bool,
}

impl Claim {
    /// Claims this process and publishes `version` and `build`, and whether the mod loaded this runtime. When another
    /// runtime holds it: what that one published, if anything. When Windows gives no mutex, nothing can be told, and that
    /// never blocks a start.
    pub fn take(version: &str, build: &str, by_mod: bool) -> Result<Claim, RuntimeInfo> {
        let pid = sys::GetCurrentProcessId();
        let claim = |info| Claim { info, version: version.into(), build: build.into(), by_mod };
        let (mutex, existed) = sys::create_mutex(&object_name("Runtime", pid));
        if !mutex.is_valid() {
            return Ok(claim(OwnedHandle(0)));
        }
        if existed {
            return Err(published_by(pid).unwrap_or_default());
        }
        mutex.keep();
        let claim = claim(sys::create_mapping(&object_name("RuntimeInfo", pid), INFO_SIZE as u32));
        claim.publish(false);
        Ok(claim)
    }

    fn publish(&self, failed: bool) {
        if self.info.is_valid() {
            sys::write_mapping(self.info.get(), &info_block(&self.version, &self.build, failed, self.by_mod));
        }
    }

    /// The runtime could not start: a later launch must say so instead of "Vigil is already running".
    pub fn failed(&self) {
        self.publish(true);
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        std::mem::replace(&mut self.info, OwnedHandle(0)).keep();
    }
}

/// Writes a short reason into the launcher's failure channel, when a launcher made one for `pid`.
pub fn publish_failure_reason(pid: u32, reason: &str) {
    let channel = sys::open_mapping(&object_name("FailReason", pid), true);
    if channel.is_valid() {
        sys::write_mapping(channel.get(), &block::<REASON_SIZE>(&[reason.as_bytes()]));
    }
}

/// Sets the launcher's event `kind` of this process: "Ready" once Vigil runs, "Failed" when it gives up. False when
/// no launcher waits (the DLL was loaded by hand).
pub fn signal_launcher(kind: &str) -> bool {
    let event = sys::open_event(&object_name(kind, sys::GetCurrentProcessId()));
    event.is_valid() && {
        sys::SetEvent(event.get());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both halves in one process: the whole handshake of a start that works, one that is refused, and one that
    /// fails. One test, because the claim is the process's.
    #[test]
    fn the_two_halves_understand_each_other() {
        let pid = sys::GetCurrentProcessId();
        assert_eq!(published_by(pid), None);
        assert!(!signal_launcher("Ready"), "no launcher waits");
        let ready = sys::create_event(&object_name("Ready", pid));
        assert!(signal_launcher("Ready") && sys::is_set(&ready));

        let claim = Claim::take("1.0-dev.36", "abc.1", true).expect("the first claim");
        let running = published_by(pid).expect("published");
        assert!(running.by_mod);
        assert_eq!((running.version.as_str(), running.build.as_str(), running.failed), ("1.0-dev.36", "abc.1", false));
        assert_eq!(Claim::take("1.0-dev.37", "def.2", false).expect_err("refused"), running);

        publish_failure_reason(pid, "nobody reads this");
        let channel = create_failure_channel(pid);
        assert_eq!(read_failure_reason(&channel), "");
        publish_failure_reason(pid, "Vigil 1.0-dev.36 is already running");
        assert_eq!(read_failure_reason(&channel), "Vigil 1.0-dev.36 is already running");

        claim.failed();
        assert!(published_by(pid).is_some_and(|r| r.failed && r.by_mod), "still published");
        drop(claim);
        assert!(
            Claim::take("1.0-dev.36", "abc.1", false).is_err_and(|r| r.failed),
            "held as long as the process lives"
        );
    }
}
