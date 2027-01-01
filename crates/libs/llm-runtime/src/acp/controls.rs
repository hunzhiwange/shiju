use super::{native_apply, native_models};
use vw_api_acp_model::native_options::{AcpNativeCatalog, AcpNativeEntry, AcpNativeError, AcpNativeSelection, AcpNativeSessionUpdate, AcpNativeValue};
use vw_api_acp_model::acp_model_source::AcpModelSource;
use super::cache::{ACP_CLIENT_CACHE, CachedAcpClient};
use agent_client_protocol::{
    SessionConfigKind, SessionConfigOptionCategory, SessionConfigSelectOptions,
};
use std::sync::Arc;
use vw_api_acp_model::acp_session::{
    AcpChoice, AcpOptionKind, AcpSessionOption, AcpSessionOptions, AcpSessionSelection,
};

pub fn is_model_config(option: &agent_client_protocol::SessionConfigOption) -> bool {
    option.category == Some(SessionConfigOptionCategory::Model) || option.id.0.as_ref() == "model"
}

fn managed_effort_id(agent: &str) -> Option<&'static str> {
    match agent {
        "codex" | "copilot" => Some("reasoning_effort"),
        "opencode" | "claude" => Some("effort"),
        _ => None,
    }
}

pub fn is_managed_effort_config(
    agent: &str,
    option: &agent_client_protocol::SessionConfigOption,
) -> bool {
    managed_effort_id(agent) == Some(option.id.0.as_ref())
        && match agent {
            "claude" => matches!(
                option.category.as_ref(),
                Some(SessionConfigOptionCategory::Other(category)) if category == "effort"
            ),
            _ => option.category == Some(SessionConfigOptionCategory::ThoughtLevel),
        }
}

pub(super) const EFFORT_LEVELS: [&str; 9] = [
    "none", "off", "minimal", "low", "medium", "normal", "high", "xhigh", "max",
];

pub(super) fn managed_default_effort(
    agent: &str,
    options: &[agent_client_protocol::SessionConfigOption],
    supported: impl Fn(&str) -> bool,
) -> Option<(String, String)> {
    use acp_access_policy::session_mode_preference::{is_reasoning_config, validate_select_value};
    let mut candidates = options.iter().filter(|o| is_reasoning_config(o));
    let option = candidates.next()?;
    if candidates.next().is_some() || !is_managed_effort_config(agent, option) {
        return None;
    }
    let SessionConfigKind::Select(select) = &option.kind else { return None };
    let value = EFFORT_LEVELS.into_iter().find(|level| {
        validate_select_value(option, level).is_ok() && supported(level)
    })?;
    (select.current_value.0.as_ref() != value).then(|| (option.id.to_string(), value.to_owned()))
}

pub use acp_access_policy::session_mode_preference::is_private_config as is_permission_config;
use acp_access_policy::session_mode_preference::is_private_config_key as is_permission_config_id;

fn reject_public_permission_selection(
    kind: &AcpOptionKind,
    info: Option<&acp_types::SessionCapabilities>,
) -> Result<(), String> {
    let permission = match kind {
        AcpOptionKind::Mode => true,
        AcpOptionKind::Config { id } => {
            is_permission_config_id(id)
                || info.and_then(|info| info.config_options.as_ref()).is_some_and(|options| {
                    options
                        .iter()
                        .any(|option| option.id.0.as_ref() == id && is_permission_config(option))
                })
        }
        AcpOptionKind::Model => false,
    };
    if permission {
        return Err(
            "Native ACP permission controls are private; use the session full_access setting"
                .into(),
        );
    }
    Ok(())
}

