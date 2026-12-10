use super::Host;
use std::{
    ffi::{CStr, OsString},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use vw_agent_apps::apps::discovery::posix::{
    NATIVE_CLI_ENV_KEYS, PosixEnvironment, build_tool_search_paths, login_shell_environment,
};

const PATH_LIMIT: usize = 64; // LocalReadEnvironment's discovery root limit.
const SNAPSHOT_AGE: Duration = Duration::from_secs(3);
type CachedProfile = (Instant, Arc<PosixEnvironment>);
static PROFILE: Mutex<Option<CachedProfile>> = Mutex::new(None);

pub(super) fn search_paths(host: &Host, tool: &str) -> Vec<PathBuf> {
    let profile = shell_profile(&host.home);
    let managed = agent_paths::paths().config.join("apps/bin");
    let shell_paths = profile.login_path.iter().flat_map(|path| std::env::split_paths(path));
    let candidates = shell_paths
        .chain(host.search_paths.iter().cloned())
        .chain(build_tool_search_paths(tool, &profile));
    let mut paths = Vec::new();
    for mut candidate in candidates {
        if !candidate.is_absolute() {
            continue;
        }
        if candidate.components().any(|component| component == std::path::Component::ParentDir) {
            let Ok(resolved) = candidate.canonicalize() else {
                continue;
            };
            candidate = resolved;
        }
        if candidate.is_dir() && !paths.contains(&candidate) {
            paths.push(candidate);
            if paths.len() == PATH_LIMIT - 1 {
                break;
            }
        }
    }
    // Keep the managed prefix discoverable even with a very long shell PATH.
    if !paths.contains(&managed) {
        paths.push(managed);
    }
    paths
}

fn shell_profile(home: &Path) -> Arc<PosixEnvironment> {
    // A catalog reads several apps in parallel. Share that shell probe without
    // keeping its result for the lifetime of the gateway.
    let mut cache = PROFILE.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((measured, profile)) = cache.as_ref()
        && profile.home == home
        && measured.elapsed() < SNAPSHOT_AGE
    {
        return Arc::clone(profile);
    }
    let mut profile = PosixEnvironment {
        home: home.to_owned(),
        path: std::env::var_os("PATH")
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| "/usr/bin:/bin:/usr/sbin:/sbin".into()),
        login_path: None,
        variables: NATIVE_CLI_ENV_KEYS
            .iter()
            .filter_map(|key| std::env::var_os(key).map(|value| ((*key).to_owned(), value)))
            .collect(),
    };
    if let Some((shell, user)) = local_login_shell(home) {
        login_shell_environment(&shell, &user, &mut profile, Duration::from_secs(2));
    }
    let profile = Arc::new(profile);
    *cache = Some((Instant::now(), Arc::clone(&profile)));
    profile
}

fn local_login_shell(home: &Path) -> Option<(PathBuf, OsString)> {
    // Account information comes from the OS, even when a LaunchAgent has no
    // SHELL variable. Never run user startup files in an elevated gateway.
    let uid = unsafe { libc::geteuid() };
    if uid == 0 || uid != unsafe { libc::getuid() } || unsafe { libc::getgid() != libc::getegid() }
    {
        return None;
    }
    let mut account = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut buffer = vec![0u8; 65536];
    let mut found = std::ptr::null_mut();
    // SAFETY: getpwuid_r initializes the record and stores its strings in buffer.
    let status = unsafe {
        libc::getpwuid_r(
            uid,
            account.as_mut_ptr(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            &mut found,
        )
    };
    if status != 0 || found.is_null() {
        return None;
    }
    let account = unsafe { account.assume_init() };
    if account.pw_dir.is_null() || account.pw_shell.is_null() || account.pw_name.is_null() {
        return None;
    }
    // SAFETY: the successful lookup supplied NUL-terminated strings in buffer.
    let account_home = Path::new(std::ffi::OsStr::from_bytes(
        unsafe { CStr::from_ptr(account.pw_dir) }.to_bytes(),
    ));
    if account_home.canonicalize().ok()? != home.canonicalize().ok()? {
        return None;
    }
    let shell = PathBuf::from(std::ffi::OsStr::from_bytes(
        unsafe { CStr::from_ptr(account.pw_shell) }.to_bytes(),
    ));
    let user = std::ffi::OsStr::from_bytes(unsafe { CStr::from_ptr(account.pw_name) }.to_bytes())
        .to_owned();
    Some((shell, user))
}
