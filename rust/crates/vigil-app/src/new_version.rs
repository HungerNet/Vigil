//! A newer Vigil than this one, for the player who has the mod: no program beside the game tells of it. vigil-runtime looks for it.

use std::sync::{Mutex, PoisonError};

static NEWEST: Mutex<Option<String>> = Mutex::new(None);

pub fn set(version: &str) {
    *NEWEST.lock().unwrap_or_else(PoisonError::into_inner) = Some(version.to_string());
}

pub fn get() -> Option<String> {
    NEWEST.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Where a person gets it.
pub fn page(version: &str) -> String {
    format!("https://github.com/HungerNet/Vigil/releases/tag/{version}")
}