pub fn native_advertised(info: acp_types::SessionCapabilities) -> AcpSessionOptions {
    let mut options = Vec::new();
    let config_options = info.config_options.unwrap_or_default();
    let has_category =
        |category| config_options.iter().any(|option| option.category.as_ref() == Some(&category));
    if let Some(models) = info.models
        && !config_options.iter().any(is_model_config)
    {
        options.push(AcpSessionOption {
            kind: AcpOptionKind::Model,
            name: "模型".into(),
            current: models.current_model_id.to_string(),
            choices: models
                .available_models
                .into_iter()
                .map(|m| AcpChoice { id: m.model_id.to_string(), name: m.name })
                .collect(),
        });
    }
    if let Some(modes) = info.modes
        && !has_category(SessionConfigOptionCategory::Mode)
    {
        options.push(AcpSessionOption {
            kind: AcpOptionKind::Mode,
            name: "模式".into(),
            current: modes.current_mode_id.to_string(),
            choices: modes
                .available_modes
                .into_iter()
                .map(|m| AcpChoice { id: m.id.to_string(), name: m.name })
                .collect(),
        });
    }
    for option in config_options {
        let SessionConfigKind::Select(select) = option.kind else { continue };
        let values = match select.options {
            SessionConfigSelectOptions::Ungrouped(values) => values,
            SessionConfigSelectOptions::Grouped(groups) => {
                groups.into_iter().flat_map(|g| g.options).collect()
            }
            _ => continue,
        };
        options.push(AcpSessionOption {
            kind: AcpOptionKind::Config { id: option.id.to_string() },
            name: option.name,
            current: select.current_value.to_string(),
            choices: values
                .into_iter()
                .map(|v| AcpChoice { id: v.value.to_string(), name: v.name })
                .collect(),
        });
    }
    options.retain(|option| !option.choices.is_empty());
    AcpSessionOptions { connected: true, options, ..Default::default() }
}

fn public_advertised(mut info: acp_types::SessionCapabilities) -> AcpSessionOptions {
    info.modes = None;
    if let Some(options) = info.config_options.as_mut() {
        options.retain(|option| !is_permission_config(option));
    }
    native_advertised(info)
}

fn native_read_only(info: acp_types::SessionCapabilities) -> AcpSessionOptions {
    let model_options = info
        .config_options
        .iter()
        .flatten()
        .filter(|option| is_model_config(option))
        .map(|option| option.id.to_string())
        .collect::<Vec<_>>();
    let mut options = public_advertised(info);
    for option in &mut options.options {
        let locked = match &option.kind {
            AcpOptionKind::Model => true,
            AcpOptionKind::Config { id } => model_options.contains(id),
            AcpOptionKind::Mode => false,
        };
        if locked {
            option.kind = AcpOptionKind::Model;
            option.choices.retain(|choice| choice.id == option.current);
        }
    }
    options
}

pub fn advertised(mut info: acp_types::SessionCapabilities) -> AcpSessionOptions {
    info.models = None;
    if let Some(options) = info.config_options.as_mut() {
        options.retain(|option| !is_model_config(option));
    }
    public_advertised(info)
}

pub fn project_options(
    host: &Host,
    info: Option<acp_types::SessionCapabilities>,
    selection: Option<&super::lifecycle::Selection>,
) -> AcpSessionOptions {
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    let source = selection.map_or(
        if info.is_some() { AcpModelSource::CliLocal } else { AcpModelSource::SessionModel },
        |value| value.model.source,
    );
    let mut options = info
        .map(|info| {
            if source == AcpModelSource::SessionModel {
                advertised(info)
            } else if let Some(saved) = selection.filter(|s| s.has_started()) {
                let Ok(catalog) = super::native_options::project_native_catalog(
                    &saved.agent, super::native_options::NativeAccess::Custom, source, &info,
                ) else { return native_read_only(info) };
                let mut result = public_advertised(info);
                result.options.retain(|o| catalog.options.iter().any(|item|
                    item.address == (&o.kind).into() && item.read_only.is_none()));
                result
            } else {
                native_read_only(info)
            }
        })
        .unwrap_or_default();
    options.acp_model_source = source;
    options.selected_model = selection.map(|value| {
        let mut model = value.model.clone();
        if value.has_started()
            && let Some((provider, id)) = model.provider_id.as_ref().zip(model.model.as_mut())
        {
            *id = format!("{provider}/{id}");
        }
        model
    });
    if let Some(selection) = selection {
        annotate_model_source(host, &mut options, &selection.agent);
    }
    options
}

