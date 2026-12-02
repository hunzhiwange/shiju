use super::Profile;

// Keep the native installer and PATH discovery. Darwin's managed package and
// the Linux projection candidate are not reviewed Linux host entries.
pub(super) const PROFILE: Profile = Profile::Local;
