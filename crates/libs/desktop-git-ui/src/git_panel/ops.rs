use super::utils::FileStatus;

#[cfg(not(target_arch = "wasm32"))]
pub fn git_repo_path(selected: Option<&str>, active: Option<&str>, project: Option<&str>) -> Option<String> {
    if let Some(dir) = selected {
        let dir = dir.trim();
        if !dir.is_empty() {
            let dir_path = std::path::Path::new(dir);
            if dir_path.exists() && git2::Repository::open(dir).is_ok() {
                return Some(dir.to_string());
            }
        }
        return None;
    }

    if let Some(active) = active {
        let dir = active.trim();
        if !dir.is_empty() {
            let dir_path = std::path::Path::new(dir);
            if dir_path.exists() && git2::Repository::open(dir).is_ok() {
                return Some(dir.to_string());
            }
        }
    }
    project.filter(|path| git2::Repository::open(path).is_ok()).map(str::to_owned)
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct DiffFileMeta {
    pub path: String,
    pub status: FileStatus,
    pub submodule_needs_commit: bool,
    pub old_oid: Option<git2::Oid>,
    pub old_size: u64,
    pub new_size: u64,
    pub new_exists: bool,
    pub insertions: usize,
    pub deletions: usize,
}

#[cfg(target_arch = "wasm32")]
#[derive(Debug, Clone)]
pub struct DiffFileMeta {
    pub path: String,
    pub status: FileStatus,
    pub submodule_needs_commit: bool,
    pub old_size: u64,
    pub new_size: u64,
    pub new_exists: bool,
    pub insertions: usize,
    pub deletions: usize,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn current_branch(path: &str) -> Option<String> {
    let repo = git2::Repository::open(path).ok()?;
    let head = repo.head().ok()?;
    let name = head.name().ok()?;
    let short = name.strip_prefix("refs/heads/").unwrap_or(name);
    if short == "HEAD" { None } else { Some(short.to_string()) }
}

#[cfg(target_arch = "wasm32")]
pub fn current_branch(_path: &str) -> Option<String> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub fn list_branches(path: &str) -> Result<Vec<String>, git2::Error> {
    let repo = git2::Repository::open(path)?;
    let mut names = Vec::new();
    let branches = repo.branches(Some(git2::BranchType::Local))?;
    for (branch, _) in branches.flatten() {
        if let Some(name) = branch.name()? {
            names.push(name.to_string());
        }
    }
    Ok(names)
}

#[cfg(target_arch = "wasm32")]
pub fn list_branches(_path: &str) -> Result<Vec<String>, String> {
    Ok(vec![])
}

#[cfg(not(target_arch = "wasm32"))]
pub fn checkout_branch(path: &str, branch: &str) -> Result<(), git2::Error> {
    let repo = git2::Repository::open(path)?;
    let refname = format!("refs/heads/{}", branch);
    let obj = repo.revparse_single(&refname)?;
    repo.checkout_tree(&obj, None)?;
    repo.set_head(&refname)?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn checkout_branch(_path: &str, _branch: &str) -> Result<(), String> {
    Err("Not supported on Web".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub fn get_diff_file_metas(path: Option<&str>) -> Vec<DiffFileMeta> {
    path.map(get_diff_file_metas_for_repo_path).unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_diff_file_metas_for_repo_path(path: &str) -> Vec<DiffFileMeta> {
    let Ok(repo) = git2::Repository::open(path) else {
        return vec![];
    };
    let Ok(head) = repo.head() else {
        return vec![];
    };
    let Ok(tree) = head.peel_to_tree() else {
        return vec![];
    };

    let mut opts = git2::DiffOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true);
    let Ok(diff) = repo.diff_tree_to_workdir_with_index(Some(&tree), Some(&mut opts)) else {
        return vec![];
    };

    let mut line_stats: std::collections::HashMap<String, (usize, usize)> =
        std::collections::HashMap::new();
    let _ = diff.foreach(
        &mut |_, _| true,
        None,
        None,
        Some(&mut |delta, _hunk, line| {
            let old_file = delta.old_file();
            let new_file = delta.new_file();
            if old_file.mode() == git2::FileMode::Commit || new_file.mode() == git2::FileMode::Commit
            {
                return true;
            }
            let path_str: String = new_file
                .path()
                .or_else(|| old_file.path())
                .and_then(|p| p.to_str())
                .unwrap_or("unknown")
                .to_string();
            let entry = line_stats.entry(path_str).or_insert((0, 0));
            match line.origin() {
                '+' => entry.0 += 1,
                '-' => entry.1 += 1,
                _ => {}
            }
            true
        }),
    );

    let mut results: Vec<DiffFileMeta> = Vec::new();

    for delta in diff.deltas() {
        let old_file = delta.old_file();
        let new_file = delta.new_file();

        let status = match delta.status() {
            git2::Delta::Modified => FileStatus::Modified,
            git2::Delta::Added => FileStatus::Added,
            git2::Delta::Deleted => FileStatus::Deleted,
            git2::Delta::Renamed => FileStatus::Renamed,
            git2::Delta::Untracked => FileStatus::Untracked,
            _ => FileStatus::Unknown,
        };

        let path_str: String = new_file
            .path()
            .or_else(|| old_file.path())
            .and_then(|p| p.to_str())
            .unwrap_or("unknown")
            .to_string();

        let old_is_submodule = old_file.mode() == git2::FileMode::Commit;
        let new_is_submodule = new_file.mode() == git2::FileMode::Commit;
        let is_submodule = old_is_submodule || new_is_submodule;
        let submodule_needs_commit = old_is_submodule
            && new_is_submodule
            && repo
                .find_submodule(&path_str)
                .ok()
                .and_then(|module| module.workdir_id())
                .unwrap_or_else(|| new_file.id())
                == old_file.id();

        let (old_oid, old_size) = if old_file.exists() {
            let oid = old_file.id();
            let size = repo.find_blob(oid).map(|b| b.size() as u64).unwrap_or(0);
            (Some(oid), size)
        } else {
            (None, 0)
        };

        let (new_exists, new_size) =
            if new_file.exists() { (true, new_file.size()) } else { (false, 0) };

        let (mut insertions, mut deletions) =
            line_stats.get(&path_str).copied().unwrap_or((0usize, 0usize));

        if !is_submodule
            && matches!(status, FileStatus::Added | FileStatus::Untracked)
            && insertions == 0
        {
            let full_path = std::path::Path::new(path).join(&path_str);
            let content = std::fs::read_to_string(full_path).unwrap_or_default();
            insertions = content.lines().count();
            deletions = 0;
        }

        if !is_submodule
            && matches!(status, FileStatus::Deleted)
            && deletions == 0
            && let Some(oid) = old_oid
        {
            let content = repo
                .find_blob(oid)
                .map(|b| String::from_utf8_lossy(b.content()).to_string())
                .unwrap_or_default();
            deletions = content.lines().count();
            insertions = 0;
        }

        results.push(DiffFileMeta {
            path: path_str,
            status,
            submodule_needs_commit,
            old_oid,
            old_size,
            new_size,
            new_exists,
            insertions,
            deletions,
        });
    }

    results
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_diff_content_for_repo_path(repo_path: &str, meta: &DiffFileMeta) -> (String, String) {
    let Ok(repo) = git2::Repository::open(repo_path) else {
        return (String::new(), String::new());
    };

    let old_content = if let Some(oid) = meta.old_oid {
        repo.find_blob(oid)
            .map(|b| String::from_utf8_lossy(b.content()).to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };

    let new_content = if meta.new_exists && !matches!(meta.status, FileStatus::Deleted) {
        let full_path = std::path::Path::new(repo_path).join(&meta.path);
        std::fs::read_to_string(full_path).unwrap_or_default()
    } else {
        String::new()
    };

    (old_content, new_content)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_changed_file_paths(repo_path: &str) -> Vec<String> {
    let Ok(repo) = git2::Repository::open(repo_path) else {
        return vec![];
    };
    let mut out: Vec<String> = Vec::new();

    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_unmodified(false)
        .exclude_submodules(true);

    let Ok(statuses) = repo.statuses(Some(&mut opts)) else {
        return vec![];
    };

    for entry in statuses.iter() {
        let status = entry.status();

        let is_changed = status.intersects(
            git2::Status::INDEX_NEW
                | git2::Status::INDEX_MODIFIED
                | git2::Status::INDEX_DELETED
                | git2::Status::INDEX_RENAMED
                | git2::Status::INDEX_TYPECHANGE
                | git2::Status::WT_NEW
                | git2::Status::WT_MODIFIED
                | git2::Status::WT_DELETED
                | git2::Status::WT_RENAMED
                | git2::Status::WT_TYPECHANGE,
        );
        if !is_changed {
            continue;
        }

        let Ok(path) = entry.path() else {
            continue;
        };

        if path.starts_with(".git/") {
            continue;
        }

        if path.split('/').any(|p| p == ".git" || p == "node_modules" || p == "target") {
            continue;
        }
        if path.ends_with("/.DS_Store") || path == ".DS_Store" {
            continue;
        }

        if !out.iter().any(|x| x == path) {
            out.push(path.to_string());
        }
    }

    out.sort();
    out
}

#[cfg(target_arch = "wasm32")]
#[allow(dead_code)]
pub fn get_diff_file_metas(_path: Option<&str>) -> Vec<DiffFileMeta> {
    vec![]
}

#[cfg(target_arch = "wasm32")]
#[allow(dead_code)]
pub fn load_diff_content_for_repo_path(_repo_path: &str, _meta: &DiffFileMeta) -> (String, String) {
    (String::new(), String::new())
}

#[cfg(target_arch = "wasm32")]
pub fn get_changed_file_paths(_repo_path: &str) -> Vec<String> {
    vec![]
}
