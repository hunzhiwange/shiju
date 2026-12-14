#[cfg(test)]
use super::capture_native;
#[cfg(not(test))]
pub use audio_capture::{
    Capture, LiveCapture,
};

#[cfg(test)]
#[expect(dead_code, reason = "The test backend compiles only the desktop capture fixture paths")]
#[path = "../../audio-capture/src/capture.rs"]
mod test_backend;
#[cfg(test)]
pub use test_backend::{
    Capture, CaptureError, InputDevice, LiveCapture,
    Recording,
};
#[cfg(test)]
pub(super) use test_backend::{CaptureBackend, CaptureSink, PcmConverter, device_lease};
