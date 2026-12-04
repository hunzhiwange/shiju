//! 项目元数据的发现、持久化与更新入口。
//!
//! 本模块把目录映射为稳定的项目 `Info`：优先用 git2 识别 Git 仓库根与初始提交，
//! 在非仓库目录时退回本地路径哈希。它同时维护 sandbox 列表、初始化时间、
//! 用户可编辑的项目名称/图标/命令，并通过事件总线通知调用方。
//!
//! 本路径使用 git2，不启动系统 Git。仍依赖 Git CLI 的范围外能力：
//! `/v1/git/command`、普通 worktree fetch/submodule、skill clone/pull、snapshot 等。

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

fn local_project_id_from_path(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let normalized = canonical.to_string_lossy().replace('\\', "/");
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    // 非 Git 目录没有天然仓库 ID，用路径的稳定哈希避免把绝对路径直接暴露成 ID。
    for b in normalized.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("local-{hash:016x}")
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
    let id = registered_workspace_project(store, &tenant, &directory)?
        .map_or_else(|| local_project_id_from_path(&directory), |project| project.id);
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
            Err(_) => {} // Another process registered the project after our lookup.
        }
    }

    let existing = store
        .get(&scope)?
        .ok_or_else(|| anyhow::anyhow!("workspace project disappeared"))?;
    if Path::new(&existing.worktree) != directory.as_path() {
        return Err(anyhow::anyhow!("workspace project id conflicts with a registered project").into());
    }
    if existing.name.as_deref() != Some(name) {
        store.mutate(&scope, |draft| draft.name = Some(name.to_owned()))?;
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn registered_workspace_project(
    store: &crate::store::ProjectStore,
    tenant: &TenantScope,
    directory: &Path,
) -> Result<Option<Info>, Error> {
    let id = local_project_id_from_path(directory);
    let scope = ProjectScope::new(tenant.clone(), ProjectId::from(id))?;
    if let Some(info) = store.get(&scope)?
        && Path::new(&info.worktree) == directory
    {
        return Ok(Some(info));
    }

    // Older installs may have registered this directory using its Git repository ID.
    Ok(store.list(tenant)?.into_iter().find(|info| Path::new(&info.worktree) == directory))
}

fn read_cached_id(git_entry: &Path) -> Option<String> {
    std::fs::read_to_string(git_entry.join("vibewindow"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn write_cached_id(git_entry: &Path, id: &str) {
    let _ = std::fs::write(git_entry.join("vibewindow"), id);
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
/// 从目录创建 wasm 目标下的项目信息。
///
/// wasm 环境不能可靠访问本机 Git 与文件系统元数据，因此返回一个最小可用的
/// 项目描述。
///
/// # 返回值
///
/// 成功时返回项目信息和 sandbox 路径字符串。
///
/// # 错误
///
/// 当前实现不产生错误，保留 `Result` 是为了与非 wasm 入口保持一致。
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
/// 从目录发现或创建项目信息。
///
/// 函数会识别所在 Git 仓库、复用 `.git/vibewindow` 缓存的项目 ID，更新项目
/// worktree/sandbox 元数据，并在需要时触发图标发现。
///
/// # 返回值
///
/// 成功时返回最新项目信息，以及本次输入目录对应的 sandbox 路径。
///
/// # 错误
///
/// 存储读写失败、后台任务 join 失败，或图标发现/更新中传播的错误会返回。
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
    let local_project_id = local_project_id_from_path(&directory);
    let builtin_workspace = is_builtin_workspace_project(&directory);
    LOGGER.debug(
        "from_directory",
        Some(extra([("directory", Value::String(directory.to_string_lossy().to_string()))])),
    );

    let discovery_tenant = tenant.clone();
    let (id, sandbox, worktree, vcs) = tokio::task::spawn_blocking(move || {
        let mut id = local_project_id;
        let mut sandbox = directory.clone();
        let mut worktree = directory.clone();
        let mut vcs = fake_vcs();
        if builtin_workspace {
            let store = super::runtime_store()?;
            if let Some(project) = registered_workspace_project(&store, &discovery_tenant, &directory)? {
                id = project.id;
            }
        }

        if let Some(discovered) = git_repository::discover(&directory)
            .filter(|repo| !builtin_workspace || repo.common_root == directory)
        {
            sandbox = discovered.workdir.clone();
            worktree = discovered.common_root.clone();

            let cached = read_cached_id(&discovered.common_dir);
            let cached_non_global =
                cached.as_deref().filter(|c| *c != "global").map(str::to_string);

            if builtin_workspace {
                if cached_non_global.as_deref() != Some(id.as_str()) {
                    write_cached_id(&discovered.common_dir, &id);
                }
            } else if let Some(cached) = cached_non_global {
                id = cached;
            } else if let Some(root) = discovered.root_commit_ids.first() {
                // 多根历史的仓库按字典序取稳定首项，避免项目 ID 随遍历顺序漂移。
                id = root.clone();
                write_cached_id(&discovered.common_dir, &id);
            } else {
                // 空仓库保留 Git 身份，并用路径 ID 写入 common git dir 缓存，
                // 避免首个提交后项目 ID 漂移。
                id = local_project_id_from_path(&discovered.common_root);
                write_cached_id(&discovered.common_dir, &id);
            }
            vcs = Some(Vcs::Git);
        }
        Ok::<_, Error>((id, sandbox, worktree, vcs))
    })
    .await
    .map_err(Error::Join)??;

    let tenant = tenant.clone();
    let (mut result, scope, sandbox_s, changed) = run_storage_operation(move || {
        let worktree_s = worktree.to_string_lossy().to_string();
        let sandbox_s = sandbox.to_string_lossy().to_string();
        let store = super::runtime_store()?;
        let scope = ProjectScope::new(tenant.clone(), ProjectId::from(id.as_str()))?;
        let existing = store.get(&scope)?;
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
        // 清理已不存在的目录及旧记录中被误登记为 sandbox 的主工作树。
        result.sandboxes.retain(|p| p != &worktree_s && Path::new(p).is_dir());
        // 同一个目录可能通过符号链接或不同的路径拼写打开。保留已登记的项目根目录。
        if result.worktree != worktree_s
            && !std::fs::canonicalize(&worktree).is_ok_and(|resolved| {
                std::fs::canonicalize(&result.worktree).is_ok_and(|registered| registered == resolved)
            })
        {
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
                        && registered.worktree == result.worktree
                        && (sandbox_s == registered.worktree || registered.sandboxes.contains(&sandbox_s))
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

/// 标记项目已完成初始化。
///
/// # 错误
///
/// 当项目记录不存在或存储更新失败时返回错误。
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

/// 列出所有已保存的项目。
///
/// 返回前会过滤掉已经不存在的 sandbox 路径，但不会修改存储中的原始记录。
///
/// # 错误
///
/// 当项目 key 列表读取失败时返回错误；单个项目读取失败会被跳过。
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

/// 更新项目的用户可编辑字段。
///
/// 支持名称、图标和启动命令的局部更新；空字符串形式的图标覆盖与启动命令会被
/// 归一化为 `None`。
///
/// # 错误
///
/// 当目标项目不存在或存储更新失败时返回错误。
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

/// 查询项目仍然存在的 sandbox 列表。
///
/// # 错误
///
/// 存储层出现非 NotFound 错误时返回错误；项目不存在时返回空列表。
pub async fn sandboxes(scope: &ProjectScope) -> Result<Vec<String>, Error> {
    Ok(get(scope).await?.map(|project| project.sandboxes).unwrap_or_default())
}

/// 为项目追加一个 sandbox 目录。
///
/// 已存在的目录不会重复追加。
///
/// # 错误
///
/// 当项目不存在或存储更新失败时返回错误。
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

/// 从项目中移除一个 sandbox 目录。
///
/// # 错误
///
/// 当项目不存在或存储更新失败时返回错误。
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
