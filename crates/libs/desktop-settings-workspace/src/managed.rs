//! Managed checkout browsing effects; all operations keep the gateway scope.
use crate::{messages::{ManagedMessage, WorktreeSettingsMessage}, state::*};
use crate::lifecycle::Effect;
use iced::Task;
use {
    vw_gateway_client::GatewayClient,
    vw_api_transport::id::ProjectScope,
    vw_api_project::ProjectDto,
    vw_api_worktree::ManagedWorktreeDto,
    vw_api_worktree::WorktreeStatus,
};


fn message(event: ManagedMessage) -> WorktreeSettingsMessage {
    WorktreeSettingsMessage::Managed(event)
}
fn same_host(a: &WorktreeSettingsIdentity, b: &WorktreeSettingsIdentity) -> bool {
    a.gateway == b.gateway && a.tenant == b.tenant && a.auth_fingerprint == b.auth_fingerprint
}
fn scope(identity: &WorktreeSettingsIdentity, project: &str) -> Result<ProjectScope, String> {
    ProjectScope::new(identity.tenant.clone(), project.into()).map_err(|e| e.to_string())
}

async fn resolve_project(
    client: &GatewayClient,
    path: String,
) -> Result<ProjectDto, String> {
    let endpoint = client.endpoint();
    gateway_project::GatewayProjectClient::new(client.transport().clone())
        .project_resolve(
            endpoint.tenant_scope(),
            &vw_api_project::ResolveProjectRequest {
                directory: path,
                create_if_missing: endpoint.is_loopback(),
            },
        )
        .await
        .map(|response| response.project)
}

pub(crate) async fn load_project(
    client: &GatewayClient,
    path: String,
) -> Result<ProjectWorktreeInventory, String> {
    let project = resolve_project(client, path).await?;
    let mut group = ProjectWorktreeInventory {
        project,
        items: Vec::new(),
        git_items: Vec::new(),
        error: None,
    };
    if group.project.git.is_repo {
        let api = gateway_project::GatewayProjectClient::new(client.transport().clone());
        let scope = ProjectScope::new(client.endpoint().tenant_scope().clone(), group.project.id.clone())
            .map_err(|error| error.to_string())?;
        group.git_items = api.project_worktrees(&scope).await?.items;
        match api.managed_worktrees(&scope).await {
            Ok(list) => group.items = list.items,
            Err(error) => group.error = Some(error),
        }
    }
    Ok(group)
}

