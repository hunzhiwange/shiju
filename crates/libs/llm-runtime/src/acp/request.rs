use std::sync::Arc;
use serde_json::Value;
use tokio::sync::mpsc;
use acp_access_policy::session_mode_preference::{
    dedup_reasoning_aliases, is_reasoning_config, is_reasoning_config_id,
    is_unadvertised_reasoning_config,
};
use acp_agent_registry::{EMPLOYEE_ACP_BACKEND, EMPLOYEE_ACP_CREDENTIAL_ENV, normalize_agent_name};
use acp_types::{AcpError, AcpJsonRpcMessage, PromptRequest, SessionStrategy};
use acp_lifecycle::apply_lifecycle_snapshot_to_record;
use acp_storage::write_session_record;

use agent_auth as auth;
use agent_config as config;
use model_types as provider;
use message_types as message;
use session_ui_types as ui_types;
use super::host::{Host, SkillLease};
use super::options::AcpReplayStrategy;
use super::session::CachedAcpClientEntry;
use crate::{Error, StreamEvent};

use super::config::{lookup_acp_command, normalize_acp_agent_config, parse_acp_options};
use super::replay::{build_request_prompt, parse_recent_count, parse_replay_strategy};
use super::session::{
    CachedRecordPolicy, SessionModelLeaseInput, acp_session_name,
    close_cached_acp_client_if_unshared, evict_cached_acp_client,
    find_or_create_cached_session_record, find_reusable_session_model_client,
    get_cached_acp_client_with_approval, register_leased_session_model_client,
    schedule_session_model_idle_eviction, session_model_lease_key, should_abort,
};
use super::updates::{AcpToolUpdates, dispatch_acp_message};
use super::{acp_option_error, is_acp_session_changed_error, to_api_error};

fn requires_aionrs_text_replay(
    agent: &str,
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
    has_profile: bool,
) -> bool {
    super::model_source::LINUX_GNU && agent == "aionrs" && has_profile
        && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
}

#[cfg(target_os = "linux")]
fn requires_harn_text_replay(
    agent: &str,
    read_only_desktop: bool,
    profile: Option<&super::model_source::profile::AcpLaunchProfile>,
) -> bool {
    agent == "harn"
        && read_only_desktop
        && profile.is_some_and(|profile| profile.harn_linux_session.is_some())
}

#[cfg(test)]
#[path = "request_aionrs_replay_tests.rs"]
mod aionrs_replay_tests;

fn needs_read_only_desktop_launch<S>(
    agent: &str,
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
    options: &super::options::ParsedAcpOptions<S>,
) -> bool {
    super::model_source::LINUX_GNU
        && matches!(agent, "harn" | "vtcode")
        && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
        && !options.full_access
        && options.permission_mode == Some(acp_types::PermissionMode::ApproveReads)
        && options.skill_mounts.is_empty()
        && options.mcp_servers.is_empty()
}

#[cfg(target_os = "linux")]
fn verify_read_only_desktop_launch(
    agent: &str,
    profile: Option<&super::model_source::profile::AcpLaunchProfile>,
    identity: &model_transport::RelayIdentity,
) -> anyhow::Result<()> {
    let profile = profile.ok_or_else(|| anyhow::anyhow!("Missing {agent} isolated launch"))?;
    let config = profile.config();
    let expected_reference = super::model_source::profile::launch_reference(identity)?;
    anyhow::ensure!(
        profile.binding.accepts(profile.binding.bearer_token(), identity)
            && config.env.get(super::model_source::profile::REFERENCE_ENV) == Some(&expected_reference)
            && profile.managed_mcp.is_none(),
        "{agent} isolated launch requires the current model-only session binding"
    );
    let isolated = match agent {
        "harn" => {
            config.args.is_empty()
                && profile.harn_linux_session.is_some()
                && profile
                    .relay_address()
                    .is_some_and(|address| address.ip().is_loopback() && address.port() != 0)
        }
        "vtcode" => {
            config.args == ["acp"]
                && profile.vtcode_linux_sandbox.as_ref().is_some_and(|sandbox| {
                    profile.relay_unix_socket() == Some(sandbox.relay_socket.as_path())
                        && sandbox.model_config == profile.directory().join("vtcode.toml")
                })
        }
        _ => false,
    };
    anyhow::ensure!(isolated, "Missing {agent} read-only isolated launch");
    acp_agent_registry::verify_reviewed_agent_executable(agent, &config.command)
        .map_err(anyhow::Error::msg)
}

#[cfg(all(test, target_os = "linux"))]
#[path = "request_read_only_desktop_tests.rs"]
mod read_only_desktop_tests;

