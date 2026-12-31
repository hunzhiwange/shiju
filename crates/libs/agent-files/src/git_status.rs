use super::{Info, Status};
use git2::{Delta, DiffFormat, DiffOptions, Repository, StatusOptions, StatusShow};
use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::Path;

const MAX_UNTRACKED_LINE_COUNT_BYTES: u64 = 2 * 1024 * 1024;
const BINARY_PROBE_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GitWorktreeSummary {
    pub current_branch: Option<String>,
    pub has_uncommitted_changes: bool,
}

pub fn git_worktree_summary(worktree: impl AsRef<Path>, check_changes: bool) -> GitWorktreeSummary {
    let worktree = worktree.as_ref();
    let repo = match Repository::open(worktree) {
        Ok(repo) => repo,
        Err(_) => {
            let current_branch =
                Repository::discover(worktree).ok().and_then(|repo| current_branch_in_repo(&repo));
            return GitWorktreeSummary { current_branch, has_uncommitted_changes: false };
        }
    };
    let current_branch = current_branch_in_repo(&repo);
    let has_uncommitted_changes = check_changes && has_git_changes_in_repo(&repo);
    GitWorktreeSummary { current_branch, has_uncommitted_changes }
}

pub fn status_git(worktree: impl AsRef<Path>) -> Vec<Info> {
    let worktree = worktree.as_ref();
    let Ok(repo) = Repository::open(worktree) else {
        return Vec::new();
    };

    let Some(head_tree) = repo.head().ok().and_then(|head| head.peel_to_tree().ok()) else {
        return untracked_only(&repo, worktree);
    };

    let mut opts = worktree_diff_options();
    opts.show_binary(true);

    let Ok(diff) = repo.diff_tree_to_workdir_with_index(Some(&head_tree), Some(&mut opts)) else {
        return Vec::new();
    };

    let mut line_counts = HashMap::<String, (i64, i64)>::new();
    let _ = diff.print(DiffFormat::Patch, |delta, _hunk, line| {
        if is_untracked_delta(delta.status()) {
            return true;
        }
        let Some(path) = delta_path(&delta) else {
            return true;
        };
        let entry = line_counts.entry(path).or_insert((0, 0));
        match line.origin() {
            '+' => entry.0 += 1,
            '-' => entry.1 += 1,
            _ => {}
        }
        true
    });

    let mut changed = Vec::new();
    for delta in diff.deltas() {
        let status = delta.status();
        let Some(path) = delta_path(&delta) else {
            continue;
        };
        match status {
            Delta::Untracked => {
                let full = worktree.join(&path);
                let lines = count_untracked_lines(&full);
                changed.push(Info { path, added: lines, removed: 0, status: Status::Added });
            }
            Delta::Deleted => {
                let (added, removed) = line_counts.get(&path).copied().unwrap_or((0, 0));
                changed.push(Info { path: path.clone(), added, removed, status: Status::Modified });
                changed.push(Info { path, added: 0, removed: 0, status: Status::Deleted });
            }
            Delta::Added | Delta::Modified | Delta::Renamed | Delta::Copied | Delta::Typechange => {
                let (added, removed) = line_counts.get(&path).copied().unwrap_or((0, 0));
                changed.push(Info { path, added, removed, status: Status::Modified });
            }
            _ => {}
        }
    }

    changed
}

pub fn has_git_changes(worktree: impl AsRef<Path>) -> bool {
    let Ok(repo) = Repository::open(worktree) else {
        return false;
    };
    has_git_changes_in_repo(&repo)
}

fn has_git_changes_in_repo(repo: &Repository) -> bool {
    let Some(head_tree) = repo.head().ok().and_then(|head| head.peel_to_tree().ok()) else {
        return repo.statuses(Some(&mut untracked_status_options())).is_ok_and(|statuses| {
            statuses.iter().any(|entry| is_new(entry.status()) && entry.path().is_ok())
        });
    };

    repo.diff_tree_to_workdir_with_index(Some(&head_tree), Some(&mut worktree_diff_options()))
        .is_ok_and(|diff| {
            diff.deltas().any(|delta| {
                matches!(
                    delta.status(),
                    Delta::Untracked
                        | Delta::Deleted
                        | Delta::Added
                        | Delta::Modified
                        | Delta::Renamed
                        | Delta::Copied
                        | Delta::Typechange
                ) && delta_path(&delta).is_some()
            })
        })
}

fn current_branch_in_repo(repo: &Repository) -> Option<String> {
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

fn count_untracked_lines(path: &Path) -> i64 {
    let Ok(file) = std::fs::File::open(path) else {
        return 0;
    };
    let Ok(metadata) = file.metadata() else {
        return 0;
    };
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_UNTRACKED_LINE_COUNT_BYTES
    {
        return 0;
    }

    let mut reader = BufReader::with_capacity(BINARY_PROBE_BYTES, file);
    let mut buf = [0_u8; BINARY_PROBE_BYTES];
    let mut total_bytes: u64 = 0;
    let mut newlines: i64 = 0;
    let mut last_byte: u8 = 0;

    loop {
        let Ok(read) = reader.read(&mut buf) else {
            return 0;
        };
        if read == 0 {
            break;
        }
        let chunk = &buf[..read];
        if total_bytes < BINARY_PROBE_BYTES as u64 {
            let probe_len = (BINARY_PROBE_BYTES as u64 - total_bytes).min(read as u64) as usize;
            if chunk[..probe_len].contains(&0) {
                return 0;
            }
        }
        total_bytes = total_bytes.saturating_add(read as u64);
        if total_bytes > MAX_UNTRACKED_LINE_COUNT_BYTES {
            return 0;
        }
        newlines += chunk.iter().filter(|&&byte| byte == b'\n').count() as i64;
        last_byte = chunk[read - 1];
    }

    if total_bytes == 0 {
        0
    } else if last_byte == b'\n' {
        newlines
    } else {
        newlines + 1
    }
}

fn worktree_diff_options() -> DiffOptions {
    let mut opts = DiffOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true);
    opts
}

fn untracked_status_options() -> StatusOptions {
    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .show(StatusShow::IndexAndWorkdir);
    opts
}

fn is_new(status: git2::Status) -> bool {
    status.intersects(git2::Status::WT_NEW | git2::Status::INDEX_NEW)
}

fn untracked_only(repo: &Repository, worktree: &Path) -> Vec<Info> {
    let Ok(statuses) = repo.statuses(Some(&mut untracked_status_options())) else {
        return Vec::new();
    };

    let mut changed = Vec::new();
    for entry in statuses.iter() {
        if !is_new(entry.status()) {
            continue;
        }
        let Ok(path) = entry.path() else {
            continue;
        };
        let full = worktree.join(path);
        let lines = count_untracked_lines(&full);
        changed.push(Info {
            path: path.to_string(),
            added: lines,
            removed: 0,
            status: Status::Added,
        });
    }
    changed
}

fn is_untracked_delta(status: Delta) -> bool {
    matches!(status, Delta::Untracked)
}

fn delta_path(delta: &git2::DiffDelta<'_>) -> Option<String> {
    delta
        .new_file()
        .path()
        .or_else(|| delta.old_file().path())
        .and_then(|value| value.to_str())
        .map(str::to_string)
        .filter(|value| !value.is_empty())
}
