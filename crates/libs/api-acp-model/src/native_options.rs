//! Public native intent is independent of the agent's catalog and access policy.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_OPTIONS: usize = 64;
const MAX_CHOICES: usize = 4096;
const MAX_ID_BYTES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpNativeError {
    InvalidText,
    LimitExceeded,
    Duplicate,
    EmptySelection,
    InvalidType,
    InvalidChoice,
    SourceMismatch,
    BackendMismatch,
    ReadOnly,
    Stale,
    Busy,
    NotInstalled,
    LoginRequired,
    MissingDirectory,
    ConnectionRequired,
    PreviewUnavailable,
    Rejected,
    Timeout,
}

impl std::fmt::Display for AcpNativeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ACP native options: {self:?}")
    }
}
impl std::error::Error for AcpNativeError {}

fn check_text(s: &str, max: usize) -> Result<(), AcpNativeError> {
    if s.len() > max {
        return Err(AcpNativeError::LimitExceeded);
    }
    if s.trim().is_empty() || s.chars().any(char::is_control) {
        return Err(AcpNativeError::InvalidText);
    }
    Ok(())
}

fn deserialize_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let id = String::deserialize(d)?;
    check_text(&id, MAX_ID_BYTES).map_err(serde::de::Error::custom)?;
    Ok(id)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpNativeAddress {
    Model,
    Mode,
    Config(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AcpNativeValue {
    Select(String),
    Boolean(bool),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpNativeEntry {
    pub address: AcpNativeAddress,
    pub value: AcpNativeValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SelectionWire")]
pub struct AcpNativeSelection {
    pub backend: String,
    pub values: Vec<AcpNativeEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SelectionWire {
    backend: String,
    values: Vec<AcpNativeEntry>,
}

impl TryFrom<SelectionWire> for AcpNativeSelection {
    type Error = AcpNativeError;
    fn try_from(raw: SelectionWire) -> Result<Self, Self::Error> {
        let selection = Self { backend: raw.backend, values: raw.values };
        selection.validate()?;
        Ok(selection)
    }
}

impl AcpNativeSelection {
    /// Structural checks only. The gateway must also check binding, policy and the live catalog.
    pub fn validate(&self) -> Result<(), AcpNativeError> {
        check_text(&self.backend, MAX_ID_BYTES)?;
        if self.values.is_empty() {
            return Err(AcpNativeError::EmptySelection);
        }
        if self.values.len() > MAX_OPTIONS {
            return Err(AcpNativeError::LimitExceeded);
        }
        let mut seen = HashSet::new();
        for entry in &self.values {
            if !seen.insert(&entry.address) {
                return Err(AcpNativeError::Duplicate);
            }
            if let AcpNativeAddress::Config(id) = &entry.address {
                check_text(id, MAX_ID_BYTES)?;
                match id.trim().to_ascii_lowercase().replace(['-', '_', '.', ' '], "").as_str() {
                    "elevatedlevel" | "permission" | "permissions" | "permissionmode"
                    | "permissionlevel" | "approval" | "approvalpolicy" | "sandbox"
                    | "sandboxmode" | "apikey" | "token" | "accesstoken" | "password"
                    | "command" | "writable" => {
                        return Err(AcpNativeError::ReadOnly);
                    }
                    _ => {}
                }
            } else if matches!(entry.value, AcpNativeValue::Boolean(_)) {
                return Err(AcpNativeError::InvalidType);
            }
            if let AcpNativeValue::Select(id) = &entry.value {
                check_text(id, MAX_ID_BYTES)?;
            }
        }
        Ok(())
    }
}

pub const ACP_NATIVE_SELECTION: &str = "acp_native_selection";
/// Gateway-owned launch preferences, separate from ACP peer config IDs.
pub const CLAUDE_FAST_MODE: &str = "shiju.claude.fast";
pub const CLAUDE_ULTRACODE: &str = "shiju.claude.ultracode";

/// Omitted keeps the previous intent, null clears it, an object replaces it in full.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpNativePatch {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_patch"
    )]
    pub acp_native_selection: Option<Option<AcpNativeSelection>>,
}

pub fn deserialize_patch<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<AcpNativeSelection>>, D::Error> {
    Option::deserialize(d).map(Some)
}

impl AcpNativePatch {
    pub fn apply(self, current: &mut Option<AcpNativeSelection>) {
        if let Some(next) = self.acp_native_selection {
            *current = next;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpNativeGroup {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpNativeChoice {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub group: Option<AcpNativeGroup>,
    /// A fixed preset that the connected agent did not offer for this session.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unavailable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpNativeKind {
    Select(Vec<AcpNativeChoice>),
    Boolean,
    Unsupported(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpNativeReadOnly {
    Permission,
    UnknownSemantics,
    UnsupportedType,
    ConnectionRequired,
    Policy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpNativeState {
    Default,
    /// A draft choice from the gateway's bundled list. Check it against the live session before use.
    Preset,
    /// Saved by the gateway for the next launch, without a live peer readback.
    Scheduled,
    Pending,
    Acknowledged,
    Confirmed,
    Invalidated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpNativeOption {
    pub address: AcpNativeAddress,
    pub category: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub kind: AcpNativeKind,
    pub current: Option<AcpNativeValue>,
    pub state: AcpNativeState,
    pub read_only: Option<AcpNativeReadOnly>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "CatalogWire")]
pub struct AcpNativeCatalog {
    pub backend: String,
    pub options: Vec<AcpNativeOption>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogWire {
    backend: String,
    options: Vec<AcpNativeOption>,
}

impl TryFrom<CatalogWire> for AcpNativeCatalog {
    type Error = AcpNativeError;
    fn try_from(raw: CatalogWire) -> Result<Self, Self::Error> {
        let catalog = Self { backend: raw.backend, options: raw.options };
        catalog.validate()?;
        Ok(catalog)
    }
}

fn check_label(name: &str, description: Option<&str>) -> Result<(), AcpNativeError> {
    check_text(name, MAX_ID_BYTES)?;
    if let Some(description) = description.filter(|s| !s.is_empty()) {
        check_text(description, 4096)?;
    }
    Ok(())
}

impl AcpNativeCatalog {
    pub fn validate(&self) -> Result<(), AcpNativeError> {
        check_text(&self.backend, MAX_ID_BYTES)?;
        if self.options.len() > MAX_OPTIONS {
            return Err(AcpNativeError::LimitExceeded);
        }
        let mut addresses = HashSet::new();
        let mut remaining = MAX_CHOICES;
        for option in &self.options {
            if !addresses.insert(&option.address) {
                return Err(AcpNativeError::Duplicate);
            }
            if let AcpNativeAddress::Config(id) = &option.address {
                check_text(id, MAX_ID_BYTES)?;
            }
            if let Some(category) = &option.category {
                check_text(category, MAX_ID_BYTES)?;
            }
            check_label(&option.name, option.description.as_deref())?;
            match &option.kind {
                AcpNativeKind::Select(choices) => {
                    remaining = remaining
                        .checked_sub(choices.len())
                        .ok_or(AcpNativeError::LimitExceeded)?;
                    let mut ids = HashSet::new();
                    for choice in choices {
                        if !ids.insert(&choice.id) {
                            return Err(AcpNativeError::Duplicate);
                        }
                        check_text(&choice.id, MAX_ID_BYTES)?;
                        check_label(&choice.name, choice.description.as_deref())?;
                        if let Some(group) = &choice.group {
                            check_text(&group.id, MAX_ID_BYTES)?;
                            check_text(&group.name, MAX_ID_BYTES)?;
                        }
                    }
                    match &option.current {
                        Some(AcpNativeValue::Select(id)) => check_text(id, MAX_ID_BYTES)?,
                        Some(_) => return Err(AcpNativeError::InvalidType),
                        None => {}
                    }
                }
                AcpNativeKind::Boolean => {
                    if !matches!(option.address, AcpNativeAddress::Config(_))
                        || matches!(option.current, Some(AcpNativeValue::Select(_)))
                    {
                        return Err(AcpNativeError::InvalidType);
                    }
                }
                AcpNativeKind::Unsupported(kind) => {
                    check_text(kind, MAX_ID_BYTES)?;
                    if option.read_only.is_none() || option.current.is_some() {
                        return Err(AcpNativeError::InvalidType);
                    }
                }
            }
        }
        Ok(())
    }

    /// Use only with a fresh gateway projection, never a client-supplied catalog.
    pub fn validate_selection(&self, selection: &AcpNativeSelection) -> Result<(), AcpNativeError> {
        self.check_selection(selection, false)
    }

    /// A picker may retain a confirmed model from an older session even when it is
    /// absent from today's presets. Execution still requires strict live validation.
    pub fn validate_picker_selection(
        &self,
        selection: &AcpNativeSelection,
    ) -> Result<(), AcpNativeError> {
        self.check_selection(selection, true)
    }

    fn check_selection(
        &self,
        selection: &AcpNativeSelection,
        retain_current_model: bool,
    ) -> Result<(), AcpNativeError> {
        self.validate()?;
        selection.validate()?;
        if self.backend != selection.backend {
            return Err(AcpNativeError::BackendMismatch);
        }
        for entry in &selection.values {
            let option = self
                .options
                .iter()
                .find(|o| o.address == entry.address)
                .ok_or(AcpNativeError::Stale)?;
            if option.read_only.is_some() {
                return Err(AcpNativeError::ReadOnly);
            }
            match (&option.kind, &entry.value) {
                (AcpNativeKind::Boolean, AcpNativeValue::Boolean(_)) => {}
                (AcpNativeKind::Select(choices), AcpNativeValue::Select(id)) => {
                    let valid = match choices.iter().find(|choice| &choice.id == id) {
                        Some(choice) => !choice.unavailable,
                        None => {
                            retain_current_model
                                && option.category.as_deref() == Some("model")
                                && option.state == AcpNativeState::Confirmed
                                && option.current.as_ref() == Some(&entry.value)
                        }
                    };
                    if !valid {
                        return Err(AcpNativeError::InvalidChoice);
                    }
                }
                _ => return Err(AcpNativeError::InvalidType),
            }
        }
        Ok(())
    }
}

/// Project and profile identifiers are resolved on the execution host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcpNativeDraft {
    #[serde(deserialize_with = "deserialize_id")]
    pub project_id: String,
    #[serde(deserialize_with = "deserialize_id")]
    pub agent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum AcpNativeDraftRequest {
    Query(AcpNativeDraft),
    Preview { draft: AcpNativeDraft, acp_native_selection: AcpNativeSelection },
}

/// The session is bound by the route. Clearing is an explicit operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum AcpNativeSessionUpdate {
    Set { acp_native_selection: AcpNativeSelection },
    Clear,
}

/// Shared result for discovery, preview and session updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum AcpNativeResponse {
    Catalog(AcpNativeCatalog),
    NoCapability,
    Failed(AcpNativeError),
}
