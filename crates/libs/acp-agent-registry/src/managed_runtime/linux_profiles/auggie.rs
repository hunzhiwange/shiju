use super::Profile;

// Keep operator-installed native discovery. The 0.37.1 npm contract pins the
// JavaScript entry, but has no reviewed Linux node-pty payload or install layout.
pub(super) const PROFILE: Profile = Profile::Unavailable;
