use super::{ApiError, resolve_file_root, resolve_workspace_path};
use axum::{Extension, Json};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::path::{Component, Path, PathBuf};
use vw_api_file::file::{FileExportFormat, FileExportRequest};
use vw_api_transport::TenantScope;

pub(super) async fn export<H: crate::Host>(
    Extension(tenant): Extension<TenantScope>,
    Json(body): Json<FileExportRequest>,
) -> Result<Json<String>, ApiError> {
    let root = resolve_file_root::<H>(
        &tenant,
        &body.project_id.0,
        body.worktree_id.as_ref().map(|id| id.0.as_str()),
    )
    .await?;
    tokio::task::spawn_blocking(move || {
        export_file(root.into(), &body.path, body.format, body.github_commit.as_deref()).map(Json)
    })
    .await
    .map_err(|_| ApiError::internal("file export failed"))?
}

fn export_file(
    root: PathBuf,
    path: &str,
    format: FileExportFormat,
    github_commit: Option<&str>,
) -> Result<String, ApiError> {
    if path.chars().any(char::is_control)
        || Path::new(path).components().any(|part| part == Component::ParentDir)
    {
        return Err(ApiError::bad_request("invalid file path"));
    }
    let file = resolve_workspace_path(&root, path)?;
    let relative =
        file.strip_prefix(&root).map_err(|_| ApiError::bad_request("invalid workspace path"))?;
    if format == FileExportFormat::GitHubUrl {
        return github_url(&root, relative, github_commit)
            .ok_or_else(|| ApiError::bad_request("no GitHub file at this commit"));
    }
    let metadata = file.metadata().map_err(super::file_import::io_error)?;
    if !metadata.is_file() {
        return Err(ApiError::bad_request("expected a regular file"));
    }
    if format == FileExportFormat::AbsolutePath {
        return Ok(file.to_string_lossy().into_owned());
    }
    if metadata.len() > gateway_types::MAX_BODY_SIZE as u64 {
        return Err(ApiError::bad_request("file exceeds export size limit"));
    }
    if format == FileExportFormat::Text {
        return agent_files::read_text(&root, &relative.to_string_lossy())
            .map_err(|error| ApiError::bad_request(error.to_string()));
    }
    let bytes = std::fs::read(file).map_err(super::file_import::io_error)?;
    Ok(STANDARD.encode(bytes))
}

// Use a tracked blob and a fixed HTTPS origin. Never return credentials or arbitrary remote URLs.
fn github_url(root: &Path, relative: &Path, revision: Option<&str>) -> Option<String> {
    let repo = git2::Repository::open(root).ok()?;
    let commit = match revision {
        None => repo.head().ok()?.peel_to_commit().ok()?,
        Some(sha) if sha.len() == 40 => repo.find_commit(git2::Oid::from_str(sha).ok()?).ok()?,
        Some(_) => return None,
    };
    let entry = commit.tree().ok()?.get_path(relative).ok()?;
    if entry.kind() != Some(git2::ObjectType::Blob) {
        return None;
    }
    let remote = repo.find_remote("origin").ok()?;
    let name = remote.url().ok()?;
    let slug = name
        .strip_prefix("git@github.com:")
        .or_else(|| name.strip_prefix("ssh://git@github.com/"))
        .or_else(|| name.strip_prefix("https://github.com/"))?
        .trim_end_matches('/');
    let slug = slug.strip_suffix(".git").unwrap_or(slug);
    let (owner, project) = slug.split_once('/')?;
    if [owner, project].iter().any(|part| {
        matches!(*part, "" | "." | "..")
            || !part.bytes().all(|ch| ch.is_ascii_alphanumeric() || b"._-".contains(&ch))
    }) {
        return None;
    }
    let mut url = url::Url::parse("https://github.com").ok()?;
    url.path_segments_mut().ok()?.extend([owner, project, "blob", &commit.id().to_string()]);
    for component in relative.iter() {
        url.path_segments_mut().ok()?.push(component.to_str()?);
    }
    Some(url.into())
}

#[cfg(test)]
#[path = "file_export_tests.rs"]
mod tests;
