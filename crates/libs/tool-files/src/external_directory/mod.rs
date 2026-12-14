use agent_paths as global;
use agent_security::SecurityPolicy;
use crate::FileToolHost;
use agent_util::filesystem;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,

    Directory,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub bypass: bool,

    pub kind: Kind,
}

impl Default for Options {
    fn default() -> Self {
        Self { bypass: false, kind: Kind::File }
    }
}

pub fn resolve_full_path(security: &SecurityPolicy, target: &str) -> PathBuf {
    let target = target.trim();
    if Path::new(target).is_absolute() {
        PathBuf::from(target)
    } else {
        security.workspace_dir.join(target)
    }
}

pub fn normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;

    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(Path::new(std::path::MAIN_SEPARATOR_STR)),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(segment) => out.push(segment),
        }
    }
    out
}

fn within_allowed_basics(security: &SecurityPolicy, full: &Path) -> bool {
    if security.is_resolved_path_allowed(full) {
        return true;
    }

    let tool_output_dir = global::paths().data.join("tool-output");
    if filesystem::contains(&tool_output_dir, full) {
        return true;
    }

    false
}

pub async fn assert_external_directory<H: FileToolHost>(
    security: &SecurityPolicy,
    target: Option<&str>,
    options: Option<Options>,
) -> Result<(), String> {
    let Some(target) = target.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };

    let options = options.unwrap_or_default();

    if options.bypass {
        return Ok(());
    }

    let full = normalize_path(&resolve_full_path(security, target));

    if within_allowed_basics(security, &full) {
        return Ok(());
    }

    let skill_dirs = H::skill_directories().await;
    for dir in skill_dirs {
        let path = PathBuf::from(dir);
        if !path.as_os_str().is_empty() && filesystem::contains(&path, &full) {
            return Ok(());
        }
    }

    let checked_path = match options.kind {
        Kind::Directory => full,
        Kind::File => full.parent().unwrap_or(full.as_path()).to_path_buf(),
    };

    Err(security.resolved_path_violation_message(&checked_path))
}
