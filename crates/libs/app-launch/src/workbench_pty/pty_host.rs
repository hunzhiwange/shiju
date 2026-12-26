use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs::{self, DirBuilder, File, OpenOptions, Permissions},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, RawFd},
        unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
            process::ExitStatusExt,
        },
    },
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{ProgramStatus, PtyOutput, PtySize, WorkbenchPty};

pub const WORKBENCH_PTY_HOST_COMMAND: &str = "__workbench-pty-host";

const DAEMON_FLAG: &str = "--daemon";
const PROTOCOL_VERSION: u32 = 1;
const STORE_DIRECTORY: &str = "cli-workbench";
const LOCK_FILE: &str = "pty-host.lock";
const AUTH_FILE: &str = "pty-host.auth";
const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
const DETACHED_EXITED_TTL: Duration = Duration::from_secs(600);
const MAX_HOSTED_SESSIONS: usize = 1024;
const MAX_CONCURRENT_CONNECTIONS: usize = 512;
const MAX_HEADER_BYTES: usize = 256 * 1024;
const MAX_PAYLOAD_BYTES: usize = 512 * 1024;
const MAX_WAIT_MS: u64 = 15_000;
const READ_POLL_SLICE: Duration = Duration::from_millis(200);
const IO_TIMEOUT: Duration = Duration::from_secs(20);
const STARTUP_WAIT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommandSpec {
    program_b64: String,
    args_b64: Vec<String>,
    cwd_b64: String,
    envs_b64: Vec<(String, String)>,
}

impl CommandSpec {
    pub fn from_command(command: &Command) -> io::Result<Self> {
        let cwd =
            command.get_current_dir().filter(|cwd| cwd.is_absolute() && cwd.is_dir()).ok_or_else(
                || io::Error::new(io::ErrorKind::InvalidInput, "validated launch cwd required"),
            )?;
        let encode = |value: &OsStr| BASE64.encode(value.as_bytes());
        let envs_b64 = command
            .get_envs()
            .filter_map(|(key, value)| value.map(|val| (encode(key), encode(val))))
            .collect();
        Ok(Self {
            program_b64: encode(command.get_program()),
            args_b64: command.get_args().map(encode).collect(),
            cwd_b64: encode(cwd.as_os_str()),
            envs_b64,
        })
    }

