use once_cell::sync::Lazy;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

static BLACKLIST: Lazy<std::collections::HashSet<&'static str>> =
    Lazy::new(|| ["fish", "nu"].into_iter().collect());

#[cfg(not(windows))]
pub(crate) const COMMON_COMMAND_DIRS: &[&str] = &[
    "/opt/homebrew/bin",
    "/opt/homebrew/sbin",
    "/usr/local/bin",
    "/usr/local/sbin",
    "/usr/bin",
    "/bin",
    "/usr/sbin",
    "/sbin",
];

#[cfg(windows)]
pub(crate) const COMMON_COMMAND_DIRS: &[&str] = &[];

pub(crate) fn basename(p: &str) -> Option<String> {
    Path::new(p).file_name().and_then(|s| s.to_str()).map(|s| s.to_string())
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn which(program: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let p = dir.join(program);
        if p.is_file() {
            return Some(p);
        }
        #[cfg(windows)]
        {
            let p = dir.join(format!("{program}.exe"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub(crate) fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
}

#[cfg(not(windows))]
pub(crate) fn shell_profile_paths(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".zshenv"),
        home.join(".zprofile"),
        home.join(".zshrc"),
        home.join(".bash_profile"),
        home.join(".bashrc"),
        home.join(".profile"),
    ]
}

#[cfg(not(windows))]
pub(crate) fn path_separator() -> char {
    ':'
}

#[cfg(not(windows))]
pub(crate) fn strip_matching_quotes(value: &str) -> &str {
    let bytes = value.as_bytes();
    if value.len() >= 2
        && ((bytes[0] == b'"' && bytes[value.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[value.len() - 1] == b'\''))
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

#[cfg(not(windows))]
pub(crate) fn replace_shell_home_and_path_vars(value: &str, home: &str, current_path: &str) -> String {
    let mut expanded = strip_matching_quotes(value.trim()).to_string();
    expanded = expanded.replace("${HOME}", home).replace("$HOME", home);
    expanded = expanded.replace("${PATH}", current_path).replace("$PATH", current_path);
    if expanded == "~" {
        expanded = home.to_string();
    } else if let Some(rest) = expanded.strip_prefix("~/") {
        expanded = format!("{home}/{rest}");
    }
    expanded
}

#[cfg(not(windows))]
pub(crate) fn extract_env_assignment_rhs<'a>(line: &'a str, env_name: &str) -> Option<&'a str> {
    let candidate = line.trim().strip_prefix("export ").unwrap_or(line.trim()).trim();
    let (lhs, rhs) = candidate.split_once('=')?;
    if lhs.trim() == env_name { Some(rhs.trim()) } else { None }
}

#[cfg(not(windows))]
pub(crate) fn extract_path_assignment_rhs(line: &str) -> Option<&str> {
    extract_env_assignment_rhs(line, "PATH")
}

#[cfg(not(windows))]
pub(crate) fn brew_shellenv_dirs(line: &str) -> Option<Vec<PathBuf>> {
    if !line.contains("brew shellenv") {
        return None;
    }

    let prefix = if line.contains("/opt/homebrew/") {
        Some("/opt/homebrew")
    } else if line.contains("/usr/local/") {
        Some("/usr/local")
    } else {
        None
    }?;

    Some(vec![PathBuf::from(format!("{prefix}/bin")), PathBuf::from(format!("{prefix}/sbin"))])
}

pub(crate) fn push_unique_path(paths: &mut Vec<PathBuf>, candidate: PathBuf) {
    if !candidate.is_dir() {
        return;
    }
    push_known_path(paths, candidate);
}

pub(crate) fn push_known_path(paths: &mut Vec<PathBuf>, candidate: PathBuf) {
    if paths.iter().any(|existing| existing == &candidate) {
        return;
    }
    paths.push(candidate);
}

#[cfg(not(windows))]
pub(crate) fn split_path_value(value: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in value.split(path_separator()) {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        push_unique_path(&mut out, PathBuf::from(trimmed));
    }
    out
}

#[cfg(target_os = "linux")]
fn expand_xdg_path_entries(value: &str, home: &Path) -> String {
    value
        .split(':')
        .map(|entry| {
            for (name, default) in [
                ("XDG_DATA_HOME", ".local/share"),
                ("XDG_CONFIG_HOME", ".config"),
                ("XDG_CACHE_HOME", ".cache"),
                ("XDG_STATE_HOME", ".local/state"),
            ] {
                let suffix = entry
                    .strip_prefix(&format!("${{{name}}}"))
                    .or_else(|| entry.strip_prefix(&format!("${name}")));
                if let Some(suffix) = suffix
                    && (suffix.is_empty() || suffix.starts_with('/'))
                {
                    let base = std::env::var_os(name)
                        .map(PathBuf::from)
                        .filter(|path| path.is_absolute())
                        .unwrap_or_else(|| home.join(default));
                    return format!("{}{suffix}", base.display());
                }
            }
            entry.to_owned()
        })
        .collect::<Vec<_>>()
        .join(":")
}

#[cfg(not(windows))]
pub(crate) fn infer_path_from_shell_profiles(home: &Path) -> Option<String> {
    let home_string = home.to_string_lossy().to_string();
    let mut path_value = std::env::var("PATH").unwrap_or_default();
    let mut touched = false;

    for profile in shell_profile_paths(home) {
        let Ok(contents) = std::fs::read_to_string(&profile) else {
            continue;
        };

        for raw_line in contents.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }

            if let Some(dirs) = brew_shellenv_dirs(line) {
                let mut merged = dirs
                    .into_iter()
                    .filter(|dir| dir.is_dir())
                    .map(|dir| dir.to_string_lossy().to_string())
                    .collect::<Vec<_>>();
                if !path_value.is_empty() {
                    merged.push(path_value.clone());
                }
                path_value = merged.join(":");
                touched = true;
                continue;
            }

            if let Some(rhs) = extract_path_assignment_rhs(line) {
                path_value = replace_shell_home_and_path_vars(rhs, &home_string, &path_value);
                #[cfg(target_os = "linux")]
                {
                    path_value = expand_xdg_path_entries(&path_value, home);
                }
                touched = true;
            }
        }
    }

    touched.then_some(path_value)
}

