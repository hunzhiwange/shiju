use crate::project_message::edit_meta::RecentProjectMeta;
pub use config_runtime_paths::BUILTIN_WORKSPACE_PROJECT_NAME;

#[cfg(not(target_arch = "wasm32"))]
pub fn builtin_workspace_project_dir() -> Option<std::path::PathBuf> {
    let dirs = directories::BaseDirs::new()?;
    Some(config_runtime_paths::builtin_workspace_project_dir(dirs.home_dir()))
}

pub fn is_builtin_workspace_project(path: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        builtin_workspace_project_dir()
            .is_some_and(|directory| directory.as_path() == std::path::Path::new(path))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
        false
    }
}

#[derive(Debug, Clone)]
pub struct ProjectBranchSnapshot {
    pub project_path: String,
    pub selected_branch: Option<String>,
    pub branches: Vec<String>,
}

pub fn save_recent_projects_background(dirs: Option<directories::ProjectDirs>, recent: Vec<String>) {
    let _ = std::thread::Builder::new()
        .name("vw-save-recent-projects".to_string())
        .spawn(move || save_recent_projects(dirs.clone(), &recent));
}

pub fn save_recent_projects_meta_background(dirs: Option<directories::ProjectDirs>, v: Vec<RecentProjectMeta>) {
    let _ = std::thread::Builder::new()
        .name("vw-save-recent-projects-meta".to_string())
        .spawn(move || save_recent_projects_meta(dirs.clone(), &v));
}

fn recent_projects_path(dirs: Option<directories::ProjectDirs>) -> Option<std::path::PathBuf> {
    dirs.clone()
        .map(|d: directories::ProjectDirs| d.data_local_dir().join("recent_projects.json"))
}

pub fn load_recent_projects(dirs: Option<directories::ProjectDirs>) -> Vec<String> {
    let Some(dirs) = dirs.clone() else {
        return vec![];
    };

    let candidate_paths: [std::path::PathBuf; 3] = [
        dirs.data_local_dir().join("recent_projects.json"),
        dirs.data_dir().join("recent_projects.json"),
        dirs.config_dir().join("recent_projects.json"),
    ];

    for path in candidate_paths {
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(recent) = parse_recent_projects(&content) else {
            continue;
        };

        if path != dirs.data_local_dir().join("recent_projects.json") {
            save_recent_projects_background(Some(dirs.clone()), recent.clone());
        }

        return recent;
    }

    vec![]
}

pub fn save_recent_projects(dirs: Option<directories::ProjectDirs>, recent: &Vec<String>) {
    let Some(path) = recent_projects_path(dirs.clone()) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let content = serde_json::to_string(recent).unwrap_or_else(|_| "[]".to_string());
    let _ = std::fs::write(path, content);
}

