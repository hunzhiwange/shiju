use runtime_types::RuntimeAdapter;
use config_security::DockerSandboxConfig;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DockerRuntime {
    config: DockerSandboxConfig,
}

impl DockerRuntime {
    pub fn new(config: DockerSandboxConfig) -> Self {
        Self { config }
    }

    fn workspace_mount_path(&self, workspace_dir: &Path) -> Result<PathBuf> {
        let resolved = workspace_dir.canonicalize().unwrap_or_else(|_| workspace_dir.to_path_buf());

        if !resolved.is_absolute() {
            anyhow::bail!(
                "Docker runtime requires an absolute workspace path, got: {}",
                resolved.display()
            );
        }

        if resolved == Path::new("/") {
            anyhow::bail!("Refusing to mount filesystem root (/) into docker runtime");
        }

        if self.config.allowed_workspace_roots.is_empty() {
            return Ok(resolved);
        }

        let allowed = self.config.allowed_workspace_roots.iter().any(|root| {
            let root_path = Path::new(root).canonicalize().unwrap_or_else(|_| PathBuf::from(root));
            resolved.starts_with(root_path)
        });

        if !allowed {
            anyhow::bail!(
                "Workspace path {} is not in security.sandbox.docker.allowed_workspace_roots",
                resolved.display()
            );
        }

        Ok(resolved)
    }
}

impl RuntimeAdapter for DockerRuntime {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "docker"
    }

    fn has_shell_access(&self) -> bool {
        true
    }

    fn has_filesystem_access(&self) -> bool {
        self.config.mount_workspace
    }

    fn storage_path(&self) -> PathBuf {
        if self.config.mount_workspace {
            PathBuf::from("/workspace").join(config_runtime_paths::HOME_CONFIG_DIR_NAME)
        } else {
            PathBuf::from("/tmp").join(config_runtime_paths::HOME_CONFIG_DIR_NAME)
        }
    }

    fn supports_long_running(&self) -> bool {
        false
    }

    fn memory_budget(&self) -> u64 {
        self.config.memory_limit_mb.map_or(0, |mb| mb.saturating_mul(1024 * 1024))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn build_shell_command(
        &self,
        command: &str,
        workspace_dir: &Path,
    ) -> anyhow::Result<tokio::process::Command> {
        let mut process = tokio::process::Command::new("docker");
        process.arg("run");
        self.configure_shell_command(&mut process, command, workspace_dir)?;
        Ok(process)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl DockerRuntime {
    pub fn create_shell_container(
        &self,
        name: &str,
        command: &str,
        workspace_dir: &Path,
    ) -> anyhow::Result<tokio::process::Command> {
        let mut process = tokio::process::Command::new("docker");
        process.args(["create", "--name", name]);
        self.configure_shell_command(&mut process, command, workspace_dir)?;
        Ok(process)
    }

    fn configure_shell_command(
        &self,
        process: &mut tokio::process::Command,
        command: &str,
        workspace_dir: &Path,
    ) -> anyhow::Result<()> {
        process.args(["--rm", "--init", "--interactive"]);

        process.args(["--network", "none"]);

        if let Some(memory_limit_mb) = self.config.memory_limit_mb.filter(|mb| *mb > 0) {
            process.arg("--memory").arg(format!("{memory_limit_mb}m"));
        }

        if let Some(cpu_limit) = self.config.cpu_limit.filter(|cpus| *cpus > 0.0) {
            process.arg("--cpus").arg(cpu_limit.to_string());
        }

        if self.config.read_only_rootfs {
            process.arg("--read-only");
        }

        if self.config.mount_workspace {
            let host_workspace = self.workspace_mount_path(workspace_dir).with_context(|| {
                format!("Failed to validate workspace mount path {}", workspace_dir.display())
            })?;

            process
                .arg("--volume")
                .arg(format!("{}:/workspace:rw", host_workspace.display()))
                .arg("--workdir")
                .arg("/workspace");
        }

        process.arg("--").arg(self.config.image.trim()).arg("sh").arg("-c").arg(command);

        Ok(())
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