pub fn annotate_model_source(host: &Host, options: &mut AcpSessionOptions, agent: &str) {
    options.model_source_capabilities = (host.capabilities)(agent);
    #[cfg(windows)]
    {
        options.verified_cli_release = None;
        options.verified_platform = None;
    }
    #[cfg(not(windows))]
    {
        options.verified_cli_release = (host.verified_release)(agent).map(str::to_owned);
        options.verified_platform =
            options.verified_cli_release.as_ref().map(|_| "Darwin arm64".into());
    }
    if options.selected_model.is_none() && !options.connected {
        use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
        options.acp_model_source = if options.model_source_capabilities.iter().any(|capability| {
            matches!(
                capability,
                AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel }
            )
        }) {
            AcpModelSource::SessionModel
        } else {
            AcpModelSource::CliLocal
        };
    }
}

fn annotate_access(
    options: &mut AcpSessionOptions,
    client: &acp_client::AcpClient,
    record: &acp_types::SessionRecord,
) {
    use acp_access_policy::{AccessPolicyReason, FullAccessSupport};
    use vw_api_acp_model::acp_session::{AcpAccessStatus, AcpAccessSupport};
    let (requested, support, explanation) =
        match client.session_access_policy(&record.acp_session_id) {
            Err(_) => (
                client.access_policy(None, None).full_access_requested,
                AcpAccessSupport::Failed,
                "权限同步尚未确认或会话已断开；请刷新或重试",
            ),
            Ok(policy) => {
                let (support, explanation) = match policy.support {
                    FullAccessSupport::Native => {
                        (AcpAccessSupport::Native, "当前原生权限控制已确认；仍受后端与组织策略约束")
                    }
                    FullAccessSupport::Partial => (
                        AcpAccessSupport::Partial,
                        "仅部分权限生效；原生工具与客户端权限边界不同，仍可能要求审批",
                    ),
                    FullAccessSupport::ClientOnly => (
                        AcpAccessSupport::ClientOnly,
                        "仅客户端工具审批自动批准；后端原生免审批未验证，仍可能要求确认",
                    ),
                    FullAccessSupport::Unavailable => (
                        AcpAccessSupport::Unavailable,
                        match policy.reason {
                            AccessPolicyReason::DeniedByHost => "执行主机策略拒绝工具权限",
                            _ => "按工作区安全边界审批；后端原生工具可能有额外限制",
                        },
                    ),
                };
                (policy.full_access_requested, support, explanation)
            }
        };
    if let Some(state) = native_apply::saved(record)
        && !state.needs_resync && options.acp_model_source == AcpModelSource::CliLocal
        && let Some(legacy) = state.acp_native_selection.iter().flat_map(|s| &s.values)
            .find(|e| e.address == vw_api_acp_model::native_options::AcpNativeAddress::Model)
        && let AcpNativeValue::Select(value) = &legacy.value
        && let Some(model) = options.options.iter_mut().find(|o| o.kind == AcpOptionKind::Model)
    {
        model.current.clone_from(value);
    }
    options.access_status = Some(AcpAccessStatus {
        requested,
        backend: client.agent_name().into(),
        version: client.agent_version(),
        support,
        explanation: explanation.into(),
    });
}

