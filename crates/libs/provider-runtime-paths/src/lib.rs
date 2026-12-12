use once_cell::sync::Lazy;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;

pub const APP: &str = config_runtime_paths::APP_DIR_NAME;
pub const CACHE_VERSION: &str = "21";

#[derive(Debug, Clone)]
pub struct GlobalPaths {
    pub home: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
static PATHS: Lazy<GlobalPaths> = Lazy::new(|| {
    let base = directories::BaseDirs::new();
    let home = std::env::var_os("VIBEWINDOW_TEST_HOME")
        .map(PathBuf::from)
        .or_else(|| base.as_ref().map(|b| b.home_dir().to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));

    let data = base
        .as_ref()
        .map(|b| b.data_dir().join(APP))
        .unwrap_or_else(|| home.join(".local").join("share").join(APP));
    let cache = base
        .as_ref()
        .map(|b| b.cache_dir().join(APP))
        .unwrap_or_else(|| home.join(".cache").join(APP));

    let _ = std::fs::create_dir_all(&data);
    let _ = std::fs::create_dir_all(&cache);

    ensure_cache_version(&cache);

    GlobalPaths { home, data, cache }
});

#[cfg(not(target_arch = "wasm32"))]
fn ensure_cache_version(cache: &Path) {
    let version_path = cache.join("version");
    let version = std::fs::read_to_string(&version_path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "0".to_string());

    if version != CACHE_VERSION {
        if let Ok(entries) = std::fs::read_dir(cache) {
            for entry in entries.flatten() {
                let p = entry.path();
                let _ =
                    if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            }
        }
        let _ = std::fs::write(&version_path, CACHE_VERSION);
    }
}

#[cfg(target_arch = "wasm32")]
static PATHS: Lazy<GlobalPaths> = Lazy::new(|| {
    let home = PathBuf::from("/");
    let data = home.join("data").join(APP);
    let cache = home.join("cache").join(APP);
    GlobalPaths { home, data, cache }
});

pub fn paths() -> &'static GlobalPaths {
    &PATHS
}

#[cfg(test)]
#[path = "global_tests.rs"]
mod global_tests;
