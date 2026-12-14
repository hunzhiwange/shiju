use crate::ignore;
use regex::Regex;
use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[cfg(test)]
#[path = "ripgrep_tests.rs"]
mod ripgrep_tests;

#[derive(Debug, Clone)]
pub struct FilesInput {
    pub cwd: PathBuf,
    pub glob: Option<Vec<String>>,
    pub hidden: Option<bool>,
    pub follow: Option<bool>,
    pub max_depth: Option<usize>,
}

fn is_hidden_path(rel: &str) -> bool {
    rel.split('/').any(|p| p.starts_with('.') && p.len() > 1)
}

fn match_globs(globs: &[glob::Pattern], rel: &str) -> bool {
    globs.iter().any(|g| g.matches(rel))
}

pub fn files(input: FilesInput) -> Result<Vec<String>, std::io::Error> {
    Ok(sorted_paths(walk_files(input, None, &|| false)))
}

fn sorted_paths(paths: impl Iterator<Item = String>) -> Vec<String> {
    let mut paths = paths.collect::<Vec<_>>();
    paths.sort();
    paths.dedup();
    paths
}

fn walk_files<'a>(
    input: FilesInput,
    scope: Option<&'a Path>,
    cancelled: &'a impl Fn() -> bool,
) -> impl Iterator<Item = String> + 'a {
    let include_hidden = input.hidden.unwrap_or(true);
    let follow = input.follow.unwrap_or(false);

    let globs = input
        .glob
        .unwrap_or_default()
        .into_iter()
        .filter_map(|g| glob::Pattern::new(&g).ok())
        .collect::<Vec<_>>();

    let mut walker = WalkDir::new(&input.cwd).follow_links(follow);
    if let Some(depth) = input.max_depth {
        walker = walker.max_depth(depth);
    }

    #[cfg(not(target_arch = "wasm32"))]
    let git_ignore = scope.and_then(|_| crate::fs_ops::git_ignore_for_directory(&input.cwd));
    let cwd = input.cwd;
    let mut entries = walker.into_iter();
    std::iter::from_fn(move || {
        while !cancelled() {
            let Ok(entry) = entries.next()? else {
                continue;
            };
            let path = entry.path().strip_prefix(&cwd).unwrap_or(entry.path());
            let relative = path.to_string_lossy().replace('\\', "/");
            let path = Path::new(&relative);
            let is_dir = entry.file_type().is_dir();
            let in_scope = scope.is_none_or(|scope| path.starts_with(scope));
            let on_scope_path =
                in_scope || (is_dir && scope.is_some_and(|scope| scope.starts_with(path)));

            let ignored = !on_scope_path
                || (!include_hidden && is_hidden_path(&relative))
                || if is_dir {
                    ignore::matches(&format!("{relative}/"), None, None)
                } else {
                    ignore::matches(&relative, None, None)
                };
            #[cfg(not(target_arch = "wasm32"))]
            let ignored = ignored
                || (!relative.is_empty()
                    && git_ignore.as_ref().is_some_and(|ignore| ignore(path.as_os_str(), is_dir)));

            if is_dir && ignored {
                entries.skip_current_dir();
            }
            if !ignored
                && in_scope
                && entry.file_type().is_file()
                && (globs.is_empty() || match_globs(&globs, &relative))
            {
                return Some(relative);
            }
        }
        None
    })
}

pub fn tree(cwd: impl AsRef<Path>, limit: Option<usize>) -> Result<String, std::io::Error> {
    let cwd = cwd.as_ref().to_path_buf();
    let files = files(FilesInput {
        cwd: cwd.clone(),
        glob: None,
        hidden: Some(true),
        follow: Some(false),
        max_depth: None,
    })?;

    let mut dirs: BTreeMap<String, BTreeMap<String, ()>> = BTreeMap::new();
    for file in files {
        if file.contains(".vibewindow") {
            continue;
        }
        let parts = file.split('/').collect::<Vec<_>>();
        if parts.len() < 2 {
            continue;
        }
        let mut cur = String::new();
        let end = parts.len().saturating_sub(1);
        for part in parts.into_iter().take(end) {
            if !cur.is_empty() {
                cur.push('/');
            }
            cur.push_str(part);
            dirs.entry(cur.clone()).or_default();
        }
    }

    let total = dirs.len();
    let limit = limit.unwrap_or(total);

    let mut lines = Vec::new();
    let mut used = 0usize;
    for p in dirs.keys() {
        if used >= limit {
            break;
        }
        lines.push(p.clone());
        used += 1;
    }
    if total > used {
        lines.push(format!("[{} truncated]", total - used));
    }
    Ok(lines.join("\n"))
}

#[derive(Debug, Clone)]
pub struct SearchInput {
    pub cwd: PathBuf,
    pub pattern: String,
    pub glob: Option<Vec<String>>,
    pub limit: Option<usize>,
    pub follow: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct MatchData {
    pub path: String,
    pub line_number: usize,
    pub line: String,
    pub start: usize,
    pub end: usize,
}

pub fn search(input: SearchInput) -> Result<Vec<MatchData>, std::io::Error> {
    search_cancellable(input, None, || false)
}

pub fn search_all_matches(
    input: SearchInput,
    scope: &Path,
) -> Result<Vec<MatchData>, std::io::Error> {
    search_cancellable(input, Some(scope), || false)
}

pub fn search_cancellable(
    input: SearchInput,
    scope: Option<&Path>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<MatchData>, std::io::Error> {
    if cancelled() {
        return Err(std::io::ErrorKind::Interrupted.into());
    }
    let re = Regex::new(&input.pattern)
        .map_err(std::io::Error::other)?;
    let limit = input.limit.unwrap_or(100);
    if limit == 0 {
        return Ok(Vec::new());
    }

    let mut paths = walk_files(
        FilesInput {
            cwd: input.cwd.clone(),
            glob: input.glob,
            hidden: Some(true),
            follow: input.follow,
            max_depth: None,
        },
        scope,
        &cancelled,
    );
    let mut out = Vec::new();
    let per_line = if scope.is_some() { usize::MAX } else { 1 };
    let scan_file = |rel: String| {
        if cancelled() {
            return ControlFlow::Break(());
        }
        let full = input.cwd.join(&rel);
        let Ok(content) = std::fs::read_to_string(&full) else {
            return ControlFlow::Continue(());
        };
        for (i, line) in content.lines().enumerate() {
            if cancelled() {
                return ControlFlow::Break(());
            }
            for m in re.find_iter(line).take(per_line) {
                if cancelled() {
                    return ControlFlow::Break(());
                }
                out.push(MatchData {
                    path: rel.clone(),
                    line_number: i + 1,
                    line: line.to_string(),
                    start: m.start(),
                    end: m.end(),
                });
                if out.len() >= limit {
                    return ControlFlow::Break(());
                }
            }
        }
        ControlFlow::Continue(())
    };
    if scope.is_some() {
        let _ = paths.try_for_each(scan_file);
        out.sort_by(|a, b| a.path.cmp(&b.path));
    } else {
        let _ = sorted_paths(paths).into_iter().try_for_each(scan_file);
    }
    if cancelled() {
        return Err(std::io::ErrorKind::Interrupted.into());
    }
    Ok(out)
}
