//! Recover an ACP session whose selection lost its record ID.

use acp_storage::SessionIndexEntry;
use acp_types::SessionRecord;

use agent_config::schema::AcpAgentConfig;
use model_transport::RelayIdentity;

use super::{config::build_acp_command_line, model_source::profile::launch_reference};
#[cfg(windows)]
use config_runtime_paths::windows_private_dir::DirectoryGuard;

pub enum Launch<'a> {
    Managed(RelayIdentity),
    Local { agent: &'a str, config: &'a AcpAgentConfig },
}

pub struct RecoveredSession {
    pub generation: u64,
    pub record: SessionRecord,
    #[cfg(windows)]
    _directory: DirectoryGuard,
}

pub async fn recover_session(
    session: &str,
    identity: &str,
    cwd: &str,
    generation: u64,
    launch: &Launch<'_>,
    configure_native_scanner: impl FnOnce(&str, &mut AcpAgentConfig) -> anyhow::Result<()>,
) -> anyhow::Result<Option<RecoveredSession>> {
    #[cfg(windows)]
    let directory = DirectoryGuard::open(std::path::Path::new(cwd))?;
    let session_dir = acp_types::default_session_base_dir()
        .ok_or(acp_storage::SessionRepositoryError::HomeDirUnavailable)?;
    let index = match acp_storage::load_or_rebuild_session_index(session_dir).await {
        Ok(index) => index,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let Some((generation, entry)) =
        recover_from_index(&index.entries, session, identity, cwd, generation, launch)?
    else {
        return Ok(None);
    };

    let record = acp_storage::resolve_session_record(&entry.vwacp_record_id).await?;
    anyhow::ensure!(
        record.vwacp_record_id == entry.vwacp_record_id
            && record.acp_session_id == entry.acp_session_id
            && record.name == entry.name
            && record.cwd == cwd
            && record.agent_command == entry.agent_command
            && record.closed != Some(true),
        "ACP session record changed during recovery; retry the original session"
    );
    if let Launch::Local { agent, config } = launch {
        // Compare the saved launch without reusing its environment. The scanner's
        // injected skill view can be different on every request.
        let mut configured = (*config).clone();
        configure_native_scanner(agent, &mut configured)?;
        anyhow::ensure!(
            record.agent_config.as_ref().is_some_and(|saved| {
                saved.command == config.command
                    && saved.args == config.args
                    && config.env.iter().all(|(key, value)| saved.env.get(key) == Some(value))
                    && saved.env.keys().all(|key| configured.env.contains_key(key))
            }),
            "ACP session recovery requires its original local launch configuration"
        );
    }
    Ok(Some(RecoveredSession {
        generation,
        record,
        #[cfg(windows)]
        _directory: directory,
    }))
}

fn recover_from_index<'a>(
    entries: &'a [SessionIndexEntry],
    session: &str,
    identity: &str,
    cwd: &str,
    generation: u64,
    launch: &Launch<'_>,
) -> anyhow::Result<Option<(u64, &'a SessionIndexEntry)>> {
    let prefix = format!("{session}:acp-source-");
    let suffix = format!(":{identity}");
    let local_command = match launch {
        Launch::Local { config, .. } => Some(build_acp_command_line(config)),
        Launch::Managed(_) => None,
    };
    let mut scoped_history = false;
    let mut matches = Vec::new();
    for record in entries {
        if record.cwd != cwd || record.closed {
            continue;
        }
        let Some(scoped) = record.name.as_deref().and_then(|name| name.strip_prefix("vw-session:"))
        else {
            continue;
        };
        let Some(number) = scoped.strip_prefix(&prefix).and_then(|name| name.strip_suffix(&suffix))
        else {
            continue;
        };
        let Ok(candidate) = number.parse::<u64>() else { continue };
        if number != candidate.to_string() {
            continue;
        }
        scoped_history = true;
        if candidate > generation
            || record.acp_session_id.trim().is_empty()
            || record.vwacp_record_id.trim().is_empty()
        {
            continue;
        }
        let same_launch = match launch {
            Launch::Managed(identity) => {
                let mut identity = identity.clone();
                identity.session.insert_str(0, scoped);
                record.agent_command == launch_reference(&identity)?
            }
            Launch::Local { .. } => local_command.as_deref() == Some(record.agent_command.as_str()),
        };
        if same_launch {
            matches.push((candidate, record));
        }
    }

    matches.sort_unstable_by_key(|(generation, _)| std::cmp::Reverse(*generation));
    let Some(&(latest, record)) = matches.first() else {
        anyhow::ensure!(
            !scoped_history,
            "ACP session history exists but its original launch could not be verified"
        );
        return Ok(None);
    };
    anyhow::ensure!(
        matches.get(1).is_none_or(|(other, _)| *other != latest),
        "Multiple ACP records match the original session"
    );
    Ok(Some((latest, record)))
}

