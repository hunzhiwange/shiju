use crate::message;
use agent_config::runtime as config;
use agent_log as log;
use agent_project::instance;
use agent_security::SecurityPolicy;
use agent_util::filesystem;
use runtime_flags as flag;
use serde_json::{Map, Value};
pub use session_instructions::{InstructionSource, Resolved, State, find};
use session_instructions::{normalize_str, resolved_file};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::LazyLock;

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("instruction".to_string()));
        m
    }))
});

static SYSTEM_INSTRUCTION_CACHE: LazyLock<
    std::sync::Mutex<session_instructions::instruction_cache::InstructionCache>,
> = LazyLock::new(|| {
    std::sync::Mutex::new(session_instructions::instruction_cache::InstructionCache::default())
});

fn policy_cache_scope(prefix: &str, config: &config::Config) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    if let Ok(bytes) = serde_json::to_vec(&(&config.autonomy, &config.security)) {
        bytes.hash(&mut hasher);
    }
    format!("{prefix}:{:016x}", hasher.finish())
}

pub(crate) fn load_cached_resolved(
    workspace: &Path,
    scope_key: &str,
    filepath: &Path,
    policy: &SecurityPolicy,
) -> (Option<Resolved>, session_instructions::instruction_cache::LoadReason) {
    let mut cache =
        SYSTEM_INSTRUCTION_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.load(workspace, scope_key, filepath, || resolved_file(filepath, policy, Vec::new()))
}

fn instance_state() -> impl Fn() -> agent_project::BoxFuture<Arc<State>> + Send + Sync + 'static {
    instance::state(
        "instruction",
        || async { State::default() },
        None::<fn(Arc<State>) -> agent_project::BoxFuture<()>>,
    )
}

pub fn resolve_relative(instruction: &str) -> Vec<PathBuf> {
    if !flag::vibewindow_disable_project_config() {
        let start = PathBuf::from(instance::directory());
        let stop = {
            let wt = instance::worktree();
            if wt.is_empty() { None } else { Some(PathBuf::from(wt)) }
        };
        return filesystem::glob_up(instruction, start, stop);
    }

    let Some(dir) = flag::vibewindow_config_dir() else {
        LOGGER.warn(
            format!(
                "Skipping relative instruction \"{}\" - no VIBEWINDOW_CONFIG_DIR set while project config is disabled",
                instruction
            ),
            None,
        );
        return Vec::new();
    };
    let start = PathBuf::from(dir.clone());
    filesystem::glob_up(instruction, start.clone(), Some(start))
}

pub async fn is_claimed(message_id: &str, filepath: &str) -> bool {
    instance_state()().await.is_claimed(message_id, filepath).await
}

pub async fn claim(message_id: &str, filepath: &str) {
    instance_state()().await.claim(message_id, filepath).await;
}

pub async fn clear(message_id: &str) {
    instance_state()()
        .await
        .clear(&filesystem::normalize_path(instance::directory()), message_id)
        .await;
}

pub async fn reload_after_compaction(message_id: &str) {
    instance_state()()
        .await
        .reload_after_compaction(&filesystem::normalize_path(instance::directory()), message_id)
        .await;
}

pub async fn system_paths() -> HashSet<String> {
    let _cfg = config::get().await;
    crate::instruction_discovery::system_sources()
        .into_iter()
        .filter(|source| source.kind != crate::instruction_discovery::SourceKind::Rule)
        .map(|source| normalize_str(source.filepath))
        .collect()
}

pub async fn system_resolved() -> Vec<Resolved> {
    let config = config::get_arc().await;
    let workspace = filesystem::normalize_path(instance::directory());
    let policy = instruction_policy(&config, &workspace);
    let scope_key = policy_cache_scope("system", &config);
    let mut out = Vec::new();
    for source in crate::instruction_discovery::system_sources() {
        if source.kind == crate::instruction_discovery::SourceKind::Rule {
            continue;
        }
        let (resolved, _) = load_cached_resolved(&workspace, &scope_key, &source.filepath, &policy);
        if let Some(resolved) = resolved {
            out.push(resolved);
        }
    }

    out
}

pub async fn workspace_resolved(workspace: &Path) -> Vec<Resolved> {
    let config = config::get_arc().await;
    let workspace = filesystem::normalize_path(workspace);
    let policy = instruction_policy(&config, &workspace);
    let scope_key = policy_cache_scope("workspace", &config);

    crate::instruction_discovery::workspace_sources(&workspace)
        .into_iter()
        .filter(|source| source.kind != crate::instruction_discovery::SourceKind::Rule)
        .filter_map(|source| {
            load_cached_resolved(&workspace, &scope_key, &source.filepath, &policy).0
        })
        .collect()
}

pub async fn system() -> Vec<String> {
    system_resolved().await.into_iter().map(|resolved| resolved.content).collect()
}

pub async fn project_agents(root: Option<&str>) -> Option<Resolved> {
    if flag::vibewindow_disable_project_config() || root.is_none_or(|root| root.trim().is_empty()) {
        return None;
    }
    let config = config::get().await;
    project_agents_with_config(root, &config).await
}

pub async fn project_agents_with_config(
    root: Option<&str>,
    config: &config::Config,
) -> Option<Resolved> {
    if flag::vibewindow_disable_project_config() {
        return None;
    }
    let root = root.map(str::trim).filter(|root| !root.is_empty())?;
    let root_path = PathBuf::from(root);
    let filepath = root_path.join("AGENTS.md");
    if !filesystem::exists(&filepath) {
        return None;
    }
    let policy = instruction_policy(config, &root_path);
    resolved_file(&filepath, &policy, Vec::new())
}

pub fn loaded(messages: &[message::WithParts]) -> HashSet<String> {
    let mut paths = HashSet::<String>::new();
    for msg in messages {
        for part in &msg.parts {
            let message::Part::Tool(tp) = part else { continue };
            if tp.tool != "read" && tp.tool != "file_read" {
                continue;
            }
            let message::ToolState::Completed(st) = &tp.state else { continue };
            if st.time.compacted.is_some() {
                continue;
            }
            let Some(loaded) = st.metadata.get("loaded").and_then(Value::as_array) else {
                continue;
            };
            for p in loaded {
                if let Some(s) = p.as_str() {
                    paths.insert(s.to_string());
                }
            }
        }
    }
    paths
}

fn instruction_policy(config: &config::Config, workspace: &Path) -> SecurityPolicy {
    SecurityPolicy::from_configs(&config.autonomy, &config.security, workspace)
}

pub async fn resolve(
    messages: &[message::WithParts],
    filepath: &str,
    message_id: &str,
) -> Vec<Resolved> {
    let system = system_paths().await;
    let already = loaded(messages);
    let root = filesystem::normalize_path(instance::directory());
    let config = config::get().await;
    let policy = instruction_policy(&config, &root);
    let state = instance_state()().await;
    session_instructions::resolve(&state, &system, &already, filepath, message_id, root, &policy)
        .await
}

#[cfg(test)]
#[path = "instruction_tests.rs"]
mod instruction_tests;
