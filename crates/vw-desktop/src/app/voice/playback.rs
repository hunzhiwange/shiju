#[cfg(not(test))]
pub use audio_playback::{Playback, PlaybackError};

#[cfg(test)]
#[path = "../../../../libs/audio-playback/src/playback.rs"]
mod test_backend;
#[cfg(test)]
pub use test_backend::{Playback, PlaybackError};
