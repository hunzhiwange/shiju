use std::path::Path;

pub use desktop_chat_tools::path::{normalize_file_url_to_path, normalize_file_reference_to_path};

pub fn resolve_path(project_path: Option<&str>, p: &str) -> Option<String> {
    desktop_chat_tools::path::resolve_path(project_path, p)
}

pub fn relative_to_project_root(project_path: Option<&str>, abs: &str) -> Option<String> {
    let root = project_path?;
    let abs_path = Path::new(abs);
    let root_path = Path::new(root);
    let rel = abs_path.strip_prefix(root_path).ok()?;
    let s = rel.to_string_lossy().to_string();
    Some(s.trim_start_matches('/').to_string())
}
