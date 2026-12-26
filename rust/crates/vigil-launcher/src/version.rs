//! What is installed.

pub use vigil_formats::version::version_order;

/// What is installed, seen from this executable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    Nothing,
    /// This very file runs.
    This,
    /// Another file with this version and build.
    Same,
    Older(String),
    /// A newer one, or another build of the same version.
    Other(String),
}
