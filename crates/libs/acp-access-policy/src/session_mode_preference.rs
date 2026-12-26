use std::collections::BTreeMap;

use agent_client_protocol::{
    SessionConfigKind, SessionConfigOption, SessionConfigOptionCategory,
    SessionConfigSelectOptions, SessionModelState,
};

use acp_types::{SessionAcpxState, SessionRecord, SessionStateOptions};

#[cfg(test)]
#[path = "session_mode_preference_tests.rs"]
mod session_mode_preference_tests;

fn empty_session_vwacp_state() -> SessionAcpxState {
    SessionAcpxState {
        current_mode_id: None,
        desired_mode_id: None,
        current_model_id: None,
        available_models: None,
        available_commands: None,
        config_options: None,
        desired_config_options: None,
        native_controls: None,
        session_options: None,
    }
}

fn empty_session_state_options() -> SessionStateOptions {
    SessionStateOptions { model: None, allowed_tools: None, max_turns: None }
}

fn ensure_vwacp_state(record: &mut SessionRecord) -> &mut SessionAcpxState {
    record.vwacp.get_or_insert_with(empty_session_vwacp_state)
}

pub fn normalize_mode_id(mode_id: Option<&str>) -> Option<String> {
    let trimmed = mode_id?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn normalize_model_id(model_id: Option<&str>) -> Option<String> {
    let trimmed = model_id?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn get_desired_mode_id(state: Option<&SessionAcpxState>) -> Option<String> {
    normalize_mode_id(state.and_then(|state| state.desired_mode_id.as_deref()))
}

pub fn set_desired_mode_id(record: &mut SessionRecord, mode_id: Option<&str>) {
    let normalized = normalize_mode_id(mode_id);
    let vwacp = ensure_vwacp_state(record);

    vwacp.desired_mode_id = normalized;
}

pub fn get_desired_model_id(state: Option<&SessionAcpxState>) -> Option<String> {
    normalize_model_id(
        state
            .and_then(|state| state.session_options.as_ref())
            .and_then(|options| options.model.as_deref()),
    )
}

pub fn set_desired_model_id(record: &mut SessionRecord, model_id: Option<&str>) {
    let normalized = normalize_model_id(model_id);
    let vwacp = ensure_vwacp_state(record);
    let mut session_options =
        vwacp.session_options.clone().unwrap_or_else(empty_session_state_options);

    session_options.model = normalized;

    if session_options.model.is_some()
        || session_options.allowed_tools.is_some()
        || session_options.max_turns.is_some()
    {
        vwacp.session_options = Some(session_options);
    } else {
        vwacp.session_options = None;
    }
}

pub fn set_current_model_id(record: &mut SessionRecord, model_id: Option<&str>) {
    let normalized = normalize_model_id(model_id);
    let vwacp = ensure_vwacp_state(record);

    vwacp.current_model_id = normalized.clone();
    if let Some(model_id) = normalized {
        for option in vwacp.config_options.iter_mut().flatten() {
            if (option.category == Some(SessionConfigOptionCategory::Model)
                || option.id.0.as_ref() == "model")
                && let SessionConfigKind::Select(select) = &mut option.kind
            {
                select.current_value = model_id.clone().into();
            }
        }
    }
}

pub fn sync_advertised_model_state(record: &mut SessionRecord, models: Option<&SessionModelState>) {
    let Some(models) = models else {
        return;
    };

    let vwacp = ensure_vwacp_state(record);
    vwacp.current_model_id = Some(models.current_model_id.to_string());
    vwacp.available_models =
        Some(models.available_models.iter().map(|model| model.model_id.to_string()).collect());
}

pub fn get_desired_config_options(state: Option<&SessionAcpxState>) -> BTreeMap<String, String> {
    state.and_then(|state| state.desired_config_options.clone()).unwrap_or_default()
}

pub fn set_desired_config_option(record: &mut SessionRecord, config_id: &str, value: &str) {
    let config_id = config_id.trim();
    let value = value.trim();
    if config_id.is_empty() || value.is_empty() {
        return;
    }
    ensure_vwacp_state(record)
        .desired_config_options
        .get_or_insert_with(BTreeMap::new)
        .insert(config_id.to_string(), value.to_string());
}

pub fn sync_config_options(record: &mut SessionRecord, options: Option<Vec<SessionConfigOption>>) {
    if let Some(options) = options {
        ensure_vwacp_state(record).config_options = Some(options);
    }
}

/// Old records can contain both model channels. Prefer the raw config key and
/// resolve its value against the newly advertised catalog only once.
pub fn take_saved_model(
    state: Option<&SessionAcpxState>,
    desired: &mut BTreeMap<String, String>,
    advertised: &[SessionConfigOption],
) -> Option<String> {
    let mut model = None;
    for option in advertised.iter().chain(state.into_iter().flat_map(|s| s.config_options.iter().flatten())) {
        if !is_private_config(option)
            && (option.category == Some(SessionConfigOptionCategory::Model) || option.id.0.as_ref() == "model")
            && let Some(value) = desired.remove(option.id.0.as_ref())
        {
            model.get_or_insert(value);
        }
    }
    let fallback = desired.remove("model");
    model.or(fallback).or_else(|| get_desired_model_id(state))
}

pub fn resolve_model_config_value(
    options: Option<&[SessionConfigOption]>,
    value: &str,
) -> Result<Option<String>, String> {
    let Some(options) = options else {
        return Ok(None);
    };
    let option = options
        .iter()
        .find(|option| option.category == Some(SessionConfigOptionCategory::Model))
        .or_else(|| options.iter().find(|option| option.id.0.as_ref() == "model"));
    if option.is_some_and(is_private_config) {
        return Err("Private ACP control cannot select a model".into());
    }
    option.map(|option| validate_select_value(option, value)).transpose()
}

/// Compare protocol identifiers only. Labels are untrusted presentation text.
pub fn is_private_config_key(key: &str) -> bool {
    let key: String =
        key.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    matches!(
        key.as_str(),
        "mode"
            | "auth"
            | "token"
            | "command"
            | "writable"
            | "yolo"
            | "provider"
            | "mcp"
            | "env"
            | "access"
            | "tools"
            | "role"
            | "agent"
            | "security"
    ) || [
        "permission",
        "approval",
        "sandbox",
        "elevated",
        "bravemode",
        "fullaccess",
        "policypreset",
        "authorization",
        "apikey",
        "password",
        "credential",
        "accesstoken",
        "secret",
        "allowlist",
        "accesslevel",
        "accessmode",
        "autonomy",
        "autoedit",
        "autoapprove",
        "allowedtools",
        "toolpolicy",
        "autonomous",
        "bypass",
        "toolaccess",
        "writemode",
        "autoconfirm",
        "trustmode",
    ]
    .iter()
    .any(|part| key.contains(*part))
}

pub fn is_private_config(option: &SessionConfigOption) -> bool {
    is_private_config_key(option.id.0.as_ref())
        || match &option.category {
            Some(SessionConfigOptionCategory::Mode) => true,
            Some(SessionConfigOptionCategory::Other(category)) => is_private_config_key(category),
            _ => false,
        }
}

pub fn is_reasoning_config_id(id: &str) -> bool {
    matches!(id, "reasoning_effort" | "thought_level" | "effort")
}

pub fn is_reasoning_config(option: &SessionConfigOption) -> bool {
    let id = option.id.0.as_ref();
    if id == "model"
        || is_private_config(option)
        || !matches!(&option.kind, SessionConfigKind::Select(_))
    {
        return false;
    }
    match option.category.as_ref() {
        Some(SessionConfigOptionCategory::ThoughtLevel) => true,
        Some(SessionConfigOptionCategory::Other(category)) => {
            category == "effort" && is_reasoning_config_id(id)
        }
        None => is_reasoning_config_id(id),
        _ => false,
    }
}

pub fn dedup_reasoning_aliases(
    config: &mut BTreeMap<String, String>,
    advertised: &[SessionConfigOption],
) -> bool {
    let selected = advertised
        .iter()
        .filter(|option| is_reasoning_config(option))
        .map(|option| option.id.0.as_ref())
        .find(|id| config.contains_key(*id))
        .or_else(|| {
            ["reasoning_effort", "thought_level", "effort"]
                .into_iter()
                .find(|id| config.contains_key(*id))
        });
    let Some(selected) = selected else { return false };
    config.retain(|id, _| id == selected || !is_reasoning_config_id(id));
    true
}

fn resolve_reasoning_config<'a>(
    options: &'a [SessionConfigOption],
    requested_id: &str,
) -> Result<Option<&'a SessionConfigOption>, String> {
    if let Some(exact) = options.iter().find(|option| option.id.0.as_ref() == requested_id) {
        return if is_reasoning_config(exact) {
            Ok(Some(exact))
        } else {
            Err(format!("Config option {requested_id} is not a reasoning effort selector"))
        };
    }

    let mut reasoning = options.iter().filter(|option| is_reasoning_config(option));
    let mut standard = reasoning
        .clone()
        .filter(|option| option.category == Some(SessionConfigOptionCategory::ThoughtLevel));
    let (first, alternate) = match standard.next() {
        Some(option) => (Some(option), standard.next()),
        None => (reasoning.next(), reasoning.next()),
    };
    if let (Some(first), Some(alternate)) = (first, alternate) {
        return Err(format!(
            "Ambiguous reasoning effort selector for {requested_id}: {}, {}",
            first.id, alternate.id
        ));
    }
    Ok(first)
}

