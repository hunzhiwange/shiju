//! Fixed choices for the native model picker. Keep the protocol catalog intact for
//! live validation, readback and rollback in native_apply.
use acp_types::AcpAgentConfig;
use vw_api_acp_model::native_options::*;

pub(super) type Models = &'static [(&'static str, &'static str)];

// Codex presets in display order. The connected adapter determines availability.
const CODEX: Models = &[
    ("gpt-6.3-astra", "GPT-6.3 Astra"),
    ("gpt-6.2-sol", "GPT-6.2 Sol"),
    ("gpt-6.2-astra", "GPT-6.2 Astra"),
    ("gpt-6.1-terra", "GPT-6.1 Terra"),
    ("gpt-6.1-sol", "GPT-6.1 Sol"),
    ("gpt-6-astra", "GPT-6 Astra"),
    ("gpt-6-sol", "GPT-6 Sol"),
    ("gpt-6-luna", "GPT-6 Luna"),
    ("gpt-5.6-sol", "GPT-5.6 Sol"),
    ("gpt-5.6-terra", "GPT-5.6 Terra"),
    ("gpt-5.6-luna", "GPT-5.6 Luna"),
    ("gpt-5.5", "GPT-5.5"),
];
// Claude Code model IDs in display order. Its adapter advertises only aliases, so
// these are switched through session/set_model and confirmed by the readback.
const CLAUDE: Models = &[
    ("claude-opus-5-5", "Claude Opus 5.5"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
    ("claude-opus-5", "Claude Opus 5"),
    ("claude-sonnet-5", "Claude Sonnet 5"),
    ("claude-opus-4-8", "Claude Opus 4.8"),
    ("claude-opus-4-7", "Claude Opus 4.7"),
    ("claude-sonnet-4-6", "Claude Sonnet 4.6"),
    ("claude-opus-4-6", "Claude Opus 4.6"),
    ("claude-haiku-4-5", "Claude Haiku 4.5"),
];

pub(super) fn for_command(backend: &str, cfg: &AcpAgentConfig) -> Option<Models> {
    let key = acp_agent_registry::agent_registry::built_in_agent_key(backend)?;
    let models = match key {
        "codex" => CODEX,
        "claude" => CLAUDE,
        _ => return None,
    };
    // A project can register a different program under a built-in name.
    let builtin = acp_agent_registry::resolve_agent_spec(key)?;
    if cfg.args != builtin.args || cfg.env != builtin.env {
        return None;
    }
    // A saved command may use either the registry name or its resolved path.
    if !cfg.command.is_empty() && cfg.command == builtin.command {
        return Some(models);
    }
    let command = shell_command::resolve_executable(&builtin.command)?;
    (command == shell_command::resolve_executable(&cfg.command)?).then_some(models)
}

/// Presets the verified Claude adapter accepts as full IDs beyond its advertised aliases.
pub(super) fn direct(backend: &str, record: &acp_types::SessionRecord) -> Option<Models> {
    for_command(backend, record.agent_config.as_ref()?).filter(|models| *models == CLAUDE)
}

pub(super) fn is_direct(models: Models, value: &str) -> bool {
    models.iter().any(|&(id, _)| id == value)
}

/// Make direct presets selectable in a live catalog. The switch itself is still
/// confirmed against the adapter readback before it counts.
pub(super) fn accept_direct(catalog: &mut AcpNativeCatalog, models: Models) {
    for option in &mut catalog.options {
        if option.category.as_deref() != Some("model") {
            continue;
        }
        if let AcpNativeKind::Select(items) = &mut option.kind {
            for choice in choices(models, None) {
                if !items.iter().any(|item| item.id == choice.id) {
                    items.push(choice);
                }
            }
        }
    }
}

fn choices(models: Models, offered: Option<&[AcpNativeChoice]>) -> Vec<AcpNativeChoice> {
    models
        .iter()
        .map(|&(id, name)| AcpNativeChoice {
            id: id.into(),
            name: name.into(),
            description: None,
            group: None,
            unavailable: offered.is_some_and(|items| !items.iter().any(|item| item.id == id)),
        })
        .collect()
}

fn model_option(models: Models) -> AcpNativeOption {
    AcpNativeOption {
        address: AcpNativeAddress::Config("model".into()),
        category: Some("model".into()),
        name: "Model".into(),
        description: None,
        kind: AcpNativeKind::Select(choices(models, None)),
        current: None,
        state: AcpNativeState::Default,
        read_only: Some(AcpNativeReadOnly::ConnectionRequired),
    }
}

pub(super) fn preview(
    backend: &str,
    models: Models,
    intent: Option<&AcpNativeSelection>,
    cfg: &AcpAgentConfig,
) -> Result<AcpNativeResponse, AcpNativeError> {
    let model = model_option(models);
    let option = AcpNativeOption {
        current: intent
            .and_then(|s| s.values.iter().find(|e| e.address == model.address))
            .map(|entry| entry.value.clone()),
        state: AcpNativeState::Preset,
        read_only: None,
        ..model
    };
    let mut catalog = AcpNativeCatalog { backend: backend.into(), options: vec![option] };
    super::native_modes::append(&mut catalog, cfg, intent, true)?;
    if let Some(selection) = intent {
        catalog.validate_selection(selection)?;
    }
    Ok(AcpNativeResponse::Catalog(catalog))
}

/// Apply only to the response after a successful read or write. An absent model
/// control must never become writable just because the backend has presets.
pub(super) fn present(
    mut catalog: AcpNativeCatalog,
    models: Models,
) -> Result<AcpNativeCatalog, AcpNativeError> {
    let mut found = false;
    for option in &mut catalog.options {
        if option.category.as_deref() == Some("model") {
            found = true;
            if let AcpNativeKind::Select(items) = &mut option.kind {
                *items = choices(models, Some(items));
            }
        }
    }
    let model_id_in_use = catalog
        .options
        .iter()
        .any(|option| matches!(&option.address, AcpNativeAddress::Config(id) if id == "model"));
    if !found && !model_id_in_use {
        catalog.options.push(model_option(models));
    }
    catalog.validate()?;
    Ok(catalog)
}

#[cfg(test)]
#[path = "native_models_tests.rs"]
mod tests;
