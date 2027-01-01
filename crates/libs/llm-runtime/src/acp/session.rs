use std::path::{Path, PathBuf};
use std::sync::Arc;

use acp_access_policy::session_mode_preference::set_desired_mode_id;
use acp_lifecycle::apply_lifecycle_snapshot_to_record;
use acp_storage::{create_session_conversation, write_session_record};
use acp_types::{
    AcpJsonRpcMessage, AcpSessionOptions, AuthPolicy, DEFAULT_EVENT_MAX_SEGMENTS,
    DEFAULT_EVENT_SEGMENT_MAX_BYTES, PermissionMode, SessionAcpxState, SessionEventLog,
    SessionRecord, SessionStateOptions, default_session_event_log, session_event_log,
};
use serde_json::json;
use tokio::sync::mpsc;

use super::host::{Host, SkillLease};
use super::model_source::profile::AcpLaunchProfile;
use super::options::ParsedAcpOptions;
use crate::Error;
use agent_config as config;

use super::cache::{ACP_CLIENT_CACHE, CachedAcpClient};
use super::config::build_acp_command_line;
use super::to_api_error;

pub struct CachedAcpClientEntry {
    pub request_owned: bool,
    pub key: String,
    pub client: Arc<CachedAcpClient>,
}

fn clone_non_empty_tools(entries: &[String]) -> Option<Vec<String>> {
    let allowed_tools = entries
        .iter()
        .filter_map(|value| {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        })
        .collect::<Vec<_>>();
    (!allowed_tools.is_empty()).then_some(allowed_tools)
}

pub fn should_abort(rx: Option<&tokio::sync::watch::Receiver<bool>>) -> bool {
    rx.is_some_and(|r| *r.borrow())
}

pub fn acp_session_name(session_id: &str) -> Option<String> {
    let trimmed = session_id.trim();
    (!trimmed.is_empty()).then(|| format!("vw-session:{trimmed}"))
}

/// A draft must use the execution host's project root. Never inherit a chat's
/// session identity, fallback cwd, or full-access grant.
pub(super) fn draft_workspace<H: Host>(
    requested: &Path,
) -> Result<PathBuf, vw_api_acp_model::native_options::AcpNativeError> {
    use vw_api_acp_model::native_options::AcpNativeError as Failure;
    if !requested.is_absolute() {
        return Err(Failure::MissingDirectory);
    }
    let root = requested.canonicalize().map_err(|_| Failure::MissingDirectory)?;
    if !root.is_dir() {
        return Err(Failure::MissingDirectory);
    }
    if let Some(context) = H::tool_context() {
        let workspace = H::scoped_workspace_context(&context)
            .and_then(|context| context.workspace)
            .and_then(|path| path.canonicalize().ok());
        if workspace.as_ref() != Some(&root) {
            return Err(Failure::ConnectionRequired);
        }
    }
    Ok(root)
}

pub fn desktop_workspace(
    context: &super::host::DesktopContext,
    session: &str,
    requested_cwd: Option<&Path>,
) -> Result<(PathBuf, PathBuf), Error> {
    if session.is_empty() || context.session != session {
        return Err(to_api_error("ACP desktop permissions require the current host session"));
    }
    let cwd = context
        .workspace
        .clone()
        .ok_or_else(|| to_api_error("ACP desktop permissions require a host workspace"))?;
    let root = cwd.canonicalize().map_err(to_api_error)?;
    if !root.is_dir()
        || requested_cwd.is_some_and(|path| path.canonicalize().ok().as_ref() != Some(&root))
    {
        return Err(to_api_error("ACP cwd does not match the host session workspace"));
    }
    Ok((cwd, root))
}

pub fn bind_desktop_access<S>(
    options: &mut ParsedAcpOptions<S>,
    workspace: PathBuf,
    current_full_grant: bool,
) {
    options.desktop_workspace = Some(workspace);
    let mode = match options.permission_mode {
        Some(PermissionMode::DenyAll) => PermissionMode::DenyAll,
        Some(PermissionMode::ApproveReads) => PermissionMode::ApproveReads,
        _ if options.full_access && current_full_grant => PermissionMode::ApproveAll,
        _ => PermissionMode::ApproveReads,
    };
    options.permission_mode = Some(mode);
    options.full_access = mode == PermissionMode::ApproveAll;
}

