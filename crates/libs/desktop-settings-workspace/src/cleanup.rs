//! Confirmation and cleanup suggestions use only the gateway's managed lifecycle endpoints.
use crate::lifecycle::Effect;
use crate::{
    messages::{CleanupMessage, ManagedMessage, WorktreeSettingsMessage},
    state::*,
};
use iced::Task;
use vw_api_transport::id::ProjectScope;
use vw_api_worktree::DeleteManagedWorktreeRequest;

fn message(event: CleanupMessage) -> WorktreeSettingsMessage {
    WorktreeSettingsMessage::Cleanup(event)
}
/// A navigation boundary revokes confirmations and ignores all outstanding responses.
pub fn invalidate(settings: &mut WorktreeSettingsState) {
    let state = &mut *settings;
    state.cleanup = crate::state::WorktreeCleanupState {
        generation: state.cleanup.generation + 1,
        ..Default::default()
    };
    state.managed.generation += 1;
    state.managed.preflight = None;
    state.managed.preflight_target = None;
}
fn toast(effects: &mut Vec<Effect>, success: bool) -> Task<WorktreeSettingsMessage> {
    effects.push(Effect::Toast {
        success,
        message: if success {
            "工作树操作已完成。"
        } else {
            "工作树操作失败，请查看详情并重试。"
        },
    });
    Task::none()
}
fn accepts(
    settings: &WorktreeSettingsState,
    current: &WorktreeSettingsIdentity,
    identity: &WorktreeSettingsIdentity,
    generation: u64,
) -> bool {
    identity == current
        && settings.cleanup.identity.as_ref() == Some(identity)
        && settings.cleanup.generation == generation
}
pub fn update(
    settings: &mut WorktreeSettingsState,
    event: CleanupMessage,
    current: WorktreeSettingsIdentity,
    navigation_generation: u64,
    client: Result<vw_gateway_client::GatewayClient, String>,
    effects: &mut Vec<Effect>,
) -> Task<WorktreeSettingsMessage> {
    match event {
        CleanupMessage::Cancel => {
            if settings.cleanup.pending.is_none() {
                let state = &mut *settings;
                state.managed.generation += 1;
                state.managed.preflight = None;
                state.managed.preflight_target = None;
                state.cleanup.ignored_acknowledged = false;
            }
            Task::none()
        }
        CleanupMessage::Ignored(value) => {
            if settings.cleanup.pending.is_none() {
                settings.cleanup.ignored_acknowledged = value;
            }
            Task::none()
        }
        CleanupMessage::Confirm => {
            let state = &mut *settings;
            if state.cleanup.pending.is_some() || state.managed.identity.as_ref() != Some(&current)
            {
                return Task::none();
            }
            let Some(target) = state.managed.preflight_target.clone() else {
                return Task::none();
            };
            let Some(preflight) = state.managed.preflight.as_ref() else {
                return Task::none();
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            if u128::from(preflight.expires_at_ms) <= now
                || preflight.fingerprint.is_empty()
                || !preflight.protection_reasons.is_empty()
                || (preflight.has_ignored_files && !state.cleanup.ignored_acknowledged)
            {
                state.cleanup.error =
                    Some("预检已过期、工作树受保护或尚未确认忽略文件丢失；请重新预检。".into());
                return toast(effects, false);
            }
            let request = DeleteManagedWorktreeRequest {
                fingerprint: preflight.fingerprint.clone(),
                confirmed: true,
                confirm_ignored_loss: state.cleanup.ignored_acknowledged,
            };
            state.cleanup.generation += 1;
            state.cleanup.loading = false;
            state.cleanup.pending = Some(target.clone());
            state.cleanup.identity = Some(current.clone());
            state.cleanup.error = None;
            let generation = state.cleanup.generation;
            let client = client.clone();
            let scope = ProjectScope::new(current.tenant.clone(), target.0.clone().into())
                .map_err(|e| e.to_string());
            let worktree = target.1.clone();
            Task::perform(
                async move {
                    gateway_project::GatewayProjectClient::new(client?.transport().clone())
                        .managed_worktree_delete(&scope?, &worktree, &request)
                        .await
                        .map(|_| ())
                },
                move |result| {
                    message(CleanupMessage::Deleted {
                        identity: current.clone(),
                        generation,
                        target: target.clone(),
                        result,
                    })
                },
            )
        }
        CleanupMessage::Deleted { identity, generation, target, result } => {
            if !accepts(settings, &current, &identity, generation)
                || settings.cleanup.pending.as_ref() != Some(&target)
            {
                return Task::none();
            }
            let success = result.is_ok();
            let state = &mut *settings;
            state.cleanup.pending = None;
            state.cleanup.error = result.as_ref().err().cloned();
            state.cleanup.outcomes.push((target.0, target.1, result));
            // A failed deletion also consumes the local confirmation: always re-preflight.
            state.managed.preflight = None;
            state.managed.preflight_target = None;
            state.cleanup.ignored_acknowledged = false;
            let feedback = toast(effects, success);
            if success {
                Task::batch([
                    feedback,
                    super::managed::update(
                        settings,
                        ManagedMessage::Refresh,
                        current.clone(),
                        navigation_generation,
                        client.clone(),
                        effects,
                    ),
                    update(
                        settings,
                        CleanupMessage::Refresh,
                        current,
                        navigation_generation,
                        client,
                        effects,
                    ),
                ])
            } else {
                feedback
            }
        }
        CleanupMessage::Refresh => {
            let Some(project) = settings
                .managed
                .inventory
                .as_ref()
                .filter(|inventory| inventory.project.git.is_repo)
                .map(|inventory| inventory.project.clone())
            else {
                return Task::none();
            };
            let state = &mut settings.cleanup;
            if state.pending.is_some() || state.loading {
                return Task::none();
            }
            state.generation += 1;
            state.identity = Some(current.clone());
            state.loading = true;
            state.error = None;
            let generation = state.generation;
            Task::perform(
                async move {
                    let client = client?;
                    let scope = ProjectScope::new(
                        client.endpoint().tenant_scope().clone(),
                        project.id.clone(),
                    )
                    .map_err(|error| error.to_string())?;
                    let api =
                        gateway_project::GatewayProjectClient::new(client.transport().clone());
                    let proposal = api.worktree_cleanup_proposal(&scope).await?;
                    Ok(WorktreeCleanupProject { project, proposal })
                },
                move |result| {
                    message(CleanupMessage::Loaded {
                        identity: current.clone(),
                        generation,
                        result,
                    })
                },
            )
        }
        CleanupMessage::Loaded { identity, generation, result } => {
            if !accepts(settings, &current, &identity, generation) || !settings.cleanup.loading {
                return Task::none();
            }
            let state = &mut settings.cleanup;
            state.loading = false;
            match result {
                Ok(project) => {
                    state.project = Some(project);
                }
                Err(error) => {
                    state.project = None;
                    state.error = Some(error);
                    return toast(effects, false);
                }
            }
            Task::none()
        }
    }
}
