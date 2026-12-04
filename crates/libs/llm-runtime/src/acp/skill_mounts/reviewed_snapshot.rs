//! Handoff for reviewed Linux adapters that read selected Skill snapshots.
use super::MountedSkills;
use super::super::host::SkillLease;
use model_transport::RelayBinding;
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
    sync::Arc,
};

const SANDBOX_ROOT: &str = "/run/shiju/skills";

/// Owns the captured tree, directory descriptor, and live selected-skill lease.
pub struct ReviewedSkillSnapshot {
    lease: MountedSkills,
    launch: Arc<RelayBinding>,
    selected: BTreeSet<OsString>,
    root: File,
    path: PathBuf,
    _directory: tempfile::TempDir,
}

impl MountedSkills {
    /// Capture the active selection for an already reviewed adapter launch.
    pub fn snapshot_for_reviewed_launch(
        &self,
        launch: Arc<RelayBinding>,
        workspace: &Path,
    ) -> anyhow::Result<ReviewedSkillSnapshot> {
        let scope = self.0.binding();
        let identity = launch.identity();
        anyhow::ensure!(
            self.1.is_some()
                && scope.tenant == serde_json::to_string(&identity.tenant)?
                && scope.project == workspace.canonicalize()?
                && identity.session.rsplit_once(':').is_some_and(|(session, adapter)| {
                    session == scope.session.as_str() && !adapter.is_empty()
                }),
            "Skill snapshot requires its current tenant, workspace and session selection"
        );
        anyhow::ensure!(
            launch.accepts(launch.bearer_token(), identity),
            "Skill snapshot launch was revoked"
        );
        let directory = tempfile::Builder::new()
            .prefix("shiju-reviewed-skills-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()?;
        let path = directory.path().canonicalize()?.join("skills");
        self.snapshot(&path).map_err(|error| anyhow::anyhow!("{error}"))?;
        let root = OpenOptions::new().read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&path)?;
        let selected = fs::read_dir(&path)?
            .map(|entry| -> anyhow::Result<_> {
                let entry = entry?;
                anyhow::ensure!(entry.file_type()?.is_dir(), "Invalid selected skill snapshot root");
                Ok(entry.file_name())
            })
            .collect::<anyhow::Result<BTreeSet<_>>>()?;
        anyhow::ensure!(!selected.is_empty(), "No skills in the selected snapshot");
        let snapshot = ReviewedSkillSnapshot {
            lease: self.clone(), launch, selected, root, path, _directory: directory,
        };
        snapshot.validate()?;
        Ok(snapshot)
    }
}

impl ReviewedSkillSnapshot {
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.launch.accepts(self.launch.bearer_token(), self.launch.identity()),
            "Skill snapshot launch was revoked"
        );
        self.lease.validate().map_err(|error| anyhow::anyhow!("{error}"))?;
        let held = self.root.metadata()?;
        let named = self.path.symlink_metadata()?;
        anyhow::ensure!(
            named.is_dir() && held.dev() == named.dev() && held.ino() == named.ino(),
            "Skill snapshot root was replaced"
        );
        Ok(())
    }

    /// Source for the supervisor's read-only bind mount.
    pub fn mount_source(&self) -> anyhow::Result<&Path> {
        self.validate()?;
        Ok(&self.path)
    }

    pub fn selected_sandbox_directories(&self) -> anyhow::Result<Vec<PathBuf>> {
        self.validate()?;
        Ok(self.selected.iter().map(|name| Path::new(SANDBOX_ROOT).join(name)).collect())
    }

    /// Translate one callback path. The supervisor still owns prompt authentication,
    /// approval, descriptor-relative open, and revalidation before returning data.
    pub fn resolve_read(&self, requested: &Path) -> anyhow::Result<(&File, PathBuf)> {
        let relative = requested.strip_prefix(SANDBOX_ROOT)?;
        let mut parts = relative.components();
        let Some(Component::Normal(skill)) = parts.next() else {
            anyhow::bail!("Skill read requires a selected directory");
        };
        anyhow::ensure!(self.selected.contains(skill), "Skill read is outside the selection");
        anyhow::ensure!(
            parts.clone().next().is_some() && parts.all(|part| matches!(part, Component::Normal(_))),
            "Skill read requires a path below the selected directory"
        );
        self.validate()?;
        let relative = relative.components().map(|part| part.as_os_str()).collect();
        Ok((&self.root, relative))
    }
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
impl acp_client::SigitSkillSnapshot for ReviewedSkillSnapshot {
    fn mount_source(&self) -> std::io::Result<&Path> {
        self.mount_source().map_err(std::io::Error::other)
    }

    fn selected_sandbox_directories(&self) -> std::io::Result<Vec<PathBuf>> {
        self.selected_sandbox_directories().map_err(std::io::Error::other)
    }

    fn resolve_read(&self, path: &Path) -> std::io::Result<(&File, PathBuf)> {
        self.resolve_read(path).map_err(std::io::Error::other)
    }
}

#[cfg(test)]
#[path = "reviewed_snapshot_tests.rs"]
mod tests;
