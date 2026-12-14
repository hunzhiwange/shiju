use agent_paths as global;
use agent_log as log;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("skill-discovery".to_string()));
        m
    }))
});

#[derive(Debug, Deserialize)]
struct Index {
    skills: Vec<IndexSkill>,
}

#[derive(Debug, Deserialize)]
struct IndexSkill {
    name: String,
    #[allow(dead_code)]
    description: Option<String>,
    files: Vec<String>,
}

pub fn dir() -> PathBuf {
    global::paths().cache.join("skills")
}

#[cfg(target_arch = "wasm32")]
pub async fn pull(_url: &str) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn pull(url: &str) -> Vec<PathBuf> {
    let url = url.trim();
    if url.is_empty() {
        return Vec::new();
    }

    let base = if url.ends_with('/') { url.to_string() } else { format!("{}/", url) };
    let index_url = format!("{}index.json", base);
    let host = base.trim_end_matches('/').to_string();
    let cache = dir();

    let _ = tokio::task::spawn_blocking({
        let cache = cache.clone();
        move || std::fs::create_dir_all(cache)
    })
    .await;

    LOGGER.info(
        "fetching index",
        Some({
            let mut m = Map::new();
            m.insert("url".to_string(), Value::String(index_url.clone()));
            m
        }),
    );

    let data: Option<Index> = tokio::task::spawn_blocking({
        let index_url = index_url.clone();
        move || {
            let client = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .ok()?;

            let resp = client.get(&index_url).send().ok()?;
            if !resp.status().is_success() {
                return None;
            }
            resp.json::<Index>().ok()
        }
    })
    .await
    .ok()
    .flatten();

    let Some(index) = data else {
        LOGGER.warn(
            "invalid index",
            Some({
                let mut m = Map::new();
                m.insert("url".to_string(), Value::String(index_url));
                m
            }),
        );
        return Vec::new();
    };

    let mut result: Vec<PathBuf> = Vec::new();
    let mut skills = index.skills;

    skills.retain(|s| !s.name.trim().is_empty() && !s.files.is_empty());

    for skill in skills {
        let root = cache.join(&skill.name);

        for file in skill.files {
            let file = file.trim();
            if file.is_empty() {
                continue;
            }

            let link = format!("{}/{}/{}", host, skill.name, file);
            let dest = root.join(file);

            let ok = download_if_missing(&link, &dest).await;

            if !ok {
                LOGGER.warn(
                    "failed to download skill file",
                    Some({
                        let mut m = Map::new();
                        m.insert("url".to_string(), Value::String(link));
                        m.insert(
                            "dest".to_string(),
                            Value::String(dest.to_string_lossy().to_string()),
                        );
                        m
                    }),
                );
            }
        }

        let md = root.join("SKILL.md");
        let exists = tokio::task::spawn_blocking({
            let md = md.clone();
            move || md.is_file()
        })
        .await
        .ok()
        .unwrap_or(false);

        if exists {
            result.push(root);
        }
    }

    result
}

#[cfg(not(target_arch = "wasm32"))]
async fn download_if_missing(url: &str, dest: &Path) -> bool {
    let exists = tokio::task::spawn_blocking({
        let dest = dest.to_path_buf();
        move || dest.is_file()
    })
    .await
    .ok()
    .unwrap_or(false);

    if exists {
        return true;
    }

    let url = url.to_string();
    let dest = dest.to_path_buf();

    tokio::task::spawn_blocking(move || {
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .ok()?;

        let resp = client.get(&url).send().ok()?;

        if !resp.status().is_success() {
            return Some(false);
        }

        let text = resp.text().ok()?;

        std::fs::write(dest, text).ok()?;

        Some(true)
    })
    .await
    .ok()
    .flatten()
    .unwrap_or(false)
}
#[cfg(test)]
#[path = "discovery_tests.rs"]
mod discovery_tests;