/// The gateway journals this reference before handing a prompt to the peer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkbenchAnchor {
    pub id: String,
    pub backend: String,
    pub installation_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkbenchReopenError {
    Busy,
    ShutdownUnconfirmed,
    MissingHistory,
    HistoryMismatch,
    HistoryUnavailable,
    InstallationUnavailable,
    AuthorizationRequired,
    Unsupported,
}

use WorkbenchReopenError as ReopenError;

/// Persist only the executable identity. The record's existing launch binding
/// is checked separately and its saved environment is never used to launch.
pub(super) fn installation_id(config: &AcpAgentConfig, cwd: &std::path::Path) -> Option<String> {
    use sha2::Digest;
    let command = std::path::Path::new(&config.command);
    let executable = if command.is_absolute() || command.components().count() > 1 {
        cwd.join(command)
    } else {
        shell_command::resolve_executable(&config.command)?
    }
    .canonicalize()
    .ok()?;
    let metadata = executable.metadata().ok()?;
    let modified = metadata.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    let mut digest = sha2::Sha256::new();
    digest.update(executable.as_os_str().as_encoded_bytes());
    digest.update(metadata.len().to_le_bytes());
    digest.update(modified.as_nanos().to_le_bytes());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        digest.update(metadata.dev().to_le_bytes());
        digest.update(metadata.ino().to_le_bytes());
    }
    Some(hex::encode(digest.finalize()))
}

pub(super) async fn workbench_record(
    selection: Option<&super::lifecycle::Selection>,
    anchor: &WorkbenchAnchor,
    cwd: &str,
    name: Option<&str>,
    command: &str,
) -> Result<SessionRecord, ReopenError> {
    let selection =
        selection.filter(|selection| selection.has_started()).ok_or(ReopenError::MissingHistory)?;
    if selection.agent != anchor.backend {
        return Err(ReopenError::HistoryMismatch);
    }
    let record = acp_storage::resolve_session_record(&selection.record_id).await.map_err(
        |error| match error {
            acp_storage::SessionRepositoryError::SessionNotFound(_) => ReopenError::MissingHistory,
            _ => ReopenError::HistoryUnavailable,
        },
    )?;
    if record.closed == Some(true) {
        return Err(ReopenError::MissingHistory);
    }
    if record.vwacp_record_id != selection.record_id
        || record.acp_session_id != anchor.id
        || record.cwd != cwd
        || record.name.as_deref() != name
        || record.agent_command != command
    {
        return Err(ReopenError::HistoryMismatch);
    }
    Ok(record)
}

pub(super) fn validate_workbench_model(
    saved: &super::lifecycle::Selection,
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
    model: Option<&str>,
) -> Result<(), ReopenError> {
    let stored = saved
        .model
        .provider_id
        .as_ref()
        .zip(saved.model.model.as_ref())
        .map(|(provider, model)| format!("{provider}/{model}"));
    if saved.model.source != source || model.is_some_and(|model| stored.as_deref() != Some(model)) {
        return Err(ReopenError::HistoryMismatch);
    }
    Ok(())
}