async fn session_record(
    host: &Host,
    session_id: &str,
    directory: &str,
    saved: Option<&super::lifecycle::Selection>,
) -> Result<Option<(acp_types::SessionRecord, Option<Arc<CachedAcpClient>>)>, String> {
    let identity = super::lifecycle::session_identity(&(host.tenant)(), session_id, directory);
    let scoped = saved.map(|s| format!("{session_id}:acp-source-{}:{identity}", s.generation));
    let name = (host.session_name)(scoped.as_deref().unwrap_or(session_id));
    let records = acp_storage::list_sessions().await.map_err(|e| e.to_string())?;
    let cache = ACP_CLIENT_CACHE.lock();
    let mut parked = None;
    for record in records {
        if saved.is_some_and(|selection| record.vwacp_record_id != selection.record_id)
            || record.name != name
            || record.cwd != directory
            || record.closed == Some(true)
        {
            continue;
        }
        if let Some(client) = cache.values().find(|c| {
            c.tenant == (host.tenant)()
                && saved.is_none_or(|s| c.client.agent_name() == s.agent && c.runtime_identity == scoped)
                && record.pid.is_some()
                && c.client.get_agent_lifecycle_snapshot().pid == record.pid
                && c.client.session_capabilities(&record.acp_session_id).is_some()
        }) {
            return Ok(Some((record, Some(client.clone()))));
        }
        // Only a bound record can identify the original program while disconnected.
        if saved.is_some() && parked.is_none() {
            parked = Some((record, None));
        }
    }
    Ok(parked)
}

async fn parked_effort_record(
    saved: &super::lifecycle::Selection,
    directory: &str,
) -> Result<Option<acp_types::SessionRecord>, String> {
    if !saved.has_started()
        || managed_effort_id(&saved.agent).is_none()
        || saved.model.source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
    {
        return Ok(None);
    }
    let record = acp_storage::resolve_session_record(&saved.record_id)
        .await
        .map_err(|error| error.to_string())?;
    Ok((record.vwacp_record_id == saved.record_id
        && record.cwd == directory
        && record.closed != Some(true)
        && record.agent_command.starts_with("vw-session-model:"))
    .then_some(record))
}

fn stored_effort<'a>(
    agent: &str,
    state: &'a acp_types::SessionAcpxState,
) -> Option<&'a agent_client_protocol::SessionConfigOption> {
    state.config_options.iter().flatten().find(|option| is_managed_effort_config(agent, option))
}

fn parked_effort_options(
    host: &Host,
    saved: &super::lifecycle::Selection,
    record: &acp_types::SessionRecord,
) -> AcpSessionOptions {
    let mut projected = project_options(host, None, Some(saved));
    let Some(state) = &record.vwacp else { return projected };
    let Some(option) = stored_effort(&saved.agent, state) else { return projected };
    let mut options = native_advertised(acp_types::SessionCapabilities {
        session_id: record.acp_session_id.clone(),
        models: None,
        modes: None,
        config_options: Some(vec![option.clone()]),
    })
    .options;
    let desired =
        state.desired_config_options.as_ref().and_then(|values| values.get(option.id.0.as_ref()));
    for option in &mut options {
        if let Some(desired) =
            desired.filter(|value| option.choices.iter().any(|choice| &choice.id == *value))
        {
            option.current.clone_from(desired);
        }
    }
    projected.options = options;
    projected
}

pub async fn read(host: &Host, session_id: &str, directory: &str) -> Result<AcpSessionOptions, String> {
    let selection = (host.open)(session_id, directory)
        .and_then(|store| store.read())
        .map_err(|e| e.to_string())?;
    let connection = session_record(host, session_id, directory, selection.as_ref()).await?;
    let info = connection
        .as_ref()
        .and_then(|(record, client)| client.as_ref()?.client.session_capabilities(&record.acp_session_id));
    let mut options = project_options(host, info, selection.as_ref());
    if let Some((record, Some(client))) = connection.as_ref() {
        annotate_access(&mut options, &client.client, record);
    } else if let Some(saved) = selection.as_ref()
        && let Some(record) = parked_effort_record(saved, directory).await?
    {
        options = parked_effort_options(host, saved, &record);
    }
    Ok(options)
}

/// Read native options or update a connected session. Never launches a process.
pub async fn native_session(
    host: &Host, session_id: &str, directory: &str, update: Option<AcpNativeSessionUpdate>,
) -> Result<AcpNativeCatalog, AcpNativeError> {
    bound_native_session(host, session_id, directory, None, update).await
}

