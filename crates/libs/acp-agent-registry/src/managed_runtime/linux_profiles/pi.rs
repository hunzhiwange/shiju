//! Keep the native Pi installation route until Linux managed builds are reviewed.

use super::Profile;

// Do not discover the Darwin patched runtime from a copied config directory.
// An official PATH install and an explicit CLI command keep their native behavior.
pub(super) const PROFILE: Profile = Profile::Local;

#[cfg(test)]
#[path = "pi_linux_tests.rs"]
mod tests;
