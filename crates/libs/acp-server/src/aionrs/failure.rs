//! Only adapter-owned constants may cross the protocol error boundary.
use crate::server::BackendError;

#[derive(Clone, Copy)]
pub(super) enum Reason {
    Read,
    Eof,
    OversizedFrame,
    InvalidFrame,
    FrameTimeout,
    TurnIdentity,
    SupplierError,
    UnexpectedEvent,
}

impl Reason {
    fn message(self) -> &'static str {
        match self {
            Self::Read => "aionrs protocol failure: read_io",
            Self::Eof => "aionrs protocol failure: eof",
            Self::OversizedFrame => "aionrs protocol failure: oversized_frame",
            Self::InvalidFrame => "aionrs protocol failure: invalid_frame",
            Self::FrameTimeout => "aionrs protocol failure: frame_timeout",
            Self::TurnIdentity => "aionrs protocol failure: turn_identity",
            Self::SupplierError => "aionrs protocol failure: supplier_error",
            Self::UnexpectedEvent => "aionrs protocol failure: unexpected_event",
        }
    }
}

pub(super) fn failure(reason: Reason) -> BackendError {
    BackendError::Internal(reason.message().into())
}

pub(super) fn public_message(error: &BackendError) -> &'static str {
    if let BackendError::Internal(message) = error {
        for reason in [
            Reason::Read,
            Reason::Eof,
            Reason::OversizedFrame,
            Reason::InvalidFrame,
            Reason::FrameTimeout,
            Reason::TurnIdentity,
            Reason::SupplierError,
            Reason::UnexpectedEvent,
        ] {
            if message == reason.message() {
                return reason.message();
            }
        }
    }
    // Never forward an upstream/provider/MCP diagnostic or a partially matching prefix.
    "aionrs session terminated after a protocol failure"
}

#[cfg(test)]
#[path = "failure_tests.rs"]
mod tests;
