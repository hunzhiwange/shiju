//! Bubblewrap policy for a single reviewed GNU ELF communicating over stdio.

use std::collections::HashSet;
use std::ffi::{CString, OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(test)]
#[path = "restricted_stdio_tests.rs"]
mod restricted_stdio_tests;

#[path = "reviewed_bwrap.rs"]
mod reviewed_bwrap;

const ENTRY: &str = "/app/entry";
const VTCODE_MODEL_FILE: &str = "vtcode.toml";
pub const ISOLATED_UNIX_RELAY_MODEL_CONFIG: &str = "/run/shiju/vtcode.toml";
pub const ISOLATED_UNIX_RELAY_SOCKET: &str = "/run/shiju/relay.sock";
pub const ISOLATED_UNIX_RELAY_WORKSPACE: &str = "/tmp/work";
pub const RESTRICTED_STDIO_WORKSPACE: &str = ISOLATED_UNIX_RELAY_WORKSPACE;
pub const RESTRICTED_STDIO_MODEL_SOCKET: &str = ISOLATED_UNIX_RELAY_SOCKET;
pub const RESTRICTED_STDIO_HOME: &str = "/tmp/home";
pub const RESTRICTED_STDIO_SKILLS: &str = "/run/shiju/skills";
pub const RESTRICTED_STDIO_CONFIG: &str = "/run/shiju/config";
pub const RESTRICTED_STDIO_PACKAGE: &str = "/app/package";
pub const RESTRICTED_STDIO_LIBRARIES: &str = "/app/libraries";
pub const RESTRICTED_STDIO_MCP_SOCKET: &str = "/run/shiju/mcp.sock";
#[cfg(target_arch = "x86_64")]
const LOADER: &str = "/lib64/ld-linux-x86-64.so.2";
#[cfg(target_arch = "aarch64")]
const LOADER: &str = "/lib/ld-linux-aarch64.so.1";
#[cfg(target_arch = "x86_64")]
const LIB_DIRS: &[&str] = &[
    "/lib/x86_64-linux-gnu",
    "/usr/lib/x86_64-linux-gnu",
    "/lib64",
    "/usr/lib64",
    "/lib",
    "/usr/lib",
];
#[cfg(target_arch = "aarch64")]
const LIB_DIRS: &[&str] = &[
    "/lib/aarch64-linux-gnu",
    "/usr/lib/aarch64-linux-gnu",
    "/lib64",
    "/usr/lib64",
    "/lib",
    "/usr/lib",
];

/// Prepare a fail-closed command for an absolute, caller-selected native ELF.
/// The caller owns the executable's provenance. The sandbox receives a read-only
/// copy of the entry and individual system runtime files. It gets no host paths,
/// environment overlay or file descriptors beyond the three private stdio pipes.
pub fn isolated_stdio_command(executable: &Path, args: &[OsString]) -> io::Result<Command> {
    stdio_command(executable, args, None, None, None, false)
}

/// Add exactly one request-owned Unix stream listener and an empty read-only
/// workspace. Keep the host listener alive for this request and authorize its
/// protocol on the host. The socket's path must be inside a private directory.
pub fn isolated_unix_relay_command(
    executable: &Path,
    args: &[OsString],
    relay_socket: &Path,
) -> io::Result<Command> {
    stdio_command(executable, args, Some(open_relay_socket(relay_socket)?), None, None, false)
}

/// Add only the caller's request-owned VT Code TOML at the fixed sandbox path.
/// Pass the sandbox path if the entry needs a config argument. Keep credentials
/// in the private file and the host relay, never in the provided arguments.
pub fn isolated_unix_relay_with_model_config_command(
    executable: &Path,
    args: &[OsString],
    relay_socket: &Path,
    model_config: &Path,
) -> io::Result<Command> {
    let config = open_model_config(model_config)?;
    stdio_command(
        executable,
        args,
        Some(open_relay_socket(relay_socket)?),
        Some(config),
        None,
        false,
    )
}

/// Prepare the caller-reviewed VT Code entry with its fixed ACP arguments,
/// empty read-only workspace, one private read-only TOML and one Unix relay.
/// The entry must lock further exec in trusted startup before serving ACP.
pub fn isolated_vtcode_command(
    executable: &Path,
    relay_socket: &Path,
    model_config: &Path,
) -> io::Result<Command> {
    let config = open_model_config(model_config)?;
    stdio_command(
        executable,
        &["--config".into(), ISOLATED_UNIX_RELAY_MODEL_CONFIG.into(), "acp".into()],
        Some(open_relay_socket(relay_socket)?),
        Some(config),
        None,
        true,
    )
}

