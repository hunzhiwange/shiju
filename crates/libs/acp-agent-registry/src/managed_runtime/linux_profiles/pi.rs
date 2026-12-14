use super::Profile;

pub(super) const PROFILE: Profile = Profile::Local;

#[cfg(test)]
#[path = "pi_linux_tests.rs"]
mod tests;
