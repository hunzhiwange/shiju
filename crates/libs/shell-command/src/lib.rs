mod environment;
mod command;
mod process;
pub mod windows_path;

pub use environment::{effective_path_env, shell_profile_env_var, resolve_executable, PREFERRED, ACCEPTABLE};
pub use command::{apply_augmented_path_std_command, std_command, std_system_command, apply_git_defaults_std_command, git_std_command};
#[cfg(feature = "shell-tokio")]
pub use command::{apply_augmented_path_tokio_command, tokio_command, tokio_system_command, apply_git_defaults_tokio_command, git_tokio_command};
pub use process::kill_tree;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