/// Write permission within the staged workspace. A subdirectory must be an
/// existing normalized relative path. Changes stay in the staging directory.
#[derive(Clone, Copy, Debug, Default)]
pub enum RestrictedWorkspaceWrite<'a> {
    #[default]
    ReadOnly,
    Root,
    Subdirectory(&'a Path),
}

/// Roots prepared and owned by the caller's request/session. Stage only the
/// approved data, excluding sensitive workspace metadata and local configs.
/// Keep each tree exclusively owned throughout the child's lifetime. In
/// particular, do not edit, replace, mount into, or run another writer against
/// these inputs while the sandbox holds them. Apply any approved worktree
/// writeback separately through the host's permission boundary.
///
/// State is mounted as HOME. Skills, config, package and dynamic libraries are
/// read-only. The caller reviews the entry, package and libraries, keeps
/// secrets in config files, and owns relay authentication and revocation.
#[derive(Clone, Copy, Debug)]
pub struct RestrictedStdioPaths<'a> {
    pub workspace: &'a Path,
    pub workspace_write: RestrictedWorkspaceWrite<'a>,
    pub state: Option<&'a Path>,
    pub skills: Option<&'a Path>,
    pub config: Option<&'a Path>,
    pub package: Option<&'a Path>,
    pub libraries: Option<&'a Path>,
    pub model_socket: Option<&'a Path>,
    pub mcp_socket: Option<&'a Path>,
    /// Allow new threads and deny new processes. The entry must be a native
    /// ELF using the target's system loader or no interpreter. Its reviewed
    /// startup code must call [`lock_restricted_stdio_exec`] to deny re-exec.
    pub threads_only: bool,
    /// Mount procfs for the new PID namespace (never the host procfs). Needed
    /// by standalone Bun to locate its own read-only embedded executable.
    pub private_proc: bool,
}

impl<'a> RestrictedStdioPaths<'a> {
    pub fn new(workspace: &'a Path) -> Self {
        Self {
            workspace,
            workspace_write: RestrictedWorkspaceWrite::ReadOnly,
            state: None,
            skills: None,
            config: None,
            package: None,
            libraries: None,
            model_socket: None,
            mcp_socket: None,
            threads_only: false,
            private_proc: false,
        }
    }
}

/// Prepare a native entry with explicit request-owned views and pathname Unix
/// stream relay endpoints. AF_INET and the host network are unavailable.
pub fn restricted_stdio_command(
    executable: &Path,
    args: &[OsString],
    paths: RestrictedStdioPaths<'_>,
) -> io::Result<Command> {
    let mounts = RestrictedMounts::open(paths)?;
    stdio_command(executable, args, None, None, Some(mounts), paths.threads_only)
}

struct RestrictedMount {
    source: File,
    destination: PathBuf,
    writable: bool,
}

struct RestrictedMounts {
    mounts: Vec<RestrictedMount>,
    has_relay: bool,
    private_proc: bool,
}

