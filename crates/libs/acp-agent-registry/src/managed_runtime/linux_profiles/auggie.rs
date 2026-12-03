use super::Profile;

// Keep operator-installed native discovery. linux-runtime.json now pins both
// Node and upstream node-pty architectures, but the candidate has no attested
// system-library closure or formal install/session-staging contract yet.
pub(super) const PROFILE: Profile = Profile::Unavailable;
