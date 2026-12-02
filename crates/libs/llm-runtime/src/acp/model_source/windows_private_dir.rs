//! Windows ACP launch and state directory boundary.

use std::path::Path;

pub(super) use config_runtime_paths::windows_private_dir::{
    PrivateTempDir, validate_file_name, verify_credential_file,
};

pub(super) fn create_or_verify(path: &Path) -> anyhow::Result<()> {
    Ok(config_runtime_paths::windows_private_dir::create_or_verify(path)?)
}

pub(super) fn secure_new_temporary_directory(
    parent: &Path,
    prefix: &str,
) -> anyhow::Result<PrivateTempDir> {
    Ok(PrivateTempDir::new_in(parent, prefix)?)
}

#[cfg(test)]
#[path = "windows_private_dir_tests.rs"]
mod tests;