impl RestrictedMounts {
    fn open(paths: RestrictedStdioPaths<'_>) -> io::Result<Self> {
        let roots = [
            Some(paths.workspace),
            paths.state,
            paths.skills,
            paths.config,
            paths.package,
            paths.libraries,
        ];
        for (index, path) in roots.iter().enumerate() {
            if let Some(path) = path
                && roots[..index]
                    .iter()
                    .flatten()
                    .any(|other| path.starts_with(other) || other.starts_with(path))
            {
                return Err(invalid_restricted_path("restricted stdio directories overlap"));
            }
        }

        let mut directories = HashSet::new();
        let workspace = open_staged_tree(paths.workspace, &mut directories)?;
        let write = match paths.workspace_write {
            RestrictedWorkspaceWrite::ReadOnly | RestrictedWorkspaceWrite::Root => None,
            RestrictedWorkspaceWrite::Subdirectory(relative) => {
                if relative.as_os_str().is_empty()
                    || relative.components().any(|part| !matches!(part, Component::Normal(_)))
                    || relative.components().collect::<PathBuf>().as_os_str() != relative.as_os_str()
                {
                    return Err(invalid_restricted_path("invalid workspace write subdirectory"));
                }
                Some(RestrictedMount {
                    source: open_tree_entry(&workspace, relative, libc::O_DIRECTORY)?,
                    destination: Path::new(ISOLATED_UNIX_RELAY_WORKSPACE).join(relative),
                    writable: true,
                })
            }
        };
        let mut mounts = vec![RestrictedMount {
            source: workspace,
            destination: ISOLATED_UNIX_RELAY_WORKSPACE.into(),
            writable: matches!(paths.workspace_write, RestrictedWorkspaceWrite::Root),
        }];
        mounts.extend(write);
        for (source, destination, writable) in [
            (paths.state, RESTRICTED_STDIO_HOME, true),
            (paths.skills, RESTRICTED_STDIO_SKILLS, false),
            (paths.config, RESTRICTED_STDIO_CONFIG, false),
            (paths.package, RESTRICTED_STDIO_PACKAGE, false),
            (paths.libraries, RESTRICTED_STDIO_LIBRARIES, false),
        ] {
            if let Some(source) = source {
                mounts.push(RestrictedMount {
                    source: open_staged_tree(source, &mut directories)?,
                    destination: destination.into(),
                    writable,
                });
            }
        }
        let model = paths.model_socket.map(open_restricted_socket).transpose()?;
        let mcp = paths.mcp_socket.map(open_restricted_socket).transpose()?;
        if let (Some(model), Some(mcp)) = (&model, &mcp)
            && same_file(model, mcp)?
        {
            return Err(invalid_restricted_path("model and MCP relays must be distinct"));
        }
        let has_relay = model.is_some() || mcp.is_some();
        for (source, destination) in
            [(model, ISOLATED_UNIX_RELAY_SOCKET), (mcp, RESTRICTED_STDIO_MCP_SOCKET)]
        {
            if let Some(source) = source {
                mounts.push(RestrictedMount { source, destination: destination.into(), writable: false });
            }
        }
        Ok(Self { mounts, has_relay, private_proc: paths.private_proc })
    }
}

