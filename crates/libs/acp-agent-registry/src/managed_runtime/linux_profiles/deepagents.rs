use super::Profile;

// GNU targets retain the fixed v5 installer and discovery. The v6 projection
// is only exercised by the acceptance driver until both targets are reviewed.
pub(super) const PROFILE: Profile = if cfg!(all(
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
)) {
    Profile::Existing
} else {
    Profile::Unavailable
};

#[cfg(test)]
#[path = "deepagents_tests.rs"]
mod tests;
