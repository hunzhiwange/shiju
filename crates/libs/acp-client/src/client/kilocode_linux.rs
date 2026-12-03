//! Linux model-only KiloCode supervisor. No host workspace or TCP network.
use super::{AcpError, KilocodeSandbox};
use acp_host_io::isolated_stdio::{
    PrivateStdioRelay, RestrictedStdioPaths, prepare_restricted_stdio,
};
use std::{
    fs,
    os::fd::AsRawFd,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

impl KilocodeSandbox {
    pub fn linux(
        directory: std::path::PathBuf,
        workspace: std::path::PathBuf,
        state: std::path::PathBuf,
        upstream: std::net::SocketAddrV4,
    ) -> Result<Self, AcpError> {
        let relay = PrivateStdioRelay::start(upstream).map_err(AcpError::Spawn)?;
        Ok(Self { directory, workspace, state, relay: std::sync::Arc::new(relay) })
    }

    pub(in crate::client) fn linux_command(
        &self,
        executable: &str,
        args: &[String],
    ) -> Result<(tokio::process::Command, fs::File), AcpError> {
        if args != ["acp", "--pure"] {
            return Err(AcpError::Initialize("Invalid KiloCode Linux arguments".into()));
        }
        let (reviewed, reviewed_args) = acp_agent_registry::reviewed_agent_command("kilocode")
            .map_err(AcpError::Initialize)?
            .ok_or_else(|| AcpError::Initialize("Missing KiloCode Linux runtime".into()))?;
        if reviewed_args != args || Path::new(executable) != Path::new(&reviewed) {
            return Err(AcpError::Initialize("KiloCode Linux requires its reviewed entry".into()));
        }
        acp_agent_registry::verify_fixed_linux_cli_launch("kilocode", executable, args)
            .map_err(AcpError::Initialize)?;
        let stage = self.directory.join("linux");
        let lease = claim_stage(&stage).map_err(AcpError::Spawn)?;
        let workspace = stage.join("workspace");
        if fs::read_dir(&workspace).map_err(AcpError::Spawn)?.next().is_some() {
            return Err(AcpError::Initialize("KiloCode model-only workspace must be empty".into()));
        }
        let config = stage.join("config");
        verify_config(&config).map_err(AcpError::Spawn)?;
        let paths = RestrictedStdioPaths {
            state: Some(&self.state),
            config: Some(&config),
            model_socket: Some(self.relay.socket_path()),
            threads_only: true,
            private_proc: true,
            ..RestrictedStdioPaths::new(&workspace)
        };
        let mut command = prepare_restricted_stdio(
            Path::new(executable),
            &["acp".into(), "--pure".into(), "--shiju-linux-bound".into()],
            paths,
        )
        .map_err(AcpError::Spawn)?;
        command.stderr(std::process::Stdio::null());
        Ok((command, lease))
    }
}

pub(super) fn claim_stage(stage: &Path) -> std::io::Result<fs::File> {
    if stage.canonicalize()? != stage {
        return Err(std::io::Error::other("KiloCode stage must be canonical"));
    }
    let lease = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(stage)?;
    let meta = lease.metadata()?;
    if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o7777 != 0o700 {
        return Err(std::io::Error::other("KiloCode stage must be private"));
    }
    if unsafe { libc::flock(lease.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(lease)
}

pub(super) fn verify_config(config: &Path) -> std::io::Result<()> {
    let names = fs::read_dir(config)?.collect::<Result<Vec<_>, _>>()?;
    if names.len() != 2
        || names.iter().any(|entry| {
            !matches!(entry.file_name().to_str(), Some("bound.json" | "bootstrap.mjs"))
        })
    {
        return Err(std::io::Error::other("Unexpected KiloCode private config"));
    }
    for entry in &names {
        let meta = entry.path().symlink_metadata()?;
        if !meta.is_file()
            || meta.uid() != unsafe { libc::geteuid() }
            || meta.mode() & 0o7777 != 0o600
            || meta.nlink() != 1
        {
            return Err(std::io::Error::other("Insecure KiloCode private config"));
        }
    }
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(config.join("bootstrap.mjs"))?;
    let expected =
        include_bytes!("../../../../../patches/acp-model-source/kilocode/linux-bound.js");
    use std::io::Read;
    let mut bytes = Vec::new();
    (&mut file).take(expected.len() as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.as_slice() != expected {
        return Err(std::io::Error::other("KiloCode bootstrap differs from the reviewed source"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "kilocode_linux_tests.rs"]
mod tests;
