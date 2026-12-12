#[cfg(not(test))]
pub use audio_playback::{Playback, PlaybackError};

#[cfg(test)]
#[path = "../../audio-playback/src/playback.rs"]
mod test_backend;
#[cfg(test)]
pub use test_backend::{Playback, PlaybackError};
#[cfg(test)]
pub(super) use test_backend::{fixture, fixture_stream};
