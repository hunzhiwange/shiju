use agent_client_protocol::{SessionConfigOption, SessionModeState};

use acp_types::PermissionMode;

pub mod claude;
pub mod codebuddy;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod droid;
pub mod gemini;
pub mod goose;
pub mod hermes;
pub mod iflow;
pub mod kimi;
pub mod kiro;
pub mod opencode;
pub mod qoder;
pub mod qwen;
pub mod vibe;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullAccessSupport {
    Native,
    ClientOnly,
    Partial,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessPolicyReason {
    NotRequested,
    VerifiedNativeControl,
    DeniedByHost,
    ReadApprovalOnly,
    NoAdvertisedControls,
    UnverifiedControls,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessPolicy {
    pub full_access_requested: bool,
    pub permission_mode: PermissionMode,
    pub support: FullAccessSupport,
    pub reason: AccessPolicyReason,
}

impl AccessPolicy {
    pub fn resolve(
        full_access_requested: bool,
        permission_mode: PermissionMode,
        modes: Option<&SessionModeState>,
        config_options: Option<&[SessionConfigOption]>,
    ) -> Self {
        let (support, reason) = match (permission_mode, full_access_requested) {
            (PermissionMode::DenyAll, _) => {
                (FullAccessSupport::Unavailable, AccessPolicyReason::DeniedByHost)
            }
            (_, false) => (FullAccessSupport::Unavailable, AccessPolicyReason::NotRequested),
            (PermissionMode::ApproveReads, true) => {
                (FullAccessSupport::Partial, AccessPolicyReason::ReadApprovalOnly)
            }
            (PermissionMode::ApproveAll, true) => {
                let has_controls = modes.is_some_and(|state| !state.available_modes.is_empty())
                    || config_options.is_some_and(|options| !options.is_empty());
                let reason = if has_controls {
                    AccessPolicyReason::UnverifiedControls
                } else {
                    AccessPolicyReason::NoAdvertisedControls
                };
                (FullAccessSupport::ClientOnly, reason)
            }
        };
        Self { full_access_requested, permission_mode, support, reason }
    }
}
