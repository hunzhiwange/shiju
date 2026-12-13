pub mod common;
pub mod error;
pub mod id;

pub use common::*;
pub use error::*;
pub use id::*;

#[cfg(test)]
mod common_tests;
#[cfg(test)]
mod error_tests;
#[cfg(test)]
mod id_tests;

pub const LOCAL_PROJECT_ID: &str = "desktop-local";

pub const GIT_TIMEOUT_SECS: u64 = 5 * 60;

pub fn is_git_request(method: &str, path: &str) -> bool {
    if let Some(action) = path.strip_prefix("/v1/git/") {
        return method == "POST"
            && matches!(
                action,
                "resolve"
                    | "repository"
                    | "history/detail"
                    | "remote"
                    | "command"
                    | "commit"
                    | "merge"
            );
    }
    let Some((project, route)) = path.strip_prefix("/v1/projects/").and_then(|p| p.split_once('/'))
    else {
        return false;
    };
    if project.is_empty() {
        return false;
    }
    let mut parts = route.split('/');
    let resource = parts.next().unwrap_or_default();
    let Some(id) = parts.next() else {
        return matches!(
            (method, resource),
            ("GET", "worktrees" | "managed-worktrees" | "worktree-cleanup-proposal")
                | ("POST", "worktrees")
        );
    };
    let action = parts.next();
    !id.is_empty()
        && parts.next().is_none()
        && matches!(
            (method, resource, action),
            ("GET", "worktrees", None)
                | ("DELETE", "worktrees" | "git-worktrees" | "managed-worktrees", None)
                | ("POST", "worktrees", Some("reset"))
                | (
                    "POST",
                    "managed-worktrees",
                    Some("deletion-preflight" | "retry-initialization" | "record-use")
                )
        )
}

pub fn local_settings_project(project: Option<&str>) -> &str {
    project.filter(|id| !id.trim().is_empty()).unwrap_or(LOCAL_PROJECT_ID)
}

pub const LOCAL_HOST_ID: &str = "desktop-local";

pub fn local_project_id() -> ProjectId {
    LOCAL_PROJECT_ID.into()
}

pub fn local_host_id() -> String {
    LOCAL_HOST_ID.into()
}
