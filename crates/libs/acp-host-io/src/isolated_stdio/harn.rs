//! Candidate native Harn command under the shared networkless GNU supervisor.
//! This is not a driver registration or installation-review bypass.
use super::{RestrictedStdioPaths, RestrictedWorkspaceWrite, prepare_restricted_stdio};
use std::{io, path::Path};

/// Prepare only the native worker. The caller retains ACP control and permission
/// translation on the host; `builtin_call` must not be treated as a generic tool.
/// Keep the reviewed executable, private staged data and relay leases alive until
/// the supervisor is reaped. No Python interpreter or shell enters the sandbox.
pub fn prepare(
    executable: &Path,
    workspace: &Path,
    state: &Path,
    config: &Path,
    model_socket: &Path,
) -> io::Result<tokio::process::Command> {
    // Provenance belongs to the registry/session owner. These are fixed data
    // names consumed by the patched native startup, never runtime-supplied args.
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
    // Harn loads the private token before starting runtime threads and then
    // installs a synchronized exec lock on top of this inherited seccomp filter.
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

/// Owns the sandbox supervisor and the host's read-only ACP control translator.
/// Installation, model capability and registry review remain the caller's gates.
pub struct Worker {
    process: super::IsolatedStdio,
    bridge: Option<tokio::task::JoinHandle<io::Result<()>>>,
    stream: Option<tokio::io::DuplexStream>,
}

impl Worker {
    /// Spawn only after verifying the native artifact and staging the approved
    /// workspace snapshot. No ambient configuration or account material is copied.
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
            // EOF, malformed frames and host disconnect all revoke this worker.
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
        // IsolatedStdio drops next and kills this supervisor's own process group.
    }
}