fn parse_recent_projects(content: &str) -> Option<Vec<String>> {
    if let Ok(v) = serde_json::from_str::<Vec<String>>(content) {
        return Some(normalize_recent_projects(v));
    }

    if let Ok(v) = serde_json::from_str::<Vec<RecentProjectMeta>>(content) {
        return Some(normalize_recent_projects(v.into_iter().map(|m| m.path).collect()));
    }

    let Ok(v) = serde_json::from_str::<serde_json::Value>(content) else {
        return None;
    };

    let mut out: Vec<String> = vec![];

    match v {
        serde_json::Value::Array(items) => {
            for item in items {
                match item {
                    serde_json::Value::String(s) => out.push(s),
                    serde_json::Value::Object(map) => {
                        if let Some(serde_json::Value::String(path)) = map.get("path") {
                            out.push(path.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        serde_json::Value::Object(map) => {
            let Some(serde_json::Value::Array(items)) = map.get("recent_projects") else {
                return None;
            };
            for item in items {
                match item {
                    serde_json::Value::String(s) => out.push(s.clone()),
                    serde_json::Value::Object(map) => {
                        if let Some(serde_json::Value::String(path)) = map.get("path") {
                            out.push(path.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    Some(normalize_recent_projects(out))
}

fn recent_project_dir_name(path: &str) -> Option<&str> {
    let path = path.trim().trim_end_matches(['/', '\\']);
    if path.is_empty() {
        return None;
    }

    path.rsplit(['/', '\\']).find(|part| !part.is_empty())
}

pub fn is_visible_recent_project_path(path: &str) -> bool {
    recent_project_dir_name(path).is_some_and(|name| !name.starts_with('.'))
}

fn normalize_recent_projects(recent: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(recent.len());
    for p in recent {
        let p = p.trim().to_string();
        if p.is_empty() {
            continue;
        }
        if !is_visible_recent_project_path(&p) {
            continue;
        }
        if out.iter().any(|x| x == &p) {
            continue;
        }
        out.push(p);
    }
    out
}

fn normalize_recent_projects_meta(recent: Vec<RecentProjectMeta>) -> Vec<RecentProjectMeta> {
    let mut out: Vec<RecentProjectMeta> = Vec::with_capacity(recent.len());
    for mut meta in recent {
        let path = meta.path.trim().to_string();
        if path.is_empty() || !is_visible_recent_project_path(&path) {
            continue;
        }
        if out.iter().any(|item| item.path == path) {
            continue;
        }

        meta.path = path;
        out.push(meta);
    }
    out
}

pub fn push_recent_project(dirs: Option<directories::ProjectDirs>, recent: &mut Vec<String>, path: String) {
    if let Some(pos) = recent.iter().position(|p| p == &path) {
        recent.remove(pos);
    }
    recent.insert(0, path);
    save_recent_projects_background(dirs.clone(), recent.clone());
}

pub fn ensure_recent_project(dirs: Option<directories::ProjectDirs>, recent: &mut Vec<String>, path: String) {
    if recent.iter().any(|p| p == &path) {
        return;
    }
    recent.insert(0, path);
    save_recent_projects_background(dirs.clone(), recent.clone());
}

fn recent_projects_meta_path(dirs: Option<directories::ProjectDirs>) -> Option<std::path::PathBuf> {
    dirs.clone()
        .map(|d: directories::ProjectDirs| d.data_local_dir().join("recent_projects_meta.json"))
}

pub fn load_recent_projects_meta(dirs: Option<directories::ProjectDirs>) -> Vec<RecentProjectMeta> {
    let Some(dirs) = dirs.clone() else {
        return vec![];
    };

    let candidate_paths = [
        dirs.data_local_dir().join("recent_projects_meta.json"),
        dirs.data_dir().join("recent_projects_meta.json"),
        dirs.config_dir().join("recent_projects_meta.json"),
    ];

    for path in candidate_paths {
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Vec<RecentProjectMeta>>(&content) else {
            continue;
        };
        let v = normalize_recent_projects_meta(v);

        if path != dirs.data_local_dir().join("recent_projects_meta.json") {
            save_recent_projects_meta_background(Some(dirs.clone()), v.clone());
        }

        return v;
    }

    vec![]
}

pub fn save_recent_projects_meta(dirs: Option<directories::ProjectDirs>, v: &Vec<RecentProjectMeta>) {
    let Some(path) = recent_projects_meta_path(dirs.clone()) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let content = serde_json::to_string(v).unwrap_or_else(|_| "[]".to_string());
    let _ = std::fs::write(path, content);
}


#[cfg(test)]
#[path = "projects_tests.rs"]
mod projects_tests;

pub fn project_tab(path: &str) -> (String, String) {
    let title = crate::basic::display_name_for_path(&[], path);
    (format!("project_{}", path), title)
}
pub fn recent_project_labels(recent: &[String], meta: &[RecentProjectMeta]) -> Vec<String> {
    recent.iter().map(|path| crate::basic::display_name_for_path(meta, path)).collect()
}
pub fn project_board_settings(meta: &[RecentProjectMeta], path: &str) -> desktop_task_model::models::TaskBoardSettings {
    meta.iter().find(|meta| meta.path == path).and_then(|meta| meta.task_board_settings.clone())
        .unwrap_or_else(desktop_task_model::models::TaskBoardSettings::new).sanitized()
}
pub fn refresh_branches(project_path: Option<&str>, selected_branch: &mut Option<String>,
    branches: &mut Vec<String>, updated_at: &mut Option<u64>) {
    if project_path.is_some() { *selected_branch = None; branches.clear(); *updated_at = None; }
}

pub fn apply_branch_snapshot(current_project: Option<&str>, snapshot: ProjectBranchSnapshot,
    selected_branch: &mut Option<String>, branches: &mut Vec<String>) {
    if current_project != Some(snapshot.project_path.as_str()) { return; }
    *selected_branch = snapshot.selected_branch;
    *branches = snapshot.branches;
}

pub fn replace_recent_project_views(
    paths: &mut Vec<String>, labels: &mut Vec<String>, metadata: &mut Vec<RecentProjectMeta>,
    loaded: Vec<RecentProjectMeta>,
) {
    *paths = loaded.iter().map(|item| item.path.clone()).collect();
    *labels = loaded.iter().map(|item| item.name.clone()).collect();
    *metadata = loaded;
}
