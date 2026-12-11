//! Windows execution-host path rules. Inputs must come from the authorized host.
use shell_command::windows_path::{executable_candidate, executable_candidates};
use std::path::{Path, PathBuf};

/// Merge process, user, machine and package-manager directories in priority order.
pub fn merge_paths(parts: &[&str]) -> Vec<String> {
    let mut result = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in parts {
        for entry in part.split(';') {
            let entry = entry.trim().trim_matches('"');
            let bytes = entry.as_bytes();
            let absolute = entry.starts_with(r"\\")
                || (bytes.len() >= 3
                    && bytes[0].is_ascii_alphabetic()
                    && bytes[1] == b':'
                    && matches!(bytes[2], b'\\' | b'/'));
            if absolute
                && seen.insert(entry.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase())
            {
                result.push(entry.to_owned());
            }
        }
    }
    result
}

/// Find a runnable entry without consulting the current working directory.
pub fn find_executable(
    tool: &str,
    directories: &[PathBuf],
    pathext: Option<&str>,
) -> Option<PathBuf> {
    if tool.is_empty()
        || !tool.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return None;
    }
    for path in executable_candidates(Path::new(tool), directories.iter().cloned(), pathext) {
        if tool.eq_ignore_ascii_case("opencode") {
            let directory = path.parent()?;
            for sidecar in
                [directory.join("opencode-cli.exe"), directory.join("resources/opencode-cli.exe")]
            {
                if executable_candidate(&sidecar) {
                    return Some(sidecar);
                }
            }
            if directory.join("resources/app.asar").is_file() {
                continue;
            }
        }
        return Some(path);
    }

    None
}

/// Add conventional package-manager locations after effective PATH entries.
/// Environment values are a host snapshot, never client-supplied execution authority.
pub fn search_directories(parts: &[&str], environment: &[(String, String)]) -> Vec<String> {
    let mut paths = merge_paths(parts);
    let mut extra = Vec::new();
    for (key, value) in environment {
        let suffixes: &[&str] = match key.to_ascii_uppercase().as_str() {
            "APPDATA" => &["npm", "fnm\\aliases\\default"],
            "LOCALAPPDATA" => &["pnpm", "Volta\\bin", "fnm\\aliases\\default"],
            "USERPROFILE" => &["scoop\\shims", ".bun\\bin", ".cargo\\bin", ".local\\bin"],
            "VOLTA_HOME" => &["bin"],
            "FNM_DIR" => &["aliases\\default"],
            "PNPM_HOME" | "NVM_SYMLINK" => &[""],
            _ => continue,
        };
        for suffix in suffixes {
            extra.push(if suffix.is_empty() {
                value.clone()
            } else {
                format!("{}\\{suffix}", value.trim_end_matches(['\\', '/']))
            });
        }
    }
    paths.extend(extra);
    merge_paths(&[&paths.join(";")])
}

/// Only the gateway process can supply these values. Ignore remote shares and
/// aliases before doing any filesystem IO, including looking up npm itself.
#[cfg(windows)]
pub fn host_directories() -> Vec<PathBuf> {
    let environment = [
        "APPDATA",
        "LOCALAPPDATA",
        "USERPROFILE",
        "VOLTA_HOME",
        "FNM_DIR",
        "PNPM_HOME",
        "NVM_SYMLINK",
    ]
    .into_iter()
    .filter_map(|key| Some((key.to_owned(), std::env::var(key).ok()?)))
    .collect::<Vec<_>>();
    search_directories(&[&std::env::var("PATH").unwrap_or_default()], &environment)
        .into_iter()
        .map(PathBuf::from)
        .filter(|dir| local_path(dir))
        .collect()
}

#[cfg(windows)]
pub fn local_path(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    let mut parts = path.components();
    matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        && parts.next() == Some(Component::RootDir)
        && parts.all(|part| matches!(part, Component::Normal(_)))
}