    fn to_command(&self) -> io::Result<Command> {
        let decode = |encoded: &str| -> io::Result<OsString> {
            BASE64.decode(encoded).map(OsString::from_vec).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidInput, "invalid base64 command field")
            })
        };
        let program = decode(&self.program_b64)?;
        let cwd = PathBuf::from(decode(&self.cwd_b64)?);
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "validated launch cwd required",
            ));
        }
        let mut command = Command::new(program);
        command.current_dir(cwd).env_clear();
        for arg in &self.args_b64 {
            command.arg(decode(arg)?);
        }
        for (key, value) in &self.envs_b64 {
            command.env(decode(key)?, decode(value)?);
        }
        Ok(command)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostedSessionSummary {
    pub id: String,
    pub pid: u32,
    pub exit_raw: Option<i32>,
    pub metadata: serde_json::Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgramStatusWire {
    Idle,
    Working,
    Blocked,
}

impl From<ProgramStatus> for ProgramStatusWire {
    fn from(value: ProgramStatus) -> Self {
        match value {
            ProgramStatus::Idle => Self::Idle,
            ProgramStatus::Working => Self::Working,
            ProgramStatus::Blocked => Self::Blocked,
        }
    }
}

impl From<ProgramStatusWire> for ProgramStatus {
    fn from(value: ProgramStatusWire) -> Self {
        match value {
            ProgramStatusWire::Idle => Self::Idle,
            ProgramStatusWire::Working => Self::Working,
            ProgramStatusWire::Blocked => Self::Blocked,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostedStatus {
    pub exit_raw: Option<i32>,
    pub program_status: Option<ProgramStatusWire>,
    pub terminal_title: Option<String>,
}

impl HostedStatus {
    pub fn exit_status(&self) -> Option<ExitStatus> {
        self.exit_raw.map(ExitStatus::from_raw)
    }

    pub fn program_status(&self) -> Option<ProgramStatus> {
        self.program_status.map(ProgramStatus::from)
    }
}

#[derive(Serialize, Deserialize)]
struct RequestEnvelope {
    version: u32,
    auth: String,
    request: HostRequest,
}

#[derive(Serialize)]
struct OutboundEnvelope<'a> {
    version: u32,
    auth: &'a str,
    request: &'a HostRequest,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum HostRequest {
    Ping,
    List,
    Spawn { id: String, spec: CommandSpec, rows: u16, cols: u16, metadata: serde_json::Value },
    UpdateMetadata { id: String, metadata: serde_json::Value },
    Status { id: String, app_id: Option<String> },
    Read { id: String, cursor: u64, wait_ms: u64 },
    Write { id: String, size: Option<(u16, u16)> },
    Stop { id: String },
    Remove { id: String },
}

impl HostRequest {
    fn is_idempotent(&self) -> bool {
        matches!(
            self,
            Self::Ping
                | Self::List
                | Self::UpdateMetadata { .. }
                | Self::Status { .. }
                | Self::Read { .. }
        )
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum HostResponse {
    Pong,
    Ack,
    Sessions { sessions: Vec<HostedSessionSummary> },
    Spawned { pid: u32 },
    SessionStatus(HostedStatus),
    Output { start: u64, next: u64, truncated: bool, finished: bool },
    Written { count: usize },
    Stopped { exit_raw: i32 },
    Error { kind: WireErrorKind, message: String },
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WireErrorKind {
    NotFound,
    InvalidInput,
    BrokenPipe,
    PermissionDenied,
    AlreadyExists,
    Other,
}

impl WireErrorKind {
    fn from_io(kind: io::ErrorKind) -> Self {
        match kind {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::InvalidInput => Self::InvalidInput,
            io::ErrorKind::BrokenPipe => Self::BrokenPipe,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            io::ErrorKind::AlreadyExists => Self::AlreadyExists,
            _ => Self::Other,
        }
    }

    fn into_io(self, message: String) -> io::Error {
        let kind = match self {
            Self::NotFound => io::ErrorKind::NotFound,
            Self::InvalidInput => io::ErrorKind::InvalidInput,
            Self::BrokenPipe => io::ErrorKind::BrokenPipe,
            Self::PermissionDenied => io::ErrorKind::PermissionDenied,
            Self::AlreadyExists => io::ErrorKind::AlreadyExists,
            Self::Other => io::ErrorKind::Other,
        };
        io::Error::new(kind, message)
    }
}

/// Intercepts `<bin> __workbench-pty-host [--daemon] <state_root>` before starting heavy runtimes.
pub fn try_run_from_args() -> Option<u8> {
    let mut args = std::env::args_os();
    let _exe = args.next()?;
    if args.next().as_deref() != Some(OsStr::new(WORKBENCH_PTY_HOST_COMMAND)) {
        return None;
    }
    let first = match args.next() {
        Some(value) => value,
        None => return Some(2),
    };
    let (daemonize, state_root) = if first == OsStr::new(DAEMON_FLAG) {
        match (args.next(), args.next()) {
            (Some(root), None) => (true, PathBuf::from(root)),
            _ => return Some(2),
        }
    } else if args.next().is_none() {
        (false, PathBuf::from(first))
    } else {
        return Some(2);
    };
    if daemonize && let Err(_) = daemonize_current_process() {
        return Some(1);
    }
    Some(match serve_with_options(&state_root, DEFAULT_IDLE_TIMEOUT, None) {
        Ok(()) => 0,
        Err(_) => 1,
    })
}

fn daemonize_current_process() -> io::Result<()> {
    unsafe {
        if libc::setsid() < 0 {
            return Err(io::Error::last_os_error());
        }
        let pid = libc::fork();
        if pid < 0 {
            return Err(io::Error::last_os_error());
        }
        if pid > 0 {
            libc::_exit(0);
        }
        let devnull = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
        if devnull >= 0 {
            let _ = libc::dup2(devnull, libc::STDIN_FILENO);
            let _ = libc::dup2(devnull, libc::STDOUT_FILENO);
            let _ = libc::dup2(devnull, libc::STDERR_FILENO);
            if devnull > libc::STDERR_FILENO {
                let _ = libc::close(devnull);
            }
        }
    }
    Ok(())
}

struct HostPaths {
    state_root: PathBuf,
    host_dir: PathBuf,
    lock_path: PathBuf,
    auth_path: PathBuf,
    socket_path: PathBuf,
}

impl HostPaths {
    fn resolve(state_root: &Path) -> io::Result<Self> {
        if !state_root.is_absolute() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "state root must be absolute"));
        }
        let euid = unsafe { libc::geteuid() };
        let mut builder = DirBuilder::new();
        builder.recursive(true).mode(0o700);
        let raw_host_dir = state_root.join(STORE_DIRECTORY);
        builder.create(&raw_host_dir)?;
        verify_private_dir(&raw_host_dir, euid)?;
        let host_dir = raw_host_dir.canonicalize()?;
        verify_private_dir(&host_dir, euid)?;
        let canonical_state = host_dir
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid host directory"))?
            .to_path_buf();

        let socket_dir = PathBuf::from(format!("/tmp/shiju-pty-{euid}"));
        let mut sock_builder = DirBuilder::new();
        sock_builder.recursive(true).mode(0o700);
        sock_builder.create(&socket_dir)?;
        verify_private_dir(&socket_dir, euid)?;

        let mut hasher = Sha256::new();
        hasher.update(host_dir.as_os_str().as_bytes());
        let digest = hex_encode(&hasher.finalize());
        let socket_path = socket_dir.join(format!("h-{}.sock", &digest[..24]));

        Ok(Self {
            state_root: canonical_state,
            lock_path: host_dir.join(LOCK_FILE),
            auth_path: host_dir.join(AUTH_FILE),
            socket_path,
            host_dir,
        })
    }
}

fn verify_private_dir(path: &Path, expected_uid: u32) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "PTY host directory must not be a symlink",
        ));
    }
    if meta.uid() != expected_uid || (meta.mode() & 0o077) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "PTY host directory has unsafe ownership or permissions",
        ));
    }
    Ok(())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn random_auth_token() -> io::Result<String> {
    let mut file = File::open("/dev/urandom")?;
    let mut bytes = [0_u8; 32];
    file.read_exact(&mut bytes)?;
    Ok(hex_encode(&bytes))
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() || left.is_empty() {
        return false;
    }
    let mut diff = 0_u8;
    for (&a, &b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn verify_peer_uid(fd: RawFd) -> bool {
    let expected = unsafe { libc::geteuid() };
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    ))]
    unsafe {
        let mut uid: libc::uid_t = u32::MAX;
        let mut gid: libc::gid_t = u32::MAX;
        libc::getpeereid(fd, &mut uid, &mut gid) == 0 && uid == expected
    }
    #[cfg(target_os = "linux")]
    unsafe {
        let mut cred: libc::ucred = std::mem::zeroed();
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        ) == 0
            && len as usize == std::mem::size_of::<libc::ucred>()
            && cred.uid == expected
    }
}

