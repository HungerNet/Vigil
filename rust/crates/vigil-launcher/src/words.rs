//! The words that each system has of its own.

#[cfg(windows)]
mod system {
    pub const WAITS_WHERE: &str = "Vigil then waits beside the clock.";
    pub const GOES_ON: &str = "You can close this window. Vigil goes on beside the clock.";
    pub const INSTALLS: &str = "You then find it in the Start menu. It needs no administrator rights, and you can remove it in Windows' list of apps.";
    pub const REMOVES: &str = "The program goes, with its place in the Start menu and its start with Windows.";
    pub const DOES_NOT_END: &str = "The Vigil beside the clock does not end. Quit it there and try again.";
    pub const REPLACED_LATER: &str =
        "the waiting Vigil of the old version did not end; it is replaced with the next start of Windows";
    pub const STARTS_ITSELF: &str = "Start with Windows";
    pub const PROGRAM: &str = "Vigil.exe";
}

#[cfg(target_os = "macos")]
mod system {
    pub const WAITS_WHERE: &str = "Vigil then waits in the menu bar.";
    pub const GOES_ON: &str = "You can close this window. Vigil goes on in the menu bar.";
    pub const INSTALLS: &str = "Vigil then is among your applications. It needs no password, and you can remove it with its menu at the top of the screen.";
    pub const REMOVES: &str = "Vigil leaves your applications and no longer starts when you log in.";
    pub const DOES_NOT_END: &str = "The Vigil in the menu bar does not end. Quit it there and try again.";
    pub const REPLACED_LATER: &str =
        "the waiting Vigil of the old version did not end; it is replaced with the next login";
    pub const STARTS_ITSELF: &str = "Start when I log in";
    pub const PROGRAM: &str = "Vigil Inject";
}

#[cfg(all(unix, not(target_os = "macos")))]
mod system {
    pub const WAITS_WHERE: &str = "Vigil then waits in the background.";
    pub const GOES_ON: &str = "You can close this window. Vigil goes on in the background.";
    pub const INSTALLS: &str = "You then find Vigil in your applications menu. It needs no password, and you can remove it there with a right click.";
    pub const REMOVES: &str = "Vigil leaves your applications menu and no longer starts when you log in.";
    pub const DOES_NOT_END: &str = "The waiting Vigil does not end. Quit it and try again.";
    pub const REPLACED_LATER: &str =
        "the waiting Vigil of the old version did not end; it is replaced with the next login";
    pub const STARTS_ITSELF: &str = "Start when I log in";
    pub const PROGRAM: &str = "Vigil Inject";
}

pub use system::*;
