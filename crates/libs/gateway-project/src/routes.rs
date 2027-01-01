use axum::Json;
use axum::Router;
use axum::extract::{Extension, Path, Query};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine;
use {
    vw_api_transport::common::OperationAck,
    vw_api_transport::common::PaginatedResponse,
    vw_api_transport::common::TimestampMs,
};
use {
    vw_api_transport::id::ProjectId,
    vw_api_transport::id::ProjectScope,
    vw_api_transport::id::TenantScope,
};
use vw_api_project::{
    GetProjectResponse, ListProjectChangeRecordsRequest, ListProjectChangeRecordsResponse,
    ListProjectsRequest, ProjectChangeRecordDto, ProjectDto, ProjectGitStateDto, ProjectStatus,
    RegisterWorkProjectRequest, ResolveProjectRequest, ResolveProjectResponse, UpdateProjectRequest, WorkProjectProperties,
    ProjectAccessResponse, UpdateProjectAccessRequest, WorkProjectPropertyChange,
};
use vw_api_worktree::{
    CreateWorktreeRequest, CreateWorktreeResponse, DeleteWorktreeRequest, GetWorktreeResponse,
    ListWorktreesResponse, ResetMode, ResetWorktreeRequest, WorktreeDto, WorktreeStatus,
};

use agent_files as file;
use gateway_types::ApiError;
use super::host::{ProjectHost, with_instance};
use agent_project as project;
use worktree_core as worktree;

pub fn router<S>(host: ProjectHost) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/projects", get(project_list_v1))
        .route("/projects/resolve", post(resolve_response))
        .route("/git/resolve", post(git_resolve_v1))
        .route("/projects/register-work-project", post(project_register_work_project_v1))
        .route("/projects/resolve-workspace", post(project_resolve_workspace_v1))
        .route("/projects/{project_id}", get(get_response).patch(project_update_v1))
        .route(
            "/projects/{project_id}/work-properties",
            get(project_work_properties_v1).patch(project_update_work_properties_v1),
        )
        .route("/projects/{project_id}/access", get(project_access).put(update_project_access))
        .route("/projects/{project_id}/change-records", get(project_change_records_v1))
        .route(
            "/projects/{project_id}/git-worktrees/{worktree_id}",
            axum::routing::delete(remove_git_checkout_v1),
        )
        .route(
            "/projects/{project_id}/worktrees",
            get(project_worktrees_v1).post(project_worktree_create_v1),
        )
        .route(
            "/projects/{project_id}/worktrees/{worktree_id}",
            get(worktree_get_v1).delete(worktree_delete_v1),
        )
        .route("/projects/{project_id}/worktrees/{worktree_id}/reset", post(worktree_reset_v1))
        .layer(Extension(host))
}

pub fn normalize_path(value: &str) -> String {
    let normalized = value.replace('\\', "/");
    normalized
        .trim_end_matches('/')
        .trim_start_matches('/')
        .strip_prefix("./")
        .unwrap_or_else(|| normalized.trim_end_matches('/').trim_start_matches('/'))
        .to_string()
}

pub fn project_context_directory(info: &project::Info) -> Result<String, ApiError> {
    if !info.worktree.trim().is_empty() {
        return Ok(info.worktree.clone());
    }
    info.sandboxes
        .iter()
        .find(|path| !path.trim().is_empty())
        .cloned()
        .ok_or_else(|| ApiError::bad_request("project directory missing"))
}

pub async fn list_project_catalog(tenant: &TenantScope) -> Result<Vec<project::Info>, ApiError> {
    let mut projects =
        project::accessible_projects(tenant).await.map_err(|_| ApiError::internal("project catalog unavailable"))?;
    projects.retain(|info| project_context_directory(info).is_ok());
    projects.sort_by(|left, right| {
        right.time.updated.cmp(&left.time.updated).then_with(|| left.id.cmp(&right.id))
    });
    Ok(projects)
}

pub fn timestamp_ms(value: u64) -> TimestampMs {
    TimestampMs(value.min(i64::MAX as u64) as i64)
}

pub fn current_branch(directory: &str) -> Option<String> {
    git_discovery::git_repository::current_branch(std::path::Path::new(directory))
}

