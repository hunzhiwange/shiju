use super::{PosixEnvironment, capture_shell_output};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    os::unix::{ffi::OsStringExt, process::CommandExt},
    path::Path,
    process::Command,
    time::Duration,
};

pub const NATIVE_CLI_ENV_KEYS: &[&str] = &[
    "FNM_MULTISHELL_PATH",
    "GOPATH",
    "HOMEBREW_PREFIX",
    "N_PREFIX",
    "NPM_CONFIG_PREFIX",
    "NVM_DIR",
    "OPENCODE_INSTALL_DIR",
    "PNPM_HOME",
    "XDG_BIN_DIR",
];
const RECORD: &str = "SHIJU_NATIVE_CLI_PATH";

/// Run the execution account's shell with a minimal environment and read only
/// exported search-path variables. Shell commands, aliases, and functions stay
/// inside the probe and are never used to launch an application.
pub fn login_shell_environment(
    shell: &Path,
    user: &OsStr,
    env: &mut PosixEnvironment,
    timeout: Duration,
) {
    if !shell.is_absolute() || !env.home.is_absolute() || timeout.is_zero() {
        return;
    }
    let Some(name) = shell.file_name().and_then(OsStr::to_str) else {
        return;
    };
    let modes: &[&str] = match name {
        "zsh" | "fish" | "ksh" => &["-lic"],
        // Login Bash reads one profile. An interactive non-login shell reads
        // .bashrc even when the profile does not source it.
        "bash" => &["-lic", "-ic"],
        "sh" | "dash" => &["-lc"],
        "csh" | "tcsh" => &["-ic"],
        _ => return,
    };
    let variables = NATIVE_CLI_ENV_KEYS
        .iter()
        .map(|key| format!(" \"{dollar}{key}\"", dollar = '$'))
        .collect::<String>();
    let probe = format!(
        r#"/bin/sh -c 'printf "\000"; exec /usr/bin/printf "%s\000" {RECORD} "$PATH"{variables}'"#
    );
    let config =
        ["ZDOTDIR", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME"]
            .into_iter()
            .filter_map(|name| {
                std::env::var_os(name)
                    .filter(|path| Path::new(path).is_absolute())
                    .map(|value| (name, value))
            })
            .collect::<Vec<_>>();
    let Ok(seed_path) = std::env::join_paths(
        std::env::split_paths(&env.path)
            .filter(|path| path.is_absolute())
            .chain(["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(std::path::PathBuf::from)),
    ) else {
        return;
    };
    let mut search_paths = Vec::new();
    let mut discovered = BTreeMap::new();
    for mode in modes {
        let mut command = Command::new(shell);
        // csh/tcsh recognize a login shell by argv[0] when -c is present.
        if matches!(name, "csh" | "tcsh") {
            command.arg0(format!("-{name}"));
        }
        command
            .args([*mode, probe.as_str()])
            .current_dir(&env.home)
            .env_clear()
            .env("HOME", &env.home)
            .env("USER", user)
            .env("LOGNAME", user)
            .env("SHELL", shell)
            .env("TERM", "xterm-256color")
            .env("PATH", &seed_path)
            .envs(config.iter().map(|(name, value)| (*name, value)));
        let Ok(bytes) = capture_shell_output(command, timeout) else {
            continue;
        };
        let Some((path, variables)) = decode(&bytes) else {
            continue;
        };
        for dir in std::env::split_paths(&path).filter(|dir| dir.is_absolute()) {
            if !search_paths.contains(&dir) {
                search_paths.push(dir);
            }
        }
        for (name, value) in variables {
            discovered.entry(name).or_insert(value);
        }
    }
    if !search_paths.is_empty() {
        env.login_path = std::env::join_paths(search_paths).ok();
    }
    env.variables.extend(discovered);
}

fn decode(bytes: &[u8]) -> Option<(OsString, BTreeMap<String, OsString>)> {
    let marker = format!("\0{RECORD}\0");
    let start = bytes.windows(marker.len()).rposition(|window| window == marker.as_bytes())?;
    let mut fields = bytes[start + marker.len()..].split_inclusive(|byte| *byte == 0);
    let mut field =
        || fields.next()?.strip_suffix(&[0]).map(|bytes| OsString::from_vec(bytes.to_vec()));
    let path = field()?;
    let variables = NATIVE_CLI_ENV_KEYS
        .iter()
        .map(|key| Some(((*key).to_owned(), field()?)))
        .collect::<Option<BTreeMap<_, _>>>()?;
    Some((path, variables.into_iter().filter(|(_, value)| !value.is_empty()).collect()))
}
