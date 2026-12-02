use super::Profile;

// The source-build candidate has no reviewed Linux host release on either
// architecture. The stock package cannot enforce the reviewed host callbacks.
pub(super) const PROFILE: Profile = Profile::Unavailable;
