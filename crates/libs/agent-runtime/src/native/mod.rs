use runtime_types::RuntimeAdapter;
use std::path::{Path, PathBuf};

pub struct NativeRuntime {
    shell: Option<ShellProgram>,
}

mod shell_types {
    use std::path::PathBuf;
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ShellProgram {
        pub kind: ShellKind,
        pub program: PathBuf,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ShellKind {
        Zsh,
        Sh,
        Bash,
        Pwsh,
        PowerShell,
        Cmd,
    }

}

use shell_types::{ShellKind, ShellProgram};

#[cfg(feature = "test-support")]
pub mod test_support {
    pub use super::shell_types::{ShellKind, ShellProgram};

    pub fn is_windows_wsl_bash_launcher(program: &std::path::Path) -> bool {
        super::is_windows_wsl_bash_launcher(program)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellLaunchStyle {
    ZshLoginInteractive,
    Posix,
    BashLogin,
    PowerShell,
    Cmd,
}

impl ShellKind {
    fn as_str(self) -> &'static str {
        match self {
            ShellKind::Zsh => "zsh",
            ShellKind::Sh => "sh",
            ShellKind::Bash => "bash",
            ShellKind::Pwsh => "pwsh",
            ShellKind::PowerShell => "powershell",
            ShellKind::Cmd => "cmd",
        }
    }

    fn launch_style(self) -> ShellLaunchStyle {
        match self {
            ShellKind::Zsh => ShellLaunchStyle::ZshLoginInteractive,
            ShellKind::Sh => ShellLaunchStyle::Posix,
            ShellKind::Bash => ShellLaunchStyle::BashLogin,
            ShellKind::Pwsh | ShellKind::PowerShell => ShellLaunchStyle::PowerShell,
            ShellKind::Cmd => ShellLaunchStyle::Cmd,
        }
    }
}

impl ShellProgram {
    #[cfg(not(target_arch = "wasm32"))]
    fn add_shell_args(&self, process: &mut tokio::process::Command, command: &str) {
        match self.kind.launch_style() {
            ShellLaunchStyle::ZshLoginInteractive => {
                process.args(["-l", "-i", "+m", "-c"]).arg(command);
            }
            ShellLaunchStyle::Posix => {
                process.arg("-c").arg(command);
            }
            ShellLaunchStyle::BashLogin => {
                process.arg("-l").arg("-c").arg(command);
            }
            ShellLaunchStyle::PowerShell => {
                process
                    .arg("-NoLogo")
                    .arg("-NoProfile")
                    .arg("-NonInteractive")
                    .arg("-Command")
                    .arg(format!(
                        "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); \
                         $OutputEncoding = [Console]::OutputEncoding; {command}"
                    ));
            }
            ShellLaunchStyle::Cmd => {
                #[cfg(windows)]
                process.args(["/D", "/S", "/C"]).raw_arg(format!("\"{command}\""));
                #[cfg(not(windows))]
                process.arg("/C").arg(command);
            }
        }
    }
}

fn detect_native_shell() -> Option<ShellProgram> {
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
    #[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
    {
        let comspec = std::env::var_os("COMSPEC").map(PathBuf::from);
        detect_native_shell_with(true, resolve_shell_on_path, comspec, None)
    }
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "windows")))]
    {
        let user_shell = std::env::var_os("SHELL").map(PathBuf::from);
        detect_native_shell_with(false, resolve_shell_on_path, None, user_shell)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_shell_on_path(name: &str) -> Option<PathBuf> {
    which::which(name).ok()
}

fn windows_shell_candidates() -> [(&'static str, ShellKind); 6] {
    [
        ("bash", ShellKind::Bash),
        ("sh", ShellKind::Sh),
        ("pwsh", ShellKind::Pwsh),
        ("powershell", ShellKind::PowerShell),
        ("cmd", ShellKind::Cmd),
        ("cmd.exe", ShellKind::Cmd),
    ]
}

fn unix_shell_candidates() -> [(&'static str, ShellKind); 3] {
    [("zsh", ShellKind::Zsh), ("bash", ShellKind::Bash), ("sh", ShellKind::Sh)]
}

fn detect_native_shell_with<F>(
    is_windows: bool,
    mut resolve: F,
    comspec: Option<PathBuf>,
    user_shell: Option<PathBuf>,
) -> Option<ShellProgram>
where
    F: FnMut(&str) -> Option<PathBuf>,
{
    if is_windows {
        for (name, kind) in windows_shell_candidates() {
            if let Some(program) = resolve(name) {
                if name == "bash" && is_windows_wsl_bash_launcher(&program) {
                    continue;
                }
                return Some(ShellProgram { kind, program });
            }
        }
        if let Some(program) = comspec {
            return Some(ShellProgram { kind: ShellKind::Cmd, program });
        }
        return None;
    }

    if let Some(program) = user_shell
        && let Some(kind) = classify_unix_shell_program(&program) {
            if program.exists() {
                return Some(ShellProgram { kind, program });
            }
        }

    for (name, kind) in unix_shell_candidates() {
        if let Some(program) = resolve(name) {
            return Some(ShellProgram { kind, program });
        }
    }
    None
}

fn classify_unix_shell_program(program: &Path) -> Option<ShellKind> {
    let shell_name = program.file_name()?.to_str()?.to_ascii_lowercase();
    if shell_name.contains("zsh") {
        return Some(ShellKind::Zsh);
    }
    if shell_name.contains("bash") {
        return Some(ShellKind::Bash);
    }
    if shell_name == "sh" {
        return Some(ShellKind::Sh);
    }
    None
}

fn is_windows_wsl_bash_launcher(program: &Path) -> bool {
    let normalized = program.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    normalized.ends_with("\\windows\\system32\\bash.exe")
        || normalized.ends_with("\\windows\\sysnative\\bash.exe")
}

fn missing_shell_error() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Native runtime could not find a usable shell (tried: bash, sh, pwsh, powershell, cmd). \
         Install Git Bash or PowerShell and ensure it is available on PATH."
    }
    #[cfg(not(target_os = "windows"))]
    {
        "Native runtime could not find a usable shell (tried: zsh, bash, sh). \
         Install a POSIX shell and ensure it is available on PATH."
    }
}

fn storage_path_from_home_dir(home_dir: Option<&Path>) -> PathBuf {
    match home_dir {
        Some(home_dir) => config_runtime_paths::home_config_dir(home_dir),
        None => PathBuf::from(config_runtime_paths::HOME_CONFIG_DIR_NAME),
    }
}

impl NativeRuntime {
    pub fn new() -> Self {
        Self { shell: detect_native_shell() }
    }

    #[cfg(windows)]
    pub fn for_powershell() -> Self {
        let shell = [("pwsh", ShellKind::Pwsh), ("powershell", ShellKind::PowerShell)]
            .into_iter()
            .find_map(|(name, kind)| {
                resolve_shell_on_path(name).map(|program| ShellProgram { kind, program })
            });
        Self { shell }
    }

    pub fn selected_shell_kind(&self) -> Option<&'static str> {
        self.shell.as_ref().map(|shell| shell.kind.as_str())
    }

    #[cfg(test)]
    pub(crate) fn selected_shell_program(&self) -> Option<&Path> {
        self.shell.as_ref().map(|shell| shell.program.as_path())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn new_for_test(shell: Option<ShellProgram>) -> Self {
        Self { shell }
    }
}

impl Default for NativeRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeAdapter for NativeRuntime {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "native"
    }

    fn has_shell_access(&self) -> bool {
        self.shell.is_some()
    }

    fn has_filesystem_access(&self) -> bool {
        true
    }

    fn storage_path(&self) -> PathBuf {
        let home_dir =
            directories::UserDirs::new().map(|user_dirs| user_dirs.home_dir().to_owned());
        storage_path_from_home_dir(home_dir.as_deref())
    }

    fn supports_long_running(&self) -> bool {
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn build_shell_command(
        &self,
        command: &str,
        workspace_dir: &Path,
    ) -> anyhow::Result<tokio::process::Command> {
        let shell = self.shell.as_ref().ok_or_else(|| anyhow::anyhow!(missing_shell_error()))?;

        let mut process = tokio::process::Command::new(&shell.program);
        shell.add_shell_args(&mut process, command);
        process.current_dir(workspace_dir);
        Ok(process)
    }
}

#[cfg(test)]
mod tests;