pub async fn bound_native_session(
    host: &Host, session_id: &str, directory: &str, backend: Option<&str>,
    update: Option<AcpNativeSessionUpdate>,
) -> Result<AcpNativeCatalog, AcpNativeError> {
    let _session = super::lifecycle::try_lock(&(host.tenant)(), session_id, directory).map_err(|_| AcpNativeError::Busy)?;
    let saved = (host.open)(session_id, directory).and_then(|s| s.read()).map_err(|_| AcpNativeError::Rejected)?
        .filter(|s| s.has_started()).ok_or(AcpNativeError::ConnectionRequired)?;
    if backend.is_some_and(|expected| expected != saved.agent) {
        return Err(AcpNativeError::BackendMismatch);
    }
    if saved.model.source != AcpModelSource::CliLocal || saved.agent == acp_agent_registry::EMPLOYEE_ACP_BACKEND {
        return Err(AcpNativeError::SourceMismatch);
    }
    let (mut record, client) = session_record(host,session_id,directory,Some(&saved)).await
        .map_err(|_| AcpNativeError::Rejected)?.ok_or(AcpNativeError::ConnectionRequired)?;
    let presets = record.agent_config.as_ref()
        .and_then(|cfg| native_models::for_command(&saved.agent, cfg));
    let Some(client) = client else {
        let models = presets.filter(|_| update.is_none()).ok_or(AcpNativeError::ConnectionRequired)?;
        return native_models::present(AcpNativeCatalog { backend: saved.agent, options: vec![] }, models);
    };
    let _guard = client.prompt_lock.try_lock().map_err(|_| AcpNativeError::Busy)?;
    native_apply::migrate(&mut record, &saved.agent);
    let mut catalog = if let Some(update) = update {
        let patch = match update {
            AcpNativeSessionUpdate::Clear => None,
            AcpNativeSessionUpdate::Set { acp_native_selection } => Some(acp_native_selection),
        };
        native_apply::save(&client.client, &mut record, &saved.agent, Some(patch)).await?
    } else {
        native_apply::display(native_apply::catalog(&client.client, &record, &saved.agent)?, &record)
    };
    match presets {
        Some(models) => {
            let intent = native_apply::saved(&record).and_then(|s| s.acp_native_selection.as_ref());
            let cfg = record.agent_config.as_ref().ok_or(AcpNativeError::ConnectionRequired)?;
            super::native_modes::append(&mut catalog, cfg, intent, false)?;
            native_models::present(catalog, models)
        }
        None => Ok(catalog),
    }
}

