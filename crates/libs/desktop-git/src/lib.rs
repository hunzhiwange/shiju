pub const DIFF_CONTEXT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
}
#[cfg(not(target_arch = "wasm32"))]
use similar::TextDiff;

#[cfg(not(target_arch = "wasm32"))]
pub fn git_stage_file(repo_path: &str, file: &str, shell: Shell) -> Result<(), String> {
    fn sh_quote(s: &str) -> String {
        let escaped = s.replace("'", "'\"'\"'");
        format!("'{}'", escaped)
    }
    let cmd = format!("git add -A -- {}", sh_quote(file));
    let _ = run_shell_command(Some(repo_path.to_string()), cmd, shell);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_commit(repo_path: &str, message: &str, shell: Shell) -> Result<(), String> {
    let _ = shell;
    git_commit_internal(repo_path, message, None)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_commit_with_body(
    repo_path: &str,
    summary: &str,
    body: &str,
    shell: Shell,
) -> Result<(), String> {
    let _ = shell;
    git_commit_internal(repo_path, summary, Some(body))
}

#[cfg(not(target_arch = "wasm32"))]
fn git_commit_internal(repo_path: &str, summary: &str, body: Option<&str>) -> Result<(), String> {
    let repo = git2::Repository::open(repo_path).map_err(|e| e.message().to_string())?;
    let mut index = repo.index().map_err(|e| e.message().to_string())?;
    let tree_id = index.write_tree().map_err(|e| e.message().to_string())?;
    let tree = repo.find_tree(tree_id).map_err(|e| e.message().to_string())?;
    let signature = repo
        .signature()
        .or_else(|_| git2::Signature::now("Vibe Window", "vibe@example.test"))
        .map_err(|e| e.message().to_string())?;
    let parents = if let Ok(head) = repo.head() {
        vec![head.peel_to_commit().map_err(|e| e.message().to_string())?]
    } else {
        Vec::new()
    };
    let parent_refs: Vec<&git2::Commit<'_>> = parents.iter().collect();
    let message = match body {
        Some(body) if !body.is_empty() => format!("{summary}\n\n{body}"),
        _ => summary.to_string(),
    };

    repo.commit(Some("HEAD"), &signature, &signature, &message, &tree, &parent_refs)
        .map_err(|e| e.message().to_string())?;
    index.write().map_err(|e| e.message().to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_log(repo_path: &str, n: usize) -> Vec<(String, String)> {
    let cmd = format!("git log --pretty=format:'%H|%s' -n {}", n);
    let out = run_shell_command(Some(repo_path.to_string()), cmd, Shell::Bash);
    out.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(2, '|');
            let id = parts.next()?.to_string();
            let subject = parts.next()?.to_string();
            Some((id, subject))
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_discard_file(repo_path: &str, file: &str) -> Result<(), String> {
    let repo = git2::Repository::open(repo_path).map_err(|e| e.message().to_string())?;

    let status =
        repo.status_file(std::path::Path::new(file)).map_err(|e| e.message().to_string())?;

    if status.contains(git2::Status::WT_NEW) || status.contains(git2::Status::INDEX_NEW) {
        let full_path = std::path::Path::new(repo_path).join(file);
        if full_path.exists() {
            std::fs::remove_file(full_path).map_err(|e| e.to_string())?;
        }
        if status.contains(git2::Status::INDEX_NEW) {
            let mut index = repo.index().map_err(|e| e.message().to_string())?;
            index.remove_path(std::path::Path::new(file)).map_err(|e| e.message().to_string())?;
            index.write().map_err(|e| e.message().to_string())?;
        }
        return Ok(());
    }

    let head = repo.head().map_err(|e| e.message().to_string())?;
    let tree = head.peel_to_tree().map_err(|e| e.message().to_string())?;
    let mut cb = git2::build::CheckoutBuilder::new();
    cb.force().path(file);
    repo.checkout_tree(tree.as_object(), Some(&mut cb)).map_err(|e| e.message().to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_diff_for_file(repo_path: &str, file: &str) -> Option<String> {
    let repo = git2::Repository::open(repo_path).ok()?;
    let head = repo.head().ok()?;
    let tree = head.peel_to_tree().ok()?;
    let mut opts = git2::DiffOptions::new();
    opts.include_untracked(true);
    let diff = repo.diff_tree_to_workdir_with_index(Some(&tree), Some(&mut opts)).ok()?;
    let mut out = String::new();
    let _ = diff.print(git2::DiffFormat::Patch, |delta, _hunk, line| {
        let path = delta
            .new_file()
            .path()
            .or_else(|| delta.old_file().path())
            .and_then(|p| p.to_str())
            .unwrap_or("");
        if path == file
            && let Ok(s) = std::str::from_utf8(line.content())
        {
            match line.origin() {
                '+' | '-' | ' ' => out.push(line.origin()),
                _ => {}
            }
            out.push_str(s);
        }
        true
    });
    if !out.is_empty() {
        return Some(out);
    }

    let (old_content, new_content) = get_file_content_pair(repo_path, file)?;
    if old_content == new_content {
        return None;
    }

    let diff = TextDiff::from_lines(&old_content, &new_content);
    let mut patch = String::new();
    patch.push_str(&format!("diff --git a/{} b/{}\n", file, file));

    let is_new_file = old_content.is_empty() && !new_content.is_empty();
    let is_deleted_file = !old_content.is_empty() && new_content.is_empty();

    if is_new_file {
        patch.push_str("new file mode 100644\n");
        patch.push_str("index 0000000..0000000\n");
        patch.push_str("--- /dev/null\n");
        patch.push_str(&format!("+++ b/{}\n", file));
    } else if is_deleted_file {
        patch.push_str("deleted file mode 100644\n");
        patch.push_str("index 0000000..0000000\n");
        patch.push_str(&format!("--- a/{}\n", file));
        patch.push_str("+++ /dev/null\n");
    } else {
        patch.push_str("index 0000000..0000000 100644\n");
        patch.push_str(&format!("--- a/{}\n", file));
        patch.push_str(&format!("+++ b/{}\n", file));
    }

    for hunk in diff.unified_diff().context_radius(DIFF_CONTEXT).iter_hunks() {
        patch.push_str(&hunk.to_string());
    }

    Some(patch)
}

#[cfg(not(target_arch = "wasm32"))]
fn get_file_content_pair(repo_path: &str, file_path: &str) -> Option<(String, String)> {
    let repo = git2::Repository::open(repo_path).ok()?;
    let head = repo.head().ok()?;
    let tree = head.peel_to_tree().ok()?;

    let old_content = if let Ok(entry) = tree.get_path(std::path::Path::new(file_path)) {
        let obj = entry.to_object(&repo).ok()?;
        let blob = obj.as_blob()?;
        String::from_utf8_lossy(blob.content()).to_string()
    } else {
        String::new()
    };

    let full_path = std::path::Path::new(repo_path).join(file_path);
    let new_content = std::fs::read_to_string(full_path).unwrap_or_default();

    Some((old_content, new_content))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_discard_hunk(
    repo_path: &str,
    file: &str,
    idx: usize,
    shell: Shell,
) -> Result<(), String> {
    let _ = shell;
    let (old_content, new_content) = get_file_content_pair(repo_path, file)
        .ok_or_else(|| "Failed to read file content".to_string())?;
    let old_lines: Vec<&str> = old_content.lines().collect();
    let new_lines: Vec<&str> = new_content.lines().collect();

    let diff = TextDiff::from_lines(&old_content, &new_content);
    let groups = diff.grouped_ops(DIFF_CONTEXT);

    if idx >= groups.len() {
        return Err("bad hunk index".to_string());
    }

    let mut restored_lines: Vec<String> =
        new_lines.iter().map(|line| (*line).to_string()).collect();
    let mut offset: isize = 0;
    for op in groups[idx].clone() {
        match op {
            similar::DiffOp::Equal { .. } => {}
            similar::DiffOp::Delete { old_index, old_len, new_index } => {
                let start = (new_index as isize + offset) as usize;
                let restored = old_lines[old_index..old_index + old_len]
                    .iter()
                    .map(|line| (*line).to_string());
                restored_lines.splice(start..start, restored);
                offset += old_len as isize;
            }
            similar::DiffOp::Insert { new_index, new_len, .. } => {
                let start = (new_index as isize + offset) as usize;
                restored_lines.drain(start..start + new_len);
                offset -= new_len as isize;
            }
            similar::DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                let start = (new_index as isize + offset) as usize;
                let restored = old_lines[old_index..old_index + old_len]
                    .iter()
                    .map(|line| (*line).to_string());
                restored_lines.splice(start..start + new_len, restored);
                offset += old_len as isize - new_len as isize;
            }
        }
    }

    let full_path = std::path::Path::new(repo_path).join(file);
    if restored_lines.is_empty() && old_content.is_empty() {
        if full_path.exists() {
            std::fs::remove_file(&full_path).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }

    if let Some(parent) = full_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut restored_content = restored_lines.join("\n");
    if old_content.ends_with('\n') {
        restored_content.push('\n');
    }
    std::fs::write(full_path, restored_content).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_stage_hunk(repo_path: &str, file: &str, idx: usize, shell: Shell) -> Result<(), String> {
    let _ = shell;
    let (old_content, new_content) = get_file_content_pair(repo_path, file)
        .ok_or_else(|| "Failed to read file content".to_string())?;
    let old_lines: Vec<&str> = old_content.lines().collect();
    let new_lines: Vec<&str> = new_content.lines().collect();

    let diff = TextDiff::from_lines(&old_content, &new_content);
    let groups = diff.grouped_ops(DIFF_CONTEXT);

    if idx >= groups.len() {
        return Err("bad hunk index".to_string());
    }

    let mut staged_lines: Vec<String> = old_lines.iter().map(|line| (*line).to_string()).collect();
    let mut offset: isize = 0;
    for op in groups[idx].clone() {
        match op {
            similar::DiffOp::Equal { .. } => {}
            similar::DiffOp::Delete { old_index, old_len, .. } => {
                let start = (old_index as isize + offset) as usize;
                staged_lines.drain(start..start + old_len);
                offset -= old_len as isize;
            }
            similar::DiffOp::Insert { old_index, new_index, new_len } => {
                let start = (old_index as isize + offset) as usize;
                let inserted = new_lines[new_index..new_index + new_len]
                    .iter()
                    .map(|line| (*line).to_string());
                staged_lines.splice(start..start, inserted);
                offset += new_len as isize;
            }
            similar::DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                let start = (old_index as isize + offset) as usize;
                let inserted = new_lines[new_index..new_index + new_len]
                    .iter()
                    .map(|line| (*line).to_string());
                staged_lines.splice(start..start + old_len, inserted);
                offset += new_len as isize - old_len as isize;
            }
        }
    }

    write_index_content(repo_path, file, lines_to_content(staged_lines, &new_content))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_stage_line_insert(
    repo_path: &str,
    file_path: &str,
    new_idx: usize,
    shell: Shell,
) -> Result<(), String> {
    let _ = shell;
    let (old_content, new_content) = get_file_content_pair(repo_path, file_path)
        .ok_or_else(|| "Failed to read file".to_string())?;
    let old_lines: Vec<&str> = old_content.lines().collect();
    let new_lines: Vec<&str> = new_content.lines().collect();

    let diff = TextDiff::from_lines(&old_content, &new_content);

    let mut last_old_end = 0usize;
    let mut target_old_pos = None::<usize>;

    for group in diff.grouped_ops(DIFF_CONTEXT) {
        for op in group {
            match op {
                similar::DiffOp::Equal { old_index, new_index, len } => {
                    last_old_end = last_old_end.max(old_index + len);
                    if new_index <= new_idx && new_idx < new_index + len {
                        target_old_pos = Some(old_index + (new_idx - new_index));
                    }
                }
                similar::DiffOp::Delete { old_index, old_len, .. } => {
                    last_old_end = last_old_end.max(old_index + old_len);
                }
                similar::DiffOp::Insert { new_index, new_len, .. } => {
                    if new_index <= new_idx && new_idx < new_index + new_len {
                        target_old_pos = Some(last_old_end);
                    }
                }
                similar::DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                    last_old_end = last_old_end.max(old_index + old_len);
                    if new_index <= new_idx && new_idx < new_index + new_len {
                        target_old_pos = Some(old_index);
                    }
                }
            }
        }
    }

    let old_pos = target_old_pos.ok_or_else(|| "Cannot locate insertion anchor".to_string())?;

    let mut staged_lines: Vec<String> = old_lines.iter().map(|line| (*line).to_string()).collect();
    staged_lines.insert(old_pos, new_lines.get(new_idx).copied().unwrap_or("").to_string());
    write_index_content(repo_path, file_path, lines_to_content(staged_lines, &new_content))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_stage_line_delete(
    repo_path: &str,
    file_path: &str,
    old_idx: usize,
    shell: Shell,
) -> Result<(), String> {
    let _ = shell;
    let (old_content, new_content) = get_file_content_pair(repo_path, file_path)
        .ok_or_else(|| "Failed to read file".to_string())?;
    let old_lines: Vec<&str> = old_content.lines().collect();
    let _new_lines: Vec<&str> = new_content.lines().collect();

    if old_idx >= old_lines.len() {
        return Err("Old line index out of bounds".to_string());
    }

    let diff = TextDiff::from_lines(&old_content, &new_content);

    let mut last_new_end = 0usize;
    let mut target_new_pos = None::<usize>;

    for group in diff.grouped_ops(DIFF_CONTEXT) {
        for op in group {
            match op {
                similar::DiffOp::Equal { old_index, new_index, len } => {
                    if old_index <= old_idx && old_idx < old_index + len {
                        target_new_pos = Some(new_index + (old_idx - old_index));
                    }
                    last_new_end = last_new_end.max(new_index + len);
                }
                similar::DiffOp::Delete { old_index, old_len, new_index } => {
                    if old_index <= old_idx && old_idx < old_index + old_len {
                        target_new_pos = Some(new_index);
                    }
                    last_new_end = last_new_end.max(new_index);
                }
                similar::DiffOp::Insert { new_index, new_len, .. } => {
                    last_new_end = last_new_end.max(new_index + new_len);
                }
                similar::DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                    if old_index <= old_idx && old_idx < old_index + old_len {
                        target_new_pos = Some(new_index);
                    }
                    last_new_end = last_new_end.max(new_index + new_len);
                }
            }
        }
    }

    let _ = target_new_pos.unwrap_or(last_new_end);
    let mut staged_lines: Vec<String> = old_lines.iter().map(|line| (*line).to_string()).collect();
    staged_lines.remove(old_idx);
    write_index_content(repo_path, file_path, lines_to_content(staged_lines, &new_content))
}

#[cfg(not(target_arch = "wasm32"))]
fn lines_to_content(lines: Vec<String>, reference: &str) -> String {
    let mut content = lines.join("\n");
    if reference.ends_with('\n') && !content.is_empty() {
        content.push('\n');
    }
    content
}

#[cfg(not(target_arch = "wasm32"))]
fn write_index_content(repo_path: &str, file_path: &str, content: String) -> Result<(), String> {
    let repo = git2::Repository::open(repo_path).map_err(|e| e.message().to_string())?;
    let oid = repo.blob(content.as_bytes()).map_err(|e| e.message().to_string())?;
    let mut index = repo.index().map_err(|e| e.message().to_string())?;
    let path = std::path::Path::new(file_path);
    let entry = index.get_path(path, 0).ok_or_else(|| "index entry not found".to_string())?;
    let mode = format!("{:o}", entry.mode);
    let status = std::process::Command::new("git")
        .arg("update-index")
        .arg("--cacheinfo")
        .arg(mode)
        .arg(oid.to_string())
        .arg(file_path)
        .current_dir(repo_path)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        index.read(true).map_err(|e| e.message().to_string())?;
        return index.write().map_err(|e| e.message().to_string());
    }
    Err(format!("git update-index failed with status {status}"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_revert_line_delete(
    repo_path: &str,
    file_path: &str,
    line_idx: usize,
) -> Result<(), String> {
    let full_path = std::path::Path::new(repo_path).join(file_path);
    let content = std::fs::read_to_string(&full_path).map_err(|e| e.to_string())?;
    let mut lines: Vec<&str> = content.lines().collect();

    if line_idx >= lines.len() {
        return Err("Line index out of bounds".to_string());
    }

    lines.remove(line_idx);

    let mut final_content = lines.join("\n");
    if !final_content.is_empty() {
        final_content.push('\n');
    }

    std::fs::write(&full_path, final_content).map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn git_revert_line_restore(
    repo_path: &str,
    file_path: &str,
    insert_idx: usize,
    old_line_idx: usize,
) -> Result<(), String> {
    let (old_content, _) = get_file_content_pair(repo_path, file_path)
        .ok_or_else(|| "Failed to read file".to_string())?;
    let old_lines: Vec<&str> = old_content.lines().collect();

    if old_line_idx >= old_lines.len() {
        return Err("Old line index out of bounds".to_string());
    }
    let line_to_restore = old_lines[old_line_idx];

    let full_path = std::path::Path::new(repo_path).join(file_path);
    let content = std::fs::read_to_string(&full_path).map_err(|e| e.to_string())?;
    let mut lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();

    if insert_idx > lines.len() {
        lines.push(line_to_restore.to_string());
    } else {
        lines.insert(insert_idx, line_to_restore.to_string());
    }

    let mut final_content = lines.join("\n");
    if !final_content.is_empty() {
        final_content.push('\n');
    }

    std::fs::write(&full_path, final_content).map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn run_shell_command(
    cwd: Option<String>,
    cmd: String,
    #[cfg_attr(windows, allow(unused_variables))] shell: Shell,
) -> String {
    #[cfg(windows)]
    let mut command = std::process::Command::new("cmd");
    #[cfg(windows)]
    {
        command.arg("/C").arg(cmd.clone());
    }
    #[cfg(not(windows))]
    let mut command = std::process::Command::new(match shell {
        Shell::Bash => "bash",
        Shell::Zsh => "zsh",
    });
    #[cfg(not(windows))]
    {
        command.arg("-lc").arg(cmd);
    }
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    match command.output() {
        Ok(out) => {
            let mut s = String::new();
            s.push_str(&String::from_utf8_lossy(&out.stdout));
            s.push_str(&String::from_utf8_lossy(&out.stderr));
            s.replace("\r\n", "\n").replace('\r', "\n")
        }
        Err(e) => format!("执行失败: {}\n", e),
    }
}

#[cfg(target_arch = "wasm32")]
pub fn git_discard_file(_repo_path: &str, _file: &str) -> Result<(), String> {
    Err("Not supported on Web".to_string())
}

#[cfg(target_arch = "wasm32")]
pub fn git_diff_for_file(_repo_path: &str, _file: &str) -> Option<String> {
    None
}

#[cfg(target_arch = "wasm32")]
pub fn git_discard_hunk(
    _repo_path: &str,
    _file: &str,
    _idx: usize,
    _shell: Shell,
) -> Result<(), String> {
    Err("Not supported on Web".to_string())
}

#[cfg(target_arch = "wasm32")]
pub fn git_revert_line_delete(
    _repo_path: &str,
    _file_path: &str,
    _line_idx: usize,
) -> Result<(), String> {
    Err("Not supported on Web".to_string())
}

#[cfg(target_arch = "wasm32")]
pub fn git_revert_line_restore(
    _repo_path: &str,
    _file_path: &str,
    _insert_idx: usize,
    _old_line_idx: usize,
) -> Result<(), String> {
    Err("Not supported on Web".to_string())
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod git_tests;