struct HostedEntry {
    pty: Arc<WorkbenchPty>,
    metadata: serde_json::Value,
    exited_at: Option<Instant>,
}

struct HostState {
    runtime_root: PathBuf,
    auth_token: String,
    sessions: Mutex<HashMap<String, HostedEntry>>,
    active_connections: AtomicUsize,
}

struct ConnectionGuard<'a>(&'a AtomicUsize);

impl Drop for ConnectionGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn serve_with_options(
    state_root: &Path,
    idle_timeout: Duration,
    stop_flag: Option<Arc<AtomicBool>>,
) -> io::Result<()> {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
    let paths = HostPaths::resolve(state_root)?;
    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&paths.lock_path)?;
    let lock_meta = lock_file.metadata()?;
    if !lock_meta.is_file() || (lock_meta.mode() & 0o077) != 0 || lock_meta.nlink() != 1 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "unsafe PTY host lock file"));
    }
    if unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let err = io::Error::last_os_error();
        if matches!(err.raw_os_error(), Some(libc::EWOULDBLOCK | libc::EAGAIN)) {
            return Ok(());
        }
        return Err(err);
    }

    let _ = fs::remove_file(&paths.auth_path);
    let _ = fs::remove_file(&paths.socket_path);
    let listener = UnixListener::bind(&paths.socket_path)?;
    fs::set_permissions(&paths.socket_path, Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;

    let auth_token = random_auth_token()?;
    write_atomic_private(&paths.host_dir, &paths.auth_path, auth_token.as_bytes())?;

    let state = Arc::new(HostState {
        runtime_root: paths.host_dir.clone(),
        auth_token,
        sessions: Mutex::new(HashMap::new()),
        active_connections: AtomicUsize::new(0),
    });

    let mut idle_since = Instant::now();
    let mut last_maintenance = Instant::now();
    loop {
        if stop_flag.as_ref().is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            break;
        }
        let mut pfd = libc::pollfd { fd: listener.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let ready = unsafe { libc::poll(&mut pfd, 1, 200) };
        if ready < 0 {
            let err = io::Error::last_os_error();
            if err.kind() != io::ErrorKind::Interrupted {
                return Err(err);
            }
        } else if ready > 0 && (pfd.revents & libc::POLLIN) != 0 {
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if !verify_peer_uid(stream.as_raw_fd()) {
                            continue;
                        }
                        let prev = state.active_connections.fetch_add(1, Ordering::SeqCst);
                        if prev >= MAX_CONCURRENT_CONNECTIONS {
                            state.active_connections.fetch_sub(1, Ordering::SeqCst);
                            continue;
                        }
                        let conn_state = Arc::clone(&state);
                        let _ = thread::Builder::new()
                            .name("workbench-pty-host-conn".into())
                            .spawn(move || {
                                let _guard = ConnectionGuard(&conn_state.active_connections);
                                handle_connection(stream, &conn_state);
                            });
                    }
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }

        let now = Instant::now();
        if now.duration_since(last_maintenance) >= Duration::from_millis(500) {
            last_maintenance = now;
            let mut sessions = state.sessions.lock().unwrap();
            sessions.retain(|_, entry| {
                if entry.pty.exit_status().ok().flatten().is_some() {
                    let exited_at = *entry.exited_at.get_or_insert(now);
                    now.duration_since(exited_at) < DETACHED_EXITED_TTL
                } else {
                    true
                }
            });
            if !sessions.is_empty() || state.active_connections.load(Ordering::SeqCst) > 0 {
                idle_since = now;
            } else if now.duration_since(idle_since) >= idle_timeout {
                let _ = fs::remove_file(&paths.auth_path);
                let _ = fs::remove_file(&paths.socket_path);
                drop(sessions);
                drop(listener);
                drop(lock_file);
                return Ok(());
            }
        }
    }

    let _ = fs::remove_file(&paths.auth_path);
    let _ = fs::remove_file(&paths.socket_path);
    let sessions: Vec<_> =
        state.sessions.lock().unwrap().drain().map(|(_, entry)| entry.pty).collect();
    for pty in sessions {
        let _ = pty.stop();
    }
    drop(listener);
    drop(lock_file);
    Ok(())
}

