use agent_util::filesystem;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const AGENTS_FILE: &str = "AGENTS.md";
const LOCAL_AGENTS_FILE: &str = "AGENTS.local.md";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Managed,
    User,
    Project,
    ProjectConfig,
    Rule,
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub kind: SourceKind,
    pub filepath: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct DiscoveryRoots {
    pub managed_config: Option<PathBuf>,
    pub user_config: Option<PathBuf>,
    pub current_directory: Option<PathBuf>,
    pub worktree: Option<PathBuf>,
    pub project_config_enabled: bool,
}

pub fn discover(roots: &DiscoveryRoots) -> Vec<Source> {
    let mut sources = Vec::new();
    let mut seen = HashSet::new();

    if let Some(directory) = &roots.managed_config {
        push_file(&mut sources, &mut seen, SourceKind::Managed, directory.join(AGENTS_FILE));
    }
    if let Some(directory) = &roots.user_config {
        push_file(&mut sources, &mut seen, SourceKind::User, directory.join(AGENTS_FILE));
    }
    if roots.project_config_enabled {
        for directory in
            project_directories(roots.current_directory.as_deref(), roots.worktree.as_deref())
        {
            sources.extend(directory_sources_with_seen(&directory, &mut seen));
        }
    }

    sources
}

pub fn directory_sources(directory: &Path) -> Vec<Source> {
    let mut seen = HashSet::new();
    directory_sources_with_seen(directory, &mut seen)
}

fn project_directories(current: Option<&Path>, worktree: Option<&Path>) -> Vec<PathBuf> {
    let Some(current) = current else { return Vec::new() };
    let current = filesystem::normalize_path(current);
    let worktree = worktree.map(filesystem::normalize_path);
    if worktree.as_ref().is_some_and(|root| !current.starts_with(root)) {
        return Vec::new();
    }

    let mut directories = Vec::new();
    let mut directory = current;
    loop {
        directories.push(directory.clone());
        if worktree.as_ref().is_some_and(|root| root == &directory) {
            break;
        }
        let Some(parent) = directory.parent().map(Path::to_path_buf) else { break };
        if parent == directory {
            break;
        }
        directory = parent;
    }
    directories.reverse();
    directories
}

fn directory_sources_with_seen(directory: &Path, seen: &mut HashSet<PathBuf>) -> Vec<Source> {
    let mut sources = Vec::new();
    push_file(&mut sources, seen, SourceKind::Project, directory.join(AGENTS_FILE));
    let vibewindow = directory.join(".vibewindow");
    push_file(&mut sources, seen, SourceKind::ProjectConfig, vibewindow.join(AGENTS_FILE));

    let mut rules = std::fs::read_dir(vibewindow.join("rules"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file() && path.extension().is_some_and(|extension| extension == "md")
        })
        .collect::<Vec<_>>();
    rules.sort();
    for rule in rules {
        push_file(&mut sources, seen, SourceKind::Rule, rule);
    }
    push_file(&mut sources, seen, SourceKind::Local, directory.join(LOCAL_AGENTS_FILE));
    sources
}

fn push_file(
    sources: &mut Vec<Source>,
    seen: &mut HashSet<PathBuf>,
    kind: SourceKind,
    filepath: PathBuf,
) {
    let filepath = filesystem::normalize_path(filepath);
    if filepath.is_file() && seen.insert(filepath.clone()) {
        sources.push(Source { kind, filepath });
    }
}

#[cfg(test)]
#[path = "instruction_discovery_tests.rs"]
mod instruction_discovery_tests;
