use git2::Repository;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredRepository {
    pub workdir: PathBuf,
    pub common_dir: PathBuf,
    pub common_root: PathBuf,
}

pub fn discover(path: &Path) -> Option<DiscoveredRepository> {
    let repo = Repository::discover(path).ok()?;
    let workdir = repo.workdir()?.to_path_buf();
    let workdir = canonicalize(&workdir);
    let common_dir = canonicalize(repo.commondir());
    let common_root = if repo.is_worktree() {
        Repository::open(&common_dir)
            .ok()
            .and_then(|primary| primary.workdir().map(canonicalize))
            .or_else(|| common_dir.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| workdir.clone())
    } else {
        workdir.clone()
    };
    Some(DiscoveredRepository { workdir, common_dir, common_root })
}

pub fn current_branch(path: &Path) -> Option<String> {
    let repo = Repository::discover(path).ok()?;
    match repo.head() {
        Ok(head) => {
            if head.is_branch() {
                head.shorthand().ok().map(str::to_string).filter(|name| !name.is_empty())
            } else {
                Some("HEAD".to_string())
            }
        }
        Err(_) => repo.find_reference("HEAD").ok().and_then(|reference| {
            reference
                .symbolic_target()
                .ok()
                .flatten()
                .and_then(|target| target.strip_prefix("refs/heads/"))
                .map(str::to_string)
                .filter(|name| !name.is_empty())
        }),
    }
}

fn canonicalize(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
#[path = "git_repository_tests.rs"]
mod git_repository_tests;