fn write_atomic_private(dir: &Path, destination: &Path, content: &[u8]) -> io::Result<()> {
    let mut temp = tempfile::Builder::new()
        .prefix(".pty-host-auth-")
        .permissions(Permissions::from_mode(0o600))
        .tempfile_in(dir)?;
    temp.write_all(content)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(destination).map_err(|err| err.error)?;
    Ok(())
}

fn handle_connection(mut stream: UnixStream, state: &HostState) {
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    while let Ok((envelope, payload)) = read_frame::<RequestEnvelope>(&mut stream) {
        if envelope.version != PROTOCOL_VERSION
            || !constant_time_eq(envelope.auth.as_bytes(), state.auth_token.as_bytes())
        {
            let _ = write_frame(
                &mut stream,
                &HostResponse::Error {
                    kind: WireErrorKind::PermissionDenied,
                    message: "unauthorized PTY host client".into(),
                },
                &[],
            );
            return;
        }
        let (response, out_bytes) = dispatch_request(&stream, state, envelope.request, &payload);
        if write_frame(&mut stream, &response, &out_bytes).is_err() {
            return;
        }
    }
}

fn dispatch_request(
    stream: &UnixStream,
    state: &HostState,
    request: HostRequest,
    payload: &[u8],
) -> (HostResponse, Vec<u8>) {
    match handle_request(stream, state, request, payload) {
        Ok(pair) => pair,
        Err(err) => (
            HostResponse::Error {
                kind: WireErrorKind::from_io(err.kind()),
                message: err.to_string(),
            },
            Vec::new(),
        ),
    }
}

