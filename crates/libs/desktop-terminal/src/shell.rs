#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    Sh,
    WindowsPowerShell,
    PowerShell,
    Cmd,
}

impl Shell {
    pub fn all() -> Vec<Self> {
        #[cfg(target_arch = "wasm32")]
        return vec![Self::Bash, Self::Zsh];

        #[cfg(not(target_arch = "wasm32"))]
        INSTALLED_SHELLS.iter().map(|(shell, _)| *shell).collect()
    }

    pub fn from_config(key: &str) -> Self {
        let available = Self::all();
        available
            .iter()
            .copied()
            .find(|shell| shell.config_key() == key)
            .or_else(|| available.first().copied())
            .unwrap_or(if cfg!(windows) { Self::WindowsPowerShell } else { Self::Bash })
    }

    pub(crate) fn config_key(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Sh => "sh",
            Self::WindowsPowerShell => "powershell",
            Self::PowerShell => "pwsh",
            Self::Cmd => "cmd",
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resolve(program: &str) -> Option<(Self, &'static Path)> {
        INSTALLED_SHELLS.iter().find_map(|(shell, path)| {
            (<&str>::from(*shell) == program).then_some((*shell, path.as_path()))
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn interactive_args(self) -> &'static [&'static str] {
        match self {
            Self::Bash | Self::Zsh | Self::Sh => &["-il"],
            Self::WindowsPowerShell | Self::PowerShell | Self::Cmd => &[],
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn format_paste_paths(self, paths: &[PathBuf]) -> String {
        let mut text = String::new();
        for path in paths {
            let Some(path) = path.to_str().filter(|path| !path.chars().any(char::is_control)) else {
                continue;
            };
            match self {
                Self::Bash | Self::Zsh | Self::Sh => {
                    text.push('\'');
                    text.push_str(&path.replace('\'', "'\\''"));
                    text.push('\'');
                }
                Self::WindowsPowerShell | Self::PowerShell => {
                    text.push('\'');
                    for ch in path.chars() {
                        if matches!(ch, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
                            text.push(ch);
                        }
                        text.push(ch);
                    }
                    text.push('\'');
                }
                Self::Cmd => {
                    if path.contains(['%', '!', '"']) {
                        continue;
                    }
                    text.push('"');
                    text.push_str(path);
                    text.push('"');
                }
            }
            text.push(' ');
        }
        text
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn command_flag(self) -> &'static str {
        match self {
            Self::Bash | Self::Zsh | Self::Sh => "-lc",
            Self::WindowsPowerShell | Self::PowerShell => "-Command",
            Self::Cmd => "/C",
        }
    }
}

impl Default for Shell {
    fn default() -> Self {
        Self::from_config("bash")
    }
}

impl std::fmt::Display for Shell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::WindowsPowerShell => "Windows PowerShell",
            Self::PowerShell => "PowerShell 7",
            Self::Cmd => "cmd.exe",
            shell => shell.config_key(),
        })
    }
}

impl From<Shell> for &'static str {
    fn from(shell: Shell) -> Self {
        match shell {
            Shell::Bash => "/bin/bash",
            Shell::Zsh => "/bin/zsh",
            Shell::Sh => "/bin/sh",
            Shell::WindowsPowerShell => "powershell.exe",
            Shell::PowerShell => "pwsh.exe",
            Shell::Cmd => "cmd.exe",
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
static INSTALLED_SHELLS: LazyLock<Vec<(Shell, PathBuf)>> = LazyLock::new(|| {
    let candidates: &[Shell] = if cfg!(windows) {
        &[Shell::WindowsPowerShell, Shell::PowerShell, Shell::Cmd]
    } else {
        &[Shell::Bash, Shell::Zsh]
    };
    let mut installed: Vec<_> = candidates
        .iter()
        .copied()
        .filter_map(|shell| find_shell(shell).map(|path| (shell, path)))
        .collect();
    if !cfg!(windows)
        && installed.is_empty()
        && let Some(path) = find_shell(Shell::Sh)
    {
        installed.push((Shell::Sh, path));
    }
    installed
});

#[cfg(all(not(windows), not(target_arch = "wasm32")))]
fn find_shell(shell: Shell) -> Option<PathBuf> {
    let system_path = PathBuf::from(<&str>::from(shell));
    let name = system_path.file_name()?;
    std::env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(|path| path.file_name() == Some(name) && is_executable(path))
        .or_else(|| is_executable(&system_path).then(|| system_path.clone()))
        .or_else(|| find_on_path(name))
}

#[cfg(windows)]
fn find_shell(shell: Shell) -> Option<PathBuf> {
    let path = match shell {
        Shell::WindowsPowerShell => PathBuf::from(std::env::var_os("SystemRoot")?)
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
        Shell::Cmd => PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\cmd.exe"),
        Shell::PowerShell => {
            return std::env::var_os("ProgramFiles")
                .map(|root| PathBuf::from(root).join(r"PowerShell\7\pwsh.exe"))
                .filter(|path| is_executable(path))
                .or_else(|| find_on_path(std::ffi::OsStr::new("pwsh.exe")));
        }
        _ => return None,
    };
    is_executable(&path).then_some(path)
}

#[cfg(not(target_arch = "wasm32"))]
fn find_on_path(name: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| is_executable(path))
}

#[cfg(not(target_arch = "wasm32"))]
fn is_executable(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return metadata.is_file() && metadata.permissions().mode() & 0o111 != 0;
    }
    #[cfg(not(unix))]
    metadata.is_file()
}
