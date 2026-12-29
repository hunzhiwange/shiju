use super::{Error, Info, LOGGER, TimeInfo, UpdateInput, Vcs, discover, event, extra};
use agent_bus as bus;
use runtime_flags as flag;
use git_discovery::git_repository;
use serde_json::Value;
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use {
    vw_api_transport::id::ProjectId,
    vw_api_transport::id::ProjectScope,
    vw_api_transport::id::TenantScope,
};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

async fn run_storage_operation<T>(
    operation: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error>
where
    T: Send + 'static,
{
    agent_database::run_isolated(operation).await.map_err(Error::from)?
}

fn project_id_from_directory(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in canonical.as_os_str().as_encoded_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("directory-{hash:016x}")
}

#[cfg(test)]
fn find_git_entry(start: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut cur = start.to_path_buf();
    loop {
        let git = cur.join(".git");
        if git.exists() {
            return Some((cur.clone(), git));
        }
        if !cur.pop() {
            break;
        }
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_workspace_project_dir() -> std::path::PathBuf {
    config_runtime_paths::builtin_workspace_project_dir(&agent_paths::paths().home)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_builtin_workspace_project(path: &Path) -> bool {
    let directory = builtin_workspace_project_dir();
    path == directory.as_path()
}

#[cfg(all(not(target_arch = "wasm32"), any(test, not(feature = "test-support"))))]
pub(crate) fn ensure_builtin_workspace_project(
    store: &crate::store::ProjectStore,
    home: &Path,
) -> Result<(), Error> {
    let directory = config_runtime_paths::builtin_workspace_project_dir(home);
    std::fs::create_dir_all(&directory)?;
    let tenant = TenantScope::default();
    let directory_id = project_id_from_directory(&directory);
    let id = registered_project_for_directory(store, &tenant, &directory_id, &directory, None)?
        .map_or(directory_id, |project| project.id);
    let scope = ProjectScope::new(tenant.clone(), ProjectId::from(id.as_str()))?;
    let name = config_runtime_paths::BUILTIN_WORKSPACE_PROJECT_NAME;
    if store.get(&scope)?.is_none() {
        let now = now_ms();
        let info = Info {
            id,
            worktree: directory.to_string_lossy().into_owned(),
            vcs: None,
            name: Some(name.to_owned()),
            icon: None,
            commands: None,
            time: TimeInfo { created: now, updated: now, initialized: None },
            sandboxes: Vec::new(),
        };
        match store.create(&tenant, &info) {
            Ok(()) => return Ok(()),
            Err(error) if store.get(&scope)?.is_none() => return Err(error.into()),
            Err(_) => {}
        }
    }

    let existing = store
        .get(&scope)?
        .ok_or_else(|| anyhow::anyhow!("workspace project disappeared"))?;
    if !same_project_directory(&existing.worktree, &directory) {
        return Err(anyhow::anyhow!("workspace project id conflicts with a registered project").into());
    }
    if existing.name.as_deref() != Some(name) {
        store.mutate(&scope, |draft| draft.name = Some(name.to_owned()))?;
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn registered_project_for_directory(
    store: &crate::store::ProjectStore,
    tenant: &TenantScope,
    directory_id: &str,
    directory: &Path,
    legacy_submodule_parent: Option<&Path>,
) -> Result<Option<Info>, Error> {
    let matches_root = |info: &Info| same_project_directory(&info.worktree, directory);
    let matches_legacy_submodule = |info: &Info| {
        info.vcs == Some(Vcs::Git)
            && legacy_submodule_parent
                .is_some_and(|path| same_project_directory(&info.worktree, path))
            && info.sandboxes.iter().any(|path| same_project_directory(path, directory))
    };
    let scope = ProjectScope::new(tenant.clone(), ProjectId::from(directory_id))?;
    if let Some(info) = store.get(&scope)? {
        if !matches_root(&info) && !matches_legacy_submodule(&info) {
            return Err(anyhow::anyhow!("project id conflicts with a registered directory").into());
        }
        return Ok(Some(info));
    }

    let mut projects = store.list(tenant)?;
    let index = projects
        .iter()
        .position(matches_root)
        .or_else(|| projects.iter().position(matches_legacy_submodule));
    Ok(index.map(|index| projects.swap_remove(index)))
}

fn same_project_directory(registered: &str, directory: &Path) -> bool {
    let registered = Path::new(registered);
    registered == directory
        || std::fs::canonicalize(directory).is_ok_and(|resolved| {
            std::fs::canonicalize(registered).is_ok_and(|registered| registered == resolved)
        })
}

fn fake_vcs() -> Option<Vcs> {
    if flag::VIBEWINDOW_FAKE_VCS.as_deref() == Some("git") {
        return Some(Vcs::Git);
    }
    None
}

fn project_discovery_changed(previous: &Info, next: &Info) -> bool {
    previous.worktree != next.worktree
        || previous.vcs != next.vcs
        || previous.name != next.name
        || previous.sandboxes != next.sandboxes
        || serde_json::to_value(&previous.icon).ok() != serde_json::to_value(&next.icon).ok()
        || serde_json::to_value(&previous.commands).ok()
            != serde_json::to_value(&next.commands).ok()
}

#[cfg(target_arch = "wasm32")]
pub async fn from_directory(
    _tenant: &TenantScope,
    directory: impl AsRef<Path>,
) -> Result<(Info, String), Error> {
    let directory = directory.as_ref().to_path_buf();
    let id = "wasm-project".to_string();
    let info = Info {
        id: id.clone(),
        worktree: directory.to_string_lossy().to_string(),
        vcs: None,
        name: Some("Wasm Project".to_string()),
        icon: None,
        commands: None,
        time: TimeInfo { created: 0, updated: 0, initialized: None },
        sandboxes: vec![],
    };
    Ok((info, directory.to_string_lossy().to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn from_directory(
    tenant: &TenantScope,
    directory: impl AsRef<Path>,
) -> Result<(Info, String), Error> {
    discover_directory(tenant, directory, None, false).await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn from_directory_with_work_properties(
    tenant: &TenantScope,
    directory: impl AsRef<Path>,
    initial_properties: Option<project_types::WorkProjectProperties>,
) -> Result<(Info, String), Error> {
    discover_directory(tenant, directory, initial_properties, true).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn discover_directory(
    tenant: &TenantScope,
    directory: impl AsRef<Path>,
    initial_properties: Option<project_types::WorkProjectProperties>,
    enforce_access: bool,
) -> Result<(Info, String), Error> {
    let directory = directory.as_ref().to_path_buf();
    let builtin_workspace = is_builtin_workspace_project(&directory);
    LOGGER.debug(
        "from_directory",
        Some(extra([("directory", Value::String(directory.to_string_lossy().to_string()))])),
    );

    let (sandbox, worktree, vcs, legacy_submodule_parent) =
        tokio::task::spawn_blocking(move || {
            match git_repository::discover(&directory)
                // Only a checkout root can supply the project's Git identity.
                .filter(|repo| {
                    repo.workdir == directory
                        || directory.canonicalize().is_ok_and(|path| path == repo.workdir)
                })
                .filter(|repo| !builtin_workspace || repo.common_root == directory)
            {
                Some(repo) => {
                    let legacy_submodule_parent = repo
                        .common_dir
                        .parent()
                        .filter(|path| *path != repo.common_root.as_path())
                        .map(Path::to_path_buf);
                    (repo.workdir, repo.common_root, Some(Vcs::Git), legacy_submodule_parent)
                }
                None => (directory.clone(), directory, fake_vcs(), None),
            }
        })
        .await
        .map_err(Error::Join)?;

    let tenant = tenant.clone();
    let (mut result, scope, sandbox_s, changed) = run_storage_operation(move || {
        let worktree_s = worktree.to_string_lossy().to_string();
        let sandbox_s = sandbox.to_string_lossy().to_string();
        let store = super::runtime_store()?;
        let directory_id = project_id_from_directory(&worktree);
        let existing = registered_project_for_directory(
            &store,
            &tenant,
            &directory_id,
            &worktree,
            legacy_submodule_parent.as_deref(),
        )?;
        let id = existing.as_ref().map_or(directory_id, |project| project.id.clone());
        let scope = ProjectScope::new(tenant.clone(), ProjectId::from(id.as_str()))?;
        if enforce_access && !store.project_access(&scope)?.is_none_or(|access| access.allows(scope.user_id())) {
            return Err(anyhow::anyhow!("project not found").into());
        }
        let is_new_project = existing.is_none();
        let mut result = existing.unwrap_or_else(|| {
            let now = now_ms();
            Info {
                id: id.clone(),
                worktree: worktree_s.clone(),
                vcs: vcs.clone(),
                name: None,
                icon: None,
                commands: None,
                time: TimeInfo { created: now, updated: now, initialized: None },
                sandboxes: Vec::new(),
            }
        });
        let previous = result.clone();

        if sandbox_s != worktree_s
            && sandbox_s != result.worktree
            && result.sandboxes.iter().all(|s| s != &sandbox_s)
        {
            result.sandboxes.push(sandbox_s.clone());
        }
        result.sandboxes.retain(|p| p != &worktree_s && Path::new(p).is_dir());
        if !same_project_directory(&result.worktree, &worktree) {
            result.worktree = worktree_s;
        }
        result.vcs = vcs;
        if is_builtin_workspace_project(Path::new(&result.worktree)) {
            result.name = Some(config_runtime_paths::BUILTIN_WORKSPACE_PROJECT_NAME.to_owned());
        }
        let changed = is_new_project || project_discovery_changed(&previous, &result);
        if changed {
            result.time.updated = now_ms();
            if is_new_project {
                let created = if let Some(properties) = &initial_properties {
                    store.create_with_work_properties(&scope, &result, properties)
                } else {
                    store.create(&tenant, &result)
                };
                if let Err(error) = created {
                    if let Some(registered) = store.get(&scope)?
                        && same_project_directory(&registered.worktree, &worktree)
                        && (worktree == sandbox || registered.sandboxes.contains(&sandbox_s))
                    {
                        if enforce_access && !store.project_access(&scope)?.is_none_or(|access| access.allows(scope.user_id())) {
                            return Err(anyhow::anyhow!("project not found").into());
                        }
                        return Ok((registered, scope, sandbox_s, false));
                    }
                    return Err(error.into());
                }
            } else if !store.update(&scope, &result)? {
                return Err(anyhow::anyhow!("project disappeared while updating: {id}").into());
            }
        }

        Ok::<_, Error>((result, scope, sandbox_s, changed))
    })
    .await?;

    if changed {
        let _ = bus::publish(event::UPDATED, &result, None);
    }

    if *flag::VIBEWINDOW_EXPERIMENTAL_ICON_DISCOVERY {
        let _ = discover(&scope, &result).await;
        if let Some(updated) = get(&scope).await? {
            result = updated;
        }
    }

    Ok((result, sandbox_s))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn accessible_projects(tenant: &TenantScope) -> Result<Vec<Info>, Error> {
    let tenant = tenant.clone();
    run_storage_operation(move || {
        let store = super::runtime_store()?;
        let mut projects = store.list(&tenant)?;
        let denied = store.inaccessible_projects(&tenant)?;
        projects.retain(|project| !denied.contains(&project.id));
        Ok(projects)
    })
    .await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn visible_project(scope: &ProjectScope) -> Result<Option<Info>, Error> {
    let scope = scope.clone();
    run_storage_operation(move || {
        let store = super::runtime_store()?;
        let project = store.get(&scope)?;
        let access = store.project_access(&scope)?;
        Ok(project.filter(|_| access.is_none_or(|access| access.allows(scope.user_id()))))
    })
    .await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn project_is_accessible(scope: &ProjectScope) -> Result<bool, Error> {
    let scope = scope.clone();
    run_storage_operation(move || {
        Ok(super::runtime_store()?.project_access(&scope)?.is_none_or(|access| access.allows(scope.user_id())))
    })
    .await
}

pub async fn set_initialized(scope: &ProjectScope) -> Result<(), Error> {
    let scope = scope.clone();
    run_storage_operation(move || {
        let store = super::runtime_store()?;
        store
            .mutate(&scope, |draft| {
                draft.time.initialized = Some(now_ms());
                draft.time.updated = now_ms();
            })
            .map_err(Error::from)?
            .ok_or_else(|| anyhow::anyhow!("project not found: {}", scope.project_id().as_ref()))?;
        Ok(())
    })
    .await
}

pub async fn list(tenant: &TenantScope) -> Result<Vec<Info>, Error> {
    let tenant = tenant.clone();
    run_storage_operation(move || {
        let store = super::runtime_store()?;
        let mut projects = store.list(&tenant)?;
        for project in &mut projects {
            project.sandboxes.retain(|path| Path::new(path).is_dir());
        }
        Ok(projects)
    })
    .await
}

pub async fn get(scope: &ProjectScope) -> Result<Option<Info>, Error> {
    let scope = scope.clone();
    run_storage_operation(move || {
        let store = super::runtime_store()?;
        let mut project = store.get(&scope)?;
        if let Some(project) = project.as_mut() {
            project.sandboxes.retain(|path| Path::new(path).is_dir());
        }
        Ok(project)
    })
    .await
}

pub async fn update(scope: &ProjectScope, input: UpdateInput) -> Result<Info, Error> {
    update_with_task_prefix(scope, input, None).await
}

pub async fn update_with_task_prefix(
    scope: &ProjectScope,
    input: UpdateInput,
    task_prefix: Option<String>,
) -> Result<Info, Error> {
    if input.project_id != scope.project_id().as_ref() {
        return Err(anyhow::anyhow!("project update id must match project scope").into());
    }
    let scope = scope.clone();
    let updated = run_storage_operation(move || {
        let store = super::runtime_store()?;
        store
            .mutate_with_task_prefix(&scope, task_prefix.as_deref(), |draft| {
                if !is_builtin_workspace_project(Path::new(&draft.worktree))
                    && let Some(name) = input.name
                {
                    draft.name = name;
                }

                if let Some(icon) = input.icon.clone() {
                    let mut cur = draft.icon.clone().unwrap_or_default();
                    if let Some(url) = icon.url {
                        cur.url = url;
                    }
                    if let Some(ov) = icon.override_icon {
                        cur.override_icon =
                            ov.filter(|s| !s.is_empty());
                    }
                    if let Some(color) = icon.color {
                        cur.color = color;
                    }
                    draft.icon = Some(cur);
                }

                if let Some(cmds) = input.commands.clone() {
                    let mut cur = draft.commands.clone().unwrap_or_default();
                    if let Some(start) = cmds.start {
                        cur.start = start.filter(|s| !s.is_empty());
                    }
                    if cur.start.is_none() {
                        draft.commands = None;
                    } else {
                        draft.commands = Some(cur);
                    }
                }

                draft.time.updated = now_ms();
            })
            .map_err(Error::from)?
            .ok_or_else(|| anyhow::anyhow!("project not found: {}", scope.project_id().as_ref()))
            .map_err(Error::from)
    })
    .await?;

    let _ = bus::publish(event::UPDATED, &updated, None);
    Ok(updated)
}

pub async fn sandboxes(scope: &ProjectScope) -> Result<Vec<String>, Error> {
    Ok(get(scope).await?.map(|project| project.sandboxes).unwrap_or_default())
}

pub async fn add_sandbox(scope: &ProjectScope, directory: &str) -> Result<Info, Error> {
    let scope = scope.clone();
    let directory = directory.to_string();
    let updated = run_storage_operation(move || {
        let store = super::runtime_store()?;
        store
            .mutate(&scope, |draft| {
                if !draft.sandboxes.iter().any(|p| p == &directory) {
                    draft.sandboxes.push(directory);
                }
                draft.time.updated = now_ms();
            })
            .map_err(Error::from)?
            .ok_or_else(|| anyhow::anyhow!("project not found: {}", scope.project_id().as_ref()))
            .map_err(Error::from)
    })
    .await?;
    let _ = bus::publish(event::UPDATED, &updated, None);
    Ok(updated)
}

pub async fn remove_sandbox(scope: &ProjectScope, directory: &str) -> Result<Info, Error> {
    let scope = scope.clone();
    let directory = directory.to_string();
    let updated = run_storage_operation(move || {
        let store = super::runtime_store()?;
        store
            .mutate(&scope, |draft| {
                draft.sandboxes.retain(|p| p != &directory);
                draft.time.updated = now_ms();
            })
            .map_err(Error::from)?
            .ok_or_else(|| anyhow::anyhow!("project not found: {}", scope.project_id().as_ref()))
            .map_err(Error::from)
    })
    .await?;
    let _ = bus::publish(event::UPDATED, &updated, None);
    Ok(updated)
}

#[cfg(test)]
#[path = "core_tests.rs"]
mod core_tests;
