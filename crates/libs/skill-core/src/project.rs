#[cfg(not(target_arch = "wasm32"))]
use agent_log as log;
#[cfg(not(target_arch = "wasm32"))]
use serde_json::{Map, Value};
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashSet;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::LazyLock;

#[cfg(not(target_arch = "wasm32"))]
static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("skill".to_string()));
        m
    }))
});

#[derive(Debug, Clone)]
pub struct Info {
    pub name: String,
    pub description: String,
    pub location: String,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub skills: HashMap<String, Info>,
    pub dirs: Vec<String>,
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn load_state<F, Fut>(external_dirs: &[PathBuf], config_dirs: F) -> State
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Vec<String>>,
{
    let mut skills: HashMap<String, Info> = HashMap::new();
    let mut dirs: HashSet<String> = HashSet::new();
    async fn add_skill(
        match_path: PathBuf,
        skills: &mut HashMap<String, Info>,
        dirs: &mut HashSet<String>,
    ) {
        let Some((name, description, content)) = parse_skill_md(&match_path).await else {
            return;
        };

        if let Some(existing) = skills.get(&name) {
            LOGGER.warn(
                "duplicate skill name",
                Some({
                    let mut m = Map::new();
                    m.insert("name".to_string(), Value::String(name.clone()));
                    m.insert("existing".to_string(), Value::String(existing.location.clone()));
                    m.insert(
                        "duplicate".to_string(),
                        Value::String(match_path.to_string_lossy().to_string()),
                    );
                    m
                }),
            );
        }

        if let Some(parent) = match_path.parent() {
            dirs.insert(parent.to_string_lossy().to_string());
        }

        let location = match_path.to_string_lossy().to_string();
        skills.insert(name.clone(), Info { name, description, location, content });
    }

    for source in external_dirs {
        for match_path in glob_files(source, "**/SKILL.md") {
            add_skill(match_path, &mut skills, &mut dirs).await;
        }
        log_external_scan(source, "configured");
    }

    for dir in config_dirs().await {
        let base = PathBuf::from(dir);
        for pat in ["skill/**/SKILL.md", "skills/**/SKILL.md"] {
            for match_path in glob_files(&base, pat) {
                add_skill(match_path, &mut skills, &mut dirs).await;
            }
        }
    }

    State { skills, dirs: dirs.into_iter().collect() }
}

#[cfg(not(target_arch = "wasm32"))]
fn log_external_scan(root: &Path, scope: &str) {
    LOGGER.debug(
        "scanned external skills",
        Some({
            let mut m = Map::new();
            m.insert("scope".to_string(), Value::String(scope.to_string()));
            m.insert("dir".to_string(), Value::String(root.to_string_lossy().to_string()));
            m
        }),
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn glob_files(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let pat = root.join(pattern).to_string_lossy().to_string();
    let mut out = Vec::new();
    if let Ok(iter) = glob::glob(&pat) {
        for entry in iter.flatten() {
            if entry.is_file() {
                out.push(entry);
            }
        }
    }
    out
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn resolve_path(p: &str, home: &Path, project_dir: &str) -> PathBuf {
    let p = p.trim();
    if p.is_empty() {
        return PathBuf::new();
    }

    let expanded = if let Some(rest) = p.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(p)
    };

    if expanded.is_absolute() {
        expanded
    } else {
        let base = project_dir;
        if base.is_empty() { expanded } else { PathBuf::from(base).join(expanded) }
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn parse_skill_md(path: &Path) -> Option<(String, String, String)> {
    let raw = tokio::task::spawn_blocking({
        let path = path.to_path_buf();
        move || std::fs::read_to_string(path)
    })
    .await
    .ok()
    .and_then(|x| x.ok())?;

    let raw = raw.replace("\r\n", "\n").replace('\r', "\n");

    let (frontmatter, content) = split_frontmatter(&raw);

    let yaml = frontmatter
        .and_then(|s| serde_yaml::from_str::<serde_yaml::Value>(s).ok())
        .unwrap_or(serde_yaml::Value::Null);

    fn yaml_get_str<'a>(doc: &'a serde_yaml::Value, key: &str) -> Option<&'a str> {
        let serde_yaml::Value::Mapping(map) = doc else {
            return None;
        };
        map.get(serde_yaml::Value::String(key.to_string())).and_then(|v| v.as_str())
    }

    let name =
        yaml_get_str(&yaml, "name").map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?;

    let description =
        yaml_get_str(&yaml, "description").map(|s| s.trim().to_string()).unwrap_or_default();

    Some((name, description, content.trim().to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
fn split_frontmatter(input: &str) -> (Option<&str>, String) {
    if !input.starts_with("---\n") {
        return (None, input.to_string());
    }

    let rest = &input[4..];

    let Some(end) = rest.find("\n---\n") else {
        return (None, input.to_string());
    };

    let fm = &rest[..end];

    let after = &rest[(end + 5)..];

    (Some(fm), after.to_string())
}
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "project_tests.rs"]
mod skill_tests;
