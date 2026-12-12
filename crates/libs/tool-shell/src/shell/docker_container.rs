//! Lifecycle of a single container owned by the managed Shell process host.
use super::{ManagedCommand, termination};
use crate::shell::apply_allowed_shell_environment;
use agent_runtime::DockerRuntime;
use agent_security::SecurityPolicy;
use anyhow::{Context, bail};
use std::{path::Path, process::Stdio, sync::Arc, time::Duration};
use tokio::process::{Child, Command};

pub(in crate::shell) struct DockerContainer {
    name: String,
    security: Arc<SecurityPolicy>,
}

impl DockerContainer {
    pub(in crate::shell) fn create(
        runtime: &DockerRuntime,
        script: &str,
        workdir: &Path,
        security: Arc<SecurityPolicy>,
    ) -> anyhow::Result<ManagedCommand> {
        let name = format!("shiju-shell-{}", uuid::Uuid::new_v4());
        let mut create = runtime.create_shell_container(&name, script, workdir)?;
        apply_allowed_shell_environment(&mut create, &security);
        Ok(ManagedCommand::Docker { create, container: Self { name, security } })
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new("docker");
        cmd.args(args).arg(&self.name).stdin(Stdio::null()).kill_on_drop(true);
        apply_allowed_shell_environment(&mut cmd, &self.security);
        cmd
    }

    pub(super) fn start(&self) -> anyhow::Result<(Child, termination::ProcessTree)> {
        let mut cmd = self.command(&["start", "--attach", "--interactive"]);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        termination::spawn_local(&mut cmd).context("Failed to attach to Docker sandbox")
    }

    pub(super) async fn remove(&self) -> anyhow::Result<()> {
        let output = tokio::time::timeout(
            Duration::from_secs(10),
            self.command(&["rm", "--force"]).output(),
        )
        .await
        .context("Timed out removing Docker sandbox")??;
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() && !stderr.contains("No such container") {
            bail!("docker rm failed for {}: {}", self.name, stderr.trim());
        }
        Ok(())
    }
}
