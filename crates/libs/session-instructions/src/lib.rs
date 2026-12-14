use agent_util::filesystem;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tokio::sync::Mutex;
pub mod instruction_discovery;
pub mod instruction_cache;
pub mod instruction_include;
pub mod instruction_rules;
use agent_security::SecurityPolicy;
#[derive(Debug, Default)]
pub struct State {
    claims: Mutex<HashMap<String, HashSet<String>>>,
    cache: Mutex<instruction_cache::InstructionCache>,
}

pub fn normalize_str(p: impl AsRef<Path>) -> String {
    filesystem::normalize_path(p).to_string_lossy().to_string()
}

#[cfg(target_arch = "wasm32")]
pub async fn fetch_url(_url: &str) -> String {
    String::new()
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn fetch_url(url: &str) -> String {
    let url = url.to_string();
    tokio::task::spawn_blocking(move || {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .ok()?;
        let res = client.get(url).send().ok()?;
        if !res.status().is_success() {
            return None;
        }
        res.text().ok()
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default()
}

pub fn agent_workspace_root(agent_key: Option<&str>) -> Option<PathBuf> {
    let agent_key = agent_key.unwrap_or("main").trim();
    let suffix = if agent_key.is_empty() || agent_key == "main" {
        String::new()
    } else {
        format!("-{agent_key}")
    };

    if let Ok(workspace) = std::env::var("VIBEWINDOW_WORKSPACE") {
        let workspace = workspace.trim();
        if !workspace.is_empty() {
            return Some(PathBuf::from(format!("{workspace}{suffix}")));
        }
    }

    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).map(
        |home| config_runtime_paths::home_config_dir(home).join(format!("workspace{suffix}")),
    )
}

pub async fn find(dir: &str) -> Option<String> {
    instruction_discovery::directory_sources(Path::new(dir))
        .into_iter()
        .next()
        .map(|source| normalize_str(source.filepath))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub filepath: String,
    pub content: String,
    pub sources: Vec<InstructionSource>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstructionSource {
    pub filepath: String,
    pub parent: Option<String>,
    pub conditions: Vec<String>,
}

pub fn resolved_file(
    filepath: &Path,
    policy: &SecurityPolicy,
    conditions: Vec<String>,
) -> Option<Resolved> {
    let expanded = instruction_include::expand(filepath, policy);
    if expanded.content.trim().is_empty() {
        return None;
    }
    let filepath = normalize_str(filepath);
    Some(Resolved {
        filepath: filepath.clone(),
        content: format!("Instructions from: {}\n{}", filepath, expanded.content),
        sources: expanded
            .sources
            .into_iter()
            .map(|source| InstructionSource {
                filepath: source.filepath,
                parent: source.parent,
                conditions: conditions.clone(),
            })
            .collect(),
        diagnostics: expanded.diagnostics,
    })
}

#[cfg(test)]
#[path = "instruction_cache_tests.rs"]
mod instruction_cache_tests;

#[cfg(test)]
#[path = "instruction_rules_tests.rs"]
mod instruction_rules_tests;

pub async fn resolve(
    state: &State,
    system: &HashSet<String>,
    already: &HashSet<String>,
    filepath: &str,
    message_id: &str,
    root: PathBuf,
    policy: &SecurityPolicy,
) -> Vec<Resolved> {
    let mut results = Vec::new();
    let target = normalize_str(filepath);
    let mut current = PathBuf::from(&target)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from(&target));

    while current.starts_with(&root) {
        for source in instruction_discovery::directory_sources(&current) {
            let found = normalize_str(&source.filepath);
            if found != target
                && !system.contains(&found)
                && !already.contains(&found)
                && !state.is_claimed(message_id, &found).await
            {
                state.claim(message_id, &found).await;
                if source.kind == instruction_discovery::SourceKind::Rule {
                    let Some(rule) = instruction_rules::load_if_matches(
                        &source.filepath,
                        &root,
                        Path::new(&target),
                    ) else {
                        continue;
                    };
                    results.push(Resolved {
                        filepath: found.clone(),
                        content: format!("Instructions from: {}\n{}", found, rule.content),
                        sources: vec![InstructionSource {
                            filepath: found.clone(),
                            parent: None,
                            conditions: rule.conditions,
                        }],
                        diagnostics: Vec::new(),
                    });
                } else {
                    let mut cache = state.cache.lock().await;
                    let (resolved, _) = cache.load(&root, message_id, &source.filepath, || {
                        resolved_file(&source.filepath, policy, Vec::new())
                    });
                    if let Some(resolved) = resolved {
                        results.push(resolved);
                    }
                }
            }
        }

        if current == root {
            break;
        }
        current = current.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| root.clone());
    }

    results
}
impl State {
    pub async fn is_claimed(&self, message_id: &str, filepath: &str) -> bool {
        let claims = self.claims.lock().await;
        claims.get(message_id).is_some_and(|s| s.contains(filepath))
    }
    pub async fn claim(&self, message_id: &str, filepath: &str) {
        self.claims.lock().await.entry(message_id.to_string()).or_default().insert(filepath.to_string());
    }
    pub async fn clear(&self, workspace: &Path, message_id: &str) {
        self.claims.lock().await.remove(message_id);
        self.cache.lock().await.clear_session(workspace, message_id);
    }
    pub async fn reload_after_compaction(&self, workspace: &Path, message_id: &str) {
        self.claims.lock().await.remove(message_id);
        self.cache.lock().await.invalidate_for_compaction(workspace, message_id);
    }
}

#[cfg(test)]
#[path = "instruction_include_tests.rs"]
mod instruction_include_tests;

#[cfg(test)]
#[path = "path_tests.rs"]
mod path_tests;
