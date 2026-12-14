use agent_bus as bus;
use agent_files::watcher as file_watcher;
use agent_log as log;
use git_discovery::git_repository;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::{Arc, Mutex};

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    let mut tags = Map::new();
    tags.insert("service".to_string(), Value::String("vcs".to_string()));
    log::create(Some(tags))
});

pub mod event {

    use agent_bus as bus;

    pub const BRANCH_UPDATED: bus::Definition = bus::Definition { r#type: "vcs.branch.updated" };
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

fn current_branch(worktree: &str) -> Option<String> {
    git_repository::current_branch(Path::new(worktree))
}

pub async fn init(worktree: PathBuf) -> Arc<Mutex<Info>> {
    let wt = worktree.to_string_lossy().to_string();
    file_watcher::init(&worktree);

    let info = Arc::new(Mutex::new(Info { branch: current_branch(&wt) }));
    LOGGER.info(
        "initialized",
        Some({
            let mut m = Map::new();
            m.insert(
                "branch".to_string(),
                info.lock()
                    .ok()
                    .and_then(|x| x.branch.clone())
                    .map(Value::String)
                    .unwrap_or(Value::Null),
            );
            m
        }),
    );

    let info2 = info.clone();
    bus::subscribe(file_watcher::event::UPDATED, move |evt| {
        let Some(file) =
            evt.get("properties").and_then(|props| props.get("file")).and_then(|v| v.as_str())
        else {
            return;
        };
        if !file.ends_with("HEAD") {
            return;
        }
        let wt2 = wt.clone();
        let info3 = info2.clone();
        tokio::spawn(async move {
            let next = current_branch(&wt2);
            let mut lock = info3.lock().unwrap_or_else(|e| e.into_inner());
            if next != lock.branch {
                lock.branch = next.clone();
                let _ = bus::publish(event::BRANCH_UPDATED, Info { branch: next }, None);
            }
        });
    });

    info
}

#[cfg(test)]
#[path = "vcs_tests.rs"]
mod vcs_tests;
