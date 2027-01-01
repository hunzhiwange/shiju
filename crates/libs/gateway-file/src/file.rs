#[path = "file_duplicate.rs"]
mod file_duplicate;
#[path = "file_export.rs"]
mod file_export;
#[path = "file_import.rs"]
mod file_import;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::extract::Query;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Extension, Json};
use base64::Engine;
use serde::Deserialize;
use serde::Serialize;
use vw_api_transport::common::OperationAck;
use vw_api_file::file::{
    CopyFileRequest, CreateFileRequest, DeleteFileRequest, FileNodeKind, MoveFileRequest,
    WriteFileResponse, valid_file_entry_name,
};
use {
    vw_api_transport::id::ProjectScope,
    vw_api_transport::id::TenantScope,
};

use agent_files as file;
use gateway_types::ApiError;
use crate::instance_support::{Host, not_implemented};
use crate::instance_support::InstanceQuery;
use crate::instance_support::normalize_rel_path;
use crate::instance_support::resolve_directory;
use crate::instance_support::with_instance;
use agent_project::instance;

pub fn router<S, H: Host>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .merge(file_import::router::<S, H>())
        .route("/find", get(file_find_text::<H>))
        .route("/find/file", get(file_find_file::<H>))
        .route("/find/symbol", get(not_implemented))
        .route("/file", get(file_list::<H>))
        .route("/file/paths", get(file_paths::<H>))
        .route("/file/read", post(file_read_v1::<H>))
        .route("/file/content", get(file_read::<H>))
        .route("/file/write", post(file_write_v1::<H>).patch(file_replace_v1::<H>))
        .route("/file/status", get(file_status::<H>))
        .route("/files/export", post(file_export::export::<H>))
        .route("/files/create", post(file_create_v1::<H>))
        .route("/files/move", post(file_move_v1::<H>))
        .route("/files/copy", post(file_copy_v1::<H>))
        .route("/files/duplicate", post(file_duplicate::duplicate::<H>))
        .route("/files/delete", post(file_delete_v1::<H>))
}

#[derive(Debug, Deserialize)]
struct FileReadBody {
    directory: Option<String>,
    agent_key: Option<String>,
    path: String,
}

#[derive(Debug, Serialize)]
struct FileReadBodyResponse {
    root_directory: String,
    path: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct FileWriteBody {
    directory: Option<String>,
    agent_key: Option<String>,
    path: String,
    content: String,
    #[serde(default)]
    create_if_missing: bool,
}

#[derive(Debug, Deserialize)]
struct FileReplaceBody {
    directory: String,
    path: String,
    expected: String,
    content: String,
}

#[derive(Debug, Serialize)]
struct FileWriteBodyResponse {
    ok: bool,
    root_directory: String,
    path: String,
    bytes_written: u64,
}

#[derive(Debug, Deserialize)]
struct FindTextQuery {
    directory: Option<String>,

    pattern: String,

    scope: Option<String>,

    all_matches: Option<bool>,
}

#[derive(Debug, Serialize)]
struct RipgrepMatch {
    path: String,

    #[serde(rename = "lineNumber")]
    line_number: usize,

    line: String,

    start: usize,

