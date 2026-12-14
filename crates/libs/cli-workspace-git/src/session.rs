use shell_command::git_std_command;
use cli_interaction_model::GitWorkspaceStatus;
use std::fmt::Write;
use std::path::Path;

const CLI_VERSION: &str = product_version::VERSION;

pub fn build_project_info(worktree: &Path) -> String {
    let base = worktree.display().to_string();
    let branch = current_branch(worktree);

    let mut out = if let Some(branch) = branch { format!("{base}:{branch}") } else { base };

    let _ = write!(out, " • ShiJu {CLI_VERSION}");

    out
}

pub fn collect_modified_files(worktree: &Path) -> Vec<String> {
    collect_git_workspace_status(worktree).modified_files().to_vec()
}

pub fn collect_git_workspace_status(worktree: &Path) -> GitWorkspaceStatus {
    let output = git_std_command()
        .args(["-c", "core.quotepath=false", "status", "--porcelain", "--untracked-files=all"])
        .current_dir(worktree)
        .output();

    let Ok(out) = output else {
        return GitWorkspaceStatus::Unavailable;
    };

    if !out.status.success() {
        return GitWorkspaceStatus::Unavailable;
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut files = Vec::new();
    for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
        let Some(path) = parse_git_status_porcelain_path(line) else {
            return GitWorkspaceStatus::Unavailable;
        };
        files.push(path);
    }

    files.sort();
    if files.is_empty() {
        GitWorkspaceStatus::ReadyClean
    } else {
        GitWorkspaceStatus::ReadyDirty(files)
    }
}

pub(super) fn parse_git_status_porcelain_path(line: &str) -> Option<String> {
    let path = line.get(3..)?.trim();
    if path.is_empty() {
        return None;
    }

    Some(path.split_once(" -> ").map(|(_, renamed_path)| renamed_path).unwrap_or(path).to_string())
}

fn current_branch(worktree: &Path) -> Option<String> {
    let out = git_std_command()
        .current_dir(worktree)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;

    if !out.status.success() {
        return None;
    }

    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();

    if s.is_empty() { None } else { Some(s) }
}
