use std::path::{Path, PathBuf};

pub fn normalize_file_url_to_path(s: &str) -> &str {
    s.strip_prefix("file:///").or_else(|| s.strip_prefix("file://")).unwrap_or(s)
}

pub fn normalize_file_reference_to_path(s: &str) -> Option<String> {
    let mut value = s.trim();
    if value.is_empty() {
        return None;
    }

    if value.starts_with('[')
        && value.ends_with(')')
        && let Some((_, target)) = value.rsplit_once("](")
    {
        value = target.trim_end_matches(')');
    }

    value = value.trim().trim_matches('`').trim_matches('"').trim_matches('\'').trim();

    if value.is_empty() {
        return None;
    }

    value = normalize_file_url_to_path(value).trim();

    if let Some((path, _)) = value.split_once("#L") {
        value = path;
    } else if let Some((path, _)) = value.split_once("#line-") {
        value = path;
    }

    let normalized = value.trim();
    if normalized.is_empty() { None } else { Some(normalized.to_string()) }
}

pub fn resolve_path(project_root: Option<&str>, p: &str) -> Option<String> {
    let normalized = normalize_file_reference_to_path(p)?;
    let p = normalized.as_str();
    if Path::new(p).is_absolute() {
        return Some(p.to_string());
    }
    if let Some(root) = project_root {
        return Some(PathBuf::from(root).join(p).to_string_lossy().to_string());
    }
    std::env::current_dir().ok().map(|cwd| cwd.join(p).to_string_lossy().to_string())
}
