use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

pub fn session_scope_key(scope: &str) -> String {
    if !scope.is_empty()
        && scope.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    {
        return scope.to_string();
    }
    let mut hasher = DefaultHasher::new();
    scope.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

pub fn sessions_dir_for_scope(data_dir: &Path, scope: Option<&str>) -> Option<PathBuf> {
    let base = data_dir.join("storage").join("session");
    Some(match scope {
        Some(scope) => base.join("scoped").join(session_scope_key(scope)),
        None => base,
    })
}

#[cfg(target_arch = "wasm32")]
pub fn session_file_path(data_dir: &Path, id: &str, scope: Option<&str>) -> Option<PathBuf> {
    Some(sessions_dir_for_scope(data_dir, scope)?.join(format!("session-{id}.json")))
}

pub fn session_step_snapshot_file_path(
    data_dir: &Path,
    session_id: &str,
    step_index: u32,
    kind: &str,
    scope: Option<&str>,
) -> Option<PathBuf> {
    Some(
        sessions_dir_for_scope(data_dir, scope)?
            .join("snapshots")
            .join(format!("session-{session_id}-step-{step_index}-{kind}.json")),
    )
}

pub fn session_step_llm_raw_file_path(
    data_dir: &Path,
    session_id: &str,
    step_index: u32,
    scope: Option<&str>,
) -> Option<PathBuf> {
    session_step_llm_raw_file_path_scoped(data_dir, session_id, step_index, scope)
}

pub fn session_step_llm_raw_file_path_scoped(
    data_dir: &Path,
    session_id: &str,
    step_index: u32,
    scope: Option<&str>,
) -> Option<PathBuf> {
    Some(
        sessions_dir_for_scope(data_dir, scope)?
            .join("snapshots")
            .join(format!("session-{session_id}-step-{step_index}-llm_raw.json")),
    )
}

#[cfg(test)]
#[path = "path_tests.rs"]
mod path_tests;