pub async fn do_stream_request_acp<H: Host>(
    model: &provider::Model,
    provider_info: &provider::Info,
    auth_info: Option<&auth::Info>,
    merged_options: &Value,
    chat_messages: &Value,
    session_id: &str,
    abort: Option<&tokio::sync::watch::Receiver<bool>>,
    on_event: &mut impl FnMut(StreamEvent),
) -> Result<(), Error> {
    if should_abort(abort) {
        tracing::debug!(
            target: "vw_agent",
            model = %model.api.id,
            "ACP stream aborted before request start"
        );
        on_event(StreamEvent::Error(message::AssistantError::MessageAbortedError {
            message: "aborted".to_string(),
        }));
        return Err(Error::Aborted);
    }

    use vw_api_acp_model::acp_model_source::AcpModelSource;
    let cfg = H::config().await.map_err(to_api_error)?;
    let (acp_agent_name, acp_cfg) = lookup_acp_command(&cfg, model, merged_options)
        .ok_or_else(|| to_api_error(format!("acp command not configured for model {}", model.api.id)))?;
    let employee = normalize_agent_name(&acp_agent_name) == EMPLOYEE_ACP_BACKEND;
    let (acp_agent_name, acp_cfg, employee_text, employee_stop, source) = if employee {
        let launch = H::employee_acp_launch(session_id)
            .ok_or_else(|| acp_option_error("Employee ACP requires an authorized session binding"))?;
        let stop = launch.stop.clone();
        (
            EMPLOYEE_ACP_BACKEND.to_owned(),
            employee_launch_config(launch, H::employee_acp_executable().map_err(to_api_error)?)?,
            Some(super::replay::employee_text(chat_messages)?),
            stop,
            AcpModelSource::CliLocal,
        )
    } else {
        let source = H::model_source(merged_options).map_err(acp_option_error)?;
        if source == AcpModelSource::SessionModel {
            validate_session_model(&acp_agent_name, model, provider_info, auth_info)?;
            super::model_source::validate_linux_session_model_target(&acp_agent_name)
                .map_err(to_api_error)?;
        }
        (acp_agent_name, acp_cfg, None, None, source)
    };

    let local = !employee && source == AcpModelSource::CliLocal;
    let native_patch = super::config::native_patch(merged_options, &acp_agent_name, local)?;
    let tool_context = H::tool_context();
    let desktop_context = tool_context.as_ref().and_then(H::desktop_context).or_else(|| {
        (super::model_source::LINUX_GNU && acp_agent_name == "auggie" && source == AcpModelSource::SessionModel)
            .then(|| tool_context.as_ref().and_then(H::scoped_workspace_context)).flatten()
    });
    let desktop_context = if cfg!(windows) && acp_agent_name == "mimo-code" {
        desktop_context.or_else(|| tool_context.as_ref().and_then(H::gateway_native_context))
    } else { desktop_context };
    if cfg!(windows) && acp_agent_name == "mimo-code" && desktop_context.is_none() {
        return Err(acp_option_error("MiMo Windows requires a current authenticated workspace grant"));
    }
    let requested_cwd = merged_options
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(std::path::PathBuf::from);
    let (cwd, desktop_access) = if let Some(context) = desktop_context.as_ref() {
        let (cwd, root) =
            super::session::desktop_workspace(context, session_id, requested_cwd.as_deref())?;
        (cwd, Some((root, context.full_access)))
    } else {
        let cwd = requested_cwd
            .or_else(|| std::env::current_dir().ok())
            .ok_or_else(|| to_api_error("failed to resolve cwd for acp session"))?;
        (cwd, None)
    };
    let worktree_use =
        H::worktree_lease(&cwd).map_err(to_api_error)?;
    let cwd_text = cwd.to_string_lossy().into_owned();
    let _session_guard = super::lifecycle::try_lock(&H::tenant(), session_id, &cwd_text).map_err(to_api_error)?;
    let selection_store =
        H::open_selection(session_id, &cwd_text).map_err(to_api_error)?;
    let previous_selection = selection_store.read().map_err(to_api_error)?;
    let mut fork_replay =
        H::fork_replay(session_id, &cwd_text).await.map_err(to_api_error)?;
    let fork_history_needed = fork_replay.as_ref().is_some_and(|state| state.needs_history());
    if employee && fork_replay.is_some() {
        return Err(acp_option_error("Employee ACP does not support local history forks"));
    }
    if !employee && source == AcpModelSource::CliLocal {
        super::source_selection::validate_source_capability(
            &super::model_source::drivers::capabilities(&acp_agent_name),
            source,
        )
        .map_err(|reason| Error::Api(message::AssistantError::Unknown {
            message: reason.message().into(),
        }))?;
    }
    if !employee {
        H::reject_expanded(&acp_agent_name, chat_messages)?;
    }
    let selected_model = vw_api_acp_model::acp_model_source::AcpSessionModelSelection {
        source,
        provider_id: (source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel)
            .then(|| model.provider_id.clone()),
        model: (source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel)
            .then(|| model.id.clone()),
    };
    let locked_selection = previous_selection.as_ref().filter(|selection| selection.has_started());
    if locked_selection
        .is_some_and(|old| old.agent != acp_agent_name || old.model != selected_model)
    {
        return Err(to_api_error("changing a session agent or model requires a new session"));
    }
    let source_changed = previous_selection
        .as_ref()
        .is_some_and(|old| old.model.source != source || old.agent != acp_agent_name);
    let selected_generation = previous_selection
        .as_ref()
        .map_or(0, |old| old.generation)
        .checked_add(u64::from(source_changed))
        .ok_or_else(|| to_api_error("ACP source generation exhausted"))?;
    let identity = super::lifecycle::session_identity(&H::tenant(), session_id, &cwd_text);
    let mut normalized_acp_cfg = normalize_acp_agent_config(&acp_agent_name, &acp_cfg);
    if acp_agent_name == "codex"
        && merged_options.get("goal_evaluation").and_then(Value::as_bool) == Some(true)
        && merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true)
    {
        acp_agent_registry::verify_reviewed_agent_executable("codex", &normalized_acp_cfg.command)
            .map_err(to_api_error)?;
        if !normalized_acp_cfg.args.is_empty()
            || (source == AcpModelSource::CliLocal
                && ["CODEX_PATH", "NODE_OPTIONS", "NODE_PATH"].into_iter().any(|key| {
                    normalized_acp_cfg.env.get(key).map_or_else(
                        || std::env::var_os(key).is_some_and(|value| !value.is_empty()),
                        |value| !value.is_empty(),
                    )
                }))
        {
            return Err(acp_option_error("read-only Codex evaluation requires the reviewed ACP entry"));
        }
    }
    #[cfg(target_os = "linux")]
    if acp_agent_name == "auggie" && source == AcpModelSource::SessionModel {
        normalized_acp_cfg = super::model_source::drivers::auggie::managed_entry(&normalized_acp_cfg)
            .map_err(to_api_error)?;
    }
    let workbench_turn = H::workbench_anchor(session_id, &cwd).map_err(to_api_error)?;
    let workbench_installation = workbench_turn
        .as_ref()
        .map(|anchor| {
            let installation = super::recovery::installation_id(&normalized_acp_cfg, &cwd)
                .ok_or_else(|| acp_option_error("ACP workbench installation unavailable"))?;
            if employee
                || anchor.as_ref().is_some_and(|anchor| {
                    anchor.backend != acp_agent_name || anchor.installation_id != installation
                })
            {
                return Err(acp_option_error("ACP workbench launch has changed"));
            }
            Ok(installation)
        })
        .transpose()?;
    let workbench_anchor = workbench_turn.as_ref().and_then(Option::as_ref);

    let recovered = if !employee && previous_selection.is_some() && locked_selection.is_none() {
        let launch = match source {
            vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal => {
                super::recovery::Launch::Local {
                    agent: &acp_agent_name,
                    config: &normalized_acp_cfg,
                }
            }
            vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel => {
                let project = H::project_id()
                    .ok_or_else(|| to_api_error("ACP launch requires project context"))?;
                super::recovery::Launch::Managed(super::model_source::launch_identity(
                    H::tenant(), project,
                    &acp_agent_name,
                    model,
                    "",
                ))
            }
        };
        super::recovery::recover_session(
            session_id,
            &identity,
            &cwd_text,
            selected_generation,
            &launch,
            |agent, config| H::scanner(agent, config, None).map_err(|error| anyhow::anyhow!(error.to_string())),
        )
        .await
        .map_err(to_api_error)?
    } else {
        None
    };
    let generation = recovered.as_ref().map_or(selected_generation, |session| session.generation);
    let scoped_session = format!("{session_id}:acp-source-{generation}:{identity}");
    let mut cfg = cfg;
    let (mut parsed_options, mut chat_messages) = if employee {
        (
            super::options::ParsedAcpOptions::<H::Skills> {
                permission_mode: Some(acp_types::PermissionMode::DenyAll),
                non_interactive_permissions: Some(acp_types::NonInteractivePermissionPolicy::Deny),
                ..Default::default()
            },
            Value::Null,
        )
    } else {
        let mut parsed = parse_acp_options::<H::Skills>(merged_options, &acp_agent_name, &normalized_acp_cfg)?;
        H::bind_agent(session_id, &mut cfg).await.map_err(to_api_error)?;
        let messages = H::agent_defaults(&cfg, merged_options, &acp_agent_name, &cwd, &mut parsed, chat_messages).await?;
        (parsed, messages)
    };
    validate_linux_session_mcp(&acp_agent_name, source, !parsed_options.mcp_servers.is_empty())?;
    let mut restricted_auggie = false;
    let mut restricted_hermes = false;
    let mut restricted_droid = false;
    let mut restricted_kilocode = acp_agent_name == "kilocode"
        && super::model_source::LINUX_GNU
        && source == AcpModelSource::SessionModel;
    let mut restricted_pi = false;
    let mut restricted_opencode = false;
    let mut restricted_openclaw = false;
    let mut require_read_only_desktop = false;
    if !employee && let Some((root, full_grant)) = desktop_access {
        super::session::bind_desktop_access(&mut parsed_options, root, full_grant);
        require_read_only_desktop =
            needs_read_only_desktop_launch(&acp_agent_name, source, &parsed_options);
        restricted_auggie = acp_agent_name == "auggie"
            && super::skill_mounts::auggie::restricted_launch(source,
                parsed_options.permission_mode, parsed_options.full_access,
                merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true));
        restricted_droid = acp_agent_name == "droid"
            && parsed_options.permission_mode == Some(acp_types::PermissionMode::ApproveReads)
            && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true)
            && cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel;
        restricted_hermes = acp_agent_name == "hermes"
            && parsed_options.permission_mode == Some(acp_types::PermissionMode::ApproveReads)
            && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true)
            && cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel;
        restricted_openclaw = acp_agent_name == "openclaw"
            && super::skill_mounts::openclaw::restricted_launch(
                source,
                parsed_options.permission_mode,
                parsed_options.full_access,
                parsed_options.non_interactive_permissions.is_some(),
                merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true),
            );
        restricted_opencode = acp_agent_name == "opencode"
            && !parsed_options.full_access
            && cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel;
        restricted_pi = super::skill_mounts::pi::restricted_launch(
            &acp_agent_name, source, parsed_options.permission_mode,
            merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true),
        );
        restricted_kilocode = restricted_kilocode || acp_agent_name == "kilocode"
            && !parsed_options.full_access
            && parsed_options.permission_mode == Some(acp_types::PermissionMode::ApproveReads)
            && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true)
            && cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel;
        if !require_read_only_desktop && !(cfg!(windows) && acp_agent_name == "mimo-code" && source == AcpModelSource::SessionModel) && !restricted_droid && !restricted_auggie && !restricted_kilocode && !restricted_hermes && !restricted_opencode && !restricted_pi && !restricted_openclaw {
            acp_client::AcpClient::ensure_desktop_native_access(
                &acp_agent_name,
                parsed_options.full_access,
            )
            .map_err(to_api_error)?;
        }
    }
    if acp_agent_name == "antigravity" {
        validate_antigravity_access(
            source, &parsed_options,
            merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true),
        )?;
    }
    #[cfg(windows)]
    if acp_agent_name == "junie" && source == AcpModelSource::SessionModel {
        acp_agent_registry::junie_windows::validate_access(
            parsed_options.full_access,
            parsed_options.permission_mode.unwrap_or(acp_types::PermissionMode::ApproveReads),
            parsed_options.desktop_workspace.is_some(),
            !parsed_options.mcp_servers.is_empty(),
            parsed_options.skill_view.is_some(),
        ).map_err(to_api_error)?;
        if merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true) {
            return Err(acp_option_error("Junie Windows native tools require the explicit full access grant"));
        }
    }
    if super::model_source::LINUX_GNU && acp_agent_name == "auggie"
        && source == AcpModelSource::SessionModel && !restricted_auggie
    {
        return Err(acp_option_error("Auggie Linux requires a current workspace binding and restricted read approval"));
    }
    let linux_mounts = super::skill_mounts::linux_mounts(&acp_agent_name);
    if acp_agent_name == "auggie" {
        if restricted_auggie {
            acp_agent_registry::verify_auggie_restricted_executable(&normalized_acp_cfg.command)
                .map_err(to_api_error)?;
        } else if !parsed_options.skill_mounts.is_empty() && linux_mounts.skills.is_none() {
            return Err(acp_option_error("Auggie selected skills require its restricted session-model launch"));
        }
    }
    if acp_agent_name == "droid" {
        if restricted_droid {
            acp_agent_registry::verify_droid_restricted_executable(&normalized_acp_cfg.command)
                .map_err(to_api_error)?;
            if recovered.is_some() || fork_replay.is_some() {
                return Err(acp_option_error("Restricted Droid requires a new session"));
            }
        } else if !parsed_options.skill_mounts.is_empty() {
            return Err(acp_option_error("Droid selected skills require its restricted session-model launch"));
        }
    }
    let reviewed_session_model = super::model_source::LINUX_GNU
        && source == AcpModelSource::SessionModel;
    let glm_managed = reviewed_session_model && acp_agent_name == "glm-acp-agent";
    let iflow_managed = reviewed_session_model && acp_agent_name == "iflow";
    parsed_options.runtime_identity = Some(scoped_session.clone());
    if !employee {
        let skills_selected = !parsed_options.skill_mounts.is_empty();
        parsed_options.skill_view = if cfg!(target_os = "linux") && skills_selected {
            H::validate_mounts(&acp_agent_name, true)?;
            validate_linux_skill_launch(
                &acp_agent_name, source, &normalized_acp_cfg,
                parsed_options.permission_mode, parsed_options.full_access,
                parsed_options.non_interactive_permissions.is_some(),
                merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true),
            )?;
            H::prepare_reviewed_skills(
                &mut parsed_options.skill_mounts, &cwd, session_id, &scoped_session, &cfg,
            ).await?
        } else {
            H::prepare_skills(&parsed_options.skill_mounts, &cwd, &scoped_session, &cfg)?
        };
    }
    if acp_agent_name == "openclaw" {
        use super::model_source::drivers::openclaw::RESTRICTED_ENV;
        if normalized_acp_cfg.env.keys().any(|key| key.eq_ignore_ascii_case(RESTRICTED_ENV)) {
            return Err(acp_option_error("Reserved OpenClaw launch environment"));
        }
        if restricted_openclaw {
            if recovered.is_some() || fork_replay.is_some() {
                return Err(acp_option_error("Restricted OpenClaw requires an owned new session"));
            }
            normalized_acp_cfg.env.insert(RESTRICTED_ENV.into(), "1".into());
        }
        H::scanner(
            &acp_agent_name,
            &mut normalized_acp_cfg,
            parsed_options.skill_view.as_ref(),
        )?;
        if source == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal
            && parsed_options.skill_view.is_some()
        {
            return Err(acp_option_error(
                "OpenClaw skill mounts require an owned session-model Gateway; cli_local Gateway isolation is unverified",
            ));
        }
    }
    if acp_agent_name == "copilot"
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        normalized_acp_cfg.env.remove(super::model_source::drivers::copilot::PROJECT_SKILLS_ENV);
    }
    if acp_agent_name == "kimi"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error(
            "Kimi skill mounts require session_model with native tools enabled",
        ));
    }
    if acp_agent_name == "grok"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error(
            "Grok Build skill mounts require session_model with native tools enabled",
        ));
    }
    let cursor_skill_reads_disabled = acp_agent_name == "cursor"
        && (parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true));
    if acp_agent_name == "cursor"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || cursor_skill_reads_disabled)
    {
        return Err(acp_option_error(
            "Cursor skill mounts require session_model with native tools enabled",
        ));
    }
    if acp_agent_name == "junie"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error("Junie skill mounts require session_model with native tools enabled"));
    }
    if acp_agent_name == "qoder"
        && parsed_options.skill_view.is_some()
        && source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
    {
        return Err(acp_option_error("Qoder skill mounts require session_model"));
    }
    if acp_agent_name == "trae"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error(
            "TRAE skill mounts require session_model with native tools enabled",
        ));
    }
    if acp_agent_name == "corust-agent"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error(
            "Corust skill mounts require session_model with native tools enabled",
        ));
    }
    if acp_agent_name == "cortex-code"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error(
            "Cortex skill mounts require session_model with native tools enabled",
        ));
    }
    if acp_agent_name == "sigit"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error(
            "siGit skill mounts require session_model with native tools enabled",
        ));
    }
    if acp_agent_name == "glm-acp-agent" && parsed_options.skill_view.is_some() {
        if !super::skill_mounts::glm_acp_agent::supports_session_view_target()
            || source != AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true)
        {
            return Err(acp_option_error("GLM skill mounts require a supported session_model launch with native tools enabled"));
        }
        if cfg!(target_os = "linux")
            && (parsed_options.full_access
                || parsed_options.permission_mode == Some(acp_types::PermissionMode::ApproveAll)
                || parsed_options.non_interactive_permissions.is_some())
            {
                return Err(acp_option_error("GLM Linux skill mounts require interactive host permissions"));
            }
    }
    if !employee {
        H::supplier(&acp_agent_name, parsed_options.skill_view.as_ref())?;
    }
    if acp_agent_name == "deepagents"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error(
            "DeepAgents skill mounts require session_model with native tools enabled",
        ));
    }
    if acp_agent_name == "dirac"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error(
            "Dirac skill mounts require session_model with native tools enabled",
        ));
    }
    if acp_agent_name == "omp"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error("OMP skill mounts require session_model with native reads enabled"));
    }
    if acp_agent_name == "mimo-code"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error("MiMo Code skill mounts require session_model with native reads enabled"));
    }
    if acp_agent_name == "nova"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error(
            "Nova skill mounts require session_model with native tools enabled",
        ));
    }
    let managed_autohand = acp_agent_name == "autohand"
        && cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
        && super::skill_mounts::autohand::matches_managed_entry(&normalized_acp_cfg.command);
    let autohand_selected = acp_agent_name == "autohand"
        && linux_mounts.skills.is_none()
        && parsed_options.skill_view.is_some();
    let autohand_mcp = managed_autohand && !parsed_options.mcp_servers.is_empty();
    if acp_agent_name == "autohand" && normalized_acp_cfg.env.keys().any(|key| {
        key.eq_ignore_ascii_case(super::skill_mounts::autohand::MANAGED)
            || key.eq_ignore_ascii_case(super::skill_mounts::autohand::ROOT)
            || key.eq_ignore_ascii_case(super::skill_mounts::autohand::WORKSPACE)
    }) {
        return Err(acp_option_error("Reserved AutoHand skill and MCP launch controls"));
    }
    if (autohand_selected || autohand_mcp) && (!managed_autohand
        || parsed_options.full_access
        || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
        || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true)
        || recovered.is_some() || fork_replay.is_some())
    {
        return Err(acp_option_error("AutoHand requires a reviewed session_model launch with host approvals"));
    }
    if acp_agent_name == "stakpak"
        && parsed_options.skill_view.is_some()
        && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error("Stakpak skill mounts require session_model with native reads enabled"));
    }
    if !employee && !cfg!(target_os = "linux") {
        H::validate_mounts(&acp_agent_name, !parsed_options.skill_mounts.is_empty())?;
    }
    if acp_agent_name == "dimcode"
        && (!parsed_options.mcp_servers.is_empty() || parsed_options.skill_view.is_some())
    {
        if parsed_options.mcp_servers.iter().any(|server| {
            matches!(server, agent_client_protocol::McpServer::Stdio(_))
        }) {
            return Err(acp_option_error(
                "DimCode does not support ACP stdio MCP; select an HTTP or SSE server",
            ));
        }
        if source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
            || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true)
        {
            return Err(acp_option_error(
                "DimCode skills and MCP require session_model with enabled tool approvals",
            ));
        }
        acp_agent_registry::verify_reviewed_agent_executable("dimcode", &normalized_acp_cfg.command)
            .map_err(acp_option_error)?;
    }

    // Live controls do not affect the process cache key. Claude SDK flags are launch-only.
    let previous_native = if local && let Some(previous) = locked_selection {
        let mut anchor = acp_storage::resolve_session_record(&previous.record_id).await.map_err(to_api_error)?;
        if anchor.vwacp_record_id != previous.record_id || anchor.cwd != cwd_text
            || anchor.name != acp_session_name(&scoped_session)
            || anchor.agent_command.starts_with("vw-session-model:")
        {
            return Err(acp_option_error("ACP native session binding changed"));
        }
        super::native_apply::migrate(&mut anchor, &acp_agent_name);
        super::native_apply::saved(&anchor).cloned()
    } else { None };
    if local && (native_patch.is_some() || previous_native.is_some() || recovered.is_some()) {
        if let Some(options) = parsed_options.session_options.as_mut() { options.model = None; }
        parsed_options.session_config_options.retain(|(id, _)| !is_reasoning_config_id(id));
    }

    if local && acp_agent_name == "claude" {
        let intent = match &native_patch {
            Some(patch) => patch.as_ref(),
            None => previous_native.as_ref()
                .or_else(|| recovered.as_ref().and_then(|r| super::native_apply::saved(&r.record)))
                .and_then(|state| state.acp_native_selection.as_ref()),
        };
        let cfg = acp_types::AcpAgentConfig {
            command: normalized_acp_cfg.command.clone(),
            args: normalized_acp_cfg.args.clone(),
            env: normalized_acp_cfg.env.clone(),
        };
        parsed_options.claude_settings = super::native_modes::settings(
            &acp_agent_name, Some(&cfg), intent,
        ).map_err(to_api_error)?;
    }

    let vtcode_selected = acp_agent_name == "vtcode" && parsed_options.skill_view.is_some();
    let vtcode_reads = parsed_options.permission_mode != Some(acp_types::PermissionMode::DenyAll)
        && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true)
        && recovered.is_none()
        && fork_replay.is_none();
    if vtcode_selected {
        if !vtcode_reads
            || source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
        {
            return Err(acp_option_error("VT Code skills require a new managed session with reads enabled"));
        }
        acp_agent_registry::verify_vtcode_skill_executable(&normalized_acp_cfg.command)
            .map_err(acp_option_error)?;
    }
    let interactive_mcp = !parsed_options.full_access
        && parsed_options.non_interactive_permissions.is_none()
        && parsed_options.permission_mode != Some(acp_types::PermissionMode::DenyAll)
        && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true);
    let linux_mcp = linux_mounts.mcp.filter(|_| !parsed_options.mcp_servers.is_empty());
    use super::skill_mounts::LinuxMcpLaunch;
    let auggie_linux_mcp = matches!(linux_mcp, Some(LinuxMcpLaunch::AuggieGateway));
    let aionrs_linux_mcp = matches!(linux_mcp, Some(LinuxMcpLaunch::AionrsBroker));
    let sigit_linux_mcp = matches!(linux_mcp, Some(LinuxMcpLaunch::SigitGateway));
    if linux_mcp.is_some()
        && (!interactive_mcp || parsed_options.permission_mode == Some(acp_types::PermissionMode::ApproveAll))
    {
        return Err(acp_option_error("Linux session MCP requires interactive tool approvals"));
    }
    if auggie_linux_mcp
        && (acp_agent_name != "auggie"
            || parsed_options.desktop_workspace.is_none()
            || parsed_options.permission_mode != Some(acp_types::PermissionMode::ApproveReads))
    {
        return Err(acp_option_error("Auggie Linux MCP requires restricted read approvals"));
    }
    let vtcode_mcp = acp_agent_name == "vtcode" && !parsed_options.mcp_servers.is_empty();
    if vtcode_mcp && cfg!(target_os = "linux") {
        if !interactive_mcp {
            return Err(acp_option_error("VT Code Linux MCP requires interactive tool approvals"));
        }
        acp_agent_registry::verify_vtcode_mcp_executable(&normalized_acp_cfg.command)
            .map_err(acp_option_error)?;
    }
    let glm_mcp = glm_managed && !parsed_options.mcp_servers.is_empty();
    if glm_mcp && !interactive_mcp {
        return Err(acp_option_error("GLM Linux MCP requires interactive tool approvals"));
    }
    if vtcode_mcp && (source != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
        || parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
        || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true)
        || recovered.is_some() || fork_replay.is_some())
    {
        return Err(acp_option_error("VT Code MCP requires a new managed session with tools enabled"));
    }
    let iflow_mcp = iflow_managed && !parsed_options.mcp_servers.is_empty();
    let iflow_projection_allowed = iflow_managed
        && !parsed_options.full_access
        && parsed_options.non_interactive_permissions.is_none()
        && parsed_options.permission_mode != Some(acp_types::PermissionMode::DenyAll)
        && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true);
    if iflow_mcp && !iflow_projection_allowed {
        return Err(acp_option_error("iFlow Linux MCP requires session_model and interactive tool approvals"));
    }
    let mimo_mcp = acp_agent_name == "mimo-code"
        && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
        && !parsed_options.mcp_servers.is_empty();
    if mimo_mcp && (parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
        || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error("MiMo managed MCP requires enabled tool approvals"));
    }
    if restricted_opencode
        && (parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true))
    {
        return Err(acp_option_error("Restricted OpenCode requires native read tools and approvals"));
    }
    let auggie_mcp = restricted_auggie && !parsed_options.mcp_servers.is_empty();
    let droid_mcp = restricted_droid && !parsed_options.mcp_servers.is_empty();
    let hermes_mcp = restricted_hermes && !parsed_options.mcp_servers.is_empty();
    let openclaw_mcp = if acp_agent_name == "openclaw" && !restricted_openclaw {
        if !parsed_options.mcp_servers.is_empty()
            && merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true)
        {
            return Err(acp_option_error("OpenClaw MCP requires tools to be enabled"));
        }
        super::model_source::drivers::openclaw::project_mcp(&parsed_options, source)
            .map_err(to_api_error)?
    } else {
        serde_json::Map::new()
    };
    let explicit_close_client_after_request = parse_close_client_after_request(merged_options)?;
    let _workflow_mcp = H::mount_workflow_mcp(session_id, merged_options, &mut parsed_options).await?;
    validate_linux_session_mcp(&acp_agent_name, source, parsed_options.workflow_mcp.is_some())?;
    if acp_agent_name == "antigravity" && parsed_options.workflow_mcp.is_some() {
        validate_antigravity_access(
            source, &parsed_options,
            merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true),
        )?;
    }
    if let Some(server) = &parsed_options.workflow_mcp
        && let Some(messages) = chat_messages.as_array_mut()
    {
        messages.push(serde_json::json!({
            "role": "system",
            "content": format!(
                "阶段提示中的 `move_workflow_step` 指 `{}` MCP 服务提供的工具。请使用工具目录中的实际名称（某些 ACP 会加服务名前缀），以工具返回结果确认流转。",
                server.name,
            ),
        }));
    }
    let session_model_force_new = !employee
        && fork_replay.is_none()
        && recovered.is_none()
        && workbench_turn.is_none()
        && (requires_aionrs_text_replay(&acp_agent_name, source, true)
            || (cfg!(target_os = "linux") && acp_agent_name == "harn" && require_read_only_desktop)
            || restricted_droid
            || restricted_openclaw
            || vtcode_mcp
            || vtcode_selected
            || autohand_selected
            || autohand_mcp
            || merged_options
                .get("acp_force_new_session")
                .and_then(Value::as_bool)
                .unwrap_or(false));
    let session_model_lease_eligible = source == AcpModelSource::SessionModel
        && !employee
        && !explicit_close_client_after_request
        && !session_model_force_new
        && parsed_options.workflow_mcp.is_none();
    let restricted_flags: u16 = u16::from(restricted_auggie)
        | (u16::from(restricted_hermes) << 1)
        | (u16::from(restricted_droid) << 2)
        | (u16::from(restricted_kilocode) << 3)
        | (u16::from(restricted_pi) << 4)
        | (u16::from(restricted_opencode) << 5)
        | (u16::from(restricted_openclaw) << 6)
        | (u16::from(require_read_only_desktop) << 7)
        | (u16::from(cursor_skill_reads_disabled) << 8)
        | (u16::from(vtcode_reads) << 9);
    let session_model_lease_key = session_model_lease_eligible.then(|| {
        session_model_lease_key::<H>(&SessionModelLeaseInput {
            scoped_session: &scoped_session,
            acp_agent_name: &acp_agent_name,
            base_acp_cfg: &normalized_acp_cfg,
            cwd: &cwd,
            model,
            provider_info,
            auth_info,
            parsed_options: &parsed_options,
            openclaw_mcp: &openclaw_mcp,
            restricted_flags,
            config_revision: config::runtime::config_revision(),
        })
    });
    let mut reused_session_model = if let Some(lease_key) = session_model_lease_key.as_deref() {
        find_reusable_session_model_client(&H::tenant(), &scoped_session, lease_key).await
    } else {
        None
    };

    let (
        launch_profile,
        auggie_sandbox,
        droid_sandbox,
        hermes_sandbox,
        openclaw_sandbox,
        mut normalized_acp_cfg,
        opencode_sandbox,
        kilocode_sandbox,
        mut reused_client_entry,
    ) = if let Some((entry, profile, resolved_cfg)) = reused_session_model.take() {
        if mimo_mcp || !openclaw_mcp.is_empty() || restricted_openclaw {
            parsed_options.mcp_servers.clear();
        }
        if let Some((servers, _)) = profile.managed_mcp.as_ref() {
            parsed_options.mcp_servers = servers.clone();
        }
        (
            Some(profile),
            None,
            None,
            None,
            None,
            resolved_cfg,
            None,
            None,
            Some(entry),
        )
    } else {
    let mut launch_profile = match source {
        vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel => {
            let cancellation = async {
                if let Some(mut receiver) = abort.cloned() {
                    loop {
                        if *receiver.borrow() {
                            return;
                        }
                        if receiver.changed().await.is_err() {
                            break;
                        }
                    }
                }
                std::future::pending::<()>().await;
            };
            let prepare = if iflow_projection_allowed || (glm_managed && interactive_mcp) || mimo_mcp || vtcode_mcp || hermes_mcp || auggie_mcp || auggie_linux_mcp || aionrs_linux_mcp || sigit_linux_mcp || droid_mcp || autohand_mcp {
                H::prepare_stdio_mcp_launch(&acp_agent_name, &normalized_acp_cfg, model, &scoped_session, &cwd, &parsed_options.mcp_servers)
            } else if openclaw_mcp.is_empty() {
                H::prepare_launch(&acp_agent_name, &normalized_acp_cfg, model, &scoped_session)
            } else {
                H::prepare_openclaw_mcp_launch(&normalized_acp_cfg, model, &scoped_session, &openclaw_mcp)
            };
            let prepare = async {
                let mut profile = prepare.await?;
                if let Some(LinuxMcpLaunch::Adapter(prepare_mcp)) = linux_mcp {
                    super::skill_mounts::prepare_linux_mcp(
                        prepare_mcp, &mut profile, &cwd, &parsed_options.mcp_servers,
                    ).await?;
                }
                if auggie_linux_mcp || aionrs_linux_mcp || sigit_linux_mcp {
                    anyhow::ensure!(
                        profile.managed_mcp_current.is_some()
                            && profile.managed_mcp.as_ref().is_some_and(|(servers, _)| !servers.is_empty()),
                        "Missing reviewed Linux MCP projection"
                    );
                    profile.validate_managed_mcp()?;
                }
                #[cfg(target_os = "linux")]
                if sigit_linux_mcp {
                    anyhow::ensure!(
                        profile.sigit_mcp_unix_socket().is_some(),
                        "Missing siGit Linux private MCP socket"
                    );
                }
                Ok::<_, anyhow::Error>(profile)
            };
            let profile = tokio::select! {
                result = prepare => result.map_err(to_api_error)?,
                () = cancellation => {
                    on_event(StreamEvent::Error(message::AssistantError::MessageAbortedError { message: "aborted".to_string() }));
                    return Err(Error::Aborted);
                }
            };
            Some(profile)
        }
        vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal => None,
    };
    if acp_agent_name == "harn" {
        let enabled = parsed_options.permission_mode != Some(acp_types::PermissionMode::DenyAll)
            && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true);
        if let Some(profile) = launch_profile.as_mut() {
            super::skill_mounts::harn::configure(profile, enabled, parsed_options.skill_view.as_ref())?;
        } else if parsed_options.skill_view.is_some() {
            return Err(acp_option_error("Harn selected skills require the reviewed session-model launch"));
        }
    }
    if acp_agent_name == "amp-acp" {
        let enabled = parsed_options.permission_mode != Some(acp_types::PermissionMode::DenyAll)
            && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true);
        if let Some(profile) = launch_profile.as_mut() {
            super::skill_mounts::amp_acp::configure(profile, enabled, parsed_options.skill_view.as_ref())?;
        } else if parsed_options.skill_view.is_some() {
            return Err(acp_option_error("Amp selected skills require the reviewed session-model launch"));
        }
    }
    if acp_agent_name == "poolside" {
        let enabled = parsed_options.permission_mode != Some(acp_types::PermissionMode::DenyAll)
            && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true);
        if let Some(profile) = launch_profile.as_mut() {
            super::skill_mounts::poolside::configure(profile, enabled, parsed_options.skill_view.as_ref())?;
        } else if parsed_options.skill_view.is_some() {
            return Err(acp_option_error("Poolside skills require the reviewed session-model launch"));
        }
    }
    if restricted_pi {
        let profile = launch_profile.as_mut().ok_or_else(|| acp_option_error("Missing restricted Pi launch"))?;
        super::skill_mounts::pi::configure_restricted(profile).map_err(to_api_error)?;
    }
    let auggie_sandbox = if restricted_auggie {
        let profile = launch_profile.as_mut().ok_or_else(|| acp_option_error("Missing restricted Auggie launch"))?;
        Some(super::skill_mounts::auggie::sandbox(profile, &cwd, parsed_options.skill_view.as_ref()).map_err(to_api_error)?)
    } else {
        None
    };
    let droid_sandbox = if restricted_droid {
        let profile = launch_profile.as_ref().ok_or_else(|| acp_option_error("Missing restricted Droid launch"))?;
        Some(super::skill_mounts::droid::sandbox(profile, &cwd, parsed_options.skill_view.as_ref()).map_err(to_api_error)?)
    } else {
        None
    };
    let hermes_sandbox = if restricted_hermes {
        let profile = launch_profile.as_ref().ok_or_else(|| acp_option_error("Missing restricted Hermes launch"))?;
        Some(super::skill_mounts::hermes::sandbox(profile, &cwd, parsed_options.skill_view.as_ref()).map_err(to_api_error)?)
    } else {
        None
    };
    if let Some(publish) = linux_mounts.skills
        && let Some(view) = &parsed_options.skill_view
    {
        let profile = launch_profile.as_mut().ok_or_else(|| {
            acp_option_error("Linux selected skills require a reviewed session_model launch")
        })?;
        view.validate()?;
        publish(profile, &cwd, view.root())?;
        view.validate()?;
    }
    if acp_agent_name == "antigravity" && let Some(view) = &parsed_options.skill_view {
        super::skill_mounts::antigravity::publish(
            launch_profile.as_mut().ok_or_else(|| acp_option_error("Missing Antigravity session model launch"))?,
            view,
        )?;
    }
    if acp_agent_name == "aionrs"
        && linux_mounts.skills.is_none()
        && parsed_options.skill_view.is_some()
    {
        let profile = launch_profile.as_ref().ok_or_else(|| {
            acp_option_error("aionrs selected skills require the reviewed session-model launch")
        })?;
        if parsed_options.permission_mode == Some(acp_types::PermissionMode::DenyAll)
            || merged_options.get("disable_tools").and_then(Value::as_bool) == Some(true)
        {
            return Err(acp_option_error("aionrs selected skills require tool approval"));
        }
        super::skill_mounts::aionrs::publish(
            profile.directory(),
            &cwd,
            parsed_options.skill_view.as_ref(),
        )?;
    }
    if acp_agent_name == "dimcode"
        && parsed_options.permission_mode != Some(acp_types::PermissionMode::DenyAll)
        && merged_options.get("disable_tools").and_then(Value::as_bool) != Some(true)
        && let Some(profile) = launch_profile.as_mut()
    {
        super::skill_mounts::dimcode::configure(profile, parsed_options.skill_view.as_ref())?;
    }
    if acp_agent_name == "sigit"
        && let Some(profile) = launch_profile.as_mut()
    {
        #[cfg(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        super::skill_mounts::sigit::configure_linux(
            profile,
            &cwd,
            parsed_options.skill_view.as_ref(),
        )
        .map_err(to_api_error)?;
        #[cfg(not(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        )))]
        super::skill_mounts::sigit::configure(profile, parsed_options.skill_view.as_ref())?;
    }
    if acp_agent_name == "stakpak" && let Some(profile) = launch_profile.as_ref() {
        super::skill_mounts::stakpak::publish(profile, parsed_options.skill_view.as_ref())?;
    }
    if acp_agent_name == "junie" && let Some(profile) = launch_profile.as_ref() {
        super::skill_mounts::junie::publish(profile, parsed_options.skill_view.as_ref())?;
    }
    if acp_agent_name == "qoder" && let Some(profile) = launch_profile.as_ref() {
        super::skill_mounts::qoder::publish(profile.directory(), parsed_options.skill_view.as_ref())?;
    }
    if acp_agent_name == "trae"
        && let Some(profile) = launch_profile.as_ref()
    {
        super::skill_mounts::trae::publish(profile.directory(), parsed_options.skill_view.as_ref())?;
    }
    if acp_agent_name == "corust-agent"
        && let Some(profile) = launch_profile.as_ref()
    {
        super::skill_mounts::corust_agent::publish(
            profile.directory(),
            &cwd,
            parsed_options.skill_view.as_ref(),
        )?;
    }
    if acp_agent_name == "cortex-code"
        && let Some(profile) = launch_profile.as_ref()
    {
        super::skill_mounts::cortex_code::publish(
            profile.directory(),
            &cwd,
            parsed_options.skill_view.as_ref(),
        )?;
    }
    if (autohand_selected || autohand_mcp) && let Some(profile) = launch_profile.as_mut() {
        super::skill_mounts::autohand::configure(profile, &cwd, parsed_options.skill_view.as_ref())?;
    }
    let openclaw_sandbox = if restricted_openclaw {
        let profile = launch_profile.as_ref().ok_or_else(|| acp_option_error("Missing restricted OpenClaw launch"))?;
        Some(super::skill_mounts::openclaw::restrict(
            profile, &cwd, parsed_options.skill_view.as_ref(), &parsed_options.mcp_servers,
        ).map_err(to_api_error)?)
    } else {
        None
    };
    if mimo_mcp || !openclaw_mcp.is_empty() || restricted_openclaw {
        parsed_options.mcp_servers.clear();
    }
    if iflow_mcp && launch_profile.as_ref().is_none_or(|profile| profile.managed_mcp.is_none()) {
        return Err(acp_option_error("Missing reviewed iFlow Linux MCP projection"));
    }
    if (glm_mcp || (cfg!(target_os = "linux") && vtcode_mcp))
        && launch_profile.as_ref().is_none_or(|profile| profile.managed_mcp.is_none())
    {
        return Err(acp_option_error(format!("Missing reviewed {acp_agent_name} Linux MCP projection")));
    }
    if let Some((servers, _)) = launch_profile.as_ref().and_then(|profile| profile.managed_mcp.as_ref()) {
        parsed_options.mcp_servers = servers.clone();
    }
    if acp_agent_name == "glm-acp-agent"
        && super::skill_mounts::glm_acp_agent::supports_session_view_target()
        && let Some(profile) = launch_profile.as_mut()
    {
        super::skill_mounts::glm_acp_agent::configure(
            profile,
            &cwd,
            parsed_options.skill_view.as_ref(),
        )?;
    }
    let mut normalized_acp_cfg = launch_profile
        .as_ref()
        .map(|profile| profile.config().clone())
        .unwrap_or(normalized_acp_cfg);
    if acp_agent_name == "vtcode" && let Some(profile) = launch_profile.as_ref() {
        super::skill_mounts::vtcode::configure(
            profile, &mut normalized_acp_cfg, vtcode_reads, parsed_options.skill_view.as_ref(),
        )?;
    }
    if acp_agent_name == "omp" && let Some(profile) = launch_profile.as_ref() {
        super::skill_mounts::omp::configure(
            profile,
            &mut normalized_acp_cfg,
            parsed_options.skill_view.as_ref(),
        )?;
    }
    if acp_agent_name == "mimo-code" && let Some(profile) = launch_profile.as_ref() {
        super::skill_mounts::mimo_code::configure(
            profile,
            &mut normalized_acp_cfg,
            parsed_options.skill_view.as_ref(),
        )?;
    }
    if cursor_skill_reads_disabled && launch_profile.is_some() {
        normalized_acp_cfg
            .env
            .insert("SHIJU_ACP_CURSOR_DISABLE_SKILL_READS".into(), "1".into());
    }
    if !employee && acp_agent_name != "openclaw" {
        H::scanner(
            &acp_agent_name,
            &mut normalized_acp_cfg,
            parsed_options.skill_view.as_ref(),
        )?;
    }
    let opencode_sandbox = if restricted_opencode {
        let profile = launch_profile.as_ref().ok_or_else(|| acp_option_error("Missing restricted OpenCode launch"))?;
        Some(super::skill_mounts::opencode::sandbox(
            profile, &mut normalized_acp_cfg, &cwd, parsed_options.skill_view.as_ref(),
        ).map_err(to_api_error)?)
    } else {
        None
    };
    let kilocode_sandbox = if restricted_kilocode {
        super::skill_mounts::kilocode::validate_mcp(&parsed_options.mcp_servers)?;
        let profile = launch_profile.as_ref().ok_or_else(|| acp_option_error("Missing restricted Kilocode launch"))?;
        Some(super::skill_mounts::kilocode::sandbox(
            profile, &mut normalized_acp_cfg, &cwd, parsed_options.skill_view.as_ref(),
        ).map_err(to_api_error)?)
    } else {
        None
    };
    (
        launch_profile.map(Arc::new),
        auggie_sandbox,
        droid_sandbox,
        hermes_sandbox,
        openclaw_sandbox,
        normalized_acp_cfg,
        opencode_sandbox,
        kilocode_sandbox,
        None,
    )
    };
    let mut request_usage = std::collections::HashMap::new();
    let command = normalized_acp_cfg.command.trim();
    if command.is_empty() {
        tracing::warn!(
            target: "vw_agent",
            model = %model.api.id,
            acp_agent = %acp_agent_name,
            "ACP command is empty"
        );
        return Err(Error::Api(message::AssistantError::Unknown {
            message: format!("acp command is empty for model {}", model.api.id),
        }));
    }

    let aionrs_text_replay = requires_aionrs_text_replay(&acp_agent_name, source, launch_profile.is_some());
    #[cfg(target_os = "linux")]
    let harn_text_replay = requires_harn_text_replay(
        &acp_agent_name, require_read_only_desktop, launch_profile.as_deref(),
    );
    #[cfg(not(target_os = "linux"))]
    let harn_text_replay = false;
    let gateway_text_replay = aionrs_text_replay || harn_text_replay;
    let requested_force_new_session = !employee
        && fork_replay.is_none()
        && recovered.is_none()
        && workbench_turn.is_none()
        && (gateway_text_replay
            || restricted_droid
            || restricted_openclaw
            || vtcode_mcp
            || vtcode_selected
            || autohand_selected
            || autohand_mcp
            || merged_options
                .get("acp_force_new_session")
                .and_then(Value::as_bool)
                .unwrap_or(false));
    let replay_strategy = if fork_history_needed || gateway_text_replay {
        AcpReplayStrategy::Full
    } else {
        parse_replay_strategy(merged_options)
    };
    let replay_recent_count = parse_recent_count(merged_options);
    let initial_prompt_len = employee_text.as_ref().map_or_else(
        || build_request_prompt(
            &chat_messages,
            requested_force_new_session || fork_history_needed,
            replay_strategy,
            replay_recent_count,
        ).len(),
        String::len,
    );
    tracing::info!(
        target: "vw_agent",
        model = %model.api.id,
        acp_agent = %acp_agent_name,
        command,
        args_count = normalized_acp_cfg.args.len(),
        prompt_len = initial_prompt_len,
        reused_session_model_client = reused_client_entry.is_some(),
        "resolved ACP request configuration"
    );
    let acp_agent_name = acp_agent_name.to_string();
    if !employee && source == AcpModelSource::CliLocal && launch_profile.is_none() {
        H::apply_workbench_child_environment(session_id, &cwd, &mut normalized_acp_cfg.env);
    }
    let session_model_reusable = session_model_lease_eligible
        && launch_profile.is_some()
        && !requested_force_new_session
        && parsed_options.workflow_mcp.is_none();
    let close_client_after_request = employee
        || explicit_close_client_after_request
        || (launch_profile.is_some() && !session_model_reusable);
    let codex_responses = launch_profile.as_deref().filter(|profile| {
        acp_agent_name == "codex"
            && source == AcpModelSource::SessionModel
            && model.provider_id == "openai"
            && super::model_source::drivers::launch_route("codex", profile)
                .is_ok_and(|route| {
                    use model_protocols::ModelProtocol;
                    matches!(route.target, ModelProtocol::Responses | ModelProtocol::Chat)
                })
    });
    let claude_responses = launch_profile.as_deref().filter(|profile| {
        acp_agent_name == "claude"
            && model.connection().is_some()
            && super::model_source::drivers::launch_route("claude", profile)
                .is_ok_and(|route| {
                    super::model_source::drivers::claude::is_openai_responses_bridge(&route)
                })
    });
    let cwd_text = cwd.to_string_lossy().into_owned();
    let walk_boundary = acp_storage::find_git_repository_root(&cwd_text)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| cwd_text.clone());
    let session_name = acp_session_name(&scoped_session);
    if source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
        && let Some(options) = parsed_options.session_options.as_mut() {
            options.model = None;
        }
    let mut force_new_session = requested_force_new_session;
    let mut recovered_session_change = false;
    loop {
        let prompt = if let Some(text) = &employee_text {
            acp_types::prompt_content::text_prompt(text.clone())
        } else {
            super::content::build_request_content(
                &chat_messages,
                force_new_session || fork_history_needed,
                replay_strategy,
                replay_recent_count,
                build_request_prompt,
            )
            .map_err(to_api_error)?
        };
        if prompt.is_empty() {
            tracing::warn!(
                target: "vw_agent",
                model = %model.api.id,
                acp_agent = %acp_agent_name,
                "ACP prompt is empty"
            );
            return Err(Error::Api(message::AssistantError::Unknown {
                message: "acp prompt is empty".to_string(),
            }));
        }

        if let Some(view) = &parsed_options.skill_view {
            view.validate().map_err(to_api_error)?;
        }
        if reused_client_entry.is_none() {
            super::session::stop_incompatible_cached_clients::<H>(
                &acp_agent_name,
                &normalized_acp_cfg,
                &cwd,
                &parsed_options,
            )
            .await?;
        }
        #[cfg(target_os = "linux")]
        if auggie_sandbox.is_some() {
            super::skill_mounts::auggie::validate_protocol_owner(
                launch_profile.as_deref(), &parsed_options.mcp_servers,
            ).map_err(to_api_error)?;
        }
        #[cfg(target_os = "linux")]
        if require_read_only_desktop {
            if !needs_read_only_desktop_launch(&acp_agent_name, source, &parsed_options)
                || parsed_options.skill_view.is_some()
            {
                return Err(acp_option_error(
                    "This isolated desktop launch requires model-only read access",
                ));
            }
            let project = H::project_id()
                .ok_or_else(|| acp_option_error("ACP isolated launch requires project context"))?;
            let identity = super::model_source::launch_identity(
                H::tenant(),
                project,
                &acp_agent_name,
                model,
                &scoped_session,
            );
            verify_read_only_desktop_launch(&acp_agent_name, launch_profile.as_deref(), &identity)
                .map_err(to_api_error)?;
        }
        let cached_client_entry = if let Some(reused) = reused_client_entry.take() {
            reused
        } else if session_model_reusable
            && let (Some(profile), Some(lease_key)) =
                (launch_profile.as_ref(), session_model_lease_key.as_ref())
        {
            register_leased_session_model_client::<H>(
                &acp_agent_name,
                &normalized_acp_cfg,
                &cwd,
                &parsed_options,
                auggie_sandbox.clone(),
                hermes_sandbox.clone(),
                droid_sandbox.clone(),
                kilocode_sandbox.clone(),
                opencode_sandbox.clone(),
                openclaw_sandbox.clone(),
                Arc::clone(profile),
                lease_key.clone(),
                super::cache::DEFAULT_SESSION_MODEL_IDLE_TTL,
            )
        } else {
            get_cached_acp_client_with_approval::<H>(
                &acp_agent_name,
                &normalized_acp_cfg,
                &cwd,
                &parsed_options,
                auggie_sandbox.clone(),
                hermes_sandbox.clone(),
                droid_sandbox.clone(),
                kilocode_sandbox.clone(),
                opencode_sandbox.clone(),
                openclaw_sandbox.clone(),
                launch_profile.as_deref(),
            )
        };
        let _ = cached_client_entry.client.touch();
        let _request_cleanup = super::session::RequestClientCleanup::new(&cached_client_entry);
        let cached_client = &cached_client_entry.client;
        if let Some(lease) = &worktree_use {
            let mut held = cached_client.worktree_use.lock();
            if held.is_none() {
                *held = Some(Arc::clone(lease));
            }
        }
        let _prompt_guard = cached_client.prompt_lock.lock().await;
        #[cfg(target_os = "linux")]
        if let Some(session) = launch_profile.as_ref().and_then(|profile| profile.harn_linux_session.clone()) {
            cached_client.client.bind_harn_linux_session(session).map_err(to_api_error)?;
        }
        #[cfg(windows)]
        if let Some(session) = launch_profile.as_ref().and_then(|profile| profile.omp_windows_session.clone()) {
            cached_client.client.bind_omp_windows_session(session).map_err(to_api_error)?;
        }
        #[cfg(windows)]
        if let Some(session) = launch_profile.as_ref().and_then(|profile| profile.mimo_windows_session.clone()) {
            cached_client.client.bind_mimo_windows_session(session).map_err(to_api_error)?;
        }
        #[cfg(windows)]
        if let Some(session) = launch_profile.as_ref().and_then(|profile| profile.stakpak_windows_session.clone()) {
            cached_client.client.bind_stakpak_windows_session(session).map_err(to_api_error)?;
        }

        if let Some(profile) = launch_profile.as_ref() {
            profile.validate_managed_mcp().map_err(to_api_error)?;
        }
        let employee_reference = if employee {
            Some(normalized_acp_cfg.env.get(super::model_source::profile::REFERENCE_ENV)
                .ok_or_else(|| acp_option_error("Employee ACP launch binding is incomplete"))?)
        } else {
            None
        };
        let record = if let Some(anchor) = workbench_anchor {
            super::recovery::workbench_record(
                locked_selection,
                anchor,
                &cwd_text,
                session_name.as_deref(),
                &super::session::record_command(&normalized_acp_cfg),
            )
            .await
            .map_err(|_| acp_option_error("Original ACP workbench history is unavailable"))
        } else if let (Some(reference), Some(selection)) = (employee_reference, locked_selection) {
            acp_storage::resolve_session_record(&selection.record_id).await
                .map_err(to_api_error)
                .and_then(|record| {
                    if record.vwacp_record_id == selection.record_id
                        && (&record.agent_command == reference || legacy_employee_record(&record))
                    {
                        Ok(record)
                    } else {
                        Err(acp_option_error("Employee ACP session binding changed"))
                    }
                })
        } else if let Some(recovered) = &recovered {
            Ok(recovered.record.clone())
        } else {
            find_or_create_cached_session_record::<H>(
                cached_client.as_ref(),
                &acp_agent_name,
                &normalized_acp_cfg,
                &cwd,
                &walk_boundary,
                session_name.clone(),
                &parsed_options,
                match (force_new_session, harn_text_replay) {
                    (true, true) => CachedRecordPolicy::NewWorker,
                    (true, false) => CachedRecordPolicy::Replace,
                    (false, _) => CachedRecordPolicy::Reuse,
                },
            )
            .await
        };
        let mut record = match record {
            Ok(record) => record,
            Err(err) => {
                close_client_after_request_if_needed(
                    close_client_after_request,
                    &cached_client_entry,
                )
                .await;
                return Err(err);
            }
        };

        if let Some(state) = &fork_replay
            && let Err(error) = state.validate_record(&record)
        {
            close_client_after_request_if_needed(true, &cached_client_entry).await;
            return Err(to_api_error(error));
        }

        let acp_session_id = record.acp_session_id.clone();
        if let Some(reference) = employee_reference {
            if (record.agent_command != *reference
                || !cached_client.client.has_reusable_session(&acp_session_id))
                && let Err(error) = cached_client.client.load_session(acp_session_id.clone(), &cwd).await
            {
                close_client_after_request_if_needed(true, &cached_client_entry).await;
                return Err(to_api_error(format!("could not restore Employee ACP session: {error}")));
            }
            record.agent_command.clone_from(reference);
        }
        if local {
            if record.cwd != cwd_text || record.name != session_name
                || record.agent_command != super::session::record_command(&normalized_acp_cfg)
                || (!force_new_session && locked_selection.is_some_and(|s| s.record_id != record.vwacp_record_id))
            {
                return Err(acp_option_error("ACP native record identity changed"));
            }
            if !cached_client.client.has_reusable_session(&acp_session_id) {
                if workbench_anchor.is_some() {
                    super::recovery::load_workbench_history(&cached_client.client, &acp_session_id, &cwd)
                        .await.map_err(|_| acp_option_error("Original ACP workbench history is unavailable"))?;
                } else if cached_client.client.resume_session(&acp_session_id, &cwd).await.is_err() {
                    cached_client.client.load_session(&acp_session_id, &cwd).await.map_err(to_api_error)?;
                }
            }
            if locked_selection.is_some() || recovered.is_some() {
                super::native_apply::migrate(&mut record, &acp_agent_name);
            }
            // A fresh peer supplies its own defaults. Only an omitted patch
            // inherits controls across a forced restart of the logical session.
            if force_new_session && native_patch.is_none()
                && let Some(previous) = previous_native.as_ref()
                && let Some(state) = record.vwacp.as_mut()
            {
                state.native_controls = Some(previous.clone());
            }
        }
        let native = local && (native_patch.is_some() || super::native_apply::saved(&record).is_some());
        if !employee {
            let bound_model_id =
                launch_profile.as_ref().and_then(|profile| profile.session_model_id.as_deref());
            if let Some(model_id) = bound_model_id {
                acp_access_policy::session_mode_preference::set_desired_model_id(&mut record, Some(model_id));
            }
            if acp_access_policy::session_mode_preference::get_desired_mode_id(record.vwacp.as_ref()).is_none() {
                acp_access_policy::session_mode_preference::set_desired_mode_id(&mut record, parsed_options.session_mode.as_deref());
            }
            let saved_config = acp_access_policy::session_mode_preference::get_desired_config_options(record.vwacp.as_ref());
            for (id, value) in &parsed_options.session_config_options {
                if !saved_config.contains_key(id)
                    && matches!(id.as_str(), "mode" | "edit_approval_policy")
                {
                    acp_access_policy::session_mode_preference::set_desired_config_option(&mut record, id, value);
                }
            }
            super::controls::prepare_access_restore(&cached_client.client, &mut record);
            if !super::controls::has_saved_config_category(
                &record,
                agent_client_protocol::SessionConfigOptionCategory::Mode,
            ) && let Some(mode_id) = acp_access_policy::session_mode_preference::get_desired_mode_id(record.vwacp.as_ref())
                .or_else(|| parsed_options.session_mode.clone())
                && let Err(err) = apply_default_mode(
                    &cached_client.client,
                    &acp_session_id,
                    &cwd,
                    cached_client.client.restored_permission_value("mode", &mode_id).to_owned(),
                )
                .await
                {
                    close_client_after_request_if_needed(
                        close_client_after_request,
                        &cached_client_entry,
                    )
                    .await;
                    return Err(err);
                }
            if !native && (bound_model_id.is_some()
                || (launch_profile.is_none()
                    && !super::controls::has_saved_config_category(
                        &record,
                        agent_client_protocol::SessionConfigOptionCategory::Model,
                    )))
                && let Some(model_id) =
                    acp_access_policy::session_mode_preference::get_desired_model_id(record.vwacp.as_ref()).or_else(|| {
                        parsed_options
                            .session_options
                            .as_ref()
                            .and_then(|options| options.model.clone())
                    })
                && !cached_client
                    .client
                    .session_capabilities(&acp_session_id)
                    .and_then(|info| info.models)
                    .is_some_and(|models| models.current_model_id.0.as_ref() == model_id)
                && let Err(err) = cached_client
                    .client
                    .set_session_model(acp_session_id.clone(), &cwd, model_id)
                    .await
                    .map_err(to_api_error)
                {
                    close_client_after_request_if_needed(
                        close_client_after_request,
                        &cached_client_entry,
                    )
                    .await;
                    return Err(err);
                }
            let mut config_options: std::collections::BTreeMap<_, _> =
                parsed_options.session_config_options.iter().cloned().collect();
            let info = cached_client.client.session_capabilities(&acp_session_id);
            let advertised = info
                .as_ref()
                .and_then(|info| info.config_options.as_deref())
                .or_else(|| record.vwacp.as_ref().and_then(|state| state.config_options.as_deref()))
                .unwrap_or_default();
            let is_reasoning = |id: &str| {
                is_reasoning_config_id(id)
                    || advertised
                        .iter()
                        .any(|option| option.id.0.as_ref() == id && is_reasoning_config(option))
            };
            if parsed_options.desktop_workspace.is_some()
                && info.as_ref().and_then(|info| info.config_options.as_ref()).is_some_and(|options| {
                    options.iter().any(|option| {
                        config_options.contains_key(option.id.0.as_ref())
                            && super::controls::is_permission_config(option)
                    })
                })
            {
                close_client_after_request_if_needed(close_client_after_request, &cached_client_entry)
                    .await;
                return Err(super::acp_option_error(
                    "ACP request options cannot change native permissions",
                ));
            }
            let native_config = |id: &str| {
                info.as_ref().and_then(|info| info.config_options.as_ref()).and_then(|options| {
                    options.iter().find(|option| {
                        option.id.0.as_ref() == id && super::controls::is_model_config(option)
                    })
                })
            };
            if locked_selection.is_some() || recovered.is_some() {
                config_options.retain(|id, _| id != "model" && native_config(id).is_none());
            }
            let mut saved_config =
                acp_access_policy::session_mode_preference::get_desired_config_options(record.vwacp.as_ref());
            if dedup_reasoning_aliases(&mut saved_config, advertised) {
                config_options.retain(|id, _| !is_reasoning(id));
            } else {
                dedup_reasoning_aliases(&mut config_options, advertised);
            }
            config_options.extend(saved_config);
            if native {
                config_options.retain(|id, _| acp_access_policy::session_mode_preference::is_private_config_key(id));
            }
            if launch_profile.is_some() {
                config_options.retain(|id, _| id != "model" && native_config(id).is_none());
            }
            let implicit_effort = !native && !config_options.keys().any(|id| is_reasoning(id));
            let configured_ids: Vec<_> = config_options.keys().cloned().collect();
            let mut config_options = config_options.into_iter().collect::<Vec<_>>();
            config_options.sort_by_key(|(id, _)| is_reasoning(id));
            let explicit_config = merged_options.get("acp_session_config").and_then(Value::as_object);
            let use_default_effort = matches!(acp_agent_name.as_str(), "codex" | "claude")
                && !explicit_config.is_some_and(|config| {
                    config.iter().any(|(id, value)| {
                        is_reasoning_config_id(id.trim())
                            && !value.is_null()
                            && value.as_str().is_none_or(|value| !value.trim().is_empty())
                    })
                });
            let mut responses_effort = None;
            for (config_id, value) in config_options {
                // A new OpenAI model may precede the Codex adapter's model list.
                // Only fall back for a client effort, never an explicit ACP control.
                let codex_fallback = codex_responses.is_some()
                    && use_default_effort
                    && merged_options["reasoning_effort"].as_str() == Some(value.as_str())
                    && is_unadvertised_reasoning_config(Some(advertised), &config_id);
                if codex_fallback || (claude_responses.is_some() && is_reasoning_config_id(&config_id)) {
                    if !model_protocol::responses::supports_effort(model, &value) {
                        return Err(acp_option_error(format!(
                            "The selected OpenAI model does not support reasoning effort {value}"
                        )));
                    }
                    responses_effort = Some(value);
                    continue;
                }
                if let Some(option) = native_config(&config_id)
                    && let agent_client_protocol::SessionConfigKind::Select(select) = &option.kind
                    && select.current_value.0.as_ref() == value
                {
                    continue;
                }
                let value =
                    cached_client.client.restored_permission_value(&config_id, &value).to_owned();
                if let Err(err) = cached_client
                    .client
                    .set_session_config_option(acp_session_id.clone(), &cwd, config_id, value)
                    .await
                {
                    if use_default_effort
                        && matches!(&err, AcpError::UnadvertisedReasoningOption(_))
                    {
                        continue;
                    }
                    close_client_after_request_if_needed(
                        close_client_after_request,
                        &cached_client_entry,
                    )
                    .await;
                    return Err(to_api_error(err));
                }
            }
            // A model or mode change can replace the available levels. Use live declarations
            // rather than the previous session's snapshot, and never save a default as intent.
            if implicit_effort && local
                && let Ok(cat) = super::native_apply::catalog(&cached_client.client, &record, &acp_agent_name)
                && !cat.options.iter().any(|o| {
                    o.category.as_deref() == Some("thought_level") && match &o.address {
                        vw_api_acp_model::native_options::AcpNativeAddress::Mode =>
                            acp_access_policy::session_mode_preference::get_desired_mode_id(record.vwacp.as_ref()).is_some(),
                        vw_api_acp_model::native_options::AcpNativeAddress::Config(id) =>
                            configured_ids.contains(id),
                        _ => false,
                    }
                })
                && let Err(error) = super::native_apply::apply_default_effort(
                    &cached_client.client, &record, &acp_agent_name, cat, &[], &mut false,
                ).await
            {
                close_client_after_request_if_needed(close_client_after_request, &cached_client_entry).await;
                return Err(acp_option_error(error.to_string()));
            }
            if implicit_effort && launch_profile.as_ref().is_some_and(|p| p.model_supports_reasoning) {
                let live = cached_client.client.session_capabilities(&acp_session_id)
                    .and_then(|info| info.config_options).unwrap_or_default();
                let supports = |level: &str| model_protocol::responses::supports_effort(model, level);
                if claude_responses.is_some() || (codex_responses.is_some()
                    && is_unadvertised_reasoning_config(Some(&live), "reasoning_effort"))
                {
                    responses_effort = super::controls::EFFORT_LEVELS.into_iter()
                        .find(|level| supports(level)).map(str::to_owned);
                } else if let Some((id, value)) = super::controls::managed_default_effort(
                    &acp_agent_name, &live, |level| model.capabilities.reasoning_options.is_none() || supports(level),
                ) && let Err(err) = cached_client.client
                    .set_session_config_option(acp_session_id.clone(), &cwd, id, value).await
                {
                    close_client_after_request_if_needed(close_client_after_request, &cached_client_entry).await;
                    return Err(to_api_error(err));
                }
            }
            if let Some(profile) = claude_responses.or(codex_responses) {
                profile.set_responses_effort(responses_effort).map_err(to_api_error)?;
            }

            if local && !native {
                super::native_apply::sync(&cached_client.client, &mut record);
            }
        }
        apply_lifecycle_snapshot_to_record(
            &mut record,
            &cached_client.client.get_agent_lifecycle_snapshot(),
        );
        let selection = super::lifecycle::Selection {
            agent: acp_agent_name.clone(),
            model: selected_model.clone(),
            generation,
            record_id: record.vwacp_record_id.clone(),
        };
        if native {
            let commit = recovered.is_none().then_some((&selection_store, &selection));
            let result = super::native_apply::transact(
                &cached_client.client, &mut record, &acp_agent_name, native_patch.clone(),
                |candidate, applying| async move {
                    write_session_record(&candidate).await.is_ok()
                        && (!applying || commit.is_none_or(|(store, value)| store.commit(value).is_ok()))
                },
            ).await;
            if let Err(error) = result {
                close_client_after_request_if_needed(close_client_after_request, &cached_client_entry).await;
                return Err(acp_option_error(format!("{error}. Refresh the native options and select again.")));
            }
        } else if let Err(err) = write_session_record(&record).await.map_err(to_api_error) {
            close_client_after_request_if_needed(close_client_after_request, &cached_client_entry)
                .await;
            return Err(err);
        }

        if !native && recovered.is_none()
            && let Err(error) = selection_store.commit(&selection)
        {
            close_client_after_request_if_needed(true, &cached_client_entry).await;
            return Err(to_api_error(error));
        }

        if let Some(installation_id) = &workbench_installation {
            let register = async {
                if !cached_client.client.has_reusable_session(&acp_session_id) {
                    super::recovery::load_workbench_history(
                        &cached_client.client,
                        &acp_session_id,
                        &cwd,
                    )
                    .await
                    .map_err(|_| {
                        acp_option_error("Original ACP workbench history is unavailable")
                    })?;
                }
                let pid =
                    cached_client.client.get_agent_lifecycle_snapshot().pid.ok_or_else(|| {
                        acp_option_error("ACP workbench process could not be identified")
                    })?;
                H::record_workbench_peer(
                    session_id,
                    super::recovery::WorkbenchAnchor {
                        id: acp_session_id.clone(),
                        backend: acp_agent_name.clone(),
                        installation_id: installation_id.clone(),
                    },
                    pid,
                )
                .await
                .map_err(to_api_error)
            };
            if let Err(err) = register.await {
                close_client_after_request_if_needed(true, &cached_client_entry).await;
                return Err(err);
            }
        }

        if let Some(state) = &mut fork_replay
            && let Err(error) = state.begin(&record)
        {
            close_client_after_request_if_needed(true, &cached_client_entry).await;
            return Err(to_api_error(error));
        }

        if employee_stop.as_ref().is_some_and(|stop| stop.is_cancelled()) {
            close_client_after_request_if_needed(true, &cached_client_entry).await;
            on_event(StreamEvent::Done {
                finish_reason: Some("cancelled".into()),
                usage: ui_types::TokenUsage::default(),
            });
            return Ok(());
        }

        let (acp_message_tx, mut acp_message_rx) = {
            let (tx, rx) = mpsc::unbounded_channel::<AcpJsonRpcMessage>();
            (tx, rx)
        };
        *cached_client.output_tx.lock() = Some(acp_message_tx.clone());

        let prompt_client = cached_client.client.clone();
        let prompt_cwd = cwd.clone();
        let prompt_text = prompt.clone();
        let prompt_session_id = record.acp_session_id.clone();
        if let Some(profile) = launch_profile.as_ref() {
            profile.validate_managed_mcp().map_err(to_api_error)?;
        }
        if (glm_managed || iflow_managed || linux_mounts.skills.is_some())
            && let Some(view) = &parsed_options.skill_view
        {
            view.validate()?;
        }
        if native && let Some(expected) = super::native_apply::saved(&record).and_then(|s| s.acp_native_selection.as_ref()) {
            let current = super::native_apply::catalog(&cached_client.client, &record, &acp_agent_name).map_err(to_api_error)?;
            let launch = super::native_modes::settings(
                &acp_agent_name, record.agent_config.as_ref(), Some(expected),
            ).map_err(to_api_error)?;
            if launch != parsed_options.claude_settings {
                return Err(acp_option_error("Claude session settings changed, refresh and retry"));
            }
            let live = super::native_modes::live_entries(expected);
            super::native_apply::confirm(&current, &live).map_err(to_api_error)?;
        }
        let approval = H::approval(&cached_client.permission_confirmation, session_id);
        let mut acp_task = tokio::spawn(async move {
            let mut on_prompt_event = |_event: acp_types::PromptEvent| {};
            prompt_client
                .run_prompt(
                    PromptRequest::from_content(prompt_cwd, prompt_text)
                        .with_session_strategy(if native { SessionStrategy::ReuseOnly(prompt_session_id) } else { SessionStrategy::ResumeOrLoad(prompt_session_id) }),
                    &mut on_prompt_event,
                )
                .await
                .map_err(to_api_error)
        });

        let mut acp_error: Option<Error> = None;
        let mut delta_count = 0usize;
        let mut tool_updates = AcpToolUpdates::default();
        let mut latest_usage = ui_types::TokenUsage::default();
        let mut finish_reason = None;
        let mut abort_rx = abort.cloned();
        let stop_session = record.acp_session_id.clone();
        let request_employee_stop = async {
            let Some(stop) = &employee_stop else {
                return std::future::pending::<()>().await;
            };
            stop.cancelled().await;
            while !cached_client.client.cancel(&stop_session).await.unwrap_or(false) {
                tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            }
        };
        tokio::pin!(request_employee_stop);
        let reviewed_batch = launch_profile.as_ref().filter(|profile| {
            (iflow_managed || glm_managed || linux_mcp.is_some())
                && profile.managed_mcp_current.is_some()
        });
        let batch_revoked = async {
            if let Some(profile) = reviewed_batch {
                profile.binding.cancelled().cancelled().await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        tokio::pin!(batch_revoked);
        let revoke_auggie_relay = || {
            if cfg!(target_os = "linux") && restricted_auggie
                && let Some(profile) = launch_profile.as_ref()
            {
                profile.binding.revoke();
            }
        };
        let mut employee_stop_sent = false;
        loop {
            if should_abort(abort) {
                revoke_auggie_relay();
                drop(approval);
                *cached_client.output_tx.lock() = None;
                let _ = cached_client.client.cancel(record.acp_session_id.clone()).await;
                acp_task.abort();
                let _ = acp_task.await;
                on_event(StreamEvent::Error(message::AssistantError::MessageAbortedError {
                    message: "aborted".to_string(),
                }));
                close_client_after_request_if_needed(
                    close_client_after_request,
                    &cached_client_entry,
                )
                .await;
                return Err(Error::Aborted);
            }
            if let Some(abort_rx) = abort_rx.as_mut() {
                tokio::select! {
                    _ = &mut batch_revoked => {
                        acp_task.abort();
                        let _ = (&mut acp_task).await;
                        acp_error = Some(acp_option_error("Reviewed ACP MCP selection was revoked"));
                        break;
                    }
                    _ = &mut request_employee_stop, if !employee_stop_sent => {
                        employee_stop_sent = true;
                    }
                    changed = abort_rx.changed() => {
                        match changed {
                            Ok(_) if *abort_rx.borrow() => {
                                revoke_auggie_relay();
                                drop(approval);
                                *cached_client.output_tx.lock() = None;
                                let _ = cached_client.client.cancel(record.acp_session_id.clone()).await;
                                acp_task.abort();
                                let _ = acp_task.await;
                                on_event(StreamEvent::Error(message::AssistantError::MessageAbortedError {
                                    message: "aborted".to_string(),
                                }));
                                close_client_after_request_if_needed(
                                    close_client_after_request,
                                    &cached_client_entry,
                                )
                                .await;
                                return Err(Error::Aborted);
                            }
                            Ok(_) | Err(_) => {}
                        }
                    }
                    maybe_message = acp_message_rx.recv() => {
                        if let Some(message) = maybe_message {
                            dispatch_acp_message(
                                &message,
                                employee,
                                !employee && launch_profile.is_none(),
                                &mut request_usage,
                                on_event,
                                &mut latest_usage,
                                &mut delta_count,
                                &mut tool_updates,
                                H::tool_input_preview,
                            );
                        }
                    }
                    joined = &mut acp_task => {
                        *cached_client.output_tx.lock() = None;
                        match joined {
                            Ok(Ok(result)) => {
                                finish_reason = result.finish_reason.clone();
                                if let Some(usage) = result.usage {
                                    latest_usage = ui_types::TokenUsage {
                                        input_tokens: usage.input_tokens,
                                        output_tokens: usage.output_tokens,
                                        cached_tokens: usage.cached_tokens,
                                        reasoning_tokens: usage.reasoning_tokens,
                                    };
                                }
                                if result.session_id != record.acp_session_id {
                                    record.acp_session_id = result.session_id;
                                }
                            }
                            Ok(Err(err)) => {
                                acp_error = Some(to_api_error(err));
                            }
                            Err(err) => {
                                let api_err = to_api_error(err.to_string());
                                acp_error = Some(api_err);
                            }
                        }
                        while let Ok(message) = acp_message_rx.try_recv() {
                            dispatch_acp_message(
                                &message,
                                employee,
                                !employee && launch_profile.is_none(),
                                &mut request_usage,
                                on_event,
                                &mut latest_usage,
                                &mut delta_count,
                                &mut tool_updates,
                                H::tool_input_preview,
                            );
                        }
                        break;
                    }
                }
            } else {
                tokio::select! {
                    _ = &mut batch_revoked => {
                        acp_task.abort();
                        let _ = (&mut acp_task).await;
                        acp_error = Some(acp_option_error("Reviewed ACP MCP selection was revoked"));
                        break;
                    }
                    _ = &mut request_employee_stop, if !employee_stop_sent => {
                        employee_stop_sent = true;
                    }
                    maybe_message = acp_message_rx.recv() => {
                        if let Some(message) = maybe_message {
                            dispatch_acp_message(
                                &message,
                                employee,
                                !employee && launch_profile.is_none(),
                                &mut request_usage,
                                on_event,
                                &mut latest_usage,
                                &mut delta_count,
                                &mut tool_updates,
                                H::tool_input_preview,
                            );
                        }
                    }
                    joined = &mut acp_task => {
                        *cached_client.output_tx.lock() = None;
                        match joined {
                            Ok(Ok(result)) => {
                                finish_reason = result.finish_reason.clone();
                                if let Some(usage) = result.usage {
                                    latest_usage = ui_types::TokenUsage {
                                        input_tokens: usage.input_tokens,
                                        output_tokens: usage.output_tokens,
                                        cached_tokens: usage.cached_tokens,
                                        reasoning_tokens: usage.reasoning_tokens,
                                    };
                                }
                                if result.session_id != record.acp_session_id {
                                    record.acp_session_id = result.session_id;
                                }
                            }
                            Ok(Err(err)) => {
                                acp_error = Some(to_api_error(err));
                            }
                            Err(err) => {
                                let api_err = to_api_error(err.to_string());
                                acp_error = Some(api_err);
                            }
                        }
                        while let Ok(message) = acp_message_rx.try_recv() {
                            dispatch_acp_message(
                                &message,
                                employee,
                                !employee && launch_profile.is_none(),
                                &mut request_usage,
                                on_event,
                                &mut latest_usage,
                                &mut delta_count,
                                &mut tool_updates,
                                H::tool_input_preview,
                            );
                        }
                        break;
                    }
                }
            }
        }

        drop(approval);
        *cached_client.output_tx.lock() = None;
        if let Some(profile) = reviewed_batch
            && let Err(error) = profile.validate_managed_mcp()
        {
            acp_error = Some(to_api_error(error));
        }
        if fork_history_needed && finish_reason.as_deref() == Some("cancelled") {
            acp_error = Some(to_api_error(
                "fork history delivery is uncertain after a cancelled ACP prompt; create a new fork",
            ));
        }
        if let Some(err) = acp_error {
            if !employee
                && !harn_text_replay
                && !fork_history_needed
                && workbench_turn.is_none()
                && !recovered_session_change
                && is_acp_session_changed_error(&err)
            {
                recovered_session_change = true;
                force_new_session = false;
                tracing::warn!(
                    target: "vw_agent",
                    model = %model.api.id,
                    acp_agent = %acp_agent_name,
                    "ACP session changed during prompt; retrying the original session"
                );
                close_client_after_request_if_needed(
                    close_client_after_request || session_model_reusable,
                    &cached_client_entry,
                )
                .await;
                continue;
            }
            close_client_after_request_if_needed(
                close_client_after_request || session_model_reusable,
                &cached_client_entry,
            )
            .await;
            return Err(err);
        }

        if workbench_turn.is_some() && record.acp_session_id != acp_session_id {
            close_client_after_request_if_needed(true, &cached_client_entry).await;
            return Err(acp_option_error("ACP workbench peer changed the original session ID"));
        }
        let now = acp_storage::iso_now();
        if let Some(profile) = launch_profile.as_deref()
            && profile.model_api.as_ref().is_some_and(|api| match acp_agent_name.as_str() {
                "codex" | "claude" => {
                    super::model_source::drivers::launch_route(&acp_agent_name, profile)
                        .is_ok_and(|route| !route.conversion_required)
                }
                "opencode" => model_protocol::endpoint_urls::chat_url(api).is_ok(),
                "copilot" => {
                    profile.model_reasoning_options.is_some()
                        && model_protocol::endpoint_urls::chat_url(api).is_ok()
                }
                _ => false,
            })
        {
            let options = cached_client
                .client
                .session_capabilities(&acp_session_id)
                .and_then(|info| info.config_options)
                .unwrap_or_default();
            let effort = options
                .into_iter()
                .filter(|option| {
                    profile.model_supports_reasoning
                        && super::controls::is_managed_effort_config(&acp_agent_name, option)
                })
                .collect();
            acp_access_policy::session_mode_preference::sync_config_options(&mut record, Some(effort));
        }
        if local {
            super::native_apply::sync(&cached_client.client, &mut record);
        }
        record.last_used_at = now.clone();
        record.last_prompt_at = Some(now);
        record.closed = Some(false);
        apply_lifecycle_snapshot_to_record(
            &mut record,
            &cached_client.client.get_agent_lifecycle_snapshot(),
        );
        if let Err(err) = write_session_record(&record).await.map_err(to_api_error) {
            close_client_after_request_if_needed(close_client_after_request, &cached_client_entry)
                .await;
            return Err(err);
        }

        if recovered.is_some()
            && let Err(error) = selection_store.commit(&selection)
        {
            close_client_after_request_if_needed(true, &cached_client_entry).await;
            return Err(to_api_error(error));
        }

        if let Some(state) = &mut fork_replay
            && let Err(error) = state.complete(&record)
        {
            close_client_after_request_if_needed(true, &cached_client_entry).await;
            return Err(to_api_error(error));
        }

        for (id, usage) in request_usage.drain() {
            H::record_usage(&model.provider_id, &model.api.id, &acp_session_id, &acp_agent_name, &id, usage);
        }
        on_event(StreamEvent::Done { finish_reason, usage: latest_usage });

        tracing::info!(
            target: "vw_agent",
            model = %model.api.id,
            acp_agent = %acp_agent_name,
            delta_count,
            "forwarding ACP deltas to stream consumer"
        );
        if close_client_after_request {
            close_client_after_request_if_needed(true, &cached_client_entry).await;
        } else if session_model_reusable {
            let final_generation = cached_client_entry.client.touch();
            schedule_session_model_idle_eviction(&cached_client_entry, final_generation);
        }
        return Ok(());
    }
}

fn validate_antigravity_access<S>(
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
    options: &super::options::ParsedAcpOptions<S>,
    tools_disabled: bool,
) -> Result<(), Error> {
    use acp_types::PermissionMode;
    use vw_api_acp_model::acp_model_source::AcpModelSource;

    if !options.skill_mounts.is_empty() && source != AcpModelSource::SessionModel {
        return Err(acp_option_error("Antigravity skill mounts require the gateway-owned session model launch"));
    }
    if (source == AcpModelSource::SessionModel
        || !options.mcp_servers.is_empty()
        || options.workflow_mcp.is_some())
        && (options.desktop_workspace.is_none()
            || !options.full_access
            || options.permission_mode != Some(PermissionMode::ApproveAll)
            || options.non_interactive_permissions.is_some()
            || tools_disabled)
    {
        return Err(acp_option_error("Antigravity session models and MCP require a current workspace full access grant with tools enabled"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "request_antigravity_tests.rs"]
mod antigravity_tests;

pub(super) fn validate_linux_session_mcp(
    agent: &str,
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
    selected: bool,
) -> Result<(), Error> {
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    if !cfg!(target_os = "linux") || !selected {
        return Ok(());
    }
    let backend = acp_agent_registry::agent_registry::desktop_permission_agent(agent);
    let supported = match (backend, source) {
        (None, _) | (Some("glm-acp-agent"), AcpModelSource::CliLocal) => true,
        (Some("antigravity"), AcpModelSource::SessionModel) => {
            acp_agent_registry::ANTIGRAVITY_SESSION_MODEL_TARGET
        }
        (Some("glm-acp-agent" | "iflow"), AcpModelSource::SessionModel) => {
            super::model_source::LINUX_GNU
        }
        (Some(backend), AcpModelSource::SessionModel) => {
            super::skill_mounts::linux_mounts(backend).mcp.is_some()
        }
        _ => false,
    };
    if !supported {
        return Err(acp_option_error(format!("{agent}: no verified Linux session MCP launch")));
    }
    Ok(())
}

pub(super) fn validate_linux_skill_launch(
    agent: &str,
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
    config: &config::schema::AcpAgentConfig,
    permission_mode: Option<acp_types::PermissionMode>,
    full_access: bool,
    non_interactive: bool,
    tools_disabled: bool,
) -> Result<(), Error> {
    use acp_types::PermissionMode;
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    let permission_allowed = if agent == "antigravity" {
        full_access && permission_mode == Some(PermissionMode::ApproveAll)
    } else {
        !full_access && permission_mode != Some(PermissionMode::DenyAll)
            && (agent == "iflow" || permission_mode != Some(PermissionMode::ApproveAll))
    };
    if !super::skill_mounts::linux_reviewed_skill_target(agent)
        || source != AcpModelSource::SessionModel
        || !permission_allowed
        || non_interactive
        || tools_disabled
    {
        if agent == "antigravity" {
            return Err(acp_option_error(
                "Antigravity Linux skills require a reviewed session model and a current workspace full access grant with tools enabled",
            ));
        }
        return Err(acp_option_error(format!(
            "{agent}: Linux skills require a reviewed session_model launch with interactive tool approvals"
        )));
    }
    super::model_source::verify_session_model_config(agent, config)
        .map_err(to_api_error)
}

pub fn validate_session_model(
    agent: &str,
    model: &provider::Model,
    provider_info: &provider::Info,
    auth_info: Option<&auth::Info>,
) -> Result<(), Error> {
    use vw_api_acp_model::acp_model_source::AcpModelSourceRejectionReason as Reason;
    let refusal = |message: &'static str| Error::Api(message::AssistantError::Unknown {
        message: message.into(),
    });
    if model.status != "active" || is_acp_model(model) {
        return Err(refusal(Reason::ModelUnavailable.message()));
    }
    if model.provider_id != provider_info.id {
        return Err(refusal(Reason::ModelUnavailable.message()));
    }
    if crate::prompt::validate_acp_model_connection(model, Some(agent))
        .map_err(refusal)?
        .is_some()
    {
        let current = provider_info
            .models
            .get(&model.id)
            .ok_or_else(|| refusal(Reason::ModelUnavailable.message()))?;
        crate::prompt::validate_acp_model_snapshot(model, current)
            .map_err(|_| refusal(Reason::ModelUnavailable.message()))?;
        return Ok(());
    }
    let has_credentials =
        provider_info.key.as_deref().is_some_and(|value| is_usable_copilot_token(value.trim()))
            || provider_info.env.iter().any(|key| {
                agent_env::get(key)
                    .as_deref()
                    .is_some_and(|value| is_usable_copilot_token(value.trim()))
            })
            || match auth_info {
                Some(auth::Info::Api(info)) => is_usable_copilot_token(info.key.trim()),
                None => false,
            };
    if !has_credentials {
        return Err(Error::Api(message::AssistantError::ProviderAuthError {
            provider_id: model.provider_id.clone(),
            message: Reason::MissingCredentials.message().into(),
        }));
    }
    Ok(())
}

const EMPLOYEE_REFERENCE_PREFIX: &str = "vw-employee-acp:";

fn legacy_employee_record(record: &acp_types::SessionRecord) -> bool {
    record.agent_config.is_none()
        && record.acp_session_id == record.vwacp_record_id
        && record.acp_session_id.strip_prefix("local-")
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
        && record.agent_command.strip_prefix(EMPLOYEE_REFERENCE_PREFIX)
            .is_some_and(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn employee_launch_config(
    launch: super::host::EmployeeAcpLaunch,
    executable: std::path::PathBuf,
) -> Result<config::schema::AcpAgentConfig, Error> {
    let command = executable
        .to_str()
        .filter(|_| executable.is_absolute())
        .ok_or_else(|| acp_option_error("Employee ACP requires an absolute ShiJu executable"))?;
    let state_dir = launch
        .state_dir
        .to_str()
        .filter(|_| launch.state_dir.is_absolute())
        .ok_or_else(|| acp_option_error("Employee ACP requires an absolute state directory"))?;
    if launch.employee_id.trim().is_empty()
        || launch.account_scope.trim().is_empty()
        || launch.credential.trim().is_empty()
        || launch.credential.contains('\0')
    {
        return Err(acp_option_error("Employee ACP launch binding is incomplete"));
    }
    let kind = match launch.kind {
        super::host::EmployeeAcpKind::Private => "private",
        super::host::EmployeeAcpKind::Shared => "shared",
    };
    let binding = serde_json::json!([launch.account_scope, kind, launch.employee_id]);
    use sha2::{Digest, Sha256};
    let reference = format!(
        "{EMPLOYEE_REFERENCE_PREFIX}v1:{}",
        hex::encode(Sha256::digest(binding.to_string().as_bytes()))
    );
    Ok(config::schema::AcpAgentConfig {
        command: command.into(),
        args: vec![
            EMPLOYEE_ACP_BACKEND.into(),
            "--employee-id".into(),
            launch.employee_id,
            "--employee-kind".into(),
            kind.into(),
            "--state-dir".into(),
            state_dir.into(),
            "--account-scope".into(),
            launch.account_scope,
        ],
        env: [
            (super::model_source::profile::REFERENCE_ENV.into(), reference),
            (EMPLOYEE_ACP_CREDENTIAL_ENV.into(), launch.credential),
        ]
        .into(),
    })
}

async fn close_client_after_request_if_needed(should_close: bool, entry: &CachedAcpClientEntry) {
    if entry.client.is_session_model_leased() {
        evict_cached_acp_client(entry).await;
    } else if should_close {
        close_cached_acp_client_if_unshared(entry).await;
    }
}

fn parse_close_client_after_request(merged_options: &Value) -> Result<bool, Error> {
    let Some(value) = merged_options.get("acp_close_client_after_request") else {
        return Ok(false);
    };
    value
        .as_bool()
        .ok_or_else(|| super::acp_option_error("acp_close_client_after_request must be a boolean"))
}

fn is_usable_copilot_token(value: &str) -> bool {
    !value.is_empty() && value != auth::OAUTH_DUMMY_KEY
}

pub async fn apply_default_mode(
    client: &acp_client::AcpClient,
    session_id: &str,
    cwd: &std::path::Path,
    mode: String,
) -> Result<(), Error> {
    if client.session_capabilities(session_id).is_none() {
        return client
            .set_session_mode(session_id.to_string(), cwd, mode)
            .await
            .map_err(to_api_error);
    }
    let supported =
        client.session_capabilities(session_id).and_then(|info| info.modes).is_some_and(|modes| {
            modes.available_modes.iter().any(|candidate| candidate.id.to_string() == mode)
        });
    if !supported {
        return Err(super::acp_option_error(format!("ACP session mode is not advertised: {mode}")));
    }
    client.set_session_mode(session_id.to_string(), cwd, mode).await.map_err(to_api_error)
}


fn is_acp_model(model: &provider::Model) -> bool {
    model.provider_id == "acp" || matches!(model.api.adapter.trim(), "acp" | "agent-client-protocol" | "agent_client_protocol")
}

#[cfg(test)]
#[path = "request_tests.rs"]
mod request_tests;