pub fn acp_client_cache_key<H: Host>(
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
    cwd: &Path,
    parsed_options: &ParsedAcpOptions<H::Skills>,
) -> String {
    let mut env = acp_cfg.env.iter().collect::<Vec<_>>();
    env.sort_by(|left, right| left.0.cmp(right.0));
    let mut session_options = parsed_options.session_options.clone();
    if let Some(tools) = session_options.as_mut().and_then(|options| options.allowed_tools.as_mut())
    {
        tools.sort();
    }

    let material = json!({
        "tenant": H::tenant(),
        "runtimeIdentity": parsed_options.runtime_identity,
        "skillMounts": parsed_options.skill_mounts,
        "skillRevision": parsed_options.skill_view.as_ref().map(|view| view.fingerprint()),
        "agentName": acp_agent_name,
        "command": acp_cfg.command,
        "args": acp_cfg.args,
        "env": env.into_iter().map(|(key, value)| json!([key, value])).collect::<Vec<_>>(),
        "cwd": cwd,
        "desktopWorkspace": parsed_options.desktop_workspace,
        "mcpServers": parsed_options.mcp_servers,
        "workflowMcp": parsed_options.workflow_mcp,
        "sessionMode": parsed_options.session_mode,
        "sessionConfigOptions": parsed_options.session_config_options,
        "permissionMode": parsed_options.permission_mode,
        "fullAccess": parsed_options.full_access,
        "nonInteractivePermissions": parsed_options.non_interactive_permissions,
        "authPolicy": parsed_options.auth_policy,
        "sessionOptions": session_options,
        "claudeFastMode": parsed_options.claude_settings.fast_mode,
        "claudeUltracode": parsed_options.claude_settings.ultracode,
    })
    .to_string();
    super::model_source::fingerprint(material.as_bytes())
}

pub struct SessionModelLeaseInput<'a, S> {
    pub scoped_session: &'a str,
    pub acp_agent_name: &'a str,
    pub base_acp_cfg: &'a config::schema::AcpAgentConfig,
    pub cwd: &'a Path,
    pub model: &'a model_types::Model,
    pub provider_info: &'a model_types::Info,
    pub auth_info: Option<&'a agent_auth::Info>,
    pub parsed_options: &'a ParsedAcpOptions<S>,
    pub openclaw_mcp: &'a serde_json::Map<String, serde_json::Value>,
    pub restricted_flags: u16,
    pub config_revision: u64,
}

fn credential_fingerprint(
    provider_info: &model_types::Info,
    auth_info: Option<&agent_auth::Info>,
) -> String {
    let mut env_keys = provider_info.env.iter().collect::<Vec<_>>();
    env_keys.sort();
    let env_values = env_keys.into_iter().map(|key| (key, agent_env::get(key))).collect::<Vec<_>>();
    let auth_payload = auth_info.and_then(|info| serde_json::to_value(info).ok());
    let material = json!({
        "providerKey": provider_info.key,
        "providerEnv": env_values,
        "auth": auth_payload,
    })
    .to_string();
    super::model_source::fingerprint(material.as_bytes())
}

pub fn session_model_lease_key<H: Host>(input: &SessionModelLeaseInput<'_, H::Skills>) -> String {
    let mut env = input.base_acp_cfg.env.iter().collect::<Vec<_>>();
    env.sort_by(|left, right| left.0.cmp(right.0));
    let mut session_options = input.parsed_options.session_options.clone();
    if let Some(tools) = session_options.as_mut().and_then(|options| options.allowed_tools.as_mut())
    {
        tools.sort();
    }
    let connection =
        input.model.connection().map(|conn| json!({ "id": conn.id, "revision": conn.revision }));
    let material = json!({
        "leaseVersion": 1,
        "tenant": H::tenant(),
        "scopedSession": input.scoped_session,
        "cwd": input.cwd,
        "agentName": input.acp_agent_name,
        "command": input.base_acp_cfg.command,
        "args": input.base_acp_cfg.args,
        "env": env.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "providerId": input.model.provider_id,
        "modelId": input.model.id,
        "modelStatus": input.model.status,
        "modelApi": input.model.api,
        "modelBinding": connection,
        "credentialFingerprint": credential_fingerprint(input.provider_info, input.auth_info),
        "configRevision": input.config_revision,
        "desktopWorkspace": input.parsed_options.desktop_workspace,
        "skillMounts": input.parsed_options.skill_mounts,
        "skillFingerprint": input.parsed_options.skill_view.as_ref().map(|view| view.fingerprint()),
        "mcpServers": input.parsed_options.mcp_servers,
        "openclawMcp": input.openclaw_mcp,
        "workflowMcp": input.parsed_options.workflow_mcp,
        "sessionMode": input.parsed_options.session_mode,
        "sessionConfigOptions": input.parsed_options.session_config_options,
        "permissionMode": input.parsed_options.permission_mode,
        "fullAccess": input.parsed_options.full_access,
        "nonInteractivePermissions": input.parsed_options.non_interactive_permissions,
        "authPolicy": input.parsed_options.auth_policy,
        "sessionOptions": session_options,
        "claudeFastMode": input.parsed_options.claude_settings.fast_mode,
        "claudeUltracode": input.parsed_options.claude_settings.ultracode,
        "restrictedFlags": input.restricted_flags,
    })
    .to_string();
    super::model_source::fingerprint(material.as_bytes())
}

