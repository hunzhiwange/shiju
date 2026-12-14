use std::path::PathBuf;

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

pub fn expand_user_path(path: &str) -> PathBuf {
    if path == "~"
        && let Some(home) = home_dir() {
            return home;
        }

    if let Some(stripped) = path.strip_prefix("~/")
        && let Some(home) = home_dir() {
            return home.join(stripped);
        }

    PathBuf::from(path)
}

pub fn looks_like_path(candidate: &str) -> bool {
    candidate.starts_with('/')
        || candidate.starts_with("./")
        || candidate.starts_with("../")
        || candidate.starts_with('~')
        || candidate == "."
        || candidate == ".."
        || candidate.contains('/')
}

#[cfg(test)]
#[path = "path_utils_tests.rs"]
mod path_utils_tests;