fn stdio_command(
    executable: &Path,
    args: &[OsString],
    relay: Option<File>,
    model_config: Option<File>,
    restricted: Option<RestrictedMounts>,
    threads_only: bool,
) -> io::Result<Command> {
    if !executable.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "isolated stdio requires an absolute executable",
        ));
    }
    let mut entry = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(executable.canonicalize()?)?;
    let metadata = entry.metadata()?;
    if !metadata.is_file() || metadata.mode() & 0o111 == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "isolated stdio requires a regular executable",
        ));
    }
    if threads_only {
        if requires_system_loader(&mut entry, metadata.len())?
            && !trusted_library(Path::new(LOADER))
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "restricted stdio requires its trusted system loader",
            ));
        }
    } else {
        let mut magic = [0; 4];
        entry.read_exact(&mut magic)?;
        if magic != *b"\x7fELF" {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "isolated stdio requires a native ELF",
            ));
        }
    }
    entry.rewind()?;

    let bwrap = reviewed_bwrap::discover()?;
    let filter = stdio_filter(
        relay.is_some() || restricted.as_ref().is_some_and(|paths| paths.has_relay),
        threads_only,
    )?;
    let entry_fd = entry.as_raw_fd();
    let filter_fd = filter.as_raw_fd();
    let relay_fd = relay.as_ref().map(AsRawFd::as_raw_fd);
    let config_fd = model_config.as_ref().map(AsRawFd::as_raw_fd);
    let restricted_fds = restricted.iter().flat_map(|paths| &paths.mounts).map(|mount| mount.source.as_raw_fd());
    if [Some(entry_fd), Some(filter_fd), relay_fd, config_fd]
        .into_iter().flatten().chain(restricted_fds).any(|fd| fd < 3)
    {
        return Err(io::Error::other(
            "isolated stdio requires descriptors 0 through 2 on the host",
        ));
    }

    let mut command = Command::new(bwrap);
    command.current_dir("/").env_clear().args([
        "--unshare-user",
        "--disable-userns",
        "--unshare-pid",
        "--unshare-net",
        "--unshare-ipc",
        "--unshare-uts",
        "--die-with-parent",
        "--cap-drop",
        "ALL",
        "--clearenv",
        "--tmpfs",
        "/tmp",
        "--perms",
        "0700",
        "--dir",
        "/tmp/work",
        "--perms",
        "0700",
        "--dir",
        "/tmp/home",
        "--chdir",
        "/tmp/work",
        "--setenv",
        "HOME",
        "/tmp/home",
        "--setenv",
        "TMPDIR",
        "/tmp",
        "--setenv",
        "LD_LIBRARY_PATH",
        "/runtime",
        "--perms",
        "0555",
        "--ro-bind-data",
    ]);
    command.arg(entry_fd.to_string()).arg(ENTRY);
    if let Some(fd) = relay_fd {
        command.arg("--ro-bind-fd").arg(fd.to_string()).args([
            ISOLATED_UNIX_RELAY_SOCKET,
            "--tmpfs",
            ISOLATED_UNIX_RELAY_WORKSPACE,
            "--remount-ro",
            ISOLATED_UNIX_RELAY_WORKSPACE,
            "--setenv",
            "VW_ACP_LAUNCH_REFERENCE",
            "isolated-unix-relay",
        ]);
    }
    if let Some(fd) = config_fd {
        command.arg("--ro-bind-fd").arg(fd.to_string()).args([
            ISOLATED_UNIX_RELAY_MODEL_CONFIG,
            "--setenv",
            "SHIJU_VTCODE_MCP_ORIGIN",
            "http://127.0.0.1:1",
        ]);
    }
    if let Some(paths) = &restricted {
        if paths.private_proc { command.args(["--proc", "/proc"]); }
        command.args([
            "--setenv", "LD_LIBRARY_PATH", "/runtime:/app/libraries",
            "--setenv", "TMPDIR", "/tmp/scratch",
            "--perms", "0700", "--dir", "/tmp/scratch",
            "--dev-bind", "/dev/null", "/dev/null",
            "--dev-bind", "/dev/urandom", "/dev/urandom",
        ]);
        for mount in &paths.mounts {
            command
                .arg(if mount.writable { "--bind-fd" } else { "--ro-bind-fd" })
                .arg(mount.source.as_raw_fd().to_string())
                .arg(&mount.destination);
        }
    }
    // Bind individual system files only. Extra package libraries and interpreters
    // must not be taken from the host search path or from the host's environment.
    if trusted_library(Path::new(LOADER)) {
        command.args(["--ro-bind", LOADER, LOADER]);
    }
    for name in
        ["libc.so.6", "libm.so.6", "libgcc_s.so.1", "libpthread.so.0", "libdl.so.2", "librt.so.1"]
    {
        if let Some(source) =
            LIB_DIRS.iter().map(|dir| Path::new(dir).join(name)).find(|path| trusted_library(path))
        {
            command.arg("--ro-bind").arg(source).arg(format!("/runtime/{name}"));
        }
    }
    command
        .arg("--seccomp")
        .arg(filter_fd.to_string())
        .args(["--", ENTRY])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // CLOEXEC preserves Rust's exec-error pipe until exec, then prevents leaking any
    // inherited descriptor into Bubblewrap except the explicit policy inputs.
    let parent = std::process::id() as libc::pid_t;
    unsafe {
        command.pre_exec(move || {
            // Put setup in its own group before Bubblewrap can fork. The host
            // can cancel it even before the namespace's parent-death hook.
            if libc::setsid() < 0
                || libc::prctl(
                    libc::PR_SET_PDEATHSIG,
                    libc::SIGKILL as libc::c_ulong,
                    0 as libc::c_ulong,
                    0 as libc::c_ulong,
                    0 as libc::c_ulong,
                ) < 0
            {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() != parent {
                return Err(io::Error::from_raw_os_error(libc::ECHILD));
            }
            if restricted.is_some() {
                // Keep runtime-created files in staged trees private across
                // subsequent launches, regardless of the gateway's umask.
                libc::umask(0o077);
            }
            let inputs = [
                Some(entry.as_raw_fd()),
                Some(filter.as_raw_fd()),
                relay.as_ref().map(AsRawFd::as_raw_fd),
                model_config.as_ref().map(AsRawFd::as_raw_fd),
            ];
            if libc::syscall(libc::SYS_close_range, 3_u32, u32::MAX, libc::CLOSE_RANGE_CLOEXEC) < 0
            {
                return Err(io::Error::last_os_error());
            }
            let mounts = restricted.iter().flat_map(|paths| &paths.mounts);
            for fd in inputs.into_iter().flatten().chain(mounts.map(|mount| mount.source.as_raw_fd())) {
                if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    Ok(command)
}

fn open_relay_socket(path: &Path) -> io::Result<File> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected an absolute request socket path",
        ));
    };
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected an absolute request socket path",
        ));
    }
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(parent)?;
    let uid = unsafe { libc::geteuid() };
    let metadata = directory.metadata()?;
    if metadata.uid() != uid || metadata.mode() & 0o777 != 0o700 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "relay directory must be owned by the host user with mode 0700",
        ));
    }

    open_relay_socket_in_directory(&directory, name)
}

