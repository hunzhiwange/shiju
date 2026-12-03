//! Restricted launches for the reviewed Auggie session-model runtime.
use super::*;
use std::path::PathBuf;

#[derive(Clone)]
pub struct AuggieSandbox {
    pub workspace: PathBuf,
    pub home: PathBuf,
    pub launch: PathBuf,
    pub history: PathBuf,
    pub skill_roots: Vec<PathBuf>,
    #[cfg(not(target_os = "linux"))]
    pub relay_port: u16,
    #[cfg(target_os = "linux")]
    pub relay_socket: PathBuf,
}

impl AuggieSandbox {
    #[cfg(target_os = "linux")]
    pub(super) fn command(&self, _executable: &str) -> Result<tokio::process::Command, AcpError> {
        Err(AcpError::Initialize("Restricted Auggie requires its Linux sandbox supervisor".into()))
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn command(&self, executable: &str) -> Result<tokio::process::Command, AcpError> {
        acp_agent_registry::verify_auggie_restricted_executable(executable)
            .map_err(AcpError::Initialize)?;
        let entry = PathBuf::from(executable).canonicalize().map_err(AcpError::Spawn)?;
        let node = shell_command::resolve_executable("node")
            .filter(|path| path.is_absolute())
            .ok_or_else(|| AcpError::Initialize("Restricted Auggie requires Node.js".into()))?
            .canonicalize()
            .map_err(AcpError::Spawn)?;
        if node.starts_with(&self.workspace) {
            return Err(AcpError::Initialize(
                "Auggie Node executable overlaps the workspace".into(),
            ));
        }
        let quote = |path: &std::path::Path| {
            if !path.is_absolute() || path.parent().is_none() {
                return Err(AcpError::Initialize("Invalid Auggie sandbox path".into()));
            }
            let text = path
                .to_str()
                .filter(|text| !text.chars().any(char::is_control))
                .ok_or_else(|| AcpError::Initialize("Invalid Auggie sandbox path".into()))?;
            serde_json::to_string(text).map_err(|error| AcpError::Initialize(error.to_string()))
        };
        let mut roots = String::new();
        for root in
            [&self.workspace, &self.home, &self.history].into_iter().chain(&self.skill_roots)
        {
            roots.push_str(&format!(" (subpath {})", quote(root)?));
        }
        let bridge = entry.with_file_name("session-model.mjs");
        let policy = format!(
            r#"(version 1)
(allow default)
(deny file-read-data)
(allow file-read-data (literal "/") (subpath "/System") (subpath "/usr/lib") (subpath "/usr/share"))
(deny file-read-data (subpath "/System/Volumes/Data"))
(allow file-read-data (literal "/dev/null") (literal "/dev/urandom")
    (literal "/private/etc/hosts") (literal "/private/etc/localtime")
    (literal {}) (literal {}) (literal {}) (literal {}) (literal {}) {roots})
(deny file-write*)
(allow file-write* (subpath {}) (subpath {}) (literal "/dev/null"))
(deny process-fork process-exec)
(allow process-exec (literal {}))
(deny network*)
(allow network-outbound (remote ip "localhost:{}"))
"#,
            quote(&node)?,
            quote(&entry)?,
            quote(&bridge)?,
            quote(&self.launch.join("model.json"))?,
            quote(&self.launch.join("session.json"))?,
            quote(&self.home)?,
            quote(&self.history)?,
            quote(&node)?,
            self.relay_port
        );
        let mut command = tokio::process::Command::new("/usr/bin/sandbox-exec");
        command.current_dir(&self.workspace).arg("-p").arg(policy).arg(node).arg(entry);
        Ok(command)
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
mod linux {
    use super::AuggieSandbox;
    use crate::error::AcpError;
    use acp_host_io::isolated_stdio::{RestrictedStdioPaths, prepare_restricted_stdio};
    use std::fs::{self, File, OpenOptions};
    use std::io;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Path;

    const LAUNCHER: &str = "/app/package/linux-launch.mjs";

    impl AuggieSandbox {
        pub(super) fn required_relay_socket(&self) -> Result<&Path, AcpError> {
            if !self.relay_socket.is_absolute() {
                return Err(AcpError::Initialize("Restricted Auggie requires its private Unix relay socket".into()));
            }
            Ok(&self.relay_socket)
        }

        /// The session owner stages the approved workspace and skills, private
        /// state and config, and the registry-reviewed Node/package/library tree
        /// under `launch/linux`. The installation contract must attest all
        /// executable inputs together. Linux discovery currently denies this.
        pub(in crate::client) fn linux_command(
            &self,
            executable: &str,
        ) -> Result<(tokio::process::Command, File), AcpError> {
            let relay = self.required_relay_socket()?;
            acp_agent_registry::verify_auggie_restricted_executable(executable)
                .map_err(AcpError::Initialize)?;
            acp_agent_registry::verify_fixed_linux_cli_launch("auggie", executable, &["--acp".into()])
                .map_err(AcpError::Initialize)?;
            let stage = self.launch.join("linux");
            let node = stage.join("node");
            if Path::new(executable) != node {
                return Err(AcpError::Initialize("Restricted Auggie requires its reviewed staged Node".into()));
            }

            let stage_lease = claim_stage(&stage).map_err(AcpError::Spawn)?;
            let workspace = stage.join("workspace");
            let skills = stage.join("skills");
            let config = stage.join("config");
            let package = stage.join("package");
            let libraries = stage.join("libraries");
            let state = stage.join("state");
            let history = state.join("history");
            if self.home != state
                || self.history != history
                || !history.symlink_metadata().is_ok_and(|metadata| metadata.is_dir())
                || !(matches!(self.skill_roots.as_slice(), [only] if only == &skills)
                    || (self.skill_roots.is_empty()
                        && fs::read_dir(&skills).map_err(AcpError::Spawn)?.next().is_none()))
            {
                return Err(AcpError::Initialize("Invalid Auggie staged state or skill selection".into()));
            }
            verify_staged_config(&config).map_err(AcpError::Spawn)?;
            for name in ["augment.mjs", "session-model.mjs", "linux-http.mjs", "linux-launch.mjs"] {
                if !package.join(name).symlink_metadata().is_ok_and(|metadata| metadata.is_file()) {
                    return Err(AcpError::Initialize("Missing reviewed Auggie Linux package file".into()));
                }
            }
            for (name, expected) in [
                (
                    "linux-launch.mjs",
                    include_bytes!("../../../../../patches/acp-model-source/auggie/linux-launch.mjs").as_slice(),
                ),
                (
                    "linux-http.mjs",
                    include_bytes!("../../../../../patches/acp-model-source/auggie/linux-http.mjs").as_slice(),
                ),
            ] {
                let file = OpenOptions::new().read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(package.join(name)).map_err(AcpError::Spawn)?;
                use std::io::Read as _;
                let mut bytes = Vec::new();
                file.take(expected.len() as u64 + 1).read_to_end(&mut bytes).map_err(AcpError::Spawn)?;
                if bytes.as_slice() != expected {
                    return Err(AcpError::Initialize("Auggie Linux launcher or relay differs from the reviewed source".into()));
                }
            }
            let paths = RestrictedStdioPaths {
                state: Some(&state),
                skills: Some(&skills),
                config: Some(&config),
                package: Some(&package),
                libraries: Some(&libraries),
                // One mounted socket carries both routes. The request profile
                // owns and revokes the host listener.
                model_socket: Some(relay),
                threads_only: true,
                ..RestrictedStdioPaths::new(&workspace)
            };
            let mut command = prepare_restricted_stdio(&node, &[LAUNCHER.into(), "--acp".into()], paths)
                .map_err(AcpError::Spawn)?;
            command.stderr(std::process::Stdio::null());
            Ok((command, stage_lease))
        }
    }

    pub(super) fn claim_stage(path: &Path) -> io::Result<File> {
        if path.canonicalize()? != path {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Auggie requires a canonical stage path"));
        }
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        let metadata = directory.metadata()?;
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o7777 != 0o700 {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "Auggie stage must be private"));
        }
        if unsafe { libc::flock(directory.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(directory)
    }

    pub(super) fn verify_staged_config(config: &Path) -> io::Result<()> {
        let mut count = 0;
        for entry in fs::read_dir(config)? {
            let entry = entry?;
            let name = entry.file_name();
            let metadata = entry.metadata()?;
            if !matches!(name.to_str(), Some("model.json" | "session.json"))
                || !metadata.is_file()
                || metadata.uid() != unsafe { libc::geteuid() }
                || metadata.mode() & 0o7777 != 0o600
                || metadata.nlink() != 1
            {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "Invalid private Auggie config"));
            }
            count += 1;
        }
        if count != 2 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Missing private Auggie config"));
        }
        Ok(())
    }

}

#[cfg(all(test, target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "auggie_linux_tests.rs"]
mod linux_tests;
