//! Session-scoped Claude SDK settings are launch preferences. They are never
//! sent to session/set_config_option or treated as a peer readback.
use super::native_models;
use acp_client::ClaudeSessionSettings;
use acp_types::AcpAgentConfig;
use vw_api_acp_model::native_options::*;

pub(super) fn launch_entry(entry: &AcpNativeEntry) -> bool {
    matches!(&entry.address, AcpNativeAddress::Config(id) if matches!(id.as_str(), CLAUDE_FAST_MODE | CLAUDE_ULTRACODE))
}

pub(super) fn live_entries(intent: &AcpNativeSelection) -> std::borrow::Cow<'_, [AcpNativeEntry]> {
    if intent.values.iter().any(launch_entry) {
        std::borrow::Cow::Owned(
            intent.values.iter().filter(|e| !launch_entry(e)).cloned().collect(),
        )
    } else {
        std::borrow::Cow::Borrowed(&intent.values)
    }
}

pub(super) fn settings(
    backend: &str,
    config: Option<&AcpAgentConfig>,
    intent: Option<&AcpNativeSelection>,
) -> Result<ClaudeSessionSettings, AcpNativeError> {
    let mut settings = ClaudeSessionSettings::default();
    let Some(intent) = intent.filter(|s| s.values.iter().any(launch_entry)) else {
        return Ok(settings);
    };
    let cfg = config.ok_or(AcpNativeError::SourceMismatch)?;
    if backend != "claude"
        || intent.backend != backend
        || native_models::for_command(backend, cfg).is_none()
    {
        return Err(AcpNativeError::BackendMismatch);
    }
    intent.validate()?;
    for entry in intent.values.iter().filter(|e| launch_entry(e)) {
        let (AcpNativeAddress::Config(id), AcpNativeValue::Boolean(value)) =
            (&entry.address, &entry.value)
        else {
            return Err(AcpNativeError::InvalidType);
        };
        if id == CLAUDE_FAST_MODE {
            settings.fast_mode = Some(*value);
        } else if supports_ultracode(cfg) {
            settings.ultracode = Some(*value);
        } else {
            return Err(AcpNativeError::ReadOnly);
        }
    }
    Ok(settings)
}

// The adapter runs its own SDK. An unrelated Claude CLI on PATH does not
// establish support for newer settings in that SDK.
fn supports_ultracode(cfg: &AcpAgentConfig) -> bool {
    let Some(entry) = shell_command::resolve_executable(&cfg.command) else { return false };
    acp_access_policy::access_policy::claude::sdk_supports_ultracode(&entry)
}

fn toggle(
    id: &str,
    name: &str,
    category: &str,
    intent: Option<&AcpNativeSelection>,
    draft: bool,
) -> AcpNativeOption {
    let address = AcpNativeAddress::Config(id.into());
    let current = intent
        .and_then(|s| s.values.iter().find(|e| e.address == address))
        .map(|e| e.value.clone());
    AcpNativeOption {
        address,
        name: name.into(),
        category: Some(category.into()),
        description: None,
        kind: AcpNativeKind::Boolean,
        state: if draft {
            AcpNativeState::Preset
        } else if current.is_some() {
            AcpNativeState::Scheduled
        } else {
            AcpNativeState::Default
        },
        current,
        read_only: None,
    }
}

const CODEX_EFFORTS: &[(&str, &str)] =
    &[("low", "Low"), ("medium", "Medium"), ("high", "High"), ("xhigh", "Extra high")];
const CLAUDE_EFFORTS: &[(&str, &str)] = &[
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "Extra high"),
    ("max", "Max"),
];

// The adapters declare effort only after session/new. Offer the common levels
// in a draft; the first turn validates them against the live model.
fn preset_effort(
    id: &str,
    levels: &[(&str, &str)],
    intent: Option<&AcpNativeSelection>,
) -> AcpNativeOption {
    let address = AcpNativeAddress::Config(id.into());
    let current = intent
        .and_then(|s| s.values.iter().find(|e| e.address == address))
        .map(|e| e.value.clone());
    let choices = levels
        .iter()
        .map(|&(id, name)| AcpNativeChoice {
            id: id.into(),
            name: name.into(),
            group: None,
            description: None,
            unavailable: false,
        })
        .collect();
    AcpNativeOption {
        address,
        category: Some("thought_level".into()),
        name: "Reasoning effort".into(),
        description: None,
        kind: AcpNativeKind::Select(choices),
        current,
        state: AcpNativeState::Preset,
        read_only: None,
    }
}

pub(super) fn append(
    catalog: &mut AcpNativeCatalog,
    cfg: &AcpAgentConfig,
    intent: Option<&AcpNativeSelection>,
    draft: bool,
) -> Result<(), AcpNativeError> {
    if catalog.backend == "codex" && draft {
        let mut speed = toggle("fast-mode", "Fast", "speed", intent, true);
        // Keep old drafts typed as booleans. A new preset is checked against the
        // model's live options after the model change and before the first turn.
        if !matches!(speed.current, Some(AcpNativeValue::Boolean(_)))
            && acp_agent_registry::codex_speed_tiers_supported(&cfg.command)
        {
            speed.name = "Speed".into();
            speed.kind = AcpNativeKind::Select(
                [("standard", "Standard"), ("fast", "Fast"), ("ultrafast", "Ultrafast")]
                    .into_iter()
                    .map(|(id, name)| AcpNativeChoice {
                        id: id.into(),
                        name: name.into(),
                        group: None,
                        description: None,
                        unavailable: false,
                    })
                    .collect(),
            );
        }
        catalog.options.push(speed);
        catalog.options.push(preset_effort("reasoning_effort", CODEX_EFFORTS, intent));
    }
    if catalog.backend == "claude" {
        if !catalog.options.iter().any(|o| o.category.as_deref() == Some("speed")) {
            catalog.options.push(toggle(CLAUDE_FAST_MODE, "Fast", "speed", intent, draft));
        }
        if !catalog.options.iter().any(|o| o.category.as_deref() == Some("ultracode")) {
            let mut ultra = toggle(CLAUDE_ULTRACODE, "Ultracode", "ultracode", intent, draft);
            if !supports_ultracode(cfg) {
                ultra.read_only = Some(AcpNativeReadOnly::UnsupportedType);
            }
            catalog.options.push(ultra);
        }
        if draft && !catalog.options.iter().any(|o| o.category.as_deref() == Some("thought_level")) {
            catalog.options.push(preset_effort("effort", CLAUDE_EFFORTS, intent));
        }
    }
    catalog.validate()
}