fn handle_request(
    stream: &UnixStream,
    state: &HostState,
    request: HostRequest,
    payload: &[u8],
) -> io::Result<(HostResponse, Vec<u8>)> {
    match request {
        HostRequest::Ping => Ok((HostResponse::Pong, Vec::new())),
        HostRequest::List => {
            let mut sessions = state.sessions.lock().unwrap();
            let now = Instant::now();
            let mut list = Vec::with_capacity(sessions.len());
            for (id, entry) in sessions.iter_mut() {
                let exit_raw = entry.pty.exit_status()?.map(|status| status.into_raw());
                if exit_raw.is_some() {
                    entry.exited_at.get_or_insert(now);
                }
                list.push(HostedSessionSummary {
                    id: id.clone(),
                    pid: entry.pty.pid(),
                    exit_raw,
                    metadata: entry.metadata.clone(),
                });
            }
            Ok((HostResponse::Sessions { sessions: list }, Vec::new()))
        }
        HostRequest::Spawn { id, spec, rows, cols, metadata } => {
            if id.is_empty() || id.len() > 256 {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid PTY session ID"));
            }
            {
                let mut sessions = state.sessions.lock().unwrap();
                if let Some(existing) = sessions.get(&id) {
                    if existing.pty.exit_status()?.is_none() {
                        return Err(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            "PTY session ID is already active",
                        ));
                    }
                    sessions.remove(&id);
                }
                if sessions.len() >= MAX_HOSTED_SESSIONS {
                    return Err(io::Error::other("PTY host is at capacity"));
                }
            }
            let command = spec.to_command()?;
            let pty = Arc::new(WorkbenchPty::spawn(
                command,
                &state.runtime_root,
                PtySize { rows, cols },
            )?);
            let pid = pty.pid();
            let mut sessions = state.sessions.lock().unwrap();
            if sessions.contains_key(&id) || sessions.len() >= MAX_HOSTED_SESSIONS {
                drop(sessions);
                let _ = pty.stop();
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "PTY session ID conflict during spawn",
                ));
            }
            sessions.insert(id, HostedEntry { pty, metadata, exited_at: None });
            Ok((HostResponse::Spawned { pid }, Vec::new()))
        }
        HostRequest::UpdateMetadata { id, metadata } => {
            let mut sessions = state.sessions.lock().unwrap();
            let entry = sessions
                .get_mut(&id)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "PTY session not found"))?;
            entry.metadata = metadata;
            Ok((HostResponse::Ack, Vec::new()))
        }
        HostRequest::Status { id, app_id } => {
            let pty = get_pty(state, &id)?;
            let exit_raw = pty.exit_status()?.map(|status| status.into_raw());
            let program_status = app_id
                .as_deref()
                .and_then(|app| pty.program_status(app))
                .map(ProgramStatusWire::from);
            let terminal_title = pty.terminal_title();
            Ok((
                HostResponse::SessionStatus(HostedStatus {
                    exit_raw,
                    program_status,
                    terminal_title,
                }),
                Vec::new(),
            ))
        }
        HostRequest::Read { id, cursor, wait_ms } => {
            let pty = get_pty(state, &id)?;
            let mut attachment = pty.attach(cursor)?;
            let total_wait = Duration::from_millis(wait_ms.min(MAX_WAIT_MS));
            let started = Instant::now();
            let output = loop {
                let remaining = total_wait.saturating_sub(started.elapsed());
                let slice = remaining.min(READ_POLL_SLICE);
                let out = pty.read(&mut attachment, slice)?;
                if !out.bytes.is_empty()
                    || out.truncated
                    || out.finished
                    || started.elapsed() >= total_wait
                {
                    break out;
                }
                if client_disconnected(stream.as_raw_fd()) {
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "client disconnected"));
                }
            };
            Ok((
                HostResponse::Output {
                    start: output.start,
                    next: output.next,
                    truncated: output.truncated,
                    finished: output.finished,
                },
                output.bytes,
            ))
        }
        HostRequest::Write { id, size } => {
            let pty = get_pty(state, &id)?;
            let attachment = pty.attach(0)?;
            if let Some((rows, cols)) = size {
                pty.resize(&attachment, PtySize { rows, cols })?;
            }
            let count = if payload.is_empty() { 0 } else { pty.write(&attachment, payload)? };
            Ok((HostResponse::Written { count }, Vec::new()))
        }
        HostRequest::Stop { id } => {
            let entry =
                state.sessions.lock().unwrap().remove(&id).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, "PTY session not found")
                })?;
            let status = entry.pty.stop()?;
            Ok((HostResponse::Stopped { exit_raw: status.into_raw() }, Vec::new()))
        }
        HostRequest::Remove { id } => {
            let removed = state.sessions.lock().unwrap().remove(&id);
            if let Some(entry) = removed {
                let _ = entry.pty.stop();
            }
            Ok((HostResponse::Ack, Vec::new()))
        }
    }
}

fn get_pty(state: &HostState, id: &str) -> io::Result<Arc<WorkbenchPty>> {
    state
        .sessions
        .lock()
        .unwrap()
        .get(id)
        .map(|entry| Arc::clone(&entry.pty))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "PTY session not found"))
}