pub fn collect_project_change_records(directory: &str) -> Vec<ProjectChangeRecordDto> {
    let Ok(repo) = git2::Repository::open(directory) else {
        return Vec::new();
    };
    let Ok(head) = repo.head() else {
        return Vec::new();
    };
    let Ok(tree) = head.peel_to_tree() else {
        return Vec::new();
    };

    let mut opts = git2::DiffOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true).show_untracked_content(true);
    let Ok(diff) = repo.diff_tree_to_workdir_with_index(Some(&tree), Some(&mut opts)) else {
        return Vec::new();
    };

    let mut items = Vec::<ProjectChangeRecordDto>::new();
    let mut item_indices = std::collections::HashMap::<String, usize>::new();

    for delta in diff.deltas() {
        let path = delta
            .new_file()
            .path()
            .or_else(|| delta.old_file().path())
            .and_then(|value| value.to_str())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| "unknown".to_string());

        item_indices.entry(path.clone()).or_insert_with(|| {
            let index = items.len();
            items.push(ProjectChangeRecordDto { path, patch: String::new() });
            index
        });
    }

    let _ = diff.print(git2::DiffFormat::Patch, |delta, _hunk, line| {
        let path = delta
            .new_file()
            .path()
            .or_else(|| delta.old_file().path())
            .and_then(|value| value.to_str())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| "unknown".to_string());

        if let Ok(content) = std::str::from_utf8(line.content())
            && let Some(index) = item_indices.get(&path).copied()
            && let Some(item) = items.get_mut(index)
        {
            item.patch.push_str(content);
        }
        true
    });

    items
}

pub fn map_project(info: &project::Info, host: ProjectHost) -> ProjectDto {
    let mut item = project_summary(info);
    fill_project_details(&mut item, host);
    item
}

fn project_summary(info: &project::Info) -> ProjectDto {
    let directory = project_context_directory(info).unwrap_or_default();
    ProjectDto {
        id: info.id.as_str().into(),
        name: project_display_name(info, &directory),
        directory: directory.clone(),
        display_path: directory,
        status: ProjectStatus::Ready,
        created_at_ms: timestamp_ms(info.time.created),
        updated_at_ms: timestamp_ms(info.time.updated),
        default_branch: None,
        current_branch: None,
        git: ProjectGitStateDto {
            is_repo: matches!(info.vcs, Some(project::Vcs::Git)),
            has_uncommitted_changes: false,
            ahead: None,
            behind: None,
        },
        active_worktree_id: None,
        session_count: None,
    }
}

const PROJECT_GIT_SUMMARY_TTL: std::time::Duration = std::time::Duration::from_secs(4);
const PROJECT_GIT_SUMMARY_CACHE_MAX_ENTRIES: usize = 512;
const PROJECT_LIST_DETAIL_CONCURRENCY: usize = 4;

#[derive(Clone)]
struct CachedGitSummary {
    summary: file::GitWorktreeSummary,
    checked_changes: bool,
    fetched_at: std::time::Instant,
}

static PROJECT_GIT_SUMMARY_CACHE: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, CachedGitSummary>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

fn read_cached_git_summary(
    directory: &str,
    check_changes: bool,
) -> Option<file::GitWorktreeSummary> {
    if directory.trim().is_empty() {
        return Some(file::GitWorktreeSummary::default());
    }
    let cache = PROJECT_GIT_SUMMARY_CACHE.lock().ok()?;
    let entry = cache.get(directory)?;
    if entry.fetched_at.elapsed() < PROJECT_GIT_SUMMARY_TTL
        && (!check_changes || entry.checked_changes)
    {
        return Some(entry.summary.clone());
    }
    None
}

fn store_cached_git_summary(
    directory: &str,
    check_changes: bool,
    summary: &file::GitWorktreeSummary,
) {
    if directory.trim().is_empty() {
        return;
    }
    if let Ok(mut cache) = PROJECT_GIT_SUMMARY_CACHE.lock() {
        if cache.len() >= PROJECT_GIT_SUMMARY_CACHE_MAX_ENTRIES {
            cache.retain(|_, entry| entry.fetched_at.elapsed() < PROJECT_GIT_SUMMARY_TTL);
            if cache.len() >= PROJECT_GIT_SUMMARY_CACHE_MAX_ENTRIES {
                cache.clear();
            }
        }
        cache.insert(
            directory.to_owned(),
            CachedGitSummary {
                summary: summary.clone(),
                checked_changes: check_changes,
                fetched_at: std::time::Instant::now(),
            },
        );
    }
}

fn refresh_git_summary(directory: &str, check_changes: bool) -> file::GitWorktreeSummary {
    if directory.trim().is_empty() {
        return file::GitWorktreeSummary::default();
    }
    let summary = file::git_worktree_summary(directory, check_changes);
    store_cached_git_summary(directory, check_changes, &summary);
    summary
}

