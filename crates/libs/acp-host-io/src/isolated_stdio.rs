//! ACP host entry points for isolated fixed executables.

pub use process_sandbox::bubblewrap::{
    ISOLATED_UNIX_RELAY_MODEL_CONFIG, ISOLATED_UNIX_RELAY_SOCKET, ISOLATED_UNIX_RELAY_WORKSPACE,
    RESTRICTED_STDIO_CONFIG, RESTRICTED_STDIO_HOME, RESTRICTED_STDIO_LIBRARIES,
    RESTRICTED_STDIO_MCP_SOCKET, RESTRICTED_STDIO_MODEL_SOCKET, RESTRICTED_STDIO_PACKAGE,
    RESTRICTED_STDIO_SKILLS, RESTRICTED_STDIO_WORKSPACE, RestrictedStdioPaths,
    RestrictedWorkspaceWrite, lock_restricted_stdio_exec, open_private_stdio_directory,
};
use process_sandbox::bubblewrap::{
    isolated_stdio_command, isolated_unix_relay_command,
    isolated_unix_relay_with_model_config_command, restricted_stdio_command,
};
use std::ffi::OsString;
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::ExitStatus;
use tokio::net::{TcpStream, UnixListener};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::sync::oneshot;
use tokio::task::{JoinHandle, JoinSet};

/// The sandbox supervisor owns all namespace members. Dropping it requests
/// termination. Call `cancel` to await supervisor reaping.
pub struct IsolatedStdio(Child);

/// Spawn the isolated supervisor. A successful spawn is not a readiness signal:
/// Bubblewrap setup failures produce stderr and a failed exit and never launch
/// the entry outside the sandbox. Use the child's protocol to establish readiness.
pub fn spawn_isolated_stdio(executable: &Path, args: &[OsString]) -> io::Result<IsolatedStdio> {
    spawn(isolated_stdio_command(executable, args)?)
}

/// Spawn a reviewed Linux GNU ELF with staged filesystem views and optional
/// request-owned Unix relay sockets for model and MCP traffic. Omit both
/// sockets for a networkless worker. Keep the staged roots and relays alive
/// through `wait` or `cancel` and use the protocol to establish readiness.
pub fn spawn_restricted_stdio(
    executable: &Path,
    args: &[OsString],
    paths: RestrictedStdioPaths<'_>,
) -> io::Result<IsolatedStdio> {
    spawn(restricted_stdio_command(executable, args, paths)?)
}

/// Prepare a restricted supervisor for callers that already own ACP process
/// lifecycle management. The command creates its own Unix session at spawn.
pub fn prepare_restricted_stdio(
    executable: &Path,
    args: &[OsString],
    paths: RestrictedStdioPaths<'_>,
) -> io::Result<Command> {
    let mut command = Command::from(restricted_stdio_command(executable, args, paths)?);
    command.kill_on_drop(true);
    Ok(command)
}

/// Lifecycle owner for a pathname Unix stream listener forwarding to one
/// caller-owned loopback relay. Existing request authorization stays on the
/// upstream server. The caller must stop this lease before releasing that
/// server and its bound TCP port.
pub struct PrivateStdioRelay {
    task: Option<JoinHandle<()>>,
    stop: Option<oneshot::Sender<()>>,
    _directory: tempfile::TempDir,
    socket: std::path::PathBuf,
}

pub(super) fn verify_relay_parent(path: &Path, allow_sticky: bool) -> io::Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    let mode = metadata.mode();
    if !metadata.is_dir()
        || metadata.uid() != 0
        || (mode & 0o022 != 0 && (!allow_sticky || mode & 0o1000 == 0))
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Private ACP relay requires a root-owned, protected socket parent",
        ));
    }
    Ok(())
}

