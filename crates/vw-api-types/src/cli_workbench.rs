use serde::{Deserialize, Serialize};
pub use vw_api_acp_model::acp_model_source::AcpModelSource;
pub use vw_api_acp_model::native_options::AcpNativeSelection;

pub const CHILD_CONTEXT_ENV: &str = "SHIJU_WORKBENCH_CONTEXT";
pub const SHIJU_CLI_APP_ID: &str = "shiju";
pub const MAX_WORKBENCH_MESSAGE_BYTES: usize = 64 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliWorkbenchChildContext {
    pub port: u16,
    pub project_id: String,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CliWorkbenchTarget {
    Acp { agent: String },
    NativeCli { app_id: String },
    ManagedCodex { model: String },
    Shell,
    Ssh { connection_id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SshSessionSurface {
    Terminal,
    Workbench,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SshConnectionFields {
    pub name: String,
    pub host: String,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshConnection {
    pub id: String,
    pub from_config: bool,
    pub fields: SshConnectionFields,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshConnections {
    pub saved: Vec<SshConnection>,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum SshConnectionChange {
    Save { id: Option<String>, fields: SshConnectionFields },
    Import { aliases: Vec<String> },
    Delete { id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliWorkbenchDeliveryCapability {
    Structured,
    Draft,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchCapabilities {
    pub available: bool,
    pub terminal: bool,
    pub delivery: CliWorkbenchDeliveryCapability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliWorkbenchProcessState {
    Ready,
    Running,
    WaitingForApproval,
    Stopping,
    Exited,
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliWorkbenchAgentActivity {
    Idle,
    Working,
    NeedsInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchSession {
    pub id: String,
    pub project_id: String,
    pub directory: String,
    pub target: CliWorkbenchTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_model_source: Option<AcpModelSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<AcpNativeSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<crate::ReasoningEffortDto>,
    pub state: CliWorkbenchProcessState,
    pub capabilities: CliWorkbenchCapabilities,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_activity: Option<CliWorkbenchAgentActivity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_surface: Option<SshSessionSurface>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_request_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchProject {
    pub id: String,
    pub name: String,
    pub directory: String,
    pub sessions: Vec<CliWorkbenchSession>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchProjects {
    pub projects: Vec<CliWorkbenchProject>,
    pub preferred_project: Option<String>,
    pub terminal_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartCliWorkbenchSession {
    pub target: CliWorkbenchTarget,
    pub directory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_surface: Option<SshSessionSurface>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp: Option<CliWorkbenchAcpOptions>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_resume: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continue_latest: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_prompt: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchRecovery {
    pub supported_targets: Vec<CliWorkbenchTarget>,
    pub sessions: Vec<CliWorkbenchRecoverySession>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum CliWorkbenchRecoveryAction {
    Automatic,
    Retry { session_id: String },
    DisableAutomatic { session_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchRecoverySession {
    pub id: String,
    pub project_id: String,
    pub directory: String,
    pub target: CliWorkbenchTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_model_source: Option<AcpModelSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<AcpNativeSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<crate::ReasoningEffortDto>,
    pub auto_resume: bool,
    #[serde(default)]
    pub automatic_attempts_exhausted: bool,
    pub status: CliWorkbenchRecoveryStatus,
    pub previous_turn_interrupted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<CliWorkbenchRecoveryReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliWorkbenchRecoveryStatus {
    Attached,
    Ready,
    WaitingForProcess,
    Starting,
    Reopened,
    Unavailable,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliWorkbenchRecoveryReason {
    DifferentHost,
    UnsupportedTarget,
    MissingReference,
    DirectoryUnavailable,
    AuthorizationRequired,
    MissingHistory,
    HistoryUnavailable,
    HistoryMismatch,
    InstallationUnavailable,
    HookUnavailable,
    ConfirmationUnavailable,
    Capacity,
    ReferenceInUse,
    LaunchFailed,
}

impl CliWorkbenchRecoveryReason {
    pub fn blocks_automatic_recovery(self) -> bool {
        matches!(
            self,
            Self::DifferentHost
                | Self::UnsupportedTarget
                | Self::MissingReference
                | Self::MissingHistory
                | Self::HistoryMismatch
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliWorkbenchAcpOptions {
    pub model_source: AcpModelSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<AcpNativeSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<crate::ReasoningEffortDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub employee_target: Option<vw_api_acp_model::acp_session::EmployeeTarget>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendCliWorkbenchMessage {
    pub request_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchMessageId {
    pub request_id: String,
    pub sender_user_id: String,
    pub target_session_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliWorkbenchMessageState {
    Accepted,
    PendingSubmission,
    Submitted,
    WaitingForApproval,
    Completed,
    Failed,
}

impl CliWorkbenchMessageState {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliWorkbenchErrorCode {
    InvalidRequest,
    Unauthorized,
    NotFound,
    RequestConflict,
    Closed,
    AwaitingApproval,
    Busy,
    Unavailable,
    Disconnected,
    Cancelled,
    TimedOut,
    TurnFailed,
    GatewayFailure,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchError {
    pub code: CliWorkbenchErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchMessage {
    pub id: CliWorkbenchMessageId,
    pub turn_id: String,
    pub state: CliWorkbenchMessageState,
    #[serde(default)]
    pub manual_submission: bool,
    pub revision: u64,
    pub approval_request_id: Option<String>,
    pub approval_history: Vec<String>,
    pub assistant_message_id: Option<String>,
    pub output: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<String>,
    pub output_truncated: bool,
    pub error: Option<CliWorkbenchErrorCode>,
}

impl CliWorkbenchMessage {
    pub fn is_settled(&self) -> bool {
        self.state.is_terminal()
            || (self.manual_submission && self.state == CliWorkbenchMessageState::Submitted)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchTerminalCapability {
    pub available: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native_apps: Vec<CliWorkbenchNativeApp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliWorkbenchNativeApp {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub supports_initial_prompt: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub supports_continue: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliWorkbenchTerminalSize {
    pub rows: u16,
    pub cols: u16,
}

mod compact_bytes {
    use serde::{Deserializer, Serializer, de};
    use std::fmt;

    const B64_ENCODE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub(super) fn encode_base64(input: &[u8]) -> String {
        if input.is_empty() {
            return String::new();
        }
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        let mut chunks = input.chunks_exact(3);
        for chunk in &mut chunks {
            let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
            out.push(B64_ENCODE[((n >> 18) & 0x3f) as usize] as char);
            out.push(B64_ENCODE[((n >> 12) & 0x3f) as usize] as char);
            out.push(B64_ENCODE[((n >> 6) & 0x3f) as usize] as char);
            out.push(B64_ENCODE[(n & 0x3f) as usize] as char);
        }
        match chunks.remainder() {
            [a] => {
                let a = *a as u32;
                out.push(B64_ENCODE[(a >> 2) as usize] as char);
                out.push(B64_ENCODE[((a & 0x03) << 4) as usize] as char);
                out.push('=');
                out.push('=');
            }
            [a, b] => {
                let (a, b) = (*a as u32, *b as u32);
                out.push(B64_ENCODE[(a >> 2) as usize] as char);
                out.push(B64_ENCODE[(((a & 0x03) << 4) | (b >> 4)) as usize] as char);
                out.push(B64_ENCODE[((b & 0x0f) << 2) as usize] as char);
                out.push('=');
            }
            _ => {}
        }
        out
    }

    fn decode_val(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    pub(super) fn decode_base64(input: &str) -> Result<Vec<u8>, &'static str> {
        let bytes = input.as_bytes();
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        if bytes.len() % 4 == 1 {
            return Err("invalid base64 length");
        }
        let mut trimmed = bytes;
        if let Some(rest) = trimmed.strip_suffix(b"==") {
            if bytes.len() % 4 != 0 {
                return Err("invalid base64 padding");
            }
            trimmed = rest;
        } else if let Some(rest) = trimmed.strip_suffix(b"=") {
            if bytes.len() % 4 != 0 {
                return Err("invalid base64 padding");
            }
            trimmed = rest;
        }
        if trimmed.len() % 4 == 1 {
            return Err("invalid base64 padding");
        }
        let mut out = Vec::with_capacity((trimmed.len() / 4) * 3 + 2);
        let mut chunks = trimmed.chunks_exact(4);
        for chunk in &mut chunks {
            let v0 = decode_val(chunk[0]).ok_or("invalid base64 character")?;
            let v1 = decode_val(chunk[1]).ok_or("invalid base64 character")?;
            let v2 = decode_val(chunk[2]).ok_or("invalid base64 character")?;
            let v3 = decode_val(chunk[3]).ok_or("invalid base64 character")?;
            out.push((v0 << 2) | (v1 >> 4));
            out.push((v1 << 4) | (v2 >> 2));
            out.push((v2 << 6) | v3);
        }
        match chunks.remainder() {
            [] => {}
            [a, b] => {
                let v0 = decode_val(*a).ok_or("invalid base64 character")?;
                let v1 = decode_val(*b).ok_or("invalid base64 character")?;
                out.push((v0 << 2) | (v1 >> 4));
            }
            [a, b, c] => {
                let v0 = decode_val(*a).ok_or("invalid base64 character")?;
                let v1 = decode_val(*b).ok_or("invalid base64 character")?;
                let v2 = decode_val(*c).ok_or("invalid base64 character")?;
                out.push((v0 << 2) | (v1 >> 4));
                out.push((v1 << 4) | (v2 >> 2));
            }
            _ => return Err("invalid base64 length"),
        }
        Ok(out)
    }

    pub fn serialize<S>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&encode_base64(bytes))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct BytesOrBase64Visitor;

        impl<'de> de::Visitor<'de> for BytesOrBase64Visitor {
            type Value = Vec<u8>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a base64 string or a byte array")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                decode_base64(value).map_err(E::custom)
            }

            fn visit_bytes<E>(self, value: &[u8]) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(value.to_vec())
            }

            fn visit_byte_buf<E>(self, value: Vec<u8>) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(value)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: de::SeqAccess<'de>,
            {
                let mut bytes = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(byte) = seq.next_element::<u8>()? {
                    bytes.push(byte);
                }
                Ok(bytes)
            }
        }

        deserializer.deserialize_any(BytesOrBase64Visitor)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CliWorkbenchTerminalOutput {
    #[serde(with = "compact_bytes")]
    pub bytes: Vec<u8>,
    pub start: u64,
    pub next: u64,
    pub truncated: bool,
    pub finished: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliWorkbenchTerminalInput {
    #[serde(with = "compact_bytes")]
    pub bytes: Vec<u8>,
    pub size: Option<CliWorkbenchTerminalSize>,
}

pub const CLI_WORKBENCH_MAX_TERMINAL_INPUT: usize = 64 * 1024;

#[derive(Clone, Serialize, Deserialize)]
pub struct CliWorkbenchDraft {
    pub id: CliWorkbenchMessageId,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliWorkbenchDraftAction {
    MarkSubmitted,
    Cancel,
}

impl StartCliWorkbenchSession {
    pub fn valid_acp_options(&self) -> bool {
        match (&self.target, &self.acp) {
            (CliWorkbenchTarget::Acp { .. }, Some(options)) => options.valid_native_selection(),
            (CliWorkbenchTarget::Acp { .. }, None) => false,
            (_, options) => options.is_none(),
        }
    }
}

impl CliWorkbenchAcpOptions {
    /// The gateway separately checks the profile binding and the live catalog.
    pub fn valid_native_selection(&self) -> bool {
        self.acp_native_selection.as_ref().is_none_or(|selection| {
            self.model_source == AcpModelSource::CliLocal
                && self.model.is_none()
                && self.reasoning_effort.is_none()
                && self.employee_target.is_none()
                && selection.validate().is_ok()
        })
    }
}

impl CliWorkbenchSession {
    pub fn native_summary(&self) -> Option<CliWorkbenchNativeSummary> {
        self.acp_native_selection.as_ref().map(Into::into)
    }
}

impl CliWorkbenchRecoverySession {
    pub fn native_summary(&self) -> Option<CliWorkbenchNativeSummary> {
        self.acp_native_selection.as_ref().map(Into::into)
    }
}

/// Derived from intent only. Never echo raw option identifiers or values as labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CliWorkbenchNativeSummary {
    pub option_count: usize,
    pub has_model: bool,
}

impl From<&AcpNativeSelection> for CliWorkbenchNativeSummary {
    fn from(selection: &AcpNativeSelection) -> Self {
        Self {
            option_count: selection.values.len(),
            has_model: selection.values.iter().any(|entry| {
                matches!(entry.address, vw_api_acp_model::native_options::AcpNativeAddress::Model)
            }),
        }
    }
}

#[cfg(test)]
#[path = "cli_workbench_native_tests.rs"]
mod native_tests;