#[cfg(test)]
pub(crate) fn cached_git_summary(directory: &str, check_changes: bool) -> file::GitWorktreeSummary {
    if let Some(summary) = read_cached_git_summary(directory, check_changes) {
        return summary;
    }
    refresh_git_summary(directory, check_changes)
}

#[cfg(test)]
pub(crate) fn clear_git_summary_cache() {
    if let Ok(mut cache) = PROJECT_GIT_SUMMARY_CACHE.lock() {
        cache.clear();
    }
}

fn fill_project_details(item: &mut ProjectDto, host: ProjectHost) {
    let summary = refresh_git_summary(&item.directory, item.git.is_repo);
    item.git.has_uncommitted_changes = item.git.is_repo && summary.has_uncommitted_changes;
    item.session_count = Some((host.session_count)(&item.directory));
    item.current_branch = summary.current_branch;
}

pub fn project_display_name(info: &project::Info, directory: &str) -> String {
    info
        .name
        .clone()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            std::path::Path::new(&directory)
                .file_name()
                .and_then(|value| value.to_str())
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| directory.to_owned())
}

pub fn worktree_id_from_directory(directory: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(directory.as_bytes())
}

pub fn directory_from_worktree_id(worktree_id: &str) -> Result<String, ApiError> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(worktree_id)
        .map_err(|_| ApiError::not_found("worktree not found"))?;
    String::from_utf8(bytes).map_err(|_| ApiError::not_found("worktree not found"))
}

pub fn map_worktree(project_id: &str, info: &project::Info, directory: String) -> WorktreeDto {
    let name = std::path::Path::new(&directory)
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.trim().is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| "worktree".to_string());
    WorktreeDto {
        id: worktree_id_from_directory(&directory).as_str().into(),
        project_id: project_id.into(),
        name,
        branch: current_branch(&directory).unwrap_or_default(),
        directory,
        status: WorktreeStatus::Ready,
        created_at_ms: timestamp_ms(info.time.created),
        updated_at_ms: timestamp_ms(info.time.updated),
    }
}

pub fn project_scope(
    tenant: TenantScope,
    project_id: String,
) -> Result<ProjectScope, ApiError> {
    ProjectScope::new(tenant, ProjectId::from(project_id))
        .map_err(|error| ApiError::bad_request(error.to_string()))
}

pub async fn load_project(scope: &ProjectScope) -> Result<project::Info, ApiError> {
    project::visible_project(scope)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?
        .ok_or_else(|| ApiError::not_found("project not found"))
}

pub fn project_owns_directory(info: &project::Info, directory: &str) -> bool {
    let target = normalize_path(directory);
    normalize_path(&info.worktree) == target
        || info.sandboxes.iter().any(|sandbox| normalize_path(sandbox) == target)
}

pub async fn worktree_list_for_project(info: &project::Info, host: ProjectHost) -> Result<Vec<String>, ApiError> {
    if !matches!(info.vcs, Some(project::Vcs::Git)) {
        return Ok(Vec::new());
    }
    let context_directory = project_context_directory(info)?;
    let primary = normalize_path(&context_directory);
    let mut directories: Vec<String> = with_instance(host, context_directory, move || {
        Box::pin(async move {
            let result: Result<Vec<String>, worktree::Error> = worktree::list_directories().await;
            result.map_err(|e: worktree::Error| ApiError::bad_request(e.to_string()))
        })
    })
    .await?;
    directories.sort();
    directories.dedup_by(|left, right| normalize_path(left) == normalize_path(right));
    if !directories.iter().any(|path| normalize_path(path) == primary) {
        directories.insert(0, info.worktree.clone());
    }
    Ok(directories)
}

pub async fn project_list_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<ListProjectsRequest>,
) -> Result<Json<PaginatedResponse<ProjectDto>>, ApiError> {
    let projects = list_project_catalog(&tenant).await?;
    let mut items = projects.iter().map(project_summary).collect::<Vec<_>>();
    items.sort_by(|left, right| {
        right
            .updated_at_ms
            .0
            .cmp(&left.updated_at_ms.0)
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.directory.cmp(&right.directory))
            .then_with(|| left.id.0.cmp(&right.id.0))
    });

    if let Some(search) = query
        .query
        .as_ref()
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
    {
        items.retain(|item| {
            item.name.to_lowercase().contains(&search)
                || item.directory.to_lowercase().contains(&search)
        });
    }
    if let Some(status) = query.status.as_ref() {
        items.retain(|item| &item.status == status);
    }

    let start_index = query
        .cursor
        .as_ref()
        .and_then(|cursor| {
            items.iter().position(|item| item.id.0 == *cursor).map(|index| index + 1)
        })
        .unwrap_or(0);
    let limit = query.limit.unwrap_or(50).clamp(1, 200) as usize;
    let next_cursor =
        (items.len() - start_index > limit).then(|| items[start_index + limit - 1].id.0.clone());
    let mut items = items.into_iter().skip(start_index).take(limit).collect::<Vec<_>>();
    if !items.is_empty() {
        items = populate_project_list_details(items, host).await?;
    }
    Ok(Json(PaginatedResponse { items, next_cursor }))
}