fn collect_expired_leased_clients() -> Vec<Arc<CachedAcpClient>> {
    let mut cache = ACP_CLIENT_CACHE.lock();
    let expired_keys = cache
        .iter()
        .filter(|(_, client)| client.is_session_model_leased() && client.is_idle_expired())
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    expired_keys.into_iter().filter_map(|key| cache.remove(&key)).collect()
}

pub async fn sweep_expired_leased_clients() {
    for client in collect_expired_leased_clients() {
        let _guard = client.prompt_lock.lock().await;
        let _ = client.client.close().await;
    }
}

pub(super) async fn find_reusable_session_model_client(
    tenant: &vw_api_transport::TenantScope,
    scoped_session: &str,
    lease_key: &str,
) -> Option<(CachedAcpClientEntry, Arc<AcpLaunchProfile>, config::schema::AcpAgentConfig)> {
    sweep_expired_leased_clients().await;

    let (matching, stale) = {
        let mut cache = ACP_CLIENT_CACHE.lock();
        let mut matching = None;
        let mut stale_keys = Vec::new();
        for (key, client) in cache.iter() {
            if client.tenant != *tenant
                || client.runtime_identity.as_deref() != Some(scoped_session)
                || !client.is_session_model_leased()
            {
                continue;
            }
            if client.session_model_lease_key.as_deref() == Some(lease_key)
                && client.is_lease_valid()
                && matching.is_none()
            {
                matching = Some((key.clone(), Arc::clone(client)));
            } else {
                stale_keys.push(key.clone());
            }
        }
        let stale = stale_keys.into_iter().filter_map(|key| cache.remove(&key)).collect::<Vec<_>>();
        (matching, stale)
    };

    for client in stale {
        let _guard = client.prompt_lock.lock().await;
        let _ = client.client.close().await;
    }

    let (key, client) = matching?;
    let (profile, resolved_cfg) = {
        let _guard = client.prompt_lock.lock().await;
        if !client.is_lease_valid() {
            let removed = {
                let mut cache = ACP_CLIENT_CACHE.lock();
                if cache.get(&key).is_some_and(|existing| Arc::ptr_eq(existing, &client)) {
                    cache.remove(&key)
                } else {
                    None
                }
            };
            if let Some(stale_client) = removed {
                let _ = stale_client.client.close().await;
            }
            return None;
        }
        let profile = client.launch_profile.as_ref().map(Arc::clone)?;
        let resolved_cfg = client.resolved_acp_cfg.clone()?;
        (profile, resolved_cfg)
    };
    Some((CachedAcpClientEntry { request_owned: false, key, client }, profile, resolved_cfg))
}

#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
pub(super) fn register_leased_session_model_client<H: Host>(
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
    cwd: &Path,
    parsed_options: &ParsedAcpOptions<H::Skills>,
    auggie_sandbox: Option<acp_client::AuggieSandbox>,
    hermes_sandbox: Option<acp_client::HermesSandbox>,
    droid_sandbox: Option<acp_client::DroidSandbox>,
    kilocode_sandbox: Option<acp_client::KilocodeSandbox>,
    opencode_sandbox: Option<acp_client::OpenCodeSandbox>,
    openclaw_sandbox: Option<acp_client::OpenClawSandbox>,
    profile: Arc<AcpLaunchProfile>,
    lease_key: String,
    idle_ttl: std::time::Duration,
) -> CachedAcpClientEntry {
    let mut key = acp_client_cache_key::<H>(acp_agent_name, acp_cfg, cwd, parsed_options);
    if let Some(sandbox) = profile.vtcode_linux_sandbox.as_ref() {
        key.push_str(&super::model_source::fingerprint(
            sandbox.model_config.as_os_str().as_encoded_bytes(),
        ));
    }
    let client = build_cached_acp_client_inner::<H>(
        acp_agent_name,
        acp_cfg,
        parsed_options,
        auggie_sandbox,
        hermes_sandbox,
        droid_sandbox,
        kilocode_sandbox,
        opencode_sandbox,
        openclaw_sandbox,
        Some(profile.as_ref()),
        Some(Arc::clone(&profile)),
        Some(acp_cfg.clone()),
        Some(lease_key),
        Some(idle_ttl),
    );
    let mut cache = ACP_CLIENT_CACHE.lock();
    cache.insert(key.clone(), Arc::clone(&client));
    CachedAcpClientEntry { request_owned: false, key, client }
}