pub(super) async fn load_workbench_history(
    client: &acp_client::AcpClient,
    id: &str,
    cwd: &std::path::Path,
) -> Result<(), ReopenError> {
    #[cfg(windows)]
    let _directory = DirectoryGuard::open(cwd).map_err(|_| ReopenError::AuthorizationRequired)?;
    let load = client.load_session(id, cwd).await;
    let info = match load {
        Err(error) if classify_load_error(&error) == ReopenError::Unsupported => {
            client.resume_session(id, cwd).await
        }
        outcome => outcome,
    }
    .map_err(|error| classify_load_error(&error))?;
    if info.session_id != id || !client.has_reusable_session(id) {
        return Err(ReopenError::HistoryMismatch);
    }
    Ok(())
}

fn classify_load_error(error: &acp_types::AcpError) -> ReopenError {
    use acp_types::AcpError;
    match error {
        AcpError::LoadSession(message) | AcpError::ResumeSession(message) => {
            let message = message.to_ascii_lowercase();
            if message.starts_with("method not found")
                || message == "-32601"
                || message.contains("not supported")
                || message.contains("unsupported")
            {
                ReopenError::Unsupported
            } else if message.contains("not found")
                || message.contains("unknown session")
                || message.contains("no such session")
            {
                ReopenError::MissingHistory
            } else if message.contains("permission denied")
                || message.contains("unauthorized")
                || message.contains("authentication")
            {
                ReopenError::AuthorizationRequired
            } else {
                ReopenError::HistoryUnavailable
            }
        }
        AcpError::EmptyCommand | AcpError::Spawn(_) => ReopenError::InstallationUnavailable,
        AcpError::Prompt(message)
            if message.contains("permission") || message.contains("access") =>
        {
            ReopenError::AuthorizationRequired
        }
        _ => ReopenError::HistoryUnavailable,
    }
}