pub(crate) async fn populate_project_list_details(
    mut items: Vec<ProjectDto>,
    host: ProjectHost,
) -> Result<Vec<ProjectDto>, ApiError> {
    let mut unique_targets = std::collections::HashMap::<String, bool>::new();
    let mut directories = Vec::new();
    for item in &items {
        if let Some(check_changes) = unique_targets.get_mut(&item.directory) {
            *check_changes |= item.git.is_repo;
        } else {
            unique_targets.insert(item.directory.clone(), item.git.is_repo);
            directories.push(item.directory.clone());
        }
    }

    let mut cached_summaries =
        std::collections::HashMap::<String, file::GitWorktreeSummary>::with_capacity(
            directories.len(),
        );
    let mut git_misses = Vec::new();
    for directory in &directories {
        let check_changes = unique_targets.get(directory).copied().unwrap_or(false);
        if let Some(summary) = read_cached_git_summary(directory, check_changes) {
            cached_summaries.insert(directory.clone(), summary);
        } else {
            git_misses.push((directory.clone(), check_changes));
        }
    }

    let count_directories = directories;
    let session_counts_fut = async move {
        agent_database::run_isolated(move || {
            let mut counts =
                std::collections::HashMap::<String, u32>::with_capacity(count_directories.len());
            for directory in count_directories {
                let count = (host.session_count)(&directory);
                counts.insert(directory, count);
            }
            counts
        })
        .await
        .map_err(|error| ApiError::internal(error.to_string()))
    };

    let git_summaries_fut = async move {
        if git_misses.is_empty() {
            return Ok::<_, ApiError>(Vec::new());
        }
        let worker_count = git_misses.len().min(PROJECT_LIST_DETAIL_CONCURRENCY);
        let misses = std::sync::Arc::new(git_misses);
        let next_index = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut join_set = tokio::task::JoinSet::new();
        for _ in 0..worker_count {
            let misses = std::sync::Arc::clone(&misses);
            let next_index = std::sync::Arc::clone(&next_index);
            join_set.spawn_blocking(move || {
                let mut local = Vec::new();
                loop {
                    let index = next_index.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((directory, check_changes)) = misses.get(index) else {
                        break;
                    };
                    let summary = refresh_git_summary(directory, *check_changes);
                    local.push((directory.clone(), summary));
                }
                local
            });
        }
        let mut computed = Vec::with_capacity(misses.len());
        while let Some(result) = join_set.join_next().await {
            let batch = result.map_err(|error| {
                ApiError::internal(format!("project git summary failed: {error}"))
            })?;
            computed.extend(batch);
        }
        Ok(computed)
    };

    let (session_counts, computed_summaries) =
        tokio::try_join!(session_counts_fut, git_summaries_fut)?;
    for (directory, summary) in computed_summaries {
        cached_summaries.insert(directory, summary);
    }

    for item in &mut items {
        item.session_count = Some(session_counts.get(&item.directory).copied().unwrap_or(0));
        if let Some(summary) = cached_summaries.get(&item.directory) {
            item.git.has_uncommitted_changes = item.git.is_repo && summary.has_uncommitted_changes;
            item.current_branch = summary.current_branch.clone();
        }
    }

    Ok(items)
}

async fn project_resolve_workspace_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
) -> Result<Json<ResolveProjectResponse>, ApiError> {
    let (info, _) = project::from_directory_with_work_properties(
        &tenant, project::builtin_workspace_project_dir(), None,
    )
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    ensure_project_access(&project_scope(tenant, info.id.clone())?).await?;
    resolved_project(info, host).await
}