fn open_restricted_socket(path: &Path) -> io::Result<File> {
    let parent = path.parent().ok_or_else(|| invalid_restricted_path("invalid relay path"))?;
    let name = path.file_name().ok_or_else(|| invalid_restricted_path("invalid relay path"))?;
    if path.components().collect::<PathBuf>().as_os_str() != path.as_os_str() {
        return Err(invalid_restricted_path("relay requires a normalized path"));
    }
    let directory = open_private_stdio_directory(parent)?;
    let socket = open_relay_socket_in_directory(&directory, name)?;
    if socket.metadata()?.nlink() != 1 {
        return Err(invalid_restricted_path("restricted relay requires a single socket link"));
    }
    Ok(socket)
}

fn open_relay_socket_in_directory(directory: &File, name: &OsStr) -> io::Result<File> {
    // Pin the socket inode without connecting.
    let socket = open_child_path(directory, name, 0)?;
    let metadata = socket.metadata()?;
    if !metadata.file_type().is_socket() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "relay path is not a Unix socket"));
    }
    if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o777 != 0o600 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "relay socket must be owned by the host user with mode 0600",
        ));
    }
    Ok(socket)
}

fn open_model_config(path: &Path) -> io::Result<File> {
    let normalized = path.components().collect::<PathBuf>();
    let Some(parent) = path.parent().filter(|_| {
        path.is_absolute()
            && normalized.as_os_str() == path.as_os_str()
            && path.file_name() == Some(OsStr::new(VTCODE_MODEL_FILE))
    }) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a normalized absolute path to the request vtcode.toml",
        ));
    };
    let directory = open_private_stdio_directory(parent)?;
    let file = open_child_path(&directory, OsStr::new(VTCODE_MODEL_FILE), 0)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "model config must be a regular file",
        ));
    }
    if metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o7777 != 0o600
        || metadata.nlink() != 1
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "model config must be owned by the host user with mode 0600 and a single link",
        ));
    }
    Ok(file)
}

/// Open a normalized absolute 0700 directory owned by the effective user.
///
/// Walk the path one component at a time without following links and reject
/// untrusted ancestors. The returned close-on-exec `O_PATH` descriptor pins the
/// directory for relative operations.
pub fn open_private_stdio_directory(path: &Path) -> io::Result<File> {
    if !path.is_absolute()
        || path == Path::new("/")
        || path.components().collect::<PathBuf>().as_os_str() != path.as_os_str()
    {
        return Err(invalid_restricted_path("expected a normalized absolute private directory"));
    }
    let uid = unsafe { libc::geteuid() };
    let mut directory =
        OpenOptions::new().read(true).custom_flags(libc::O_PATH | libc::O_DIRECTORY).open("/")?;
    // Inspect the same directory inodes used for the next lookup. Trusted sticky
    // ancestors such as /tmp may contain the private request directory.
    for part in path.components().skip(1) {
        let Component::Normal(name) = part else {
            return Err(invalid_restricted_path("invalid private directory path"));
        };
        directory = open_child_path(&directory, name, libc::O_DIRECTORY)?;
        let metadata = directory.metadata()?;
        let mode = metadata.mode();
        if (metadata.uid() != 0 && metadata.uid() != uid)
            || (mode & 0o022 != 0 && mode & 0o1000 == 0)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "private directory has an insecure ancestor",
            ));
        }
    }
    let metadata = directory.metadata()?;
    if metadata.uid() != uid || metadata.mode() & 0o7777 != 0o700 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "private directory must be owned by the host user with mode 0700",
        ));
    }

    Ok(directory)
}

