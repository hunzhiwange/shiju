use std::path::PathBuf;

use axum::http::HeaderMap;
use serde::Deserialize;

use gateway_types::ApiError;
use agent_project as project;
use agent_project::instance;

#[derive(Debug, Deserialize)]
pub struct InstanceQuery {
    pub directory: Option<String>,
}

pub fn resolve_directory(query: &InstanceQuery, headers: &HeaderMap) -> String {
    if let Some(d) = query.directory.as_deref()
        && !d.trim().is_empty() {
            return d.to_string();
        }
    if let Some(d) = headers.get("x-directory").and_then(|v| v.to_str().ok()).map(|s| s.to_string())
        && !d.trim().is_empty() {
            return d;
        }
    #[cfg(not(target_arch = "wasm32"))]
    {
        display_directory(std::env::current_dir())
    }
    #[cfg(target_arch = "wasm32")]
    {
        "/".to_string()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn display_directory(current_dir: std::io::Result<PathBuf>) -> String {
    current_dir.unwrap_or_else(|_| PathBuf::from(".")).to_string_lossy().to_string()
}

pub fn instance_init(bootstrap: fn(PathBuf) -> project::BoxFuture<()>) -> Box<dyn FnOnce() -> project::BoxFuture<()> + Send + 'static> {
    Box::new(move || {
        Box::pin(async move {
            let wt = instance::worktree();
            if !wt.trim().is_empty() {
                bootstrap(PathBuf::from(wt)).await;
            }
        })
    })
}

pub async fn with_instance<T>(
    directory: String,
    bootstrap: fn(PathBuf) -> project::BoxFuture<()>,
    f: impl FnOnce() -> project::BoxFuture<Result<T, ApiError>> + Send + 'static,
) -> Result<T, ApiError> {
    let provided =
        project::instance::provide(PathBuf::from(directory), Some(instance_init(bootstrap)), f).await;

    match provided {
        Ok(res) => res,
        Err(e) => Err(ApiError::bad_request(e.to_string())),
    }
}

pub async fn load_local_project(project_id: &str) -> Result<project::Info, ApiError> {
    gateway_task::task_pool::load_project(project_id).await
}

pub fn normalize_rel_path(root: &PathBuf, input: &str) -> Option<String> {
    if input.is_empty() || input == "/" || input == "." {
        return Some(String::new());
    }
    let p = PathBuf::from(input);
    if p.is_absolute() {
        if let Ok(stripped) = p.strip_prefix(root) {
            let rel = stripped.to_string_lossy().to_string().replace('\\', "/");
            return Some(rel);
        }
        return None;
    }
    Some(input.trim_start_matches('/').to_string())
}