fn selected(settings: &WorktreeSettingsState, project: &str, worktree: &str) -> Option<(ProjectDto, ManagedWorktreeDto)> {
    let group = settings
        .managed
        .inventory
        .as_ref()
        .filter(|g| g.project.id.as_ref() == project && g.error.is_none())?;
    let item = group.items.iter().find(|w| {
        w.worktree.id.as_ref() == worktree
            && w.worktree.project_id == group.project.id
            && w.worktree.directory != group.project.directory
    })?;
    Some((group.project.clone(), item.clone()))
}
fn fail(settings: &mut WorktreeSettingsState, effects: &mut Vec<Effect>, error: String) -> Task<WorktreeSettingsMessage> {
    settings.managed.error = Some(error);
    effects.push(Effect::Toast { success: false, message: "工作树操作失败，请刷新后重试。" });
    Task::none()
}
pub fn update(
    settings: &mut WorktreeSettingsState,
    event: ManagedMessage,
    current: WorktreeSettingsIdentity,
    navigation_generation: u64,
    client: Result<vw_gateway_client::GatewayClient, String>,
    effects: &mut Vec<Effect>,
) -> Task<WorktreeSettingsMessage> {
    let state = &mut settings.managed;
    if state.identity.as_ref().is_some_and(|old| !same_host(old, &current)) {
        let generation = state.generation + 1;
        *state = crate::state::ManagedWorktreesState { generation, ..Default::default() };
    }
    let reveal = matches!(&event, ManagedMessage::Reveal(_));
    match event {
        ManagedMessage::MenuOpened(id, point) => {
            state.menu = Some((id, point));
            Task::none()
        }
        ManagedMessage::MenuClosed => {
            state.menu = None;
            Task::none()
        }
        ManagedMessage::Reveal(path) | ManagedMessage::CopyPath(path) => {
            state.menu = None;
            if state.loading || state.identity.as_ref() != Some(&current) {
                return Task::none();
            }
            if state.inventory.as_ref().is_some_and(|group| {
                group.git_items.iter().any(|tree| tree.directory == path)
                    || group.items.iter().any(|item| item.worktree.directory == path)
            }) {
                effects.push(if reveal {
                    Effect::Reveal(path)
                } else {
                    Effect::CopyPath(path)
                });
            }
            Task::none()
        }
        ManagedMessage::GitDeleteRequested(id) => {
            state.menu = None;
            if state.identity.as_ref() == Some(&current) && git_delete_scope(state, &id).is_some() {
                state.git_delete_target = Some(id);
            }
            Task::none()
        }
        ManagedMessage::GitDeleteCanceled => {
            if !state.git_deleting {
                state.git_delete_target = None;
            }
            Task::none()
        }
        ManagedMessage::GitDeleteConfirmed => {
            if state.identity.as_ref() != Some(&current) {
                return Task::none();
            }
            let Some(id) = state.git_delete_target.clone() else {
                return Task::none();
            };
            let Some(project) = git_delete_scope(state, &id) else {
                return Task::none();
            };
            state.git_deleting = true;
            let generation = state.generation;
            let scope = scope(&current, project.as_ref());
            Task::perform(
                async move {
                    gateway_project::GatewayProjectClient::new(client?.transport().clone())
                        .remove_git_checkout(&scope?, &id)
                        .await
                        .map(|_| ())
                },
                move |result| message(ManagedMessage::GitDeleted {
                    identity: current.clone(),
                    generation,
                    result,
                }),
            )
        }
        ManagedMessage::GitDeleted { identity, generation, result } => {
            if identity != current || generation != state.generation || !state.git_deleting {
                return Task::none();
            }
            state.git_deleting = false;
            state.git_delete_target = None;
            match result {
                Ok(()) => {
                    effects.push(Effect::Toast { success: true, message: "工作树操作已完成。" });
                    update(settings, ManagedMessage::Refresh, current, navigation_generation, client, effects)
                }
                Err(error) => fail(settings, effects, error),
            }
        }
        ManagedMessage::Retry { project, worktree } => {
            state.menu = None;
            if state.retrying.is_some() {
                return Task::none();
            }
            let Some((_, item)) = selected(settings, &project, &worktree) else {
                return Task::none();
            };
            if item.worktree.status != WorktreeStatus::Error {
                return Task::none();
            }
            let target = (project.clone(), worktree.clone());
            settings.managed.retrying = Some(target.clone());
            let client = client.clone();
            let scope = scope(&current, &project);
            Task::perform(
                async move { gateway_project::GatewayProjectClient::new(client?.transport().clone()).managed_worktree_retry(&scope?, &worktree).await.map(|_| ()) },
                move |result| {
                    message(ManagedMessage::Retried {
                        identity: current.clone(),
                        target: target.clone(),
                        result,
                    })
                },
            )
        }
        ManagedMessage::Retried { identity, target, result } => {
            if !same_host(&identity, &current) || state.retrying.as_ref() != Some(&target) {
                return Task::none();
            }
            state.retrying = None;
            match result {
                Ok(()) => update(settings, ManagedMessage::Refresh, current, navigation_generation, client, effects),
                Err(error) => fail(settings, effects, error),
            }
        }
        ManagedMessage::Refresh => {
            let Some(path) = current.project.clone() else {
                return Task::none();
            };
            if state.git_deleting || settings.recovery.pending.is_some() {
                return Task::none();
            }
            state.menu = None;
            state.git_delete_target = None;
            state.generation += 1;
            state.identity = Some(current.clone());
            state.loading = true;
            state.error = None;
            state.preflight = None;
            state.preflight_target = None;
            let generation = state.generation;
            let client = client.clone();
            Task::perform(async move { load_project(&client?, path).await }, move |result| {
                message(ManagedMessage::Loaded { identity: current.clone(), generation, result })
            })
        }
        ManagedMessage::Loaded { identity, generation, result } => {
            if identity != current || generation != state.generation || !state.loading {
                return Task::none();
            }
            state.loading = false;
            match result {
                Ok(inventory) => state.inventory = Some(inventory),
                Err(error) => {
                    if let Some(inventory) = &mut state.inventory {
                        inventory.error = Some(error.clone());
                    }
                    return fail(settings, effects, error);
                }

            }
            Task::none()
        }
        ManagedMessage::Open { project, worktree } => {
            state.menu = None;
            if state.opening.is_some() {
                return Task::none();
            }
            let Some((_, item)) = selected(settings, &project, &worktree) else {
                return Task::none();
            };
            if item.worktree.status != WorktreeStatus::Ready {
                return Task::none();
            }
            let target = (project.clone(), worktree.clone());
            settings.managed.opening = Some(target.clone());
            settings.managed.error = None;
            let navigation = navigation_generation;
            let client = client.clone();
            Task::perform(
                async move {
                    let client = client?;
                    let scope =
                        ProjectScope::new(client.endpoint().tenant_scope().clone(), project.into())
                            .map_err(|e| e.to_string())?;
                    let project = gateway_project::GatewayProjectClient::new(client.transport().clone()).project_get(&scope).await?.project;
                    let item = gateway_project::GatewayProjectClient::new(client.transport().clone()).managed_worktrees(&scope)
                        .await?
                        .items
                        .into_iter()
                        .find(|w| {
                            w.worktree.id.as_ref() == worktree
                                && w.worktree.project_id == project.id
                                && w.worktree.status == WorktreeStatus::Ready
                                && w.worktree.directory != project.directory
                        })
                        .ok_or("工作树已不可用，请刷新。")?;
                    Ok((project, item.worktree.directory))
                },
                move |result| {
                    message(ManagedMessage::Prepared {
                        identity: current.clone(),
                        navigation,
                        target: target.clone(),
                        result,
                    })
                },
            )
        }
        ManagedMessage::Prepared { identity, navigation, target, result } => {
            if !same_host(&identity, &current) || state.opening.as_ref() != Some(&target) {
                return Task::none();
            }
            state.opening = None;
            if identity.project != current.project
                || navigation != navigation_generation
            {
                return Task::none();
            }
            match result {
                Err(error) => fail(settings, effects, error),
                Ok((project, directory)) => {
                    if project.id.as_ref() != target.0 {
                        return fail(settings, effects, "项目身份已变化，请刷新。".into());
                    }
                    effects.push(Effect::Open { project, directory });
                    let client = client.clone();
                    let scope = scope(&current, &target.0);
                    Task::perform(
                        async move {
                            gateway_project::GatewayProjectClient::new(client?.transport().clone()).managed_worktree_record_use(&scope?, &target.1)
                                .await
                                .map(|_| ())
                        },
                        move |result| {
                            message(ManagedMessage::Used { identity: current.clone(), result })
                        },
                    )
                }
            }
        }
        ManagedMessage::Preflight { project, worktree } => {
            state.menu = None;
            if state.loading || state.git_deleting || settings.recovery.pending.is_some() {
                return Task::none();
            }

            let Some((_, item)) = selected(settings, &project, &worktree) else {
                return Task::none();
            };
            if !item.protection_reasons.is_empty() || item.worktree.status != WorktreeStatus::Ready
            {
                return Task::none();
            }
            let target = (project.clone(), worktree.clone());
            settings.recovery.ignored_acknowledged = false;
            let state = &mut settings.managed;
            state.generation += 1;
            state.identity = Some(current.clone());
            state.preflight_target = Some(target.clone());
            state.preflight = None;
            state.error = None;
            let generation = state.generation;
            let scope = scope(&current, &project);
            let client = client.clone();
            Task::perform(
                async move { gateway_project::GatewayProjectClient::new(client?.transport().clone()).managed_worktree_deletion_preflight(&scope?, &worktree).await },
                move |result| {
                    message(ManagedMessage::PreflightLoaded {
                        identity: current.clone(),
                        generation,
                        target: target.clone(),
                        result,
                    })
                },
            )
        }
        ManagedMessage::PreflightLoaded { identity, generation, target, result } => {
            if identity != current
                || generation != state.generation
                || state.preflight_target.as_ref() != Some(&target)
            {
                return Task::none();
            }
            match result {
                Ok(value) => state.preflight = Some(value),
                Err(error) => {
                    state.preflight_target = None;
                    return fail(settings, effects, error);
                }
            }
            Task::none()
        }
        ManagedMessage::Used { identity, result } => {
            if same_host(&identity, &current)
                && let Err(error) = result
            {
                return fail(settings, effects, error);
            }
            Task::none()
        }
    }
}

pub(crate) fn git_delete_scope(
    state: &ManagedWorktreesState,
    id: &str,
) -> Option<vw_api_transport::id::ProjectId> {
    if state.loading || state.git_deleting || state.preflight_target.is_some() || state.error.is_some() {
        return None;
    }
    let group = state.inventory.as_ref().filter(|group| group.error.is_none())?;
    group.git_items.iter().any(|tree| {
        tree.id.as_ref() == id
            && tree.project_id == group.project.id
            && tree.directory != group.project.directory
            && !group.items.iter().any(|item| item.worktree.directory == tree.directory)
    }).then(|| group.project.id.clone())
}
