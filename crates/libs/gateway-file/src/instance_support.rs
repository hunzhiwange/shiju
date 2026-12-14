use std::path::PathBuf;

use axum::http::HeaderMap;
use serde::Deserialize;

use gateway_types::ApiError;
use agent_project as project;
use agent_project::instance;

#[derive(Debug, Deserialize)]
pub(crate) struct InstanceQuery {
    pub(crate) directory: Option<String>,
}

pub(crate) fn resolve_directory(query: &InstanceQuery, headers: &HeaderMap) -> String {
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
fn display_directory(current_dir: std::io::Result<PathBuf>) -> String {
    current_dir.unwrap_or_else(|_| PathBuf::from(".")).to_string_lossy().to_string()
}

fn instance_init<H: Host>() -> Box<dyn FnOnce() -> project::BoxFuture<()> + Send + 'static> {
    Box::new(|| {
        Box::pin(async move {
            let wt = instance::worktree();
            if !wt.trim().is_empty() {
                H::bootstrap(PathBuf::from(wt)).await;
            }
        })
    })
}

pub(crate) async fn with_instance<H: Host, T>(
    directory: String,
    f: impl FnOnce() -> project::BoxFuture<Result<T, ApiError>> + Send + 'static,
) -> Result<T, ApiError> {
    let provided =
        project::instance::provide(PathBuf::from(directory), Some(instance_init::<H>()), f).await;

    match provided {
        Ok(res) => res,
        Err(e) => Err(ApiError::bad_request(e.to_string())),
    }
}

pub(crate) fn normalize_rel_path(root: &PathBuf, input: &str) -> Option<String> {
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

pub trait Host: Send + Sync + 'static {
    fn bootstrap(worktree: PathBuf) -> agent_project::BoxFuture<()>;
}

pub(crate) async fn not_implemented() -> Result<axum::Json<serde_json::Value>, ApiError> {
    Err(ApiError { status: axum::http::StatusCode::NOT_IMPLEMENTED, message: "not implemented".to_string() })
}