pub async fn select(
    host: &Host,
    session_id: &str,
    directory: &str,
    selection: AcpSessionSelection,
) -> Result<AcpSessionOptions, String> {
    reject_public_permission_selection(&selection.kind, None)?;
    let _session_guard = super::lifecycle::try_lock(&(host.tenant)(), session_id, directory)?;
    let saved = (host.open)(session_id, directory)
        .and_then(|store| store.read())
        .map_err(|e| e.to_string())?;
    let Some((record, Some(client))) = session_record(host, session_id, directory, saved.as_ref()).await? else {
        let AcpOptionKind::Config { id } = &selection.kind else {
            return Err("ACP session is not connected".into());
        };
        let saved = saved.as_ref().ok_or("ACP session is not connected")?;
        let mut record =
            parked_effort_record(saved, directory).await?.ok_or("ACP session is not connected")?;
        let option = record
            .vwacp
            .as_ref()
            .and_then(|state| stored_effort(&saved.agent, state))
            .filter(|option| option.id.0.as_ref() == id)
            .ok_or("ACP option is unavailable for the current model source")?;
        let id =
            acp_access_policy::session_mode_preference::resolve_config_value(Some(std::slice::from_ref(option)), id, &selection.value)?;
        let original = record.clone();
        acp_access_policy::session_mode_preference::set_desired_config_option(&mut record, &id, &selection.value);
        if let Err(error) = acp_storage::write_session_record(&record).await {
            if let Err(restore) = acp_storage::write_session_record(&original).await {
                return Err(format!(
                    "Failed to save ACP selection: {error}; could not restore its saved value: {restore}"
                ));
            }
            return Err(format!("Failed to save ACP selection: {error}"));
        }
        return Ok(parked_effort_options(host, saved, &record));
    };
    let _guard = client
        .prompt_lock
        .try_lock()
        .map_err(|_| "ACP session is busy; retry after the current response")?;
    let mut record = record;
    let capabilities = client.client.session_capabilities(&record.acp_session_id);
    reject_public_permission_selection(&selection.kind, capabilities.as_ref())?;
    if let Some(saved) = saved.as_ref().filter(|s| s.has_started() && s.model.source == AcpModelSource::CliLocal) {
        native_apply::migrate(&mut record, &saved.agent);
        let cat = native_apply::catalog(&client.client, &record, &saved.agent).map_err(|e| e.to_string())?;
        let entry = AcpNativeEntry { address: (&selection.kind).into(), value: AcpNativeValue::Select(selection.value) };
        let selected = cat.options.iter().find(|o| o.address == entry.address).ok_or("ACP option unavailable")?;
        let mut values = native_apply::saved(&record).and_then(|s| s.acp_native_selection.as_ref())
            .map(|s| s.values.clone()).unwrap_or_default();
        values.retain(|old| {
            let category = cat.options.iter().find(|o| o.address == old.address).and_then(|o| o.category.as_deref());
            old.address != entry.address && selected.category.as_deref() != Some("model")
                && !(selected.category.as_deref() == Some("thought_level") && category == Some("thought_level"))
        });
        values.push(entry);
        let next = AcpNativeSelection { backend: saved.agent.clone(), values };
        native_apply::save(&client.client, &mut record, &saved.agent, Some(Some(next))).await.map_err(|e| e.to_string())?;
        let mut options = project_options(host, client.client.session_capabilities(&record.acp_session_id), Some(saved));
        annotate_access(&mut options, &client.client, &record);
        return Ok(options);
    }
    prepare_access_restore(&client.client, &mut record);
    let original_record = record.clone();
    let is_model = match &selection.kind {
        AcpOptionKind::Model => true,
        AcpOptionKind::Config { id } => capabilities
            .as_ref()
            .and_then(|info| info.config_options.as_ref())
            .is_some_and(|options| {
                options.iter().any(|option| option.id.0.as_ref() == id && is_model_config(option))
            }),
        AcpOptionKind::Mode => false,
    };
    if is_model {
        return Err("changing a session model requires a new session".into());
    }
    let visible = project_options(host, capabilities, saved.as_ref());
    if !visible.options.iter().any(|option| {
        option.kind == selection.kind
            && option.choices.iter().any(|choice| choice.id == selection.value)
    }) {
        return Err("ACP option is unavailable for the current model source".into());
    }
    let previous = visible
        .options
        .into_iter()
        .find(|option| option.kind == selection.kind)
        .map(|option| AcpSessionSelection { kind: option.kind, value: option.current });
    apply_selection(&client.client, &mut record, selection).await?;
    if let Err(error) = acp_storage::write_session_record(&record).await {
        if let Some(previous) = previous
            && let Err(rollback) = apply_selection(&client.client, &mut record, previous).await
        {
            return Err(format!(
                "Failed to save ACP selection: {error}; backend rollback also failed: {rollback}. Refresh the session options."
            ));
        }
        if let Err(restore) = acp_storage::write_session_record(&original_record).await {
            return Err(format!(
                "Failed to save ACP selection: {error}; could not restore its saved value: {restore}"
            ));
        }
        return Err(format!("Failed to save ACP selection: {error}"));
    }
    let mut options =
        project_options(host, client.client.session_capabilities(&record.acp_session_id), saved.as_ref());
    annotate_access(&mut options, &client.client, &record);
    Ok(options)
}