/// Reopen using current host configuration and an isolated, non-interactive ACP client.
pub async fn reopen_workbench_session<H: super::host::Host>(
    session: &str,
    cwd: &std::path::Path,
    anchor: &WorkbenchAnchor,
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
    model: &model_types::Model,
    provider: &model_types::Info,
    auth: Option<&agent_auth::Info>,
    options: &serde_json::Value,
) -> Result<(), ReopenError> {
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    let directory = cwd.to_str().ok_or(ReopenError::HistoryMismatch)?;
    #[cfg(windows)]
    let _directory = DirectoryGuard::open(cwd).map_err(|_| ReopenError::AuthorizationRequired)?;
    let _lock = super::lifecycle::try_lock(&H::tenant(), session, directory)
        .map_err(|_| ReopenError::Busy)?;
    let _lease = H::worktree_lease(cwd).map_err(|_| ReopenError::AuthorizationRequired)?;
    let selection = H::open_selection(session, directory)
        .and_then(|store| store.read())
        .map_err(|_| ReopenError::HistoryUnavailable)?
        .filter(|original| original.has_started())
        .ok_or(ReopenError::MissingHistory)?;
    let model_id = format!("{}/{}", model.provider_id, model.id);
    validate_workbench_model(
        &selection,
        source,
        (source == AcpModelSource::SessionModel).then_some(model_id.as_str()),
    )?;
    let mut cfg = H::config().await.map_err(|_| ReopenError::AuthorizationRequired)?;
    let (backend, config) = super::config::lookup_acp_command(&cfg, model, options)
        .ok_or(ReopenError::InstallationUnavailable)?;
    if backend != anchor.backend || backend == acp_agent_registry::EMPLOYEE_ACP_BACKEND {
        return Err(ReopenError::HistoryMismatch);
    }
    // Reopening has no active turn and cannot receive a current full-access grant.
    acp_client::AcpClient::ensure_desktop_native_access(&backend, false)
        .map_err(|_| ReopenError::Unsupported)?;
    let config = super::config::normalize_acp_agent_config(&backend, &config);
    if installation_id(&config, cwd).as_ref() != Some(&anchor.installation_id) {
        return Err(ReopenError::InstallationUnavailable);
    }
    let mut parsed = super::config::parse_acp_options::<H::Skills>(options, &backend, &config)
        .map_err(|_| ReopenError::AuthorizationRequired)?;
    H::bind_agent(session, &mut cfg).await.map_err(|_| ReopenError::AuthorizationRequired)?;
    H::agent_defaults(&cfg, options, &backend, cwd, &mut parsed, &serde_json::json!([]))
        .await
        .map_err(|_| ReopenError::AuthorizationRequired)?;

    let identity = super::lifecycle::session_identity(&H::tenant(), session, directory);
    let scoped = format!("{session}:acp-source-{}:{identity}", selection.generation);
    let profile = if source == AcpModelSource::SessionModel {
        super::request::validate_session_model(&backend, model, provider, auth)
            .map_err(|_| ReopenError::AuthorizationRequired)?;
        Some(
            H::prepare_launch(&backend, &config, model, &scoped)
                .await
                .map_err(|_| ReopenError::InstallationUnavailable)?,
        )
    } else {
        None
    };
    let mut launch = profile.as_ref().map_or(&config, |profile| profile.config()).clone();
    let name = super::session::acp_session_name(&scoped);
    let record = workbench_record(
        Some(&selection),
        anchor,
        directory,
        name.as_deref(),
        &super::session::record_command(&launch),
    )
    .await?;
    if source == AcpModelSource::CliLocal
        && !record.agent_config.as_ref().is_some_and(|saved| {
            saved.command == config.command
                && saved.args == config.args
                && config.env.iter().all(|(key, value)| saved.env.get(key) == Some(value))
        })
    {
        return Err(ReopenError::HistoryMismatch);
    }

    // Never publish replayed updates or give the restore client any workbench
    // child connection, host tools, terminal access, or approval callback.
    let mut offline = super::options::ParsedAcpOptions::<H::Skills>::default();
    offline.desktop_workspace = Some(cwd.to_path_buf());
    offline.permission_mode = Some(acp_types::PermissionMode::DenyAll);
    offline.non_interactive_permissions = Some(acp_types::NonInteractivePermissionPolicy::Deny);
    offline.auth_policy = Some(acp_types::AuthPolicy::Skip);
    launch.env.insert("SHIJU_WORKBENCH_CONTEXT".into(), String::new());
    launch.env.insert("VIBEWINDOW_SERVER_PASSWORD".into(), String::new());
    let peer = super::session::build_cached_acp_client::<H>(&backend, &launch, &offline);
    let loaded = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        load_workbench_history(&peer.client, &anchor.id, cwd),
    )
    .await
    .unwrap_or(Err(ReopenError::HistoryUnavailable))
    .and_then(|()| {
        if source == AcpModelSource::CliLocal {
            validate_native_model(&peer.client, &record)?;
        }
        Ok(())
    });
    tokio::time::timeout(std::time::Duration::from_secs(15), peer.client.close())
        .await
        .map_err(|_| ReopenError::ShutdownUnconfirmed)?
        .map_err(|_| ReopenError::ShutdownUnconfirmed)?;
    if peer.client.get_agent_lifecycle_snapshot().pid.is_some() {
        return Err(ReopenError::ShutdownUnconfirmed);
    }
    drop(profile);
    loaded
}

fn validate_native_model(
    peer: &acp_client::AcpClient,
    record: &SessionRecord,
) -> Result<(), ReopenError> {
    use acp_access_policy::session_mode_preference::{
        get_desired_config_options, get_desired_model_id,
    };
    let Some(info) = peer.session_capabilities(&record.acp_session_id) else { return Ok(()) };
    if let Some((models, desired)) =
        info.models.as_ref().zip(get_desired_model_id(record.vwacp.as_ref()))
        && models.current_model_id.0.as_ref() != desired
    {
        return Err(ReopenError::HistoryMismatch);
    }
    let desired = get_desired_config_options(record.vwacp.as_ref());
    for config in info
        .config_options
        .iter()
        .flatten()
        .filter(|option| super::controls::is_model_config(option))
    {
        if let agent_client_protocol::SessionConfigKind::Select(current) = &config.kind
            && desired
                .get(config.id.0.as_ref())
                .is_some_and(|model| model != current.current_value.0.as_ref())
        {
            return Err(ReopenError::HistoryMismatch);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;