fn client_disconnected(fd: RawFd) -> bool {
    let mut pfd =
        libc::pollfd { fd, events: libc::POLLIN | libc::POLLHUP | libc::POLLERR, revents: 0 };
    let rc = unsafe { libc::poll(&mut pfd, 1, 0) };
    rc > 0 && (pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0
}

fn write_frame<T: Serialize>(
    stream: &mut UnixStream,
    header: &T,
    payload: &[u8],
) -> io::Result<()> {
    let json = serde_json::to_vec(header).map_err(io::Error::other)?;
    if json.len() > MAX_HEADER_BYTES || payload.len() > MAX_PAYLOAD_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "PTY host frame exceeds limit"));
    }
    stream.write_all(&(json.len() as u32).to_be_bytes())?;
    stream.write_all(&json)?;
    stream.write_all(&(payload.len() as u32).to_be_bytes())?;
    if !payload.is_empty() {
        stream.write_all(payload)?;
    }
    stream.flush()
}

fn read_frame<T: for<'de> Deserialize<'de>>(stream: &mut UnixStream) -> io::Result<(T, Vec<u8>)> {
    let mut len_buf = [0_u8; 4];
    stream.read_exact(&mut len_buf)?;
    let header_len = u32::from_be_bytes(len_buf) as usize;
    if header_len == 0 || header_len > MAX_HEADER_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid PTY host header length"));
    }
    let mut header_bytes = vec![0_u8; header_len];
    stream.read_exact(&mut header_bytes)?;
    let header: T = serde_json::from_slice(&header_bytes)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

    stream.read_exact(&mut len_buf)?;
    let payload_len = u32::from_be_bytes(len_buf) as usize;
    if payload_len > MAX_PAYLOAD_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid PTY host payload length"));
    }
    let mut payload = vec![0_u8; payload_len];
    if payload_len > 0 {
        stream.read_exact(&mut payload)?;
    }
    Ok((header, payload))
}

#[derive(Clone)]
pub struct PtyHostClient {
    inner: Arc<ClientInner>,
}

struct ClientInner {
    state_root: PathBuf,
    daemon_executable: Option<PathBuf>,
    spawn_lock: Mutex<()>,
}

pub struct InProcessPtyHost {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<io::Result<()>>>,
}

impl Drop for InProcessPtyHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl PtyHostClient {
    pub fn daemon(state_root: PathBuf, daemon_executable: PathBuf) -> Self {
        Self {
            inner: Arc::new(ClientInner {
                state_root,
                daemon_executable: Some(daemon_executable),
                spawn_lock: Mutex::new(()),
            }),
        }
    }

