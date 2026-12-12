use std::path::PathBuf;
use crate::environment::{common_executable, effective_path_env, resolve_executable};

pub(crate) const GIT_DEFAULT_ENV: &[(&str, &str)] =
    &[("GIT_PAGER", "cat"), ("GIT_MERGE_AUTOEDIT", "no"), ("GIT_EDITOR", "true")];

fn git_program() -> PathBuf {
    if std::env::var_os("VIBEWINDOW_TEST_PREFER_SYSTEM_GIT").is_some()
        && let Some(found) = common_executable("git")
    {
        return found;
    }

    resolved_program_or_original("git")
}

pub(crate) fn resolved_program_or_original(program: &str) -> PathBuf {
    resolve_executable(program).unwrap_or_else(|| PathBuf::from(program))
}

pub fn apply_augmented_path_std_command(command: &mut std::process::Command) {
    if let Some(path) = effective_path_env() {
        command.env("PATH", path);
    }
}

#[cfg(feature = "shell-tokio")]
pub fn apply_augmented_path_tokio_command(command: &mut tokio::process::Command) {
    if let Some(path) = effective_path_env() {
        command.env("PATH", path);
    }
}

pub fn std_command(program: &str) -> std::process::Command {
    let mut command = std::process::Command::new(resolved_program_or_original(program));
    apply_augmented_path_std_command(&mut command);
    command
}

#[cfg(feature = "shell-tokio")]
pub fn tokio_command(program: &str) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(resolved_program_or_original(program));
    apply_augmented_path_tokio_command(&mut command);
    command
}

pub fn std_system_command(program: &str) -> std::process::Command {
    std::process::Command::new(program)
}

#[cfg(feature = "shell-tokio")]
pub fn tokio_system_command(program: &str) -> tokio::process::Command {
    tokio::process::Command::new(program)
}

pub fn apply_git_defaults_std_command(command: &mut std::process::Command) {
    for (key, value) in GIT_DEFAULT_ENV {
        command.env(key, value);
    }
}

#[cfg(feature = "shell-tokio")]
pub fn apply_git_defaults_tokio_command(command: &mut tokio::process::Command) {
    for (key, value) in GIT_DEFAULT_ENV {
        command.env(key, value);
    }
}

pub fn git_std_command() -> std::process::Command {
    let mut command = std::process::Command::new(git_program());
    apply_augmented_path_std_command(&mut command);
    apply_git_defaults_std_command(&mut command);
    command
}

#[cfg(feature = "shell-tokio")]
pub fn git_tokio_command() -> tokio::process::Command {
    let mut command = tokio::process::Command::new(git_program());
    apply_augmented_path_tokio_command(&mut command);
    apply_git_defaults_tokio_command(&mut command);
    command
}
