//! The utilities' activity log and live state, which the UI host reads.
//! The settings are declared in [`crate::declarations`]; the detectors run in vigil-services.

use crate::clock;
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
pub use vigil_app::host::{ActivityEntry, ActivityKind, LiveState, kind_name};

#[derive(Debug)]
struct Log {
    entries: VecDeque<ActivityEntry>,
    counts: [i32; ActivityKind::ALL.len()],
}

static ACTIVITY: Mutex<Log> = Mutex::new(Log { entries: VecDeque::new(), counts: [0; ActivityKind::ALL.len()] });
static LIVE: Mutex<Option<LiveState>> = Mutex::new(None);

fn activity() -> MutexGuard<'static, Log> {
    ACTIVITY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `Activity::add`: newest first, at most 200 entries; the time is the (taped) wall clock.
pub fn add(kind: ActivityKind, text: String, highlight: bool) {
    let mut a = activity();
    a.entries.push_front(ActivityEntry { time_ms: clock::epoch_ms(), kind, text, highlight });
    a.entries.truncate(200);
    a.counts[kind as usize] += 1;
}

/// `Activity::recent(max)` (all kinds) or `recent(kind, max)`, newest first.
pub fn recent(kind: Option<ActivityKind>, max: usize) -> Vec<ActivityEntry> {
    let a = activity();
    a.entries.iter().filter(|e| kind.is_none_or(|k| e.kind == k)).take(max).cloned().collect()
}

/// `Activity::count`.
pub fn count(kind: ActivityKind) -> i32 {
    activity().counts[kind as usize]
}

/// `Activity::clear`.
pub fn clear() {
    let mut a = activity();
    a.entries.clear();
    a.counts = [0; ActivityKind::ALL.len()];
}

/// `setLiveState`.
pub fn set_live_state(s: LiveState) {
    *LIVE.lock().unwrap_or_else(PoisonError::into_inner) = Some(s);
}

/// `liveState`.
pub fn live_state() -> LiveState {
    LIVE.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default()
}