    pub fn in_process(
        state_root: PathBuf,
        idle_timeout: Duration,
    ) -> io::Result<(Self, InProcessPtyHost)> {
        let stop = Arc::new(AtomicBool::new(false));
        let server_stop = Arc::clone(&stop);
        let server_root = state_root.clone();
        let handle = thread::Builder::new()
            .name("workbench-pty-host-test".into())
            .spawn(move || serve_with_options(&server_root, idle_timeout, Some(server_stop)))?;
        let client = Self {
            inner: Arc::new(ClientInner {
                state_root,
                daemon_executable: None,
                spawn_lock: Mutex::new(()),
            }),
        };
        let deadline = Instant::now() + STARTUP_WAIT;
        loop {
            if client.ping().is_ok() {
                break;
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "in-process PTY host did not become ready",
                ));
            }
            thread::sleep(Duration::from_millis(10));
        }
        Ok((client, InProcessPtyHost { stop, handle: Some(handle) }))
    }

    pub fn ping(&self) -> io::Result<()> {
        match self.call(HostRequest::Ping, &[], false)? {
            (HostResponse::Pong, _) => Ok(()),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected PTY host ping reply")),
        }
    }

    pub fn list_if_running(&self) -> io::Result<Vec<HostedSessionSummary>> {
        match self.call(HostRequest::List, &[], false) {
            Ok((HostResponse::Sessions { sessions }, _)) => Ok(sessions),
            Ok(_) => {
                Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected PTY host list reply"))
            }
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::NotFound
                        | io::ErrorKind::ConnectionRefused
                        | io::ErrorKind::ConnectionReset
                ) =>
            {
                Ok(Vec::new())
            }
            Err(err) => Err(err),
        }
    }

    pub fn spawn(
        &self,
        id: String,
        command: &Command,
        size: PtySize,
        metadata: serde_json::Value,
    ) -> io::Result<HostedPty> {
        size.validate()?;
        let spec = CommandSpec::from_command(command)?;
        let (response, _) = self.call(
            HostRequest::Spawn { id: id.clone(), spec, rows: size.rows, cols: size.cols, metadata },
            &[],
            true,
        )?;
        match response {
            HostResponse::Spawned { pid } => Ok(HostedPty::new(self.clone(), id, pid, None)),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected PTY host spawn reply")),
        }
    }

    pub fn attach_existing(&self, id: String, pid: u32, exit_raw: Option<i32>) -> HostedPty {
        HostedPty::new(self.clone(), id, pid, exit_raw.map(ExitStatus::from_raw))
    }

    pub fn update_metadata(&self, id: &str, metadata: serde_json::Value) -> io::Result<()> {
        match self.call(HostRequest::UpdateMetadata { id: id.to_owned(), metadata }, &[], false)? {
            (HostResponse::Ack, _) => Ok(()),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected metadata reply")),
        }
    }

    pub fn remove(&self, id: &str) -> io::Result<()> {
        match self.call(HostRequest::Remove { id: id.to_owned() }, &[], false) {
            Ok((HostResponse::Ack, _)) => Ok(()),
            Ok(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected remove reply")),
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
            {
                Ok(())
            }
            Err(err) => Err(err),
        }
    }

    fn call(
        &self,
        request: HostRequest,
        payload: &[u8],
        autostart: bool,
    ) -> io::Result<(HostResponse, Vec<u8>)> {
        const FRAME_RETRY_DELAYS: [Duration; 2] =
            [Duration::from_millis(15), Duration::from_millis(40)];

        let paths = HostPaths::resolve(&self.inner.state_root)?;
        let mut attempt = 0;
        loop {
            let (mut stream, auth) = match connect_with_retry(&paths) {
                Ok(pair) => pair,
                Err(err) if autostart && self.inner.daemon_executable.is_some() => {
                    let _ = err;
                    self.start_daemon_and_connect(&paths)?
                }
                Err(err) => return Err(err),
            };
            let envelope =
                OutboundEnvelope { version: PROTOCOL_VERSION, auth: &auth, request: &request };
            let io_result = write_frame(&mut stream, &envelope, payload)
                .and_then(|()| read_frame::<HostResponse>(&mut stream));
            match io_result {
                Ok((HostResponse::Error { kind, message }, _)) => {
                    return Err(kind.into_io(message));
                }
                Ok(other) => return Ok(other),
                Err(err)
                    if request.is_idempotent()
                        && is_transient_frame_error(&err)
                        && attempt < FRAME_RETRY_DELAYS.len() =>
                {
                    thread::sleep(FRAME_RETRY_DELAYS[attempt]);
                    attempt += 1;
                }
                Err(err) => return Err(err),
            }
        }
    }

    fn start_daemon_and_connect(&self, paths: &HostPaths) -> io::Result<(UnixStream, String)> {
        let _guard = self.inner.spawn_lock.lock().unwrap();
        if let Ok(pair) = connect_once(paths) {
            return Ok(pair);
        }
        let exe = self.inner.daemon_executable.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "no PTY host daemon configured")
        })?;
        let mut child = Command::new(exe)
            .arg(WORKBENCH_PTY_HOST_COMMAND)
            .arg(DAEMON_FLAG)
            .arg(&paths.state_root)
            .current_dir("/")
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let _ = child.wait();

        let deadline = Instant::now() + STARTUP_WAIT;
        loop {
            if let Ok((mut stream, auth)) = connect_once(paths) {
                let ping = RequestEnvelope {
                    version: PROTOCOL_VERSION,
                    auth: auth.clone(),
                    request: HostRequest::Ping,
                };
                if write_frame(&mut stream, &ping, &[]).is_ok()
                    && matches!(
                        read_frame::<HostResponse>(&mut stream),
                        Ok((HostResponse::Pong, _))
                    )
                {
                    return Ok((stream, auth));
                }
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "timed out waiting for workbench PTY host daemon",
                ));
            }
            thread::sleep(Duration::from_millis(15));
        }
    }
}

