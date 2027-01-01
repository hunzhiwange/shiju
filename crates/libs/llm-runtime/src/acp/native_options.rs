//! Project live ACP declarations only. Never accept a catalog or trust decision from a client.
use acp_access_policy::session_mode_preference::{is_private_config, is_reasoning_config_id};
use acp_types::SessionCapabilities;
use agent_client_protocol::{
    SessionConfigKind, SessionConfigOption, SessionConfigOptionCategory as Category,
    SessionConfigSelectOption, SessionConfigSelectOptions,
};
use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::*};

/// Derived by the execution host from the resolved process, independently of its advertised name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NativeAccess {
    Restricted,
    Custom,
    VerifiedBuiltin,
}

fn category(option: &SessionConfigOption) -> Option<&str> {
    let id = option.id.0.as_ref();
    match &option.category {
        Some(Category::Model) => Some("model"),
        Some(Category::ThoughtLevel) => Some("thought_level"),
        Some(Category::Mode) => Some("mode"),
        Some(Category::Other(value))
            if matches!(value.as_str(), "effort" | "thinking")
                && (is_reasoning_config_id(id) || id == "thinking") =>
        {
            Some("thought_level")
        }
        Some(Category::Other(value)) => Some(value),
        None => match id {
            "model" | "mode" | "speed" => Some(id),
            "thinking" => Some("thought_level"),
            _ if is_reasoning_config_id(id) => Some("thought_level"),
            "context_window" | "context_length" => Some("model_config"),
            _ => None,
        },
        _ => None,
    }
}

fn choice(value: &SessionConfigSelectOption, group: Option<AcpNativeGroup>) -> AcpNativeChoice {
    AcpNativeChoice {
        id: value.value.to_string(),
        name: value.name.clone(),
        description: value.description.clone(),
        group,
        unavailable: false,
    }
}

fn selected(value: String) -> Option<AcpNativeValue> {
    (!value.is_empty()).then_some(AcpNativeValue::Select(value))
}

fn config(option: &SessionConfigOption, builtin: Option<&str>) -> AcpNativeOption {
    let id = option.id.0.as_ref();
    let category = match (id, category(option)) {
        ("ultracode" | "ultra-code", Some("model_config")) => Some("ultracode"),
        ("ultracode" | "ultra-code", None) if builtin == Some("claude") => Some("ultracode"),
        ("fast-mode" | "fast_mode" | "fastMode", None)
            if matches!(builtin, Some("claude" | "codex")) => Some("speed"),
        (_, category) => category,
    };
    let role = matches!(builtin, Some("opencode" | "kilocode"))
        && id == "mode"
        && category == Some("mode");
    // A private declaration can contain credentials in its current value, labels or choices.
    if is_private_config(option) && !role {
        return AcpNativeOption {
            address: AcpNativeAddress::Config(id.to_owned()),
            category: None,
            name: "Private".into(),
            description: None,
            kind: AcpNativeKind::Unsupported("private".into()),
            current: None,
            state: AcpNativeState::Default,
            read_only: Some(AcpNativeReadOnly::Permission),
        };
    }
    let (kind, current) = match &option.kind {
        SessionConfigKind::Boolean(value) => {
            (AcpNativeKind::Boolean, Some(AcpNativeValue::Boolean(value.current_value)))
        }
        SessionConfigKind::Select(select) => {
            let choices = match &select.options {
                SessionConfigSelectOptions::Ungrouped(items) => {
                    Some(items.iter().map(|v| choice(v, None)).collect())
                }
                SessionConfigSelectOptions::Grouped(groups) => Some(
                    groups
                        .iter()
                        .flat_map(|group| {
                            let label = AcpNativeGroup {
                                id: group.group.to_string(),
                                name: group.name.clone(),
                            };
                            group.options.iter().map(move |v| choice(v, Some(label.clone())))
                        })
                        .collect(),
                ),
                _ => None,
            };
            match choices {
                Some(items) => {
                    (AcpNativeKind::Select(items), selected(select.current_value.to_string()))
                }
                None => (AcpNativeKind::Unsupported("select".into()), None),
            }
        }
        _ => (AcpNativeKind::Unsupported("unknown".into()), None),
    };
    let read_only = if role {
        Some(AcpNativeReadOnly::Policy)
    } else if matches!(kind, AcpNativeKind::Unsupported(_)) {
        Some(AcpNativeReadOnly::UnsupportedType)
    } else if matches!(id, CLAUDE_FAST_MODE | CLAUDE_ULTRACODE) {
        Some(AcpNativeReadOnly::Policy)
    } else if id == "model" && category != Some("model") {
        Some(AcpNativeReadOnly::UnknownSemantics)
    } else {
        match category {
            Some("model") if matches!(kind, AcpNativeKind::Select(_)) => None,
            Some("thought_level" | "speed" | "model_config") => None,
            Some("ultracode") if matches!(id, "ultracode" | "ultra-code") => None,
            None | Some("_display" | "display" | "_custom")
                if matches!(
                    id,
                    "stream" | "verbosity" | "language" | "output_format" | "theme"
                ) =>
            {
                None
            }
            _ => Some(AcpNativeReadOnly::UnknownSemantics),
        }
    };
    AcpNativeOption {
        address: AcpNativeAddress::Config(id.to_owned()),
        category: category.map(str::to_owned),
        name: option.name.clone(),
        description: option.description.clone(),
        kind,
        current,
        state: AcpNativeState::Confirmed,
        read_only,
    }
}

