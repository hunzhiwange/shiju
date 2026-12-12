use super::{RestrictedStdioPaths, RestrictedWorkspaceWrite, prepare_restricted_stdio};
use std::{io, path::Path};

pub fn prepare(
    executable: &Path,
    workspace: &Path,
    state: &Path,
    config: &Path,
    model_socket: &Path,
) -> io::Result<tokio::process::Command> {
    for name in ["harn.json", "providers.toml", "agent.harn"] {
        let path = config.join(name);
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || path.canonicalize()? != path {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Harn restricted config must contain regular fixed files",
            ));
        }
    }
    if std::fs::read_dir(config)?.collect::<io::Result<Vec<_>>>()?.len() != 3 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unexpected Harn restricted configuration file",
        ));
    }
    let paths = RestrictedStdioPaths {
        workspace_write: RestrictedWorkspaceWrite::ReadOnly,
        state: Some(state),
        config: Some(config),
        model_socket: Some(model_socket),
        threads_only: true,
        ..RestrictedStdioPaths::new(workspace)
    };
    prepare_restricted_stdio(
        executable,
        &[
            "serve".into(),
            "acp".into(),
            "--session-environment".into(),
            "isolated".into(),
            "/run/shiju/config/agent.harn".into(),
        ],
        paths,
    )
}

#[cfg(test)]
#[path = "harn_tests.rs"]
mod tests;

#[path = "harn_control.rs"]
mod control;

pub struct Worker {
    process: super::IsolatedStdio,
    bridge: Option<tokio::task::JoinHandle<io::Result<()>>>,
    stream: Option<tokio::io::DuplexStream>,
}

impl Worker {
    pub fn spawn(
        executable: &Path,
        host_workspace: &Path,
        workspace: &Path,
        state: &Path,
        config: &Path,
        model_socket: &Path,
    ) -> io::Result<Self> {
        tokio::runtime::Handle::try_current().map_err(io::Error::other)?;
        let host_workspace = host_workspace.canonicalize()?;
        if !host_workspace.is_dir() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid Harn host workspace"));
        }
        let mut command = prepare(executable, workspace, state, config, model_socket)?;
        command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        let mut process = super::IsolatedStdio(command.spawn()?);
        let input = process.take_stdin().ok_or_else(|| io::Error::other("Missing Harn stdin"))?;
        let output =
            process.take_stdout().ok_or_else(|| io::Error::other("Missing Harn stdout"))?;
        let (client, host) = tokio::io::duplex(64 * 1024);
        let pid = process.0.id();
        let bridge = tokio::spawn(async move {
            let result = control::bridge(host, output, input, host_workspace).await;
            if let Some(pid) = pid {
                unsafe {
                    libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
                }
            }
            result
        });
        Ok(Self { process, bridge: Some(bridge), stream: Some(client) })
    }

    pub fn id(&self) -> Option<u32> {
        self.process.0.id()
    }

    pub fn take_stream(&mut self) -> Option<tokio::io::DuplexStream> {
        self.stream.take()
    }

    pub async fn cancel(&mut self) -> io::Result<()> {
        if let Some(task) = self.bridge.take() {
            task.abort();
            let _ = task.await;
        }
        self.process.kill_group();
        self.process.wait().await.map(|_| ())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(task) = self.bridge.take() {
            task.abort();
        }
    }
}
