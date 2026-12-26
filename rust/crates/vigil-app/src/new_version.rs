//! A newer Vigil than this one, for the player who has the mod: no program beside the game tells of it. vigil-runtime looks for it, and fetches it
//! when the player asks for that here.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

/// How the player gets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum How {
    /// From the download page: Vigil cannot fetch this one, or its file was no good.
    #[default]
    ByHand,
    /// Vigil can fetch it.
    Fetch,
    Fetching,
    /// It did not come, and why.
    Failed(String),
    /// It is here, and starts with the next game.
    Ready,
    /// It was started here, and the games did not end well: an earlier version runs again.
    DidNotWork,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub version: String,
    pub how: How,
}

static NEWS: Mutex<Option<News>> = Mutex::new(None);
static ASKED: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

pub fn set(version: &str, how: How) {
    *NEWS.lock().unwrap_or_else(PoisonError::into_inner) = Some(News { version: version.to_string(), how });
}

pub fn get() -> Option<News> {
    NEWS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The player wants it.
pub fn ask() {
    if let Some(news) = NEWS.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        news.how = How::Fetching;
    }
    *ASKED.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
    ASKED.1.notify_all();
}

/// Waits so long for the player to ask, and says whether they did.
pub fn wait(at_most: Duration) -> bool {
    let asked = ASKED.0.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut asked, _) = ASKED.1.wait_timeout_while(asked, at_most, |a| !*a).unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut asked)
}

/// Where a person gets it.
pub fn page(version: &str) -> String {
    format!("https://github.com/HungerNet/Vigil/releases/tag/{version}")
}