static EFFECTIVE_PATH: Lazy<Option<OsString>> = Lazy::new(build_effective_path);

pub(crate) fn build_effective_path() -> Option<OsString> {
    let mut paths = Vec::new();

    #[cfg(target_os = "linux")]
    if let Some(current_path) = std::env::var_os("PATH") {
        for entry in std::env::split_paths(&current_path) {
            push_unique_path(&mut paths, entry);
        }
    }

    #[cfg(not(windows))]
    {
        if let Some(home) = user_home_dir() {
            let profile_path = infer_path_from_shell_profiles(&home);
            for entry in profile_path.as_deref().into_iter().flat_map(split_path_value) {
                push_unique_path(&mut paths, entry);
            }

            if cfg!(target_os = "linux") || profile_path.is_some() {
                for relative in [
                    ".local/bin",
                    ".cargo/bin",
                    ".bun/bin",
                    ".rustcodegraph/bin",
                    ".rustcodegraph/current/bin",
                ] {
                    push_unique_path(&mut paths, home.join(relative));
                }
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    if let Some(current_path) = std::env::var_os("PATH") {
        for entry in std::env::split_paths(&current_path) {
            push_unique_path(&mut paths, entry);
        }
    }

    for dir in COMMON_COMMAND_DIRS {
        push_known_path(&mut paths, PathBuf::from(dir));
    }

    if paths.is_empty() {
        return None;
    }

    std::env::join_paths(paths).ok()
}

#[cfg(not(test))]
pub(crate) fn cached_effective_path() -> Option<&'static OsString> {
    EFFECTIVE_PATH.as_ref()
}

#[cfg(test)]
pub(crate) fn cached_effective_path() -> Option<OsString> {
    let _ = &*EFFECTIVE_PATH;
    build_effective_path()
}

pub fn effective_path_env() -> Option<String> {
    cached_effective_path().map(|value| value.to_string_lossy().to_string())
}

#[cfg(not(windows))]
pub(crate) fn infer_env_var_from_shell_profiles(home: &Path, env_name: &str) -> Option<String> {
    let env_name = env_name.trim();
    if env_name.is_empty() {
        return None;
    }

    let home_string = home.to_string_lossy().to_string();
    let current_path = std::env::var("PATH").unwrap_or_default();
    let mut resolved = None;

    for profile in shell_profile_paths(home) {
        let Ok(contents) = std::fs::read_to_string(&profile) else {
            continue;
        };

        for raw_line in contents.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }

            if let Some(rhs) = extract_env_assignment_rhs(line, env_name) {
                resolved = Some(replace_shell_home_and_path_vars(rhs, &home_string, &current_path));
            }
        }
    }

    resolved.filter(|value| !value.trim().is_empty())
}