pub(super) fn schedule_session_model_idle_eviction(entry: &CachedAcpClientEntry, generation: u64) {
    let Some(ttl) = entry.client.idle_ttl() else {
        return;
    };
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let key = entry.key.clone();
    let weak = Arc::downgrade(&entry.client);
    runtime.spawn(async move {
        tokio::time::sleep(ttl).await;
        evict_idle_leased_client_if_unused(&key, &weak, generation, ttl).await;
    });
}

async fn evict_idle_leased_client_if_unused(
    key: &str,
    weak: &std::sync::Weak<CachedAcpClient>,
    expected_generation: u64,
    ttl: std::time::Duration,
) {
    let Some(client) = weak.upgrade() else {
        return;
    };
    if client.use_generation() != expected_generation {
        return;
    }
    let Ok(_prompt_guard) = client.prompt_lock.try_lock() else {
        return;
    };
    if client.use_generation() != expected_generation || client.last_used_at.lock().elapsed() < ttl
    {
        return;
    }
    let removed = {
        let mut cache = ACP_CLIENT_CACHE.lock();
        if cache.get(key).is_some_and(|existing| Arc::ptr_eq(existing, &client)) {
            cache.remove(key)
        } else {
            None
        }
    };
    if let Some(removed_client) = removed {
        let _ = removed_client.client.close().await;
    }
}

pub async fn evict_cached_acp_client(entry: &CachedAcpClientEntry) {
    let removed = {
        let mut cache = ACP_CLIENT_CACHE.lock();
        if cache.get(&entry.key).is_some_and(|existing| Arc::ptr_eq(existing, &entry.client)) {
            cache.remove(&entry.key)
        } else {
            None
        }
    };
    if let Some(client) = removed {
        let _ = client.client.close().await;
    }
}

fn launch_reference(cfg: &config::schema::AcpAgentConfig) -> Option<&str> {
    cfg.env.get(super::model_source::profile::REFERENCE_ENV).map(String::as_str)
}

pub(super) fn record_command(cfg: &config::schema::AcpAgentConfig) -> String {
    launch_reference(cfg).map(str::to_owned).unwrap_or_else(|| build_acp_command_line(cfg))
}