fn legacy(
    address: AcpNativeAddress,
    category: &str,
    name: &str,
    current: String,
    choices: Vec<AcpNativeChoice>,
    read_only: Option<AcpNativeReadOnly>,
) -> AcpNativeOption {
    AcpNativeOption {
        address,
        category: Some(category.into()),
        name: name.into(),
        description: None,
        kind: AcpNativeKind::Select(choices),
        current: selected(current),
        state: AcpNativeState::Confirmed,
        read_only,
    }
}

/// The client advertises boolean support at initialize. Only a typed declaration enables it.
pub fn project_native_catalog(
    backend: &str,
    access: NativeAccess,
    source: AcpModelSource,
    info: &SessionCapabilities,
) -> Result<AcpNativeCatalog, AcpNativeError> {
    if source != AcpModelSource::CliLocal {
        return Err(AcpNativeError::SourceMismatch);
    }
    let builtin = (access == NativeAccess::VerifiedBuiltin).then_some(backend);
    let mut options: Vec<_> =
        info.config_options.iter().flatten().map(|o| config(o, builtin)).collect();
    if let Some(models) = &info.models
        && !options.iter().any(|o| o.category.as_deref() == Some("model"))
    {
        options.push(legacy(
            AcpNativeAddress::Model,
            "model",
            "Model",
            models.current_model_id.to_string(),
            models
                .available_models
                .iter()
                .map(|m| AcpNativeChoice {
                    id: m.model_id.to_string(),
                    name: m.name.clone(),
                    description: m.description.clone(),
                    group: None,
                    unavailable: false,
                })
                .collect(),
            None,
        ));
    }
    if let Some(modes) = &info.modes {
        let thinking = matches!(builtin, Some("pi" | "openclaw"));
        let role = matches!(builtin, Some("opencode" | "kilocode" | "deepagents"));
        let category = if thinking { "thought_level" } else { "mode" };
        let equivalent = if thinking {
            options.iter().any(|o| o.category.as_deref() == Some(category) && o.read_only.is_none())
        } else {
            info.config_options
                .iter()
                .flatten()
                .any(|o| o.category == Some(Category::Mode) || o.id.0.as_ref() == "mode")
        };
        if !equivalent {
            let safe = |id: &str| match builtin {
                Some("pi" | "openclaw") => {
                    matches!(id, "off" | "minimal" | "low" | "medium" | "high" | "xhigh")
                }
                Some("deepagents") => matches!(id, "agent" | "plan"),
                _ => false,
            };
            let lock = if safe(modes.current_mode_id.0.as_ref())
                && modes.available_modes.iter().all(|m| safe(m.id.0.as_ref()))
            {
                None
            } else if role {
                Some(AcpNativeReadOnly::Policy)
            } else {
                Some(AcpNativeReadOnly::UnknownSemantics)
            };
            options.push(legacy(
                AcpNativeAddress::Mode,
                category,
                "Mode",
                modes.current_mode_id.to_string(),
                modes
                    .available_modes
                    .iter()
                    .map(|m| AcpNativeChoice {
                        id: m.id.to_string(),
                        name: m.name.clone(),
                        description: m.description.clone(),
                        group: None,
                        unavailable: false,
                    })
                    .collect(),
                lock,
            ));
        }
    }
    for option in &mut options {
        if option.current.is_none() {
            option.state = AcpNativeState::Default;
        }
        if access == NativeAccess::Restricted || backend.eq_ignore_ascii_case("employee-acp") {
            option.read_only.get_or_insert(AcpNativeReadOnly::Policy);
        }
    }
    let catalog = AcpNativeCatalog { backend: backend.into(), options };
    catalog.validate()?;
    Ok(catalog)
}

pub fn validate_native_selection(
    backend: &str,
    access: NativeAccess,
    source: AcpModelSource,
    info: &SessionCapabilities,
    selection: &AcpNativeSelection,
) -> Result<(), AcpNativeError> {
    project_native_catalog(backend, access, source, info)?.validate_selection(selection)
}