impl PrivateStdioRelay {
    pub fn start(upstream: SocketAddrV4) -> io::Result<Self> {
        if *upstream.ip() != Ipv4Addr::LOCALHOST || upstream.port() == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected a fixed IPv4 loopback relay"));
        }
        let runtime = tokio::runtime::Handle::try_current().map_err(io::Error::other)?;
        // A pathname Unix socket has a short byte limit, independent of the
        // filesystem limit. Do not inherit TMPDIR for this request endpoint.
        let root = Path::new("/tmp");
        verify_relay_parent(Path::new("/"), false)?;
        verify_relay_parent(root, true)?;
        let directory = tempfile::Builder::new()
            .prefix("shiju-acp-relay-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in(root)?;
        // The protected parent prevents other users from replacing the entry,
        // and chmod restores owner bits even under a restrictive umask.
        std::fs::set_permissions(directory.path(), std::fs::Permissions::from_mode(0o700))?;
        let socket = directory.path().join("relay.sock");
        let listener = UnixListener::bind(&socket)?;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
        let (stop, stopped) = oneshot::channel();
        let task = runtime.spawn(forward_private_relay(listener, upstream, stopped));
        Ok(Self { task: Some(task), stop: Some(stop), _directory: directory, socket })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket
    }

    pub async fn shutdown(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = &mut self.task {
            let _ = task.await;
        }
        self.task = None;
    }
}

impl Drop for PrivateStdioRelay {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

async fn forward_private_relay(
    listener: UnixListener,
    upstream: SocketAddrV4,
    mut stop: oneshot::Receiver<()>,
) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = &mut stop => break,
            _ = connections.join_next(), if !connections.is_empty() => {}
            accepted = listener.accept(), if connections.len() < 16 => {
                let Ok((mut client, _)) = accepted else { break };
                connections.spawn(async move {
                    if let Ok(mut server) = TcpStream::connect(upstream).await {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
                    }
                });
            }
        }
    }
    drop(listener);
    connections.shutdown().await;
}

/// Spawn a caller-reviewed executable with one request-owned Unix relay.
/// Give it the sandbox workspace in its protocol requests. The socket must be
/// owned by the host user with mode 0600 inside a request directory of mode 0700.
/// Establish readiness through the child protocol and keep the listener
/// private and alive for the request. The host remains responsible for grants.
pub fn spawn_isolated_stdio_with_unix_relay(
    executable: &Path,
    args: &[OsString],
    relay_socket: &Path,
) -> io::Result<IsolatedStdio> {
    spawn(isolated_unix_relay_command(executable, args, relay_socket)?)
}

/// Spawn the isolated Unix relay process with one private VT Code model TOML.
/// The child can read `ISOLATED_UNIX_RELAY_MODEL_CONFIG`. Pass that fixed path
/// to `--config` when needed. Keep model credentials in the file and out of argv
/// and environment. The file must be `vtcode.toml` in a canonical 0700 request directory.
pub fn spawn_isolated_stdio_with_unix_relay_and_model_config(
    executable: &Path,
    args: &[OsString],
    relay_socket: &Path,
    model_config: &Path,
) -> io::Result<IsolatedStdio> {
    spawn(isolated_unix_relay_with_model_config_command(
        executable,
        args,
        relay_socket,
        model_config,
    )?)
}

/// Prepare the fixed VT Code supervisor for ACP client lifecycle management.
pub fn vtcode_linux_command(
    executable: &Path,
    relay_socket: &Path,
    model_config: &Path,
) -> io::Result<Command> {
    isolated_unix_relay_with_model_config_command(
        executable,
        &["--config".into(), ISOLATED_UNIX_RELAY_MODEL_CONFIG.into(), "acp".into()],
        relay_socket,
        model_config,
    )
    .map(Command::from)
}

fn spawn(command: std::process::Command) -> io::Result<IsolatedStdio> {
    let mut command = Command::from(command);
    command.kill_on_drop(true);
    command.spawn().map(IsolatedStdio)
}

impl IsolatedStdio {
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.0.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.0.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.0.stderr.take()
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.0.wait().await
    }

    pub async fn cancel(&mut self) -> io::Result<()> {
        self.kill_group();
        self.0.kill().await
    }

    fn kill_group(&self) {
        if let Some(pid) = self.0.id() {
            // The launcher creates its session before executing Bubblewrap.
            // Killing this group also covers cancellation during setup.
            unsafe { libc::kill(-(pid as libc::pid_t), libc::SIGKILL) };
        }
    }
}

impl Drop for IsolatedStdio {
    fn drop(&mut self) {
        self.kill_group();
    }
}

/// Candidate Harn worker under the shared restricted supervisor.
pub mod harn;