fn invalid_restricted_path(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn same_file(first: &File, second: &File) -> io::Result<bool> {
    let first = first.metadata()?;
    let second = second.metadata()?;
    Ok((first.dev(), first.ino()) == (second.dev(), second.ino()))
}

fn open_staged_tree(path: &Path, directories: &mut HashSet<(u64, u64)>) -> io::Result<File> {
    let root = open_private_stdio_directory(path)?;
    let uid = unsafe { libc::geteuid() };
    verify_staged_tree(&root, uid, directories)?;
    Ok(root)
}

fn verify_staged_tree(
    directory: &File,
    uid: u32,
    directories: &mut HashSet<(u64, u64)>,
) -> io::Result<()> {
    let mut pending = vec![staged_children(directory.try_clone()?, directories)?];
    while let Some((directory, children)) = pending.last_mut() {
        let Some(child) = children.next() else {
            pending.pop();
            continue;
        };
        let child = open_tree_entry(directory, Path::new(&child?.file_name()), 0)?;
        let metadata = child.metadata()?;
        // A pathname Unix socket anywhere in a mounted tree could contact a
        // host service even with an independent network namespace.
        if metadata.uid() != uid
            || metadata.mode() & 0o6022 != 0
            || !(metadata.is_dir() || (metadata.is_file() && metadata.nlink() == 1))
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "restricted stdio trees require private regular files and directories",
            ));
        }
        if metadata.is_dir() {
            pending.push(staged_children(child, directories)?);
        }
    }
    Ok(())
}

fn staged_children(
    directory: File,
    directories: &mut HashSet<(u64, u64)>,
) -> io::Result<(File, fs::ReadDir)> {
    let metadata = directory.metadata()?;
    if !directories.insert((metadata.dev(), metadata.ino())) {
        return Err(invalid_restricted_path("restricted stdio directory aliases another mount"));
    }
    let children = fs::read_dir(format!("/proc/self/fd/{}", directory.as_raw_fd()))?;
    Ok((directory, children))
}

fn open_tree_entry(directory: &File, path: &Path, flags: i32) -> io::Result<File> {
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| invalid_restricted_path("invalid staged entry path"))?;
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (libc::O_PATH | libc::O_CLOEXEC | flags) as u64;
    how.resolve = libc::RESOLVE_BENEATH | libc::RESOLVE_NO_SYMLINKS | libc::RESOLVE_NO_XDEV;
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            directory.as_raw_fd(),
            path.as_ptr(),
            &how as *const libc::open_how,
            std::mem::size_of::<libc::open_how>(),
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_fd(fd as i32) })
}