async fn resolve_response(
    host: Extension<ProjectHost>,
    tenant: Extension<TenantScope>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    body: Json<ResolveProjectRequest>,
) -> Result<Response, ApiError> {
    if query.get("view").is_some_and(|view| view == "metadata") {
        let info = resolve_project(&tenant.0, body.0, None).await?;
        let mut project = vw_api_project::ProjectMetadata::from(project_summary(&info));
        if project.git.is_repo {
            let directory = project.directory.clone();
            project.current_branch =
                tokio::task::spawn_blocking(move || current_branch(&directory))
                    .await
                    .map_err(|error| ApiError::internal(error.to_string()))?;
        }
        return Ok(Json(vw_api_project::ProjectMetadataResponse { project }).into_response());
    }
    Ok(project_resolve_v1(host, tenant, body).await?.into_response())
}

pub async fn project_resolve_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Json(body): Json<ResolveProjectRequest>,
) -> Result<Json<ResolveProjectResponse>, ApiError> {
    let info = resolve_project(&tenant, body, None).await?;
    resolved_project(info, host).await
}

async fn git_resolve_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    Json(body): Json<ResolveProjectRequest>,
) -> Result<Json<vw_api_git::GitRepositoryContext>, ApiError> {
    let directory = body.directory.clone();
    let info = if let Some(id) = query.get("project_id") {
        load_project(&project_scope(tenant, id.clone())?).await?
    } else {
        resolve_project(&tenant, body, None).await?
    };
    git_checkout_context(host, &info, &directory).await.map(Json)
}

pub(crate) async fn git_checkout_context(
    host: ProjectHost,
    info: &project::Info,
    directory: &str,
) -> Result<vw_api_git::GitRepositoryContext, ApiError> {
    let normalize = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_owned();
    let requested = normalize(directory);
    let primary = project_context_directory(info)?;
    let worktree_id = if requested == normalize(&primary) {
        None
    } else {
        if !matches!(info.vcs, Some(project::Vcs::Git)) {
            return Err(ApiError::not_found("worktree not found"));
        }
        let target = directory.to_owned();
        let matched = with_instance(host, primary, move || {
            Box::pin(async move {
                worktree::registry::resolve_linked_directory(target)
                    .await
                    .map_err(|error| ApiError::bad_request(error.to_string()))
            })
        })
        .await?
        .filter(|path| normalize(path) == requested)
        .ok_or_else(|| ApiError::not_found("worktree not found"))?;
        Some(vw_api_transport::WorktreeId(worktree_id_from_directory(&matched)))
    };
    Ok(vw_api_git::GitRepositoryContext { project_id: info.id.as_str().into(), worktree_id })
}