    end: usize,
}

async fn file_find_text<H: crate::Host>(
    Query(query): Query<FindTextQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<RipgrepMatch>>, ApiError> {
    let FindTextQuery { directory, pattern, scope, all_matches } = query;

    let dir = resolve_directory(&InstanceQuery { directory }, &headers);

    let result = with_instance::<H, _>(dir, move || {
        Box::pin(async move {
            let root = PathBuf::from(instance::directory());
            let all_matches = all_matches.unwrap_or_default();
            let scope = resolve_workspace_path(&root, scope.as_deref().unwrap_or(""))?;
            let scope = scope.strip_prefix(&root)
                .map_err(|error| ApiError::bad_request(error.to_string()))?
                .to_path_buf();
            let input = file::ripgrep::SearchInput {
                cwd: root,
                pattern,
                glob: None,
                limit: Some(if all_matches { 3001 } else { 10 }),
                follow: None,
            };
            let request = Arc::new(());
            let worker = Arc::downgrade(&request);
            let matches = tokio::task::spawn_blocking(move || {
                file::ripgrep::search_cancellable(input, all_matches.then_some(scope.as_path()), || {
                    worker.strong_count() == 0
                })
            })
            .await;
            drop(request);
            let matches = matches
                .map_err(|e| ApiError::bad_request(e.to_string()))?
                .map_err(|e| ApiError::bad_request(e.to_string()))?;

            Ok(matches
                .into_iter()
                .map(|m| RipgrepMatch {
                    path: m.path,
                    line_number: m.line_number,
                    line: m.line,
                    start: m.start,
                    end: m.end,
                })
                .collect::<Vec<_>>())
        })
    })
    .await?;

    Ok(Json(result))
}

#[derive(Debug, Deserialize)]
struct FindFileQuery {
    directory: Option<String>,

    query: String,

    dirs: Option<String>,

    r#type: Option<String>,

    limit: Option<usize>,
}

async fn file_find_file<H: crate::Host>(
    Query(query): Query<FindFileQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<String>>, ApiError> {
    let FindFileQuery { directory, query, dirs, r#type, limit } = query;

    let dir = resolve_directory(&InstanceQuery { directory }, &headers);

    let needle = query.to_ascii_lowercase();
    let include_dirs = dirs.as_deref() != Some("false");
    let filter_type = r#type;

    let limit = limit.unwrap_or(10).clamp(1, 200);

    let result = with_instance::<H, _>(dir, move || {
        Box::pin(async move {
            let root = PathBuf::from(instance::directory());
            tokio::task::spawn_blocking(move || {
                let mut out = Vec::new();

                if filter_type.as_deref() != Some("directory") {
                    let files = file::ripgrep::files(file::ripgrep::FilesInput {
                        cwd: root.clone(),
                        glob: None,
                        hidden: Some(true),
                        follow: Some(false),
                        max_depth: None,
                    })
                    .map_err(|e| ApiError::bad_request(e.to_string()))?;

                    for rel in files {
                        if out.len() >= limit {
                            break;
                        }
                        if !rel.to_ascii_lowercase().contains(&needle) {
                            continue;
                        }
                        out.push(rel);
                    }
                }

                if include_dirs && filter_type.as_deref() != Some("file") {
                    let mut dirs = Vec::new();
                    let root_ref = root.as_path();

                    for entry in walkdir::WalkDir::new(root_ref)
                        .follow_links(false)
                        .into_iter()
                        .filter_entry(|entry| {
                            if entry.depth() == 0 {
                                return true;
                            }
                            if !entry.file_type().is_dir() {
                                return false;
                            }
                            let path = entry.path();
                            let rel = path.strip_prefix(root_ref).unwrap_or(path);
                            let rel = rel.to_string_lossy().replace('\\', "/");
                            if rel.is_empty() || rel == ".git" || rel.starts_with(".git/") {
                                return false;
                            }
                            !file::ignore::matches(
                                &format!("{}/", rel.trim_end_matches('/')),
                                None,
                                None,
                            )
                        })
                        .filter_map(|e| e.ok())
                    {
                        if entry.depth() == 0 {
                            continue;
                        }
                        let path = entry.path();
                        let rel = path.strip_prefix(root_ref).unwrap_or(path);
                        let rel = rel.to_string_lossy().replace('\\', "/");
                        if rel.is_empty() {
                            continue;
                        }
                        if rel.to_ascii_lowercase().contains(&needle) {
                            dirs.push(rel);
                            if dirs.len() >= limit {
                                break;
                            }
                        }
                    }

                    dirs.sort();
                    dirs.dedup();
                    out.extend(dirs);
                }

                if let Some(t) = filter_type.as_deref() {
                    if t == "file" {
                        out.retain(|p| root.join(p).is_file());
                    } else if t == "directory" {
                        out.retain(|p| root.join(p).is_dir());
                    }
                }

                out.sort();
                out.truncate(limit);

                Ok::<_, ApiError>(out)
            })
            .await
            .map_err(|e| ApiError::internal(format!("find file task failed: {e}")))?
        })
    })
    .await?;

    Ok(Json(result))
}

async fn file_paths<H: Host>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<String>>, ApiError> {
    let directory = resolve_directory(&query, &headers);
    let paths = with_instance::<H, _>(directory, move || {
        Box::pin(async move {
            let root = PathBuf::from(instance::directory());
            tokio::task::spawn_blocking(move || file::list_paths(&root))
                .await
                .map_err(|error| ApiError::bad_request(error.to_string()))?
                .map_err(|error| ApiError::bad_request(error.to_string()))
        })
    })
    .await?;
    Ok(Json(paths))
}

#[derive(Debug, Deserialize)]
struct FileListQuery {
    directory: Option<String>,

    path: String,
}

async fn file_list<H: crate::Host>(
    Query(query): Query<FileListQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<file::Node>>, ApiError> {
    let FileListQuery { directory, path } = query;

    let dir = resolve_directory(&InstanceQuery { directory }, &headers);

    let result = with_instance::<H, _>(dir, move || {
        Box::pin(async move {
            let root = PathBuf::from(instance::directory());

            tokio::task::spawn_blocking(move || {
                let rel = normalize_rel_path(&root, &path);

                file::list(
                    root,
                    if rel.as_deref().is_some_and(|s| s.is_empty()) {
                        None
                    } else {
                        rel.as_deref()
                    },
                )
                .map_err(|e| ApiError::bad_request(e.to_string()))
            })
            .await
            .map_err(|e| ApiError::internal(format!("file list task failed: {e}")))?
        })
    })
    .await?;

    Ok(Json(result))
}

#[derive(Debug, Deserialize)]
struct FileReadQuery {
    directory: Option<String>,

    path: String,
}

async fn file_read<H: crate::Host>(
    Query(query): Query<FileReadQuery>,
    headers: HeaderMap,
) -> Result<Json<file::Content>, ApiError> {
    let FileReadQuery { directory, path } = query;

    let dir = resolve_directory(&InstanceQuery { directory }, &headers);

    let result = with_instance::<H, _>(dir, move || {
        Box::pin(async move {
            let root = PathBuf::from(instance::directory());

            tokio::task::spawn_blocking(move || {
                let rel = normalize_rel_path(&root, &path).unwrap_or(path);

                file::read(root, &rel).map_err(|e| ApiError::bad_request(e.to_string()))
            })
            .await
            .map_err(|e| ApiError::internal(format!("file read task failed: {e}")))?
        })
    })
    .await?;

    Ok(Json(result))
}

async fn file_read_v1<H: crate::Host>(
    headers: HeaderMap,
    Json(body): Json<FileReadBody>,
) -> Result<Json<FileReadBodyResponse>, ApiError> {
    let root_directory = resolve_directory_or_agent_root(
        &InstanceQuery { directory: body.directory.clone() },
        body.agent_key.as_deref(),
        &headers,
    );
    let path = body.path.clone();

    let content = with_instance::<H, _>(root_directory.clone(), move || {
        Box::pin(async move {
            let root = PathBuf::from(instance::directory());
            tokio::task::spawn_blocking(move || {
                let rel = normalize_rel_path(&root, &path).unwrap_or(path);
                let full = root.join(&rel);
                if !contains_path(&root, &full) {
                    return Err(ApiError::bad_request("path escapes workspace root"));
                }
                let content = match file::read_text(&root, &rel) {
                    Ok(content) => content,
                    Err(file::Error::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
                        String::new()
                    }
                    Err(err) => return Err(ApiError::bad_request(err.to_string())),
                };
                Ok((rel, content))
            })
            .await
            .map_err(|e| ApiError::internal(format!("file read task failed: {e}")))?
        })
    })
    .await?;

    Ok(Json(FileReadBodyResponse { root_directory, path: content.0, content: content.1 }))
}

async fn file_write_v1<H: crate::Host>(
    headers: HeaderMap,
    Json(body): Json<FileWriteBody>,
) -> Result<Json<FileWriteBodyResponse>, ApiError> {
    write_file_in_directory::<H>(headers, body, None).await
}

async fn file_replace_v1<H: crate::Host>(
    headers: HeaderMap,
    Json(body): Json<FileReplaceBody>,
) -> Result<Json<FileWriteBodyResponse>, ApiError> {
    write_file_in_directory::<H>(
        headers,
        FileWriteBody {
            directory: Some(body.directory),
            agent_key: None,
            path: body.path,
            content: body.content,
            create_if_missing: false,
        },
        Some(body.expected),
    )
    .await
}

async fn write_file_in_directory<H: crate::Host>(
    headers: HeaderMap,
    body: FileWriteBody,
    expected: Option<String>,
) -> Result<Json<FileWriteBodyResponse>, ApiError> {
    let root_directory = resolve_directory_or_agent_root(
        &InstanceQuery { directory: body.directory.clone() },
        body.agent_key.as_deref(),
        &headers,
    );
    let path = body.path.clone();
    let content = body.content.clone();
    let create_if_missing = body.create_if_missing;

    let response = with_instance::<H, _>(root_directory.clone(), move || {
        Box::pin(async move {
            let root = PathBuf::from(instance::directory());
            tokio::task::spawn_blocking(move || {
                let rel = normalize_rel_path(&root, &path).unwrap_or(path);
                let full = root.join(&rel);
                if !contains_path(&root, &full) {
                    return Err(ApiError::bad_request("path escapes workspace root"));
                }

                file::time::with_lock_sync(&full.to_string_lossy(), || {
                    if let Some(expected) = expected {
                        let current = std::fs::read(&full)
                            .map_err(|err| ApiError::bad_request(err.to_string()))?;
                        if current != expected.as_bytes() {
                            return Err(ApiError::bad_request(
                                "File content or encoding has changed",
                            ));
                        }
                    } else if let Some(parent) = full.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|err| ApiError::bad_request(err.to_string()))?;
                    }
                    if !create_if_missing && !full.exists() {
                        return Err(ApiError::bad_request(format!("file not found: {}", rel)));
                    }
                    use std::io::Write;
                    std::fs::OpenOptions::new()
                        .write(true)
                        .truncate(true)
                        .create(create_if_missing)
                        .open(&full)
                        .and_then(|mut file| file.write_all(content.as_bytes()))
                        .map_err(|err| ApiError::bad_request(err.to_string()))?;

                    Ok(WriteFileResponse {
                        ok: true,
                        path: rel,
                        bytes_written: content.len() as u64,
                    })
                })
            })
            .await
            .map_err(|err| ApiError::internal(format!("file write task failed: {err}")))?
        })
    })
    .await?;

    Ok(Json(FileWriteBodyResponse {
        ok: response.ok,
        root_directory,
        path: response.path,
        bytes_written: response.bytes_written,
    }))
}

async fn file_status<H: crate::Host>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<file::Info>>, ApiError> {
    let dir = resolve_directory(&query, &headers);

    let result = with_instance::<H, _>(dir, move || {
        Box::pin(async move {
            let worktree = PathBuf::from(instance::worktree());
            tokio::task::spawn_blocking(move || file::status_git(worktree))
                .await
                .map_err(|err| ApiError::internal(format!("file status task failed: {err}")))
        })
    })
    .await?;

    Ok(Json(result))
}

async fn file_create_v1<H: crate::Host>(
    Extension(tenant): Extension<TenantScope>,
    Json(body): Json<CreateFileRequest>,
) -> Result<Json<OperationAck>, ApiError> {
    let root = resolve_file_root::<H>(
        &tenant,
        &body.project_id.0,
        body.worktree_id.as_ref().map(|id| id.0.as_str()),
    )
    .await?;
    tokio::task::spawn_blocking(move || {
        create_workspace_entry(Path::new(&root), Path::new(&body.path), body.kind)
    })
    .await
    .map_err(|err| ApiError::internal(format!("file create task failed: {err}")))??;
    Ok(Json(OperationAck { ok: true, message: None }))
}

fn create_workspace_entry(root: &Path, path: &Path, kind: FileNodeKind) -> Result<(), ApiError> {
    let invalid_path = || ApiError::bad_request("invalid workspace entry path");
    let name = path.file_name().and_then(|name| name.to_str()).ok_or_else(invalid_path)?;
    if !valid_file_entry_name(name)
        || !path.components().all(|part| matches!(part, std::path::Component::Normal(_)))
        || (cfg!(windows) && name.contains(':'))
    {
        return Err(invalid_path());
    }
    let io_error = |err: std::io::Error| ApiError::bad_request(err.to_string());
    let root = root.canonicalize().map_err(io_error)?;
    let parent =
        root.join(path.parent().ok_or_else(invalid_path)?).canonicalize().map_err(io_error)?;
    if !parent.starts_with(&root) || !parent.is_dir() {
        return Err(ApiError::bad_request("invalid workspace parent directory"));
    }
    let target = parent.join(name);
    let result = match kind {
        FileNodeKind::File => {
            std::fs::OpenOptions::new().write(true).create_new(true).open(target).map(drop)
        }
        FileNodeKind::Directory => std::fs::create_dir(target),
    };
    result.map_err(|err| {
        if err.kind() == std::io::ErrorKind::AlreadyExists {
            ApiError::conflict("path already exists")
        } else {
            io_error(err)
        }
    })
}

async fn file_move_v1<H: crate::Host>(
    Extension(tenant): Extension<TenantScope>,
    Json(body): Json<MoveFileRequest>,
) -> Result<Json<OperationAck>, ApiError> {
    let root_directory = resolve_file_root::<H>(
        &tenant,
        &body.project_id.0,
        body.worktree_id.as_ref().map(|id| id.0.as_str()),
    )
    .await?;
    tokio::task::spawn_blocking(move || {
        let root = PathBuf::from(root_directory)
            .canonicalize()
            .map_err(|err| ApiError::bad_request(err.to_string()))?;
        let from_full = resolve_workspace_path(&root, &body.from_path)?;
        let to_full = resolve_workspace_path(&root, &body.to_path)?;
        if !from_full.exists() {
            return Err(ApiError::bad_request(format!("file not found: {}", body.from_path)));
        }
        let from = resolve_move_path(&root, &from_full)?;
        let to = resolve_move_path(&root, &to_full)?;
        if from == root
            || to == root
            || from == to
            || from.starts_with(&to)
            || to.starts_with(&from)
        {
            return Err(ApiError::bad_request("invalid move: root, equivalent or ancestor paths"));
        }
        let source =
            std::fs::metadata(&from).map_err(|err| ApiError::bad_request(err.to_string()))?;
        if !source.is_file() && !source.is_dir() {
            return Err(ApiError::bad_request("unsupported move source"));
        }
        match std::fs::metadata(&to) {
            Ok(target) => {
                if !body.overwrite {
                    return Err(ApiError::bad_request(format!(
                        "path already exists: {}",
                        body.to_path
                    )));
                }
                if !source.is_file() || !target.is_file() {
                    return Err(ApiError::bad_request("only regular files support move overwrite"));
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if source.dev() == target.dev() && source.ino() == target.ino() {
                        return Err(ApiError::bad_request(
                            "source and target refer to the same file",
                        ));
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(ApiError::bad_request(err.to_string())),
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| ApiError::bad_request(err.to_string()))?;
        }
        std::fs::rename(&from, &to)
            .map_err(|err| ApiError::bad_request(format!("move rename failed: {err}")))
    })
    .await
    .map_err(|err| ApiError::internal(format!("file move task failed: {err}")))??;

    Ok(Json(OperationAck { ok: true, message: None }))
}

fn resolve_move_path(root: &Path, path: &Path) -> Result<PathBuf, ApiError> {
    let resolved = match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(ApiError::bad_request("moving through a symbolic link is unsupported"));
            }
            path.canonicalize().map_err(|err| ApiError::bad_request(err.to_string()))?
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let parent = path.parent().ok_or_else(|| ApiError::bad_request("invalid move path"))?;
            let name =
                path.file_name().ok_or_else(|| ApiError::bad_request("invalid move path"))?;
            let parent = resolve_move_path(root, parent)?;
            if parent.exists() && !parent.is_dir() {
                return Err(ApiError::bad_request("move parent is not a directory"));
            }
            parent.join(name)
        }
        Err(err) => return Err(ApiError::bad_request(err.to_string())),
    };
    if !resolved.starts_with(root) {
        return Err(ApiError::bad_request("path escapes workspace root"));
    }
    Ok(resolved)
}

async fn file_copy_v1<H: crate::Host>(
    Extension(tenant): Extension<TenantScope>,
    Json(body): Json<CopyFileRequest>,
) -> Result<Json<OperationAck>, ApiError> {
    let root_directory = resolve_file_root::<H>(
        &tenant,
        &body.project_id.0,
        body.worktree_id.as_ref().map(|id| id.0.as_str()),
    )
    .await?;
    let from_path = body.from_path.clone();
    let to_path = body.to_path.clone();
    let overwrite = body.overwrite;

    with_instance::<H, _>(root_directory, move || {
        Box::pin(async move {
            let root = PathBuf::from(instance::directory());
            tokio::task::spawn_blocking(move || {
                let from_full = resolve_workspace_path(&root, &from_path)?;
                let to_full = resolve_workspace_path(&root, &to_path)?;

                if !from_full.exists() {
                    return Err(ApiError::bad_request(format!("file not found: {}", from_path)));
                }
                if to_full.exists() && !overwrite {
                    return Err(ApiError::bad_request(format!("path already exists: {}", to_path)));
                }
                if to_full.exists() {
                    remove_existing_path(&to_full, true)?;
                }
                copy_path_recursive(&from_full, &to_full)?;
                Ok::<(), ApiError>(())
            })
            .await
            .map_err(|err| ApiError::internal(format!("file copy task failed: {err}")))?
        })
    })
    .await?;

    Ok(Json(OperationAck { ok: true, message: None }))
}

async fn file_delete_v1<H: crate::Host>(
    Extension(tenant): Extension<TenantScope>,
    Json(body): Json<DeleteFileRequest>,
) -> Result<Json<OperationAck>, ApiError> {
    let root_directory = resolve_file_root::<H>(
        &tenant,
        &body.project_id.0,
        body.worktree_id.as_ref().map(|id| id.0.as_str()),
    )
    .await?;
    let path = body.path.clone();
    let recursive = body.recursive;

    with_instance::<H, _>(root_directory, move || {
        Box::pin(async move {
            let root = PathBuf::from(instance::directory());
            tokio::task::spawn_blocking(move || {
                let full = resolve_workspace_path(&root, &path)?;
                remove_existing_path(&full, recursive)?;
                Ok::<(), ApiError>(())
            })
            .await
            .map_err(|err| ApiError::internal(format!("file delete task failed: {err}")))?
        })
    })
    .await?;

    Ok(Json(OperationAck { ok: true, message: None }))
}

fn resolve_directory_or_agent_root(
    query: &InstanceQuery,
    agent_key: Option<&str>,
    headers: &HeaderMap,
) -> String {
    if let Some(directory) = query.directory.as_deref()
        && !directory.trim().is_empty()
    {
        return resolve_directory(query, headers);
    }

    resolve_agent_workspace_root(agent_key).unwrap_or_else(|| resolve_directory(query, headers))
}

fn resolve_agent_workspace_root(agent_key: Option<&str>) -> Option<String> {
    session_instructions::agent_workspace_root(agent_key)
        .map(|path| path.to_string_lossy().into_owned())
}

fn contains_path(root: &Path, candidate: &Path) -> bool {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let candidate = if candidate.exists() {
        candidate.canonicalize().unwrap_or_else(|_| candidate.to_path_buf())
    } else {
        let mut missing_parts = Vec::new();
        let mut current = candidate;
        while !current.exists() {
            if let Some(name) = current.file_name() {
                missing_parts.push(name.to_os_string());
            }
            let Some(parent) = current.parent() else {
                break;
            };
            current = parent;
        }
        let mut base = current.canonicalize().unwrap_or_else(|_| current.to_path_buf());
        for part in missing_parts.iter().rev() {
            base.push(part);
        }
        base
    };
    candidate.starts_with(&root)
}

async fn resolve_file_root<H: crate::Host>(
    tenant: &TenantScope,
    project_id: &str,
    worktree_id: Option<&str>,
) -> Result<String, ApiError> {
    let scope = ProjectScope::new(tenant.clone(), project_id.into())
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let info = agent_project::visible_project(&scope)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .ok_or_else(|| ApiError::not_found("project not found"))?;
    let primary = if !info.worktree.trim().is_empty() {
        info.worktree.clone()
    } else {
        info.sandboxes
            .iter()
            .find(|path| !path.trim().is_empty())
            .cloned()
            .ok_or_else(|| ApiError::bad_request("project directory missing"))?
    };
    let Some(worktree_id) = worktree_id else {
        return Ok(primary);
    };
    let requested = decode_worktree_directory(worktree_id)?;
    let requested_path =
        std::fs::canonicalize(&requested).map_err(|_| ApiError::not_found("worktree not found"))?;
    if std::fs::canonicalize(&primary).is_ok_and(|path| path == requested_path) {
        return Ok(primary);
    }
    if matches!(info.vcs, Some(agent_project::Vcs::Git)) {
        let target = requested_path.into_os_string().into_string()
            .map_err(|_| ApiError::not_found("worktree not found"))?;
        let linked = with_instance::<H, _>(primary, move || {
            Box::pin(async move {
                worktree_core::registry::resolve_linked_directory(target)
                    .await
                    .map_err(|error| ApiError::bad_request(error.to_string()))
            })
        })
        .await?;
        if let Some(directory) = linked {
            return Ok(directory);
        }
    }
    Err(ApiError::not_found("worktree not found"))
}

fn decode_worktree_directory(worktree_id: &str) -> Result<String, ApiError> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(worktree_id)
        .map_err(|_| ApiError::not_found("worktree not found"))?;
    String::from_utf8(bytes).map_err(|_| ApiError::not_found("worktree not found"))
}

fn resolve_workspace_path(root: &PathBuf, path: &str) -> Result<PathBuf, ApiError> {
    let rel = normalize_rel_path(root, path).unwrap_or_else(|| path.to_string());
    let full = root.join(&rel);
    if !contains_path(root, &full) {
        return Err(ApiError::bad_request("path escapes workspace root"));
    }
    Ok(full)
}

fn remove_existing_path(path: &Path, recursive: bool) -> Result<(), ApiError> {
    if !path.exists() {
        return Err(ApiError::bad_request(format!("file not found: {}", path.display())));
    }

    let metadata =
        std::fs::symlink_metadata(path).map_err(|err| ApiError::bad_request(err.to_string()))?;
    if metadata.is_dir() {
        if !recursive {
            return Err(ApiError::bad_request(format!(
                "directory requires recursive delete: {}",
                path.display()
            )));
        }
        std::fs::remove_dir_all(path).map_err(|err| ApiError::bad_request(err.to_string()))?;
    } else {
        std::fs::remove_file(path).map_err(|err| ApiError::bad_request(err.to_string()))?;
    }
    Ok(())
}

fn copy_path_recursive(from: &Path, to: &Path) -> Result<(), ApiError> {
    let metadata =
        std::fs::symlink_metadata(from).map_err(|err| ApiError::bad_request(err.to_string()))?;

    if metadata.is_dir() {
        std::fs::create_dir_all(to).map_err(|err| ApiError::bad_request(err.to_string()))?;
        for entry in
            std::fs::read_dir(from).map_err(|err| ApiError::bad_request(err.to_string()))?
        {
            let entry = entry.map_err(|err| ApiError::bad_request(err.to_string()))?;
            let child_from = entry.path();
            let child_to = to.join(entry.file_name());
            copy_path_recursive(&child_from, &child_to)?;
        }
        return Ok(());
    }

    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|err| ApiError::bad_request(err.to_string()))?;
    }
    std::fs::copy(from, to).map_err(|err| ApiError::bad_request(err.to_string()))?;
    Ok(())
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod file_tests;

#[cfg(test)]
#[path = "file_import_tests.rs"]
mod file_import_tests;
