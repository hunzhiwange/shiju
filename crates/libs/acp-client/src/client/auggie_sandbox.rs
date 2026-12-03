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
    #[cfg(target_os = "linux")]
    pub launch_directory: std::sync::Weak<tempfile::TempDir>,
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

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod linux {
    use super::AuggieSandbox;
    use crate::auggie_linux_io::{HistoryLease, ProcessLease};
    use crate::error::AcpError;
    use acp_host_io::isolated_stdio::{RestrictedStdioPaths, prepare_restricted_stdio};
    use std::fs::{self, File, OpenOptions};
    use std::io;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Path;

    const LAUNCHER: &str = "/app/package/linux-launch.mjs";

    pub(in crate::client) struct AuggieRunLease {
        _stage: File,
        history: HistoryLease,
        _directory: std::sync::Arc<tempfile::TempDir>,
    }
    impl ProcessLease for AuggieRunLease {
        fn started(&mut self) {
            self.history.started();
        }
        fn reaped(&mut self) {
            self.history.reaped();
        }
    }

    impl AuggieSandbox {
        pub(super) fn required_relay_socket(&self) -> Result<&Path, AcpError> {
            if !self.relay_socket.is_absolute() {
                return Err(AcpError::Initialize(
                    "Restricted Auggie requires its private Unix relay socket".into(),
                ));
            }
            Ok(&self.relay_socket)
        }

        /// The session owner stages the approved workspace and skills, private
        /// state and config, and the registry-reviewed Node/package/library tree
        /// under `launch/linux`. The installation contract must attest all
        /// executable inputs together; discovery and derivation revalidate that contract.
        pub(in crate::client) fn linux_command(
            &self,
            executable: &str,
            reference: &str,
        ) -> Result<(tokio::process::Command, AuggieRunLease), AcpError> {
            let relay = self.required_relay_socket()?;
            let directory = self.launch_directory.upgrade().ok_or_else(|| {
                AcpError::Initialize("Auggie launch directory owner is gone".into())
            })?;
            if directory.path().canonicalize().ok().as_deref() != Some(self.launch.as_path()) {
                return Err(AcpError::Initialize(
                    "Auggie launch directory does not match its owner".into(),
                ));
            }
            acp_agent_registry::verify_auggie_restricted_executable(executable)
                .map_err(AcpError::Initialize)?;
            acp_agent_registry::verify_fixed_linux_cli_launch(
                "auggie",
                executable,
                &["--acp".into()],
            )
            .map_err(AcpError::Initialize)?;
            let stage = self.launch.join("linux");
            let node = stage.join("node");
            if Path::new(executable) != node {
                return Err(AcpError::Initialize(
                    "Restricted Auggie requires its reviewed staged Node".into(),
                ));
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
                return Err(AcpError::Initialize(
                    "Invalid Auggie staged state or skill selection".into(),
                ));
            }
            verify_staged_config(&config).map_err(AcpError::Spawn)?;
            for name in [
                "augment.mjs",
                "session-model.mjs",
                "linux-http.mjs",
                "linux-launch.mjs",
                "linux-mcp.mjs",
                "native/exec-lock.node",
                "node",
            ] {
                if !package.join(name).symlink_metadata().is_ok_and(|metadata| metadata.is_file()) {
                    return Err(AcpError::Initialize(
                        "Missing reviewed Auggie Linux package file".into(),
                    ));
                }
            }
            for (name, expected) in [
                (
                    "linux-launch.mjs",
                    include_bytes!(
                        "../../../../../patches/acp-model-source/auggie/linux-launch.mjs"
                    )
                    .as_slice(),
                ),
                (
                    "linux-http.mjs",
                    include_bytes!("../../../../../patches/acp-model-source/auggie/linux-http.mjs")
                        .as_slice(),
                ),
                (
                    "linux-mcp.mjs",
                    include_bytes!("../../../../../patches/acp-model-source/auggie/linux-mcp.mjs")
                        .as_slice(),
                ),
            ] {
                let file = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(package.join(name))
                    .map_err(AcpError::Spawn)?;
                use std::io::Read as _;
                let mut bytes = Vec::new();
                file.take(expected.len() as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(AcpError::Spawn)?;
                if bytes.as_slice() != expected {
                    return Err(AcpError::Initialize(
                        "Auggie Linux launcher or relay differs from the reviewed source".into(),
                    ));
                }
            }
            let marker = self.launch.join("auggie-history.json");
            let input = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(marker)
                .map_err(AcpError::Spawn)?;
            let metadata = input.metadata().map_err(AcpError::Spawn)?;
            if !metadata.is_file()
                || metadata.uid() != unsafe { libc::geteuid() }
                || metadata.nlink() != 1
                || metadata.mode() & 0o7777 != 0o600
                || metadata.len() > 8192
            {
                return Err(AcpError::Initialize("Invalid Auggie private history binding".into()));
            }
            let marker: serde_json::Value = serde_json::from_reader(input)
                .map_err(|_| AcpError::Initialize("Invalid Auggie history binding".into()))?;
            let root = marker["root"]
                .as_str()
                .map(std::path::PathBuf::from)
                .ok_or_else(|| AcpError::Initialize("Missing Auggie history root".into()))?;
            if marker["reference"].as_str() != Some(reference)
                || reference.strip_prefix("vw-session-model:")
                    != root.file_name().and_then(|name| name.to_str())
                || root.parent().and_then(Path::file_name).and_then(|name| name.to_str())
                    != Some("acp-auggie-state")
            {
                return Err(AcpError::Initialize(
                    "Auggie history belongs to another session binding".into(),
                ));
            }
            let checkpoint =
                HistoryLease::restore(root, history.clone()).map_err(AcpError::Spawn)?;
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
            let loader = if cfg!(target_arch = "x86_64") {
                "ld-linux-x86-64.so.2"
            } else {
                "ld-linux-aarch64.so.1"
            };
            let mut command = prepare_restricted_stdio(
                &libraries.join(loader),
                &[
                    "--inhibit-cache".into(),
                    "--library-path".into(),
                    "/app/libraries".into(),
                    "/app/package/node".into(),
                    LAUNCHER.into(),
                    "--acp".into(),
                ],
                paths,
            )
            .map_err(AcpError::Spawn)?;
            command.stderr(std::process::Stdio::null());
            Ok((
                command,
                AuggieRunLease { _stage: stage_lease, history: checkpoint, _directory: directory },
            ))
        }
    }

    pub(super) fn claim_stage(path: &Path) -> io::Result<File> {
        if path.canonicalize()? != path {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Auggie requires a canonical stage path",
            ));
        }
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        let metadata = directory.metadata()?;
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o7777 != 0o700 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Auggie stage must be private",
            ));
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
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Invalid private Auggie config",
                ));
            }
            count += 1;
        }
        if count != 2 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Missing private Auggie config",
            ));
        }
        Ok(())
    }
}

#[cfg(all(
    test,
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[path = "auggie_linux_tests.rs"]
mod linux_tests;