fn normalize_session_name(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn build_cached_acp_client<H: Host>(
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
    parsed_options: &ParsedAcpOptions<H::Skills>,
) -> Arc<CachedAcpClient> {
    build_cached_acp_client_with_approval::<H>(
        acp_agent_name,
        acp_cfg,
        parsed_options,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    )
}

#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
fn build_cached_acp_client_with_approval<H: Host>(
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
    parsed_options: &ParsedAcpOptions<H::Skills>,
    auggie_sandbox: Option<acp_client::AuggieSandbox>,
    hermes_sandbox: Option<acp_client::HermesSandbox>,
    droid_sandbox: Option<acp_client::DroidSandbox>,
    kilocode_sandbox: Option<acp_client::KilocodeSandbox>,
    opencode_sandbox: Option<acp_client::OpenCodeSandbox>,
    openclaw_sandbox: Option<acp_client::OpenClawSandbox>,
    profile: Option<&AcpLaunchProfile>,
) -> Arc<CachedAcpClient> {
    build_cached_acp_client_inner::<H>(
        acp_agent_name,
        acp_cfg,
        parsed_options,
        auggie_sandbox,
        hermes_sandbox,
        droid_sandbox,
        kilocode_sandbox,
        opencode_sandbox,
        openclaw_sandbox,
        profile,
        None,
        None,
        None,
        None,
    )
}

#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
fn build_cached_acp_client_inner<H: Host>(
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
    parsed_options: &ParsedAcpOptions<H::Skills>,
    auggie_sandbox: Option<acp_client::AuggieSandbox>,
    hermes_sandbox: Option<acp_client::HermesSandbox>,
    droid_sandbox: Option<acp_client::DroidSandbox>,
    kilocode_sandbox: Option<acp_client::KilocodeSandbox>,
    opencode_sandbox: Option<acp_client::OpenCodeSandbox>,
    openclaw_sandbox: Option<acp_client::OpenClawSandbox>,
    profile: Option<&AcpLaunchProfile>,
    retained_profile: Option<Arc<AcpLaunchProfile>>,
    resolved_acp_cfg: Option<config::schema::AcpAgentConfig>,
    session_model_lease_key: Option<String>,
    idle_ttl: Option<std::time::Duration>,
) -> Arc<CachedAcpClient> {
    let permission_confirmation =
        Arc::new(parking_lot::Mutex::new(None::<acp_host_io::permissions::PermissionConfirmation>));
    let active_confirmation = permission_confirmation.clone();
    let output_tx =
        Arc::new(parking_lot::Mutex::new(None::<mpsc::UnboundedSender<AcpJsonRpcMessage>>));
    let callback_output_tx = output_tx.clone();
    let callback = Arc::new(move |_direction, message| {
        H::observe_rpc(_direction, &message);
        if let Some(tx) = callback_output_tx.lock().as_ref() {
            let _ = tx.send(message);
        }
    });

    let client = acp_client::AcpClient::new(
        acp_agent_name.to_string(),
        acp_types::AcpAgentConfig {
            command: acp_cfg.command.clone(),
            args: acp_cfg.args.clone(),
            env: acp_cfg.env.clone(),
        },
    )
    .with_skill_mounts(
        (!parsed_options.skill_mounts.is_empty() || matches!(acp_agent_name, "codex" | "claude"))
            .then(|| acp_types::SessionMountSelection {
                version: 1,
                skills: parsed_options
                    .skill_mounts
                    .iter()
                    .map(|mount| acp_types::SessionSkillMount {
                        name: mount.name.clone(),
                        path: parsed_options
                            .skill_view
                            .as_ref()
                            .map(|view| {
                                view.root().join(&mount.name).to_string_lossy().into_owned()
                            })
                            .unwrap_or_else(|| mount.path.clone()),
                    })
                    .collect(),
            }),
        parsed_options
            .skill_view
            .as_ref()
            .map(|view| Arc::new(view.clone()) as Arc<dyn acp_client::SkillMountLease>),
    )
    .with_desktop_workspace(parsed_options.desktop_workspace.clone())
    .with_mcp_servers(super::skill_mounts::auggie::protocol_mcp_servers(
        auggie_sandbox.as_ref(),
        &parsed_options.mcp_servers,
    ))
    .with_workflow_mcp(parsed_options.workflow_mcp.clone())
    .with_auggie_sandbox(auggie_sandbox)
    .with_hermes_sandbox(hermes_sandbox)
    .with_droid_sandbox(droid_sandbox)
    .with_kilocode_sandbox(kilocode_sandbox)
    .with_opencode_sandbox(opencode_sandbox)
    .with_openclaw_sandbox(openclaw_sandbox)
    .with_vtcode_linux_sandbox(profile.and_then(|profile| profile.vtcode_linux_sandbox.clone()))
    .with_managed_mcp_approval(
        profile
            .and_then(|profile| profile.managed_mcp.as_ref())
            .map(|(_, approve)| approve.clone()),
    )
    .with_permission_mode(parsed_options.permission_mode.unwrap_or(if parsed_options.full_access {
        PermissionMode::ApproveAll
    } else {
        PermissionMode::ApproveReads
    }))
    .with_full_access(parsed_options.full_access)
    .with_non_interactive_permissions(parsed_options.non_interactive_permissions)
    .with_permission_confirmation(Arc::new(move |title, arguments| {
        let active = active_confirmation.lock().clone();
        Box::pin(async move {
            match active {
                Some(confirm) => confirm(title, arguments).await,
                None => false,
            }
        })
    }))
    .with_auth_policy(parsed_options.auth_policy.unwrap_or(AuthPolicy::Skip))
    .with_session_options(parsed_options.session_options.clone())
    .with_claude_settings(parsed_options.claude_settings)
    .with_acp_output_message_callback(Some(callback))
    .with_verbose(false);

    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    let client = if let Some(snapshot) = profile.and_then(|profile| profile.sigit_skill.clone()) {
        client.with_sigit_skill_snapshot(snapshot)
    } else {
        client
    };

    Arc::new(CachedAcpClient {
        worktree_use: Default::default(),
        permission_confirmation,
        tenant: H::tenant(),
        runtime_identity: parsed_options.runtime_identity.clone(),
        client: Arc::new(client),
        validate_skill_view: parsed_options.skill_view.clone().map(|view| {
            Box::new(move || view.validate()) as Box<dyn Fn() -> Result<(), Error> + Send + Sync>
        }),
        prompt_lock: Arc::new(tokio::sync::Mutex::new(())),
        output_tx,
        launch_profile: retained_profile,
        resolved_acp_cfg,
        session_model_lease_key,
        last_used_at: parking_lot::Mutex::new(web_time::Instant::now()),
        idle_ttl,
        use_generation: std::sync::atomic::AtomicU64::new(0),
    })
}

pub fn get_cached_acp_client<H: Host>(
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
    cwd: &Path,
    parsed_options: &ParsedAcpOptions<H::Skills>,
) -> CachedAcpClientEntry {
    get_cached_acp_client_with_approval::<H>(
        acp_agent_name,
        acp_cfg,
        cwd,
        parsed_options,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    )
}

#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
pub(super) fn get_cached_acp_client_with_approval<H: Host>(
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
    cwd: &Path,
    parsed_options: &ParsedAcpOptions<H::Skills>,
    auggie_sandbox: Option<acp_client::AuggieSandbox>,
    hermes_sandbox: Option<acp_client::HermesSandbox>,
    droid_sandbox: Option<acp_client::DroidSandbox>,
    kilocode_sandbox: Option<acp_client::KilocodeSandbox>,
    opencode_sandbox: Option<acp_client::OpenCodeSandbox>,
    openclaw_sandbox: Option<acp_client::OpenClawSandbox>,
    profile: Option<&AcpLaunchProfile>,
) -> CachedAcpClientEntry {
    let mut key = acp_client_cache_key::<H>(acp_agent_name, acp_cfg, cwd, parsed_options);
    if let Some(sandbox) = profile.and_then(|profile| profile.vtcode_linux_sandbox.as_ref()) {
        key.push_str(&super::model_source::fingerprint(
            sandbox.model_config.as_os_str().as_encoded_bytes(),
        ));
    }
    let mut cache = ACP_CLIENT_CACHE.lock();
    if let Some(existing) = cache.get(&key) {
        return CachedAcpClientEntry {
            request_owned: launch_reference(acp_cfg).is_some(),
            key,
            client: existing.clone(),
        };
    }

    let client = build_cached_acp_client_with_approval::<H>(
        acp_agent_name,
        acp_cfg,
        parsed_options,
        auggie_sandbox,
        hermes_sandbox,
        droid_sandbox,
        kilocode_sandbox,
        opencode_sandbox,
        openclaw_sandbox,
        profile,
    );
    cache.insert(key.clone(), client.clone());
    CachedAcpClientEntry { request_owned: launch_reference(acp_cfg).is_some(), key, client }
}

pub async fn stop_incompatible_cached_clients<H: Host>(
    agent: &str,
    config: &config::schema::AcpAgentConfig,
    cwd: &Path,
    options: &ParsedAcpOptions<H::Skills>,
) -> Result<(), Error> {
    let Some(owner) = &options.runtime_identity else { return Ok(()) };
    let key = acp_client_cache_key::<H>(agent, config, cwd, options);
    let tenant = H::tenant();
    let candidates: Vec<_> = {
        let cache = ACP_CLIENT_CACHE.lock();
        cache
            .iter()
            .filter(|(candidate, client)| {
                client.tenant == tenant
                    && client.runtime_identity.as_ref() == Some(owner)
                    && (**candidate != key
                        || client.validate_skill_view.is_some()
                        || client.is_session_model_leased())
            })
            .map(|(key, client)| (key.clone(), client.clone()))
            .collect()
    };
    for (candidate, client) in candidates {
        let _guard = client.prompt_lock.lock().await;
        if candidate == key && client.is_lease_valid() {
            continue;
        }
        client.client.close().await.map_err(to_api_error)?;
        let mut cache = ACP_CLIENT_CACHE.lock();
        if cache.get(&candidate).is_some_and(|current| Arc::ptr_eq(current, &client)) {
            cache.remove(&candidate);
        }
    }
    Ok(())
}

fn logical_session_clients(
    tenant: &vw_api_transport::TenantScope,
    session_id: &str,
    directory: &str,
) -> Vec<(String, Arc<CachedAcpClient>)> {
    let identity = super::lifecycle::session_identity(tenant, session_id, directory);
    let prefix = format!("{session_id}:acp-source-");
    ACP_CLIENT_CACHE
        .lock()
        .iter()
        .filter(|(_, client)| {
            client.tenant == *tenant
                && client
                    .runtime_identity
                    .as_deref()
                    .and_then(|owner| owner.strip_prefix(prefix.as_str()))
                    .and_then(|owner| owner.split_once(':'))
                    .is_some_and(|(_, scope)| scope == identity.as_str())
        })
        .map(|(key, client)| (key.clone(), client.clone()))
        .collect()
}

pub fn logical_session_exited(
    tenant: &vw_api_transport::TenantScope,
    session_id: &str,
    directory: &str,
) -> bool {
    let mut exited = false;
    for (_, client) in logical_session_clients(tenant, session_id, directory) {
        let lifecycle = client.client.get_agent_lifecycle_snapshot();
        if lifecycle.pid.is_some() {
            return false;
        }
        exited |= lifecycle.last_exit.is_some();
    }
    exited
}

pub async fn close_logical_session(
    tenant: &vw_api_transport::TenantScope,
    session_id: &str,
    directory: &str,
) -> Result<(), Error> {
    let _lifecycle =
        super::lifecycle::try_lock(tenant, session_id, directory).map_err(to_api_error)?;
    for (key, client) in logical_session_clients(tenant, session_id, directory) {
        let _prompt = client.prompt_lock.lock().await;
        client.client.close().await.map_err(to_api_error)?;
        let mut cache = ACP_CLIENT_CACHE.lock();
        if cache.get(&key).is_some_and(|current| Arc::ptr_eq(current, &client)) {
            cache.remove(&key);
        }
    }
    Ok(())
}

pub async fn close_cached_acp_client_if_unshared(entry: &CachedAcpClientEntry) {
    let removed = {
        let mut cache = ACP_CLIENT_CACHE.lock();
        let should_remove = cache.get(&entry.key).is_some_and(|existing| {
            Arc::ptr_eq(existing, &entry.client)
                && (entry.request_owned || Arc::strong_count(existing) <= 2)
        });
        if should_remove { cache.remove(&entry.key) } else { None }
    };

    if let Some(client) = removed {
        let _ = client.client.close().await;
    }
}

fn session_event_log_for_record(session_id: &str) -> SessionEventLog {
    default_session_event_log(session_id).unwrap_or_else(|| SessionEventLog {
        active_path: session_event_log(session_id, PathBuf::new()).active_path,
        segment_count: DEFAULT_EVENT_MAX_SEGMENTS,
        max_segment_bytes: DEFAULT_EVENT_SEGMENT_MAX_BYTES,
        max_segments: DEFAULT_EVENT_MAX_SEGMENTS,
        last_write_at: None,
        last_write_error: None,
    })
}

fn session_state_options(
    session_options: Option<&AcpSessionOptions>,
) -> Option<SessionStateOptions> {
    let session_options = session_options?;
    if session_options.model.is_none()
        && session_options.allowed_tools.is_none()
        && session_options.max_turns.is_none()
    {
        return None;
    }

    Some(SessionStateOptions {
        model: session_options.model.clone(),
        allowed_tools: session_options
            .allowed_tools
            .as_ref()
            .and_then(|entries| clone_non_empty_tools(entries)),
        max_turns: session_options.max_turns,
    })
}

async fn create_cached_session_record<H: Host>(
    cached_client: &CachedAcpClient,
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
    cwd: &Path,
    session_name: Option<String>,
    parsed_options: &ParsedAcpOptions<H::Skills>,
) -> Result<SessionRecord, Error> {
    let session_info = cached_client.client.create_session(cwd).await.map_err(to_api_error)?;
    let session_id = session_info.session_id;
    // Remote IDs are controlled by the peer. A fork must never overwrite a
    // different logical session even when two processes return the same ID.
    if let Ok(existing) = acp_storage::resolve_session_record(&session_id).await
        && existing.vwacp_record_id == session_id
        && (existing.name != session_name || std::path::Path::new(&existing.cwd) != cwd)
    {
        return Err(to_api_error("ACP session id belongs to another session"));
    }
    let now = acp_storage::iso_now();
    let conversation = create_session_conversation(Some(&now));
    let cwd_text = cwd.to_string_lossy().into_owned();
    let mut record = SessionRecord {
        schema: acp_types::SESSION_RECORD_SCHEMA.to_string(),
        vwacp_record_id: session_id.clone(),
        acp_session_id: session_id.clone(),
        agent_session_id: None,
        agent_command: record_command(acp_cfg),
        agent_config: if launch_reference(acp_cfg).is_some() {
            None
        } else {
            Some(acp_types::AcpAgentConfig {
                command: acp_cfg.command.clone(),
                args: acp_cfg.args.clone(),
                env: acp_cfg.env.clone(),
            })
        },
        cwd: cwd_text,
        name: normalize_session_name(session_name.as_deref()),
        created_at: now.clone(),
        last_used_at: now.clone(),
        last_seq: 0,
        last_request_id: None,
        event_log: session_event_log_for_record(&session_id),
        closed: Some(false),
        closed_at: None,
        pid: None,
        agent_started_at: None,
        last_prompt_at: None,
        last_agent_exit_code: None,
        last_agent_exit_signal: None,
        last_agent_exit_at: None,
        last_agent_disconnect_reason: None,
        protocol_version: None,
        agent_capabilities: None,
        title: conversation.title,
        messages: conversation.messages,
        updated_at: conversation.updated_at,
        cumulative_token_usage: conversation.cumulative_token_usage,
        request_token_usage: conversation.request_token_usage,
        vwacp: None,
    };

    set_desired_mode_id(&mut record, parsed_options.session_mode.as_deref());
    if let Some(session_options) = session_state_options(parsed_options.session_options.as_ref()) {
        let state = record.vwacp.get_or_insert(SessionAcpxState {
            current_mode_id: None,
            desired_mode_id: None,
            current_model_id: None,
            available_models: None,
            available_commands: None,
            config_options: None,
            desired_config_options: None,
            native_controls: None,
            session_options: None,
        });
        state.session_options = Some(session_options);
    }

    apply_lifecycle_snapshot_to_record(
        &mut record,
        &cached_client.client.get_agent_lifecycle_snapshot(),
    );
    write_session_record(&record).await.map_err(to_api_error)?;

    tracing::debug!(
        target: "vw_agent",
        acp_agent = %acp_agent_name,
        acp_session_id = %record.acp_session_id,
        "created ACP session record on cached client"
    );

    Ok(record)
}

#[derive(Clone, Copy)]
pub(super) enum CachedRecordPolicy {
    Reuse,
    Replace,
    NewWorker,
}

pub(super) async fn find_or_create_cached_session_record<H: Host>(
    cached_client: &CachedAcpClient,
    acp_agent_name: &str,
    acp_cfg: &config::schema::AcpAgentConfig,
    cwd: &Path,
    walk_boundary: &str,
    session_name: Option<String>,
    parsed_options: &ParsedAcpOptions<H::Skills>,
    policy: CachedRecordPolicy,
) -> Result<SessionRecord, Error> {
    let lookup = acp_storage::FindSessionByDirectoryWalkOptions {
        agent_command: record_command(acp_cfg),
        cwd: cwd.to_string_lossy().into_owned(),
        name: session_name.clone(),
        boundary: Some(walk_boundary.to_string()),
    };

    if !matches!(policy, CachedRecordPolicy::Reuse)
        && let Some(existing) =
            acp_storage::find_session_by_directory_walk(&lookup).await.map_err(to_api_error)?
    {
        if matches!(policy, CachedRecordPolicy::NewWorker) {
            acp_storage::retire_inactive_session(existing).await.map_err(to_api_error)?;
        } else {
            acp_storage::close_session(&existing.vwacp_record_id).await.map_err(to_api_error)?;
        }
    }
    if !matches!(policy, CachedRecordPolicy::NewWorker)
        && let Some(existing) =
            acp_storage::find_session_by_directory_walk(&lookup).await.map_err(to_api_error)?
    {
        return Ok(existing);
    }

    create_cached_session_record::<H>(
        cached_client,
        acp_agent_name,
        acp_cfg,
        cwd,
        session_name,
        parsed_options,
    )
    .await
}

pub fn missing_session_error(
    walk_boundary: &str,
    acp_agent_name: &str,
    session_name: Option<&str>,
) -> Error {
    let create_cmd = if let Some(name) = session_name.filter(|value| !value.trim().is_empty()) {
        format!("vwacp {acp_agent_name} sessions new --name {name}")
    } else {
        format!("vwacp {acp_agent_name} sessions new")
    };
    Error::Api(message_types::AssistantError::Unknown {
        message: format!(
            "acp: ⚠ No vwacp session found (searched up to {walk_boundary}).\nCreate one: {create_cmd}"
        ),
    })
}

pub struct RequestClientCleanup {
    key: String,
    client: Option<Arc<CachedAcpClient>>,
}
impl RequestClientCleanup {
    pub fn new(entry: &CachedAcpClientEntry) -> Self {
        Self { key: entry.key.clone(), client: entry.request_owned.then(|| entry.client.clone()) }
    }
}
impl Drop for RequestClientCleanup {
    fn drop(&mut self) {
        let Some(owned_client) = self.client.as_ref() else {
            return;
        };
        let removed = {
            let mut cache = ACP_CLIENT_CACHE.lock();
            if cache.get(&self.key).is_some_and(|client| Arc::ptr_eq(client, owned_client)) {
                cache.remove(&self.key)
            } else {
                None
            }
        };
        if let Some(client) = removed {
            *client.output_tx.lock() = None;
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    let _ = client.client.close().await;
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;
