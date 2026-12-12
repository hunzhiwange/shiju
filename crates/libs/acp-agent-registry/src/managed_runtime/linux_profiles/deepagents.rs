use super::Profile;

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
