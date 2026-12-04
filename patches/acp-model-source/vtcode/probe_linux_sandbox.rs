//! Launch a review candidate through the real VT Code sandbox before release pinning.
#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn main() -> Result<std::process::ExitCode, Box<dyn std::error::Error>> {
    use acp_host_io::isolated_stdio::vtcode_linux_command;
    use std::{
        io,
        path::Path,
        process::{ExitCode, Stdio},
    };

    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args == ["--config", "/run/shiju/vtcode.toml", "acp"] {
        use std::io::Read;

        check_readonly_mounts()?;
        let mut request = [0];
        if io::stdin().read(&mut request)? == 1 {
            if request != [b'1'] {
                return Err(io::Error::other("unexpected sandbox probe request").into());
            }
            check_threads_only()?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    let [entry, socket, config] = args.as_slice() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected candidate, socket and config paths",
        )
        .into());
    };
    let mut command =
        vtcode_linux_command(Path::new(entry), Path::new(socket), Path::new(config))?.into_std();
    let mut child = command
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    eprintln!("sandbox_pid={}", child.id());
    Ok(ExitCode::from(child.wait()?.code().unwrap_or(1) as u8))
}

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn check_readonly_mounts() -> std::io::Result<()> {
    use std::{fs, io, os::unix::net::UnixStream};

    let config = "/run/shiju/vtcode.toml";
    let contents = fs::read_to_string(config)?;
    if !contents.starts_with("# shiju-relay-bearer = ")
        || std::env::var_os("SHIJU_VTCODE_RELAY_TOKEN").is_some()
    {
        return Err(io::Error::other("unexpected sandbox credential placement"));
    }
    for path in [config, "/tmp/work/vtcode-probe-write"] {
        let error = fs::OpenOptions::new().write(true).create(true).truncate(false).open(path);
        if !matches!(error, Err(error) if error.raw_os_error() == Some(libc::EROFS)) {
            return Err(io::Error::other(
                "sandbox accepted a write or returned an unexpected error",
            ));
        }
    }
    UnixStream::connect("/run/shiju/relay.sock")?;
    println!("vtcode-readonly-mounts-verified");
    Ok(())
}

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn check_threads_only() -> std::io::Result<()> {
    use acp_host_io::isolated_stdio::lock_restricted_stdio_exec;
    use std::{io, os::fd::AsRawFd, os::unix::net::UnixStream, ptr};

    fn denied(result: libc::c_int, operation: &str) -> io::Result<()> {
        if result == -1 && io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) {
            return Ok(());
        }
        Err(io::Error::other(format!("sandbox must deny {operation} with EPERM")))
    }

    let (first, _second) = UnixStream::pair()?;
    let socket = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
    if socket >= 0 {
        unsafe { libc::close(socket) };
    }
    denied(socket, "an external socket")?;
    let mut pair = [-1; 2];
    let result = unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_DGRAM, 0, pair.as_mut_ptr()) };
    if result == 0 {
        for fd in pair {
            unsafe { libc::close(fd) };
        }
    }
    denied(result, "a datagram pair")?;
    denied(unsafe { libc::sendmsg(first.as_raw_fd(), ptr::null(), 0) } as i32, "sendmsg")?;
    denied(unsafe { libc::recvmsg(first.as_raw_fd(), ptr::null_mut(), 0) } as i32, "recvmsg")?;
    // A wrongly permitted child exits without touching any state.
    let pid = unsafe { libc::fork() };
    if pid == 0 {
        unsafe { libc::_exit(1) };
    }
    if pid > 0 {
        unsafe { libc::waitpid(pid, ptr::null_mut(), 0) };
    }
    denied(pid, "fork")?;

    lock_restricted_stdio_exec()?;
    let entry = c"/app/entry";
    let argv = [entry.as_ptr(), ptr::null()];
    let envp = [ptr::null()];
    denied(unsafe { libc::execve(entry.as_ptr(), argv.as_ptr(), envp.as_ptr()) }, "execve")?;
    denied(
        unsafe {
            libc::syscall(
                libc::SYS_execveat,
                libc::AT_FDCWD,
                entry.as_ptr(),
                argv.as_ptr(),
                envp.as_ptr(),
                0,
            )
        } as libc::c_int,
        "execveat",
    )?;
    println!("vtcode-threads-only-and-exec-verified");
    Ok(())
}

#[cfg(not(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn main() {
    eprintln!("VT Code candidate sandbox requires Linux GNU x86_64 or aarch64");
    std::process::exit(2);
}