pub fn is_unadvertised_reasoning_config(
    options: Option<&[SessionConfigOption]>,
    requested_id: &str,
) -> bool {
    is_reasoning_config_id(requested_id)
        && options.is_some_and(|options| {
            matches!(resolve_reasoning_config(options, requested_id), Ok(None))
        })
}

pub fn resolve_config_value(
    options: Option<&[SessionConfigOption]>,
    requested_id: &str,
    value: &str,
) -> Result<String, String> {
    let options = options.ok_or_else(|| {
        format!("Agent did not advertise session config options; cannot set {requested_id}")
    })?;
    let requested_id = requested_id.trim();
    let option = if is_reasoning_config_id(requested_id) {
        resolve_reasoning_config(options, requested_id)?
    } else {
        options.iter().find(|option| option.id.0.as_ref() == requested_id)
    }
    .ok_or_else(|| {
        let available =
            options.iter().map(|option| option.id.to_string()).collect::<Vec<_>>().join(", ");
        format!(
            "Agent did not advertise config option {requested_id}; available options: {available}"
        )
    })?;
    validate_select_value(option, value)
}

pub fn validate_select_value(option: &SessionConfigOption, value: &str) -> Result<String, String> {
    let SessionConfigKind::Select(select) = &option.kind else {
        return Err(format!("Config option {} does not accept named values", option.id));
    };
    let values = match &select.options {
        SessionConfigSelectOptions::Ungrouped(options) => {
            options.iter().map(|item| item.value.to_string()).collect::<Vec<_>>()
        }
        SessionConfigSelectOptions::Grouped(groups) => groups
            .iter()
            .flat_map(|group| group.options.iter().map(|item| item.value.to_string()))
            .collect(),
        _ => Vec::new(),
    };
    if values.iter().any(|candidate| candidate == value) {
        return Ok(option.id.to_string());
    }
    Err(format!(
        "Unsupported value {value} for config option {}; available values: {}",
        option.id,
        values.join(", ")
    ))
}
