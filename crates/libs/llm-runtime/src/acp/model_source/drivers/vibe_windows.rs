//! History outlives the request credential, scoped by the existing relay identity.
use super::AcpLaunchProfile;
use config_runtime_paths::windows_private_dir::DirectoryGuard;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

fn history(root: &Path, reference: &str) -> anyhow::Result<PathBuf> {
    let digest = reference
        .strip_prefix("vw-session-model:")
        .filter(|value| {
            value.len() == 64 && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
        .ok_or_else(|| anyhow::anyhow!("invalid Windows Vibe session reference"))?;
    let _root = DirectoryGuard::open(root)?;
    let namespace = root.join("acp-vibe-state");
    let _namespace = DirectoryGuard::open_private(&namespace, true)?;
    let scope = namespace.join(digest);
    let _scope = DirectoryGuard::open_private(&scope, true)?;
    let history = scope.join("sessions");
    let _history = DirectoryGuard::open_private(&history, true)?;
    Ok(history)
}

pub(super) fn bind_history(profile: &mut AcpLaunchProfile) -> anyhow::Result<()> {
    let reference =
        crate::acp::model_source::profile::launch_reference(profile.binding.identity())?;
    let root = profile.state_root.as_deref().unwrap_or(profile.directory());
    let history = history(root, &reference)?;
    profile.overlay_environment(HashMap::from([(
        "SHIJU_VIBE_HISTORY".into(),
        history.to_string_lossy().into_owned(),
    )]))?;
    Ok(())
}

#[cfg(test)]
#[path = "vibe_windows_state_tests.rs"]
mod tests;
