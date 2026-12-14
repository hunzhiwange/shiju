use std::path::PathBuf;
use std::sync::LazyLock;

pub const APP: &str = config_runtime_paths::APP_DIR_NAME;
pub const CACHE_VERSION: &str = "21";

#[derive(Debug, Clone)]
pub struct GlobalPaths {
    pub home: PathBuf,
    pub data: PathBuf,
    pub bin: PathBuf,
    pub log: PathBuf,
    pub cache: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
struct PlatformDirs {
    home: PathBuf,
    data: PathBuf,
    cache: PathBuf,
    config: PathBuf,
    state: Option<PathBuf>,
}

#[cfg(not(target_arch = "wasm32"))]
impl From<directories::BaseDirs> for PlatformDirs {
    fn from(base: directories::BaseDirs) -> Self {
        #[allow(deprecated)]
        let state = base.state_dir().map(PathBuf::from);

        Self {
            home: base.home_dir().to_path_buf(),
            data: base.data_dir().to_path_buf(),
            cache: base.cache_dir().to_path_buf(),
            config: base.config_dir().to_path_buf(),
            state,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
static PATHS: LazyLock<GlobalPaths> = LazyLock::new(|| {
    let base = directories::BaseDirs::new().map(PlatformDirs::from);
    #[cfg(test)]
    if let Some(root) = std::env::var_os("VW_MODEL_RECOVERY_TEST_ROOT") {
        let root = PathBuf::from(root);
        assert!(root.is_absolute() && root.is_dir(), "window test root must exist and be absolute");
        let paths = resolve_paths(None, Some(root));
        prepare_paths(&paths);
        return paths;
    }
    let test_home = std::env::var_os("VIBEWINDOW_TEST_HOME").map(PathBuf::from);

    let test_root = std::env::var_os("VIBEWINDOW_TEST_ROOT").map(PathBuf::from);
    let paths = resolve_runtime_paths(base, test_home, test_root);
    prepare_paths(&paths);

    paths
});

#[cfg(not(target_arch = "wasm32"))]
fn resolve_runtime_paths(
    base: Option<PlatformDirs>,
    test_home: Option<PathBuf>,
    test_root: Option<PathBuf>,
) -> GlobalPaths {
    if let Some(root) = test_root {
        assert!(
            root.is_absolute() && root.is_dir(),
            "isolated runtime root must exist and be absolute"
        );
        return resolve_paths(None, Some(root));
    }
    resolve_paths(base, test_home)
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_paths(base: Option<PlatformDirs>, test_home: Option<PathBuf>) -> GlobalPaths {
    let home = test_home
        .or_else(|| base.as_ref().map(|b| b.home.clone()))
        .unwrap_or_else(|| PathBuf::from("."));

    let data = base
        .as_ref()
        .map(|b| b.data.join(APP))
        .unwrap_or_else(|| home.join(".local").join("share").join(APP));
    let cache =
        base.as_ref().map(|b| b.cache.join(APP)).unwrap_or_else(|| home.join(".cache").join(APP));
    let config =
        base.as_ref().map(|b| b.config.join(APP)).unwrap_or_else(|| home.join(".config").join(APP));
    let state = base
        .as_ref()
        .map(|b| b.state.clone().unwrap_or_else(|| b.data.clone()).join(APP))
        .unwrap_or_else(|| home.join(".local").join("state").join(APP));
    let bin = data.join("bin");
    let log = data.join("log");

    GlobalPaths { home, data, bin, log, cache, config, state }
}

#[cfg(not(target_arch = "wasm32"))]
fn prepare_paths(paths: &GlobalPaths) {
    let _ = std::fs::create_dir_all(&paths.data);
    let _ = std::fs::create_dir_all(&paths.config);
    let _ = std::fs::create_dir_all(&paths.state);
    let _ = std::fs::create_dir_all(&paths.log);
    let _ = std::fs::create_dir_all(&paths.bin);
    let _ = std::fs::create_dir_all(&paths.cache);

    let version_path = paths.cache.join("version");
    let version = std::fs::read_to_string(&version_path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "0".to_string());

    if version != CACHE_VERSION {
        if let Ok(entries) = std::fs::read_dir(&paths.cache) {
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
static PATHS: LazyLock<GlobalPaths> = LazyLock::new(|| {
    let home = PathBuf::from("/");
    let data = home.join("data").join(APP);
    let cache = home.join("cache").join(APP);
    let config = home.join("config").join(APP);
    let state = home.join("state").join(APP);
    let bin = data.join("bin");
    let log = data.join("log");

    GlobalPaths { home, data, bin, log, cache, config, state }
});

pub fn paths() -> &'static GlobalPaths {
    &PATHS
}

#[cfg(test)]
mod tests;