#[cfg(windows)]
pub(crate) fn infer_env_var_from_shell_profiles(_home: &Path, _env_name: &str) -> Option<String> {
    None
}

pub fn shell_profile_env_var(env_name: &str) -> Option<String> {
    std::env::var(env_name).ok().filter(|value| !value.trim().is_empty()).or_else(|| {
        let home = user_home_dir()?;
        infer_env_var_from_shell_profiles(&home, env_name)
    })
}

pub(crate) fn which_in_path_value(program: &str, path_value: &std::ffi::OsStr) -> Option<PathBuf> {
    for dir in std::env::split_paths(path_value) {
        #[cfg(target_os = "linux")]
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(program);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let candidate = dir.join(format!("{program}.exe"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;

        path.metadata().is_ok_and(|metadata| {
            metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
        })
    }
    #[cfg(not(target_os = "linux"))]
    path.is_file()
}

pub fn resolve_executable(program: &str) -> Option<PathBuf> {
    let program = program.trim();
    if program.is_empty() {
        return None;
    }

    let candidate = PathBuf::from(program);
    if candidate.is_absolute()
        || candidate.components().count() > 1
        || program.contains('/')
        || program.contains('\\')
    {
        return is_executable_file(&candidate).then_some(candidate);
    }

    if let Some(path_value) = std::env::var_os("PATH")
        && let Some(found) = which_in_path_value(program, &path_value)
    {
        return Some(found);
    }

    if let Some(path_value) = cached_effective_path()
        && let Some(found) = which_in_path_value(program, path_value.as_ref())
    {
        return Some(found);
    }

    common_executable(program)
}

pub(crate) fn common_executable(program: &str) -> Option<PathBuf> {
    let common_path = std::env::join_paths(COMMON_COMMAND_DIRS).ok()?;
    which_in_path_value(program, &common_path)
}

pub(crate) fn fallback() -> String {
    #[cfg(windows)]
    {
        if let Some(p) = std::env::var("VIBEWINDOW_GIT_BASH_PATH").ok().as_ref() {
            let p = PathBuf::from(p);
            if p.is_file() {
                return p.to_string_lossy().to_string();
            }
        }
        if let Some(git) = which("git") {
            let bash =
                git.parent().and_then(|p| p.parent()).map(|p| p.join("bin").join("bash.exe"));
            if let Some(bash) = bash
                && bash.is_file()
            {
                return bash.to_string_lossy().to_string();
            }
        }
        return std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
    }

    #[cfg(target_os = "macos")]
    {
        "/bin/zsh".to_string()
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        which("bash")
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "/bin/sh".to_string())
    }
}

pub static PREFERRED: Lazy<String> =
    Lazy::new(|| std::env::var("SHELL").unwrap_or_else(|_| fallback()));

pub static ACCEPTABLE: Lazy<String> = Lazy::new(|| {
    if let Ok(s) = std::env::var("SHELL")
        && let Some(base) = basename(&s)
        && !BLACKLIST.contains(base.as_str())
    {
        return s;
    }
    fallback()
});