fn connect_with_retry(paths: &HostPaths) -> io::Result<(UnixStream, String)> {
    const CONNECT_RETRY_DELAYS: [Duration; 3] =
        [Duration::from_millis(10), Duration::from_millis(25), Duration::from_millis(50)];

    let mut attempt = 0;
    loop {
        match connect_once(paths) {
            Ok(pair) => return Ok(pair),
            Err(err)
                if attempt < CONNECT_RETRY_DELAYS.len()
                    && is_transient_connect_error(&err, paths) =>
            {
                thread::sleep(CONNECT_RETRY_DELAYS[attempt]);
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

fn is_transient_connect_error(err: &io::Error, paths: &HostPaths) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::WouldBlock
            | io::ErrorKind::Interrupted
            | io::ErrorKind::TimedOut
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionRefused
    ) && paths.auth_path.exists()
        && paths.socket_path.exists()
}

fn is_transient_frame_error(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::WouldBlock
            | io::ErrorKind::TimedOut
            | io::ErrorKind::Interrupted
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::UnexpectedEof
    )
}

fn connect_once(paths: &HostPaths) -> io::Result<(UnixStream, String)> {
    let auth_meta = fs::symlink_metadata(&paths.auth_path)?;
    if !auth_meta.is_file() || auth_meta.file_type().is_symlink() || (auth_meta.mode() & 0o077) != 0
    {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "unsafe PTY host auth file"));
    }
    let auth = fs::read_to_string(&paths.auth_path)?;
    let auth = auth.trim().to_owned();
    if auth.len() != 64 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid PTY host auth token"));
    }
    let stream = UnixStream::connect(&paths.socket_path)?;
    if !verify_peer_uid(stream.as_raw_fd()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "PTY host UID mismatch"));
    }
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    Ok((stream, auth))
}

pub struct HostedPty {
    client: PtyHostClient,
    id: String,
    pid: u32,
    cached_exit: Mutex<Option<ExitStatus>>,
}

impl HostedPty {
    fn new(client: PtyHostClient, id: String, pid: u32, initial_exit: Option<ExitStatus>) -> Self {
        Self { client, id, pid, cached_exit: Mutex::new(initial_exit) }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn cached_exit_status(&self) -> Option<ExitStatus> {
        *self.cached_exit.lock().unwrap()
    }

    pub fn update_metadata(&self, metadata: serde_json::Value) -> io::Result<()> {
        self.client.update_metadata(&self.id, metadata)
    }

    pub fn status(&self, app_id: Option<&str>) -> io::Result<HostedStatus> {
        let (response, _) = self.client.call(
            HostRequest::Status { id: self.id.clone(), app_id: app_id.map(str::to_owned) },
            &[],
            false,
        )?;
        match response {
            HostResponse::SessionStatus(status) => {
                if let Some(raw) = status.exit_raw {
                    *self.cached_exit.lock().unwrap() = Some(ExitStatus::from_raw(raw));
                }
                Ok(status)
            }
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected PTY status reply")),
        }
    }

    pub fn exit_status(&self) -> io::Result<Option<ExitStatus>> {
        if let Some(status) = *self.cached_exit.lock().unwrap() {
            return Ok(Some(status));
        }
        Ok(self.status(None)?.exit_raw.map(ExitStatus::from_raw))
    }

    pub fn program_status(&self, app_id: &str) -> Option<ProgramStatus> {
        self.status(Some(app_id))
            .ok()
            .and_then(|status| status.program_status)
            .map(ProgramStatus::from)
    }

    pub fn terminal_title(&self) -> Option<String> {
        self.status(None).ok().and_then(|status| status.terminal_title)
    }

    pub fn read(&self, cursor: u64, wait: Duration) -> io::Result<PtyOutput> {
        let wait_ms = u64::try_from(wait.as_millis()).unwrap_or(MAX_WAIT_MS).min(MAX_WAIT_MS);
        let (response, bytes) = self.client.call(
            HostRequest::Read { id: self.id.clone(), cursor, wait_ms },
            &[],
            false,
        )?;
        match response {
            HostResponse::Output { start, next, truncated, finished } => {
                Ok(PtyOutput { bytes, start, next, truncated, finished })
            }
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected PTY read reply")),
        }
    }

    pub fn write_and_resize(&self, size: Option<PtySize>, bytes: &[u8]) -> io::Result<usize> {
        if let Some(size) = size {
            size.validate()?;
        }
        let (response, _) = self.client.call(
            HostRequest::Write { id: self.id.clone(), size: size.map(|s| (s.rows, s.cols)) },
            bytes,
            false,
        )?;
        match response {
            HostResponse::Written { count } => Ok(count),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected PTY write reply")),
        }
    }

    pub fn stop(&self) -> io::Result<ExitStatus> {
        let (response, _) =
            self.client.call(HostRequest::Stop { id: self.id.clone() }, &[], false)?;
        match response {
            HostResponse::Stopped { exit_raw } => {
                let status = ExitStatus::from_raw(exit_raw);
                *self.cached_exit.lock().unwrap() = Some(status);
                Ok(status)
            }
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected PTY stop reply")),
        }
    }

    pub fn remove(&self) -> io::Result<()> {
        self.client.remove(&self.id)
    }
}

#[cfg(test)]
#[path = "pty_host_tests.rs"]
mod tests;