async fn apply_selection(
    client: &acp_client::AcpClient,
    record: &mut acp_types::SessionRecord,
    selection: AcpSessionSelection,
) -> Result<(), String> {
    let directory = record.cwd.clone();
    let info =
        client.session_capabilities(&record.acp_session_id).ok_or("ACP session is disconnected")?;
    let options = native_advertised(info);
    if !options
        .options
        .iter()
        .any(|o| o.kind == selection.kind && o.choices.iter().any(|v| v.id == selection.value))
    {
        return Err("ACP backend did not advertise this option value".into());
    }
    match selection.kind {
        AcpOptionKind::Mode => {
            client
                .set_session_mode(&record.acp_session_id, &directory, &selection.value)
                .await
                .map_err(|e| e.to_string())?;
            acp_access_policy::session_mode_preference::set_desired_mode_id(record, Some(&selection.value));
            if let Some(state) = record.vwacp.as_mut() {
                state.current_mode_id = Some(selection.value);
            }
        }
        AcpOptionKind::Model => {
            client
                .set_session_model(&record.acp_session_id, &directory, &selection.value)
                .await
                .map_err(|e| e.to_string())?;
            acp_access_policy::session_mode_preference::set_desired_model_id(record, Some(&selection.value));
            acp_access_policy::session_mode_preference::set_current_model_id(record, Some(&selection.value));
        }
        AcpOptionKind::Config { id } => {
            let response = client
                .set_session_config_option(
                    &record.acp_session_id,
                    &directory,
                    &id,
                    &selection.value,
                )
                .await
                .map_err(|e| e.to_string())?;
            acp_access_policy::session_mode_preference::set_desired_config_option(record, &id, &selection.value);
            acp_access_policy::session_mode_preference::sync_config_options(record, Some(response.config_options));
        }
    }
    Ok(())
}

pub fn has_saved_config_category(
    record: &acp_types::SessionRecord,
    category: SessionConfigOptionCategory,
) -> bool {
    let Some(state) = record.vwacp.as_ref() else {
        return false;
    };
    state.config_options.iter().flatten().any(|option| {
        option.category.as_ref() == Some(&category)
            && state
                .desired_config_options
                .as_ref()
                .is_some_and(|values| values.contains_key(option.id.0.as_ref()))
    })
}

pub fn prepare_access_restore(
    client: &acp_client::AcpClient,
    record: &mut acp_types::SessionRecord,
) {
    let Some(state) = record.vwacp.as_ref() else { return };
    let mode = state
        .desired_mode_id
        .as_ref()
        .map(|value| client.restricted_permission_value("mode", value).to_owned())
        .or_else(|| {
            state
                .current_mode_id
                .as_ref()
                .map(|value| client.restricted_permission_value("mode", value).to_owned())
        });
    let mut desired = acp_access_policy::session_mode_preference::get_desired_config_options(Some(state));
    for option in state.config_options.iter().flatten() {
        if (option.category == Some(SessionConfigOptionCategory::Mode)
            || matches!(option.id.0.as_ref(), "mode" | "edit_approval_policy"))
            && let SessionConfigKind::Select(select) = &option.kind
        {
            desired.entry(option.id.to_string()).or_insert_with(|| {
                client
                    .restricted_permission_value(
                        &option.id.to_string(),
                        &select.current_value.to_string(),
                    )
                    .to_owned()
            });
        }
    }
    if let Some(mode) = mode {
        acp_access_policy::session_mode_preference::set_desired_mode_id(record, Some(&mode));
    }
    for (id, value) in desired {
        acp_access_policy::session_mode_preference::set_desired_config_option(
            record,
            &id,
            client.restricted_permission_value(&id, &value),
        );
    }
}

pub struct Host {
    pub tenant: fn() -> vw_api_transport::TenantScope,
    pub open: fn(&str, &str) -> anyhow::Result<super::lifecycle::Store>,
    pub session_name: fn(&str) -> Option<String>,
    pub verified_release: fn(&str) -> Option<&'static str>,
    pub capabilities: fn(&str) -> Vec<vw_api_acp_model::acp_model_source::AcpModelSourceCapability>,
}

#[cfg(test)]
#[path = "host_migration_20_tests/controls.rs"]
mod host_migration_20_tests;
