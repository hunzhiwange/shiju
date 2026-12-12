use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub fn discover_skill_directories(skills_dir: &Path) -> Vec<PathBuf> {
    if !skills_dir.is_dir() {
        return Vec::new();
    }

    let mut seen = HashSet::new();
    let mut directories = WalkDir::new(skills_dir)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| matches!(entry.file_name().to_str(), Some("SKILL.md" | "SKILL.toml")))
        .filter_map(|entry| entry.path().parent().map(Path::to_path_buf))
        .filter(|path| {
            let realpath = path.canonicalize().unwrap_or_else(|_| path.clone());
            seen.insert(realpath)
        })
        .collect::<Vec<_>>();

    directories.sort();
    directories
}