fn open_child_path(directory: &File, name: &OsStr, flags: i32) -> io::Result<File> {
    let name = CString::new(name.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid private file name"))?;
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC | flags,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn trusted_library(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| {
        metadata.is_file() && metadata.uid() == 0 && metadata.mode() & 0o6022 == 0
    })
}

fn requires_system_loader(entry: &mut (impl Read + Seek), len: u64) -> io::Result<bool> {
    #[cfg(target_arch = "x86_64")]
    const MACHINE: u16 = 62;
    #[cfg(target_arch = "aarch64")]
    const MACHINE: u16 = 183;
    const PROGRAM_HEADER_SIZE: usize = 56;
    const PT_INTERP: u32 = 3;
    let invalid = || invalid_restricted_path("restricted stdio requires a native ELF and its system interpreter");
    let mut header = [0u8; 64];
    entry.read_exact(&mut header)?;
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || !matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
        || u16::from_le_bytes([header[18], header[19]]) != MACHINE
        || usize::from(u16::from_le_bytes([header[54], header[55]])) != PROGRAM_HEADER_SIZE
    {
        return Err(invalid());
    }
    let offset = u64::from_le_bytes(header[32..40].try_into().unwrap());
    let count = u16::from_le_bytes([header[56], header[57]]);
    // Linux limits the program header table to 64 KiB. Reject extended header
    // counts and truncated or overflowing tables before traversing any entries.
    let bytes = u64::from(count) * PROGRAM_HEADER_SIZE as u64;
    if !(1..=65_536).contains(&bytes) || offset.checked_add(bytes).is_none_or(|end| end > len) {
        return Err(invalid());
    }
    entry.seek(io::SeekFrom::Start(offset))?;
    let mut interpreter = None;
    for _ in 0..count {
        let mut header = [0u8; PROGRAM_HEADER_SIZE];
        entry.read_exact(&mut header)?;
        if u32::from_le_bytes(header[..4].try_into().unwrap()) == PT_INTERP {
            let start = u64::from_le_bytes(header[8..16].try_into().unwrap());
            let size = u64::from_le_bytes(header[32..40].try_into().unwrap());
            if size != LOADER.len() as u64 + 1
                || start.checked_add(size).is_none_or(|end| end > len)
                || interpreter.replace(start).is_some()
            {
                return Err(invalid());
            }
        }
    }
    let Some(interpreter) = interpreter else { return Ok(false) };
    entry.seek(io::SeekFrom::Start(interpreter))?;
    let mut path = [0u8; LOADER.len() + 1];
    entry.read_exact(&mut path)?;
    if &path[..LOADER.len()] != LOADER.as_bytes() || path[LOADER.len()] != 0 {
        return Err(invalid());
    }
    Ok(true)
}

const BPF_LOAD_WORD: u16 = (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16;
const BPF_EQUAL: u16 = (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16;
const BPF_RETURN: u16 = (libc::BPF_RET | libc::BPF_K) as u16;

fn emit_native_seccomp_abi(mut emit: impl FnMut(u16, u8, u8, u32)) {
    // Linux audit ABI identifiers for the two supported little-endian 64-bit targets.
    #[cfg(target_arch = "x86_64")]
    const AUDIT_ARCH: u32 = 0xc000_003e;
    #[cfg(target_arch = "aarch64")]
    const AUDIT_ARCH: u32 = 0xc000_00b7;

    emit(BPF_LOAD_WORD, 0, 0, 4);
    emit(BPF_EQUAL, 1, 0, AUDIT_ARCH);
    emit(BPF_RETURN, 0, 0, libc::SECCOMP_RET_KILL_PROCESS);
    emit(BPF_LOAD_WORD, 0, 0, 0);
    #[cfg(target_arch = "x86_64")]
    {
        // x32 has the same audit ABI with bit 30 set on system calls.
        emit((libc::BPF_JMP | libc::BPF_JSET | libc::BPF_K) as u16, 0, 1, 1 << 30);
        emit(BPF_RETURN, 0, 0, libc::SECCOMP_RET_KILL_PROCESS);
    }
}

/// Permanently deny `execve` and `execveat` across the current thread group.
///
/// Call in the reviewed native entry after Bubblewrap's first exec, before
/// consuming request inputs, loading unreviewed code, or announcing protocol
/// readiness. Abort startup if this returns an error. A trusted Rust entry
/// can call directly. A trusted Node launcher must use a reviewed native
/// binding before importing any supplier modules. Audit the initial loader,
/// its libraries and initializers together with the entry and binding.
///
/// Existing filters remain in force. This runs within the child and does not
/// attest startup to the host or verify the inherited filter's provenance.
pub fn lock_restricted_stdio_exec() -> io::Result<()> {
    for (option, expected) in [
        (libc::PR_GET_NO_NEW_PRIVS, 1),
        (libc::PR_GET_SECCOMP, libc::SECCOMP_MODE_FILTER as libc::c_int),
    ] {
        let zero = 0 as libc::c_ulong;
        let status = unsafe { libc::prctl(option, zero, zero, zero, zero) };
        if status < 0 {
            return Err(io::Error::last_os_error());
        }
        if status != expected {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "restricted exec lock requires an inherited seccomp filter and no_new_privs",
            ));
        }
    }
    let mut instructions = Vec::new();
    let mut emit = |code, jt, jf, k| instructions.push(libc::sock_filter { code, jt, jf, k });
    emit_native_seccomp_abi(&mut emit);
    for syscall in [libc::SYS_execve, libc::SYS_execveat] {
        emit(BPF_EQUAL, 0, 1, syscall as u32);
        emit(BPF_RETURN, 0, 0, libc::SECCOMP_RET_ERRNO | libc::EPERM as u32);
    }
    emit(BPF_RETURN, 0, 0, libc::SECCOMP_RET_ALLOW);
    let program = libc::sock_fprog {
        len: instructions.len() as u16,
        filter: instructions.as_mut_ptr(),
    };
    let result = unsafe {
        libc::syscall(
            libc::SYS_seccomp,
            libc::SECCOMP_SET_MODE_FILTER,
            libc::SECCOMP_FILTER_FLAG_TSYNC,
            &program as *const libc::sock_fprog,
        )
    };
    match result {
        0 => Ok(()),
        -1 => Err(io::Error::last_os_error()),
        // A positive TID means the kernel did not synchronize the filters.
        _ => Err(io::Error::other("could not synchronize the restricted exec lock")),
    }
}

fn stdio_filter(unix_relay: bool, threads_only: bool) -> io::Result<File> {
    let (load, equal, ret) = (BPF_LOAD_WORD, BPF_EQUAL, BPF_RETURN);
    let deny = libc::SECCOMP_RET_ERRNO | libc::EPERM as u32;
    // Classic BPF instructions use native byte order. seccomp_data starts
    // with the 32-bit syscall number followed by its 32-bit audit ABI.
    let mut bytes = Vec::new();
    let mut emit = |code: u16, jt: u8, jf: u8, k: u32| {
        bytes.extend(code.to_ne_bytes());
        bytes.extend([jt, jf]);
        bytes.extend(k.to_ne_bytes());
    };
    emit_native_seccomp_abi(&mut emit);
    if threads_only {
        // clone3 passes its flags behind a pointer which classic seccomp
        // cannot inspect. ENOSYS makes libc fall back to legacy clone.
        emit(equal, 0, 1, libc::SYS_clone3 as u32);
        emit(ret, 0, 0, libc::SECCOMP_RET_ERRNO | libc::ENOSYS as u32);
        #[cfg(target_arch = "x86_64")]
        for syscall in [libc::SYS_fork, libc::SYS_vfork] {
            emit(equal, 0, 1, syscall as u32);
            emit(ret, 0, 0, deny);
        }
        // The flags are the first argument on both supported ABIs.
        emit(equal, 0, 4, libc::SYS_clone as u32);
        emit(load, 0, 0, 16);
        emit((libc::BPF_JMP | libc::BPF_JSET | libc::BPF_K) as u16, 1, 0, libc::CLONE_THREAD as u32);
        emit(ret, 0, 0, deny);
        emit(ret, 0, 0, libc::SECCOMP_RET_ALLOW);
        // Tokio signals use an unnamed local stream pair even for an offline
        // entry. This cannot open a pathname or a network socket.
        emit(equal, 0, 11, libc::SYS_socketpair as u32);
        emit(load, 0, 0, 16); // domain
        emit(equal, 1, 0, libc::AF_UNIX as u32);
        emit(ret, 0, 0, deny);
        emit(load, 0, 0, 24); // type
        emit(
            (libc::BPF_ALU | libc::BPF_AND | libc::BPF_K) as u16,
            0,
            0,
            !(libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK) as u32,
        );
        emit(equal, 1, 0, libc::SOCK_STREAM as u32);
        emit(ret, 0, 0, deny);
        emit(load, 0, 0, 32); // protocol
        emit(equal, 0, 1, 0);
        emit(ret, 0, 0, libc::SECCOMP_RET_ALLOW);
        emit(ret, 0, 0, deny);
    }
    if unix_relay {
        // seccomp_data.args starts at byte 16. For this ABI the low 32 bits
        // of each int argument contain the value received by socket().
        emit(equal, 0, 8, libc::SYS_socket as u32);
        emit(load, 0, 0, 16);
        emit(equal, 1, 0, libc::AF_UNIX as u32);
        emit(ret, 0, 0, deny);
        emit(load, 0, 0, 24);
        emit(
            (libc::BPF_ALU | libc::BPF_AND | libc::BPF_K) as u16,
            0,
            0,
            !(libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK) as u32,
        );
        emit(equal, 0, 1, libc::SOCK_STREAM as u32);
        emit(ret, 0, 0, libc::SECCOMP_RET_ALLOW);
        emit(ret, 0, 0, deny);
    }
    for syscall in [
        libc::SYS_socket,
        libc::SYS_socketpair,
        libc::SYS_bind,
        libc::SYS_listen,
        libc::SYS_accept,
        libc::SYS_accept4,
        // The relay is a byte stream. Prevent ancillary descriptor transfers.
        libc::SYS_sendmsg,
        libc::SYS_recvmsg,
        libc::SYS_sendmmsg,
        libc::SYS_recvmmsg,
        libc::SYS_io_uring_setup,
        libc::SYS_io_uring_enter,
        libc::SYS_io_uring_register,
        libc::SYS_keyctl,
        libc::SYS_add_key,
        libc::SYS_request_key,
    ] {
        emit(equal, 0, 1, syscall as u32);
        emit(ret, 0, 0, deny);
    }
    emit(ret, 0, 0, libc::SECCOMP_RET_ALLOW);

    let fd = unsafe { libc::memfd_create(c"acp-stdio-seccomp".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut filter = unsafe { File::from_raw_fd(fd) };
    filter.write_all(&bytes)?;
    filter.rewind()?;
    Ok(filter)
}