async fn project_register_work_project_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Json(body): Json<RegisterWorkProjectRequest>,
) -> Result<Json<ResolveProjectResponse>, ApiError> {
    let requested = WorkProjectProperties {
        priority: body.priority,
        start_date: body.start_date,
        due_date: body.due_date,
        ..Default::default()
    }
        .apply(WorkProjectPropertyChange::Lead(body.lead))
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let info = resolve_project(
        &tenant,
        ResolveProjectRequest { directory: body.directory, create_if_missing: true },
        Some(requested.clone()),
    ).await?;
    let scope = project_scope(tenant, info.id.clone())?;
    let actual = agent_database::run_isolated(move || {
        project::runtime_store()?.work_properties(&scope).map_err(project::Error::from)
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?
    .map_err(|error| ApiError::internal(error.to_string()))?
    .ok_or_else(|| ApiError::not_found("project not found"))?;
    if requested.lead.is_some() && actual.lead != requested.lead
        || requested.priority != Default::default() && actual.priority != requested.priority
        || requested.start_date.is_some() && actual.start_date != requested.start_date
        || requested.due_date.is_some() && actual.due_date != requested.due_date
    {
        return Err(ApiError::conflict("项目已登记，请在属性栏修改。"));
    }
    resolved_project(info, host).await
}

async fn resolve_project(
    tenant: &TenantScope,
    body: ResolveProjectRequest,
    initial_properties: Option<WorkProjectProperties>,
) -> Result<project::Info, ApiError> {
    let registered = project::list(tenant)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?
        .into_iter()
        .find(|info| project_owns_directory(info, &body.directory));
    if let Some(info) = &registered {
        ensure_project_access(&project_scope(tenant.clone(), info.id.clone())?).await?;
    }
    let registered = if body.create_if_missing
        && let Some(info) = registered.as_ref()
        && matches!(info.vcs, Some(project::Vcs::Git))
        && normalize_path(&info.worktree) != normalize_path(&body.directory)
    {
        let directory = body.directory.clone();
        let worktree = info.worktree.clone();
        let stale_root = tokio::task::spawn_blocking(move || {
            git2::Repository::open(directory).is_ok_and(|repo| {
                repo.workdir().is_some()
                    && !repo.is_worktree()
                    && repo.commondir().parent().is_some_and(|parent| {
                        parent
                            .canonicalize()
                            .is_ok_and(|parent| parent == std::path::Path::new(&worktree))
                    })
            })
        })
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;
        registered.filter(|_| !stale_root)
    } else {
        registered
    };
    let info = match registered {
        Some(info) => Ok(info),
        None if body.create_if_missing => project::from_directory_with_work_properties(tenant, body.directory, initial_properties)
            .await
            .map(|(info, _)| info)
            .map_err(|error| ApiError::bad_request(error.to_string())),
        None => Err(ApiError::not_found("project directory not found")),
    }?;
    ensure_project_access(&project_scope(tenant.clone(), info.id.clone())?).await?;
    Ok(info)
}

async fn resolved_project(
    info: project::Info,
    host: ProjectHost,
) -> Result<Json<ResolveProjectResponse>, ApiError> {
    let project = agent_database::run_isolated(move || map_project(&info, host))
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(Json(ResolveProjectResponse { project }))
}

pub async fn project_change_records_v1(
    Extension(tenant): Extension<TenantScope>,
    Path(project_id): Path<String>,
    Query(query): Query<ListProjectChangeRecordsRequest>,
) -> Result<Json<ListProjectChangeRecordsResponse>, ApiError> {
    let directory = query
        .directory
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("directory is required"))?
        .to_string();

    let scope = project_scope(tenant, project_id)?;
    let info = load_project(&scope).await?;
    if !project_owns_directory(&info, &directory) {
        return Err(ApiError::not_found("project directory not found"));
    }
    let items = tokio::task::spawn_blocking(move || collect_project_change_records(&directory))
        .await
        .map_err(|err| ApiError::internal(format!("project change records task failed: {err}")))?;

    Ok(Json(ListProjectChangeRecordsResponse { items }))
}

fn project_icon_settings(info: &project::Info) -> vw_api_project::IconUpdateDto {
    info.icon.as_ref().map_or_else(vw_api_project::IconUpdateDto::default, |icon| {
        vw_api_project::IconUpdateDto { override_icon: icon.override_icon.clone(), color: icon.color.clone() }
    })
}

async fn get_response(
    host: Extension<ProjectHost>,
    tenant: Extension<TenantScope>,
    id: Path<String>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Result<Response, ApiError> {
    if query.get("view").is_some_and(|view| view == "metadata") {
        let info = load_project(&project_scope(tenant.0, id.0)?).await?;
        let project = project_summary(&info).into();
        return Ok(Json(vw_api_project::ProjectMetadataResponse { project }).into_response());
    }
    Ok(project_get_v1(host, tenant, id).await?.into_response())
}

pub async fn project_get_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Path(project_id): Path<String>,
) -> Result<Json<GetProjectResponse>, ApiError> {
    let scope = project_scope(tenant, project_id)?;
    let info = load_project(&scope).await?;
    let icon = Some(project_icon_settings(&info));
    let commands = info
        .commands
        .as_ref()
        .map(|c| vw_api_project::CommandsUpdateDto { start: c.start.clone() });
    let (project, task_prefix) = project_details(scope, info, host).await?;
    Ok(Json(GetProjectResponse { project, task_prefix, icon, commands }))
}

async fn project_details(
    scope: ProjectScope,
    info: project::Info,
    host: ProjectHost,
) -> Result<(ProjectDto, Option<String>), ApiError> {
    agent_database::run_isolated(move || {
        let task_prefix = project::runtime_store()?.task_prefix(&scope).map_err(project::Error::from)?;
        Ok::<_, project::Error>((map_project(&info, host), task_prefix))
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?
    .map_err(|error| ApiError::internal(error.to_string()))
}

pub async fn project_update_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Path(project_id): Path<String>,
    Json(body): Json<UpdateProjectRequest>,
) -> Result<Json<GetProjectResponse>, ApiError> {
    let scope = project_scope(tenant, project_id.clone())?;
    ensure_project_access(&scope).await?;
    let updated = project::update_with_task_prefix(
        &scope,
        project::UpdateInput {
            project_id,
            name: body.name.map(Some),
            icon: body.icon.map(|dto| project::IconUpdate {
                url: None,
                override_icon: Some(dto.override_icon),
                color: Some(dto.color),
            }),
            commands: body.commands.map(|dto| project::CommandsUpdate { start: Some(dto.start) }),
        },
        body.task_prefix,
    )
    .await
    .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let icon = Some(project_icon_settings(&updated));
    let commands = updated
        .commands
        .as_ref()
        .map(|c| vw_api_project::CommandsUpdateDto { start: c.start.clone() });
    let (project, task_prefix) = project_details(scope, updated, host).await?;
    Ok(Json(GetProjectResponse { project, task_prefix, icon, commands }))
}

async fn project_work_properties_v1(
    Extension(tenant): Extension<TenantScope>,
    Path(project_id): Path<String>,
) -> Result<Json<WorkProjectProperties>, ApiError> {
    let scope = project_scope(tenant, project_id)?;
    ensure_project_access(&scope).await?;
    let properties = agent_database::run_isolated(move || {
        Ok::<_, anyhow::Error>(project::runtime_store()?.work_properties(&scope)?)
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?
    .map_err(|error| ApiError::internal(error.to_string()))?;
    properties.map(Json).ok_or_else(|| ApiError::not_found("project not found"))
}

async fn project_update_work_properties_v1(
    Extension(tenant): Extension<TenantScope>,
    Path(project_id): Path<String>,
    Json(change): Json<WorkProjectPropertyChange>,
) -> Result<Json<WorkProjectProperties>, ApiError> {
    let scope = project_scope(tenant, project_id)?;
    ensure_project_access(&scope).await?;
    let properties = agent_database::run_isolated(move || {
        Ok::<_, anyhow::Error>(project::runtime_store()?.update_work_properties(&scope, change)?)
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?
    .map_err(|error| ApiError::bad_request(error.to_string()))?;
    properties.map(Json).ok_or_else(|| ApiError::not_found("project not found"))
}

async fn ensure_project_access(scope: &ProjectScope) -> Result<(), ApiError> {
    if project::project_is_accessible(scope).await
        .map_err(|_| ApiError::internal("project access unavailable"))?
    {
        Ok(())
    } else {
        Err(ApiError::not_found("project not found"))
    }
}

async fn project_access(
    Extension(tenant): Extension<TenantScope>,
    Path(project_id): Path<String>,
) -> Result<Json<ProjectAccessResponse>, ApiError> {
    let scope = project_scope(tenant, project_id)?;
    let user = scope.user_id().clone();
    let access = agent_database::run_isolated(move || {
        project::runtime_store()?.project_access(&scope).map_err(project::Error::from)
    })
    .await.map_err(|_| ApiError::internal("project access unavailable"))?
    .map_err(|_| ApiError::internal("project access unavailable"))?
    .filter(|access| access.allows(&user))
    .ok_or_else(|| ApiError::not_found("project not found"))?;
    let can_manage = access.can_manage(&user);
    Ok(Json(ProjectAccessResponse { access, user, can_manage }))
}

async fn update_project_access(
    Extension(tenant): Extension<TenantScope>,
    Path(project_id): Path<String>,
    Json(request): Json<UpdateProjectAccessRequest>,
) -> Result<Json<ProjectAccessResponse>, ApiError> {
    use project::store::AccessUpdate;

    let scope = project_scope(tenant, project_id)?;
    let user = scope.user_id().clone();
    let result = agent_database::run_isolated(move || {
        project::runtime_store()?.update_project_access(&scope, request).map_err(project::Error::from)
    })
    .await.map_err(|_| ApiError::internal("project access unavailable"))?
    .map_err(|_| ApiError::bad_request("could not update project access"))?;
    match result {
        AccessUpdate::Saved(access) => Ok(Json(ProjectAccessResponse { access, user, can_manage: true })),
        AccessUpdate::Missing => Err(ApiError::not_found("project not found")),
        AccessUpdate::Forbidden => Err(ApiError {
            status: axum::http::StatusCode::FORBIDDEN,
            message: "project access management requires the owner".into(),
        }),
        AccessUpdate::Conflict => Err(ApiError::conflict("project access has changed")),
    }
}

pub async fn project_worktrees_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Path(project_id): Path<String>,
) -> Result<Json<ListWorktreesResponse>, ApiError> {
    let scope = project_scope(tenant, project_id.clone())?;
    let info = load_project(&scope).await?;
    let items = worktree_list_for_project(&info, host)
        .await?
        .into_iter()
        .map(|directory| map_worktree(&project_id, &info, directory))
        .collect();
    Ok(Json(ListWorktreesResponse {
        primary_directory: Some(project_context_directory(&info)?),
        items,
    }))
}

pub async fn project_worktree_create_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Path(project_id): Path<String>,
    Json(body): Json<CreateWorktreeRequest>,
) -> Result<Json<CreateWorktreeResponse>, ApiError> {
    let scope = project_scope(tenant, project_id.clone())?;
    let info = load_project(&scope).await?;
    let context_directory = project_context_directory(&info)?;
    let created: worktree::Info = with_instance(host, context_directory, move || {
        Box::pin(async move {
            let result: Result<worktree::Info, worktree::Error> =
                worktree::create(Some(worktree::CreateInput {
                    name: Some(body.name),
                    start_command: None,
                }))
                .await;
            result.map_err(|e: worktree::Error| ApiError::bad_request(e.to_string()))
        })
    })
    .await?;
    Ok(Json(CreateWorktreeResponse {
        worktree: map_worktree(&project_id, &info, created.directory),
    }))
}

pub async fn worktree_get_v1(
    Extension(tenant): Extension<TenantScope>,
    Path((project_id, worktree_id)): Path<(String, String)>,
) -> Result<Json<GetWorktreeResponse>, ApiError> {
    let scope = project_scope(tenant, project_id)?;
    let directory = directory_from_worktree_id(&worktree_id)?;
    let project = load_project(&scope).await?;
    if !project_owns_directory(&project, &directory) {
        return Err(ApiError::not_found("worktree not found"));
    }
    Ok(Json(GetWorktreeResponse { worktree: map_worktree(&project.id, &project, directory) }))
}

pub async fn remove_git_checkout_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Path((project_id, worktree_id)): Path<(String, String)>,
) -> Result<Json<OperationAck>, ApiError> {
    let scope = project_scope(tenant, project_id)?;
    let project = load_project(&scope).await?;
    let directory = directory_from_worktree_id(&worktree_id)?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let context = project_context_directory(&project)?;
        with_instance(host, context, move || {
            Box::pin(async move {
                worktree::remove_unmanaged_checkout(scope, directory)
                    .await
                    .map_err(|error| ApiError::bad_request(error.to_string()))
            })
        }).await?;
        Ok(Json(OperationAck { ok: true, message: None }))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (host, project, directory);
        Err(ApiError::bad_request("Git worktree removal is unavailable"))
    }
}

pub async fn worktree_delete_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Path((project_id, worktree_id)): Path<(String, String)>,
    Json(body): Json<DeleteWorktreeRequest>,
) -> Result<Json<OperationAck>, ApiError> {
    let scope = project_scope(tenant, project_id)?;
    let directory = directory_from_worktree_id(&worktree_id)?;
    let project = load_project(&scope).await?;
    if !project_owns_directory(&project, &directory) {
        return Err(ApiError::not_found("worktree not found"));
    }
    let context_directory = project_context_directory(&project)?;
    with_instance::<()>(host, context_directory, move || {
        Box::pin(async move {
            let result: Result<bool, worktree::Error> = worktree::remove(worktree::RemoveInput {
                directory: directory.clone(),
                force: body.force,
            })
            .await;
            result.map_err(|e: worktree::Error| ApiError::bad_request(e.to_string()))?;
            Ok::<(), ApiError>(())
        })
    })
    .await?;
    Ok(Json(OperationAck { ok: true, message: None }))
}

pub async fn worktree_reset_v1(
    Extension(host): Extension<ProjectHost>,
    Extension(tenant): Extension<TenantScope>,
    Path((project_id, worktree_id)): Path<(String, String)>,
    Json(body): Json<ResetWorktreeRequest>,
) -> Result<Json<OperationAck>, ApiError> {
    let scope = project_scope(tenant, project_id)?;
    let directory = directory_from_worktree_id(&worktree_id)?;
    let project = load_project(&scope).await?;
    if !project_owns_directory(&project, &directory) {
        return Err(ApiError::not_found("worktree not found"));
    }
    let context_directory = project_context_directory(&project)?;
    let base_ref = match body.mode {
        ResetMode::Soft | ResetMode::Mixed | ResetMode::Hard => body.target_ref,
    };
    with_instance::<()>(host, context_directory, move || {
        Box::pin(async move {
            let result: Result<bool, worktree::Error> =
                worktree::reset(worktree::ResetInput { directory: directory.clone(), base_ref })
                    .await;
            result.map_err(|e: worktree::Error| ApiError::bad_request(e.to_string()))?;
            Ok::<(), ApiError>(())
        })
    })
    .await?;
    Ok(Json(OperationAck { ok: true, message: None }))
}
