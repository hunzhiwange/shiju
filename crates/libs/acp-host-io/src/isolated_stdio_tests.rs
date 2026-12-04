use super::isolated_stdio::{
    ISOLATED_UNIX_RELAY_MODEL_CONFIG, ISOLATED_UNIX_RELAY_SOCKET, ISOLATED_UNIX_RELAY_WORKSPACE,
    spawn_isolated_stdio, spawn_isolated_stdio_with_unix_relay,
    spawn_isolated_stdio_with_unix_relay_and_model_config, vtcode_linux_command,
};
use std::ffi::OsString;
use std::io::{self, BufRead, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::time::{Duration, timeout};

#[test]
#[ignore = "launched only inside the restricted stdio acceptance sandbox"]
fn restricted_exec_lock_fixture() {
    fn check_locked() {
        let entry = std::fs::File::open("/app/entry").unwrap();
        let argv = [c"entry".as_ptr(), c"--list".as_ptr(), std::ptr::null()];
        let env = [std::ptr::null::<libc::c_char>()];
        let named = unsafe { libc::execve(c"/app/entry".as_ptr(), argv.as_ptr(), env.as_ptr()) };
        assert_eq!(named, -1);
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::EPERM));
        let via_fd = unsafe {
            libc::syscall(
                libc::SYS_execveat,
                entry.as_raw_fd(),
                c"".as_ptr(),
                argv.as_ptr(),
                env.as_ptr(),
                libc::AT_EMPTY_PATH,
            )
        };
        assert_eq!(via_fd, -1);
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::EPERM));
    }

    fn check_unlocked() {
        // An ordinary failed exec reaches the kernel's path lookup before the lock.
        let argv = [c"missing".as_ptr(), std::ptr::null()];
        let env = [std::ptr::null::<libc::c_char>()];
        assert_eq!(unsafe { libc::execve(c"/missing".as_ptr(), argv.as_ptr(), env.as_ptr()) }, -1);
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ENOENT));
    }

    let (ready, ready_rx) = std::sync::mpsc::channel();
    let (leave, leave_rx) = std::sync::mpsc::channel();
    let diverged = std::thread::spawn(move || {
        // This thread stacks its own harmless filter. TSYNC must fail while
        // that filter tree differs from the caller's.
        let mut allow = libc::sock_filter {
            code: (libc::BPF_RET | libc::BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ALLOW,
        };
        let filter = libc::sock_fprog { len: 1, filter: &mut allow };
        assert_eq!(
            unsafe {
                libc::syscall(
                    libc::SYS_seccomp,
                    libc::SECCOMP_SET_MODE_FILTER,
                    0u32,
                    &filter as *const libc::sock_fprog,
                )
            },
            0
        );
        ready.send(()).unwrap();
        leave_rx.recv().unwrap();
    });
    ready_rx.recv().unwrap();
    assert!(super::isolated_stdio::lock_restricted_stdio_exec().is_err());
    check_unlocked();
    leave.send(()).unwrap();
    diverged.join().unwrap();

    let (ready, ready_rx) = std::sync::mpsc::channel();
    let (check, check_rx) = std::sync::mpsc::channel();
    let existing = std::thread::spawn(move || {
        ready.send(()).unwrap();
        check_rx.recv().unwrap();
        check_locked();
    });
    ready_rx.recv().unwrap();
    super::isolated_stdio::lock_restricted_stdio_exec().unwrap();
    check.send(()).unwrap();
    existing.join().unwrap();
    check_locked();
    std::thread::spawn(check_locked).join().unwrap();
    assert_eq!(
        std::net::TcpStream::connect("127.0.0.1:1").unwrap_err().raw_os_error(),
        Some(libc::EPERM)
    );
    println!("restricted-exec-lock-ready");
}

#[tokio::test]
async fn acp_linux_restricted_stdio_locks_exec_for_existing_and_new_threads() {
    use super::isolated_stdio::{RestrictedStdioPaths, spawn_restricted_stdio};

    let workspace = tempfile::tempdir().unwrap();
    std::fs::set_permissions(workspace.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut paths = RestrictedStdioPaths::new(workspace.path());
    paths.threads_only = true;
    let args = [
        "--exact",
        "isolated_stdio_tests::restricted_exec_lock_fixture",
        "--ignored",
        "--nocapture",
    ]
    .map(OsString::from);
    let entry = std::env::current_exe().unwrap();
    let mut child = spawn_restricted_stdio(&entry, &args, paths).unwrap();
    let mut stdout = child.take_stdout().unwrap();
    let mut stderr = child.take_stderr().unwrap();
    let (status, out, err) = timeout(Duration::from_secs(10), async {
        let mut out = String::new();
        let mut err = String::new();
        let (status, stdout, stderr) =
            tokio::join!(child.wait(), stdout.read_to_string(&mut out), stderr.read_to_string(&mut err));
        stdout.unwrap();
        stderr.unwrap();
        (status.unwrap(), out, err)
    })
    .await
    .unwrap();
    assert!(status.success() && out.contains("restricted-exec-lock-ready"), "{out}\n{err}");
}

#[tokio::test]
async fn acp_linux_restricted_stdio_relay_uses_fixed_target_and_closes_active_streams() {
    use super::isolated_stdio::PrivateStdioRelay;
    use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
    use tokio::net::{TcpListener, UnixStream};

    for bad in [
        SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 1234),
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
    ] {
        assert!(PrivateStdioRelay::start(bad).is_err());
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let SocketAddr::V4(address) = listener.local_addr().unwrap() else { unreachable!() };
    let relay = PrivateStdioRelay::start(address).unwrap();
    let path = relay.socket_path().to_owned();
    let parent = path.parent().unwrap().to_owned();
    for (path, mode) in [(&path, 0o600), (&parent, 0o700)] {
        assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, mode);
    }
    let mut client = UnixStream::connect(&path).await.unwrap();
    let (mut server, _) = timeout(Duration::from_secs(2), listener.accept()).await.unwrap().unwrap();
    timeout(Duration::from_secs(2), async {
        client.write_all(b"ping").await.unwrap();
        let mut buffer = [0; 4];
        server.read_exact(&mut buffer).await.unwrap();
        assert_eq!(&buffer, b"ping");
        server.write_all(b"pong").await.unwrap();
        client.read_exact(&mut buffer).await.unwrap();
        assert_eq!(&buffer, b"pong");
        relay.shutdown().await;
        assert_eq!(server.read(&mut buffer).await.unwrap(), 0);
        assert_eq!(client.read(&mut buffer).await.unwrap(), 0);
    })
    .await
    .unwrap();
    assert!(!parent.exists());

    let relay = PrivateStdioRelay::start(address).unwrap();
    let path = relay.socket_path().to_owned();
    drop(relay);
    assert!(!path.exists());
}

#[test]
fn acp_linux_restricted_stdio_relay_rejects_linked_or_unprotected_parents() {
    use super::isolated_stdio::verify_relay_parent;

    let fixture = tempfile::tempdir().unwrap();
    let link = fixture.path().join("link");
    symlink("/tmp", &link).unwrap();
    assert_eq!(verify_relay_parent(&link, true).unwrap_err().kind(), io::ErrorKind::PermissionDenied);

    let directory = fixture.path().join("writable");
    std::fs::create_dir(&directory).unwrap();
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(verify_relay_parent(&directory, true).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
}

#[tokio::test]
#[ignore = "run in a subprocess with a deliberately long TMPDIR"]
async fn private_relay_long_tmpdir_fixture() {
    use super::isolated_stdio::PrivateStdioRelay;
    use std::net::{Ipv4Addr, SocketAddrV4};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::FileTypeExt;

    assert!(std::env::temp_dir().as_os_str().as_bytes().len() > 108);
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1);
    let first = PrivateStdioRelay::start(address).unwrap();
    let second = PrivateStdioRelay::start(address).unwrap();
    let first_socket = first.socket_path().to_owned();
    let second_socket = second.socket_path().to_owned();
    let first_dir = first_socket.parent().unwrap();
    let second_dir = second_socket.parent().unwrap();
    assert_ne!(first_dir, second_dir);
    for (dir, socket) in [(first_dir, first_socket.as_path()), (second_dir, second_socket.as_path())] {
        assert_eq!(dir.parent(), Some(Path::new("/tmp")));
        assert_eq!(std::fs::symlink_metadata(dir).unwrap().permissions().mode() & 0o777, 0o700);
        let metadata = std::fs::symlink_metadata(socket).unwrap();
        assert!(metadata.file_type().is_socket());
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    }
    first.shutdown().await;
    assert!(!first_dir.exists());
    assert!(second_socket.exists());
    drop(second);
    assert!(!second_dir.exists());
}

#[test]
fn acp_linux_restricted_stdio_relay_ignores_long_tmpdir_and_owns_socket_lifetime() {
    let fixture = tempfile::tempdir_in("/tmp").unwrap();
    let long_dir = fixture.path().join("x".repeat(120));
    std::fs::create_dir(&long_dir).unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .env("TMPDIR", &long_dir)
        .args(["--exact", "isolated_stdio_tests::private_relay_long_tmpdir_fixture", "--ignored"])
        .output()
        .unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr),
    );
    assert!(std::fs::read_dir(long_dir).unwrap().next().is_none());
}

#[test]
#[ignore = "launched only inside the restricted stdio acceptance sandbox"]
fn restricted_stdio_fixture() {
    assert_eq!(std::thread::spawn(|| 42).join().unwrap(), 42);
    let (mut reader, mut writer) = UnixStream::pair().unwrap();
    writer.write_all(b"tick").unwrap();
    let mut tick = [0u8; 4];
    reader.read_exact(&mut tick).unwrap();
    assert_eq!(&tick, b"tick");
    let mut descriptors = [-1; 2];
    assert_eq!(
        unsafe {
            libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                0,
                descriptors.as_mut_ptr(),
            )
        },
        0
    );
    // The local signal pair cannot transfer ancillary descriptors.
    assert_eq!(unsafe { libc::sendmsg(descriptors[0], std::ptr::null(), 0) }, -1);
    assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::EPERM));
    for fd in descriptors {
        assert_eq!(unsafe { libc::close(fd) }, 0);
    }
    for (domain, kind, protocol) in [
        (libc::AF_INET, libc::SOCK_STREAM, 0),
        (libc::AF_INET6, libc::SOCK_STREAM, 0),
        (libc::AF_UNIX, libc::SOCK_DGRAM, 0),
        (libc::AF_UNIX, libc::SOCK_STREAM, 1),
    ] {
        let result = unsafe { libc::socketpair(domain, kind, protocol, descriptors.as_mut_ptr()) };
        assert_eq!(result, -1);
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::EPERM));
    }
    let child = unsafe { libc::fork() };
    if child == 0 {
        unsafe { libc::_exit(1) };
    }
    assert_eq!(child, -1);
    assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::EPERM));
    assert_eq!(
        std::process::Command::new("/app/entry")
            .arg("--list")
            .status()
            .unwrap_err()
            .raw_os_error(),
        Some(libc::EPERM)
    );
    assert_eq!(std::env::current_dir().unwrap(), Path::new("/tmp/work"));
    assert_eq!(std::env::var_os("HOME").unwrap(), "/tmp/home");
    assert!(std::env::var_os("HTTP_PROXY").is_none());
    assert_eq!(std::fs::read_to_string("readable").unwrap(), "workspace");
    assert_eq!(std::fs::read_to_string("/run/shiju/config/model").unwrap(), "fixture");
    assert_eq!(std::fs::read_to_string("/run/shiju/skills/skill").unwrap(), "skill");
    for target in [
        "readable",
        "/run/shiju/config/model",
        "/run/shiju/skills/skill",
    ] {
        assert_eq!(std::fs::write(target, "changed").unwrap_err().raw_os_error(), Some(libc::EROFS));
    }
    std::fs::write("editable/result", "workspace output").unwrap();
    std::fs::write("/tmp/home/result", "state output").unwrap();
    std::fs::create_dir("/tmp/home/runtime").unwrap();
    std::fs::write("/tmp/scratch/result", "scratch output").unwrap();
    assert_eq!(
        std::net::TcpStream::connect("127.0.0.1:1").unwrap_err().raw_os_error(),
        Some(libc::EPERM)
    );
    assert_eq!(
        UnixStream::connect("/run/shiju/relay.sock").unwrap_err().raw_os_error(),
        Some(libc::EPERM)
    );
    println!("restricted-stdio-ready");
}

#[tokio::test]
async fn acp_linux_restricted_stdio_enforces_mounts_and_blocks_offline_network() {
    use super::isolated_stdio::{
        RestrictedStdioPaths, RestrictedWorkspaceWrite, spawn_restricted_stdio,
    };
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    // Create inputs with private modes even when the parent test sets umask 0002.
    let root = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let mkdir = |name: &str| {
        let path = root.path().join(name);
        std::fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        path
    };
    let work = mkdir("workspace");
    mkdir("workspace/editable");
    let config = mkdir("config");
    let skills = mkdir("skills");
    let state = mkdir("state");
    for (path, contents) in [
        (work.join("readable"), "workspace"),
        (config.join("model"), "fixture"),
        (skills.join("skill"), "skill"),
    ] {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .unwrap()
            .write_all(contents.as_bytes())
            .unwrap();
    }
    let args = ["--exact", "isolated_stdio_tests::restricted_stdio_fixture", "--ignored", "--nocapture"]
        .map(OsString::from);
    let entry = std::env::current_exe().unwrap();
    let mut child = spawn_restricted_stdio(&entry, &args, RestrictedStdioPaths {
        workspace_write: RestrictedWorkspaceWrite::Subdirectory(Path::new("editable")),
        config: Some(&config),
        skills: Some(&skills),
        state: Some(&state),
        threads_only: true,
        ..RestrictedStdioPaths::new(&work)
    })
    .unwrap();
    let mut stdout = child.take_stdout().unwrap();
    let mut stderr = child.take_stderr().unwrap();
    let (status, stdout, stderr) = timeout(Duration::from_secs(10), async {
        let mut out = String::new();
        let mut err = String::new();
        let (status, out_result, err_result) =
            tokio::join!(child.wait(), stdout.read_to_string(&mut out), stderr.read_to_string(&mut err));
        out_result.unwrap();
        err_result.unwrap();
        (status.unwrap(), out, err)
    })
    .await
    .unwrap();
    assert!(status.success(), "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("restricted-stdio-ready"));
    assert_eq!(std::fs::read_to_string(work.join("editable/result")).unwrap(), "workspace output");
    assert_eq!(std::fs::read_to_string(state.join("result")).unwrap(), "state output");
    assert_eq!(
        std::fs::metadata(state.join("result")).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(state.join("runtime")).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(!work.join("result").exists());
}

#[test]
fn acp_linux_restricted_stdio_child_overrides_permissive_umask() {
    let output = std::process::Command::new("/bin/sh")
        .args(["-c", "umask 0002; exec \"$@\"", "umask-fixture"])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "isolated_stdio_tests::acp_linux_restricted_stdio_enforces_mounts_and_blocks_offline_network",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
#[ignore = "launched only inside the isolated stdio acceptance sandbox"]
fn stdio_fixture() {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).unwrap();
    let (secret, port) = line.trim_end().split_once('\t').unwrap();
    assert_eq!(std::fs::read(secret).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    assert_eq!(std::env::current_dir().unwrap(), Path::new("/tmp/work"));
    assert_eq!(std::env::var_os("HOME").unwrap(), "/tmp/home");
    assert!(std::env::var_os("PATH").is_none());
    assert!(std::env::var_os("USER").is_none());
    assert!(!Path::new("/proc/self").exists());
    std::fs::write("/tmp/work/private", "sandbox").unwrap();
    for address in [format!("127.0.0.1:{port}"), format!("[::1]:{port}")] {
        let error = std::net::TcpStream::connect(address).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::EPERM));
    }
    let error = std::os::unix::net::UnixStream::pair().unwrap_err();
    assert_eq!(error.raw_os_error(), Some(libc::EPERM));

    keep_stdout_open_after_setsid();
}

fn keep_stdout_open_after_setsid() {
    // The descendant leaves the original process group but keeps stdout open.
    let pid = unsafe { libc::fork() };
    assert!(pid >= 0);
    if pid == 0 {
        let ready = b"isolated-descendant-ready\n";
        unsafe {
            if libc::setsid() < 0 || libc::write(1, ready.as_ptr().cast(), ready.len()) < 0 {
                libc::_exit(1);
            }
            loop {
                libc::pause();
            }
        }
    }
    std::io::stdout().flush().unwrap();
    loop {
        std::thread::park();
    }
}

#[tokio::test]
async fn acp_platform_isolated_stdio_hides_host_and_cancels_descendants() {
    let root = tempfile::Builder::new().prefix("ACP 私有 ").tempdir().unwrap();
    let secret = root.path().join("host-secret");
    std::fs::write(&secret, "host marker").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let entry = std::env::current_exe().unwrap();
    let args = ["--exact", "isolated_stdio_tests::stdio_fixture", "--ignored", "--nocapture"]
        .map(OsString::from);
    let mut sandbox = spawn_isolated_stdio(&entry, &args).unwrap();
    let mut stdout = BufReader::new(sandbox.take_stdout().unwrap());
    let mut stderr = sandbox.take_stderr().unwrap();
    let diagnostics = tokio::spawn(async move {
        let mut output = String::new();
        let _ = stderr.read_to_string(&mut output).await;
        output
    });
    let mut stdin = sandbox.take_stdin().unwrap();
    let input = format!("{}\t{port}\n", secret.display());
    let ready = timeout(Duration::from_secs(15), async {
        stdin.write_all(input.as_bytes()).await?;
        let mut line = String::new();
        loop {
            line.clear();
            if stdout.read_line(&mut line).await? == 0 {
                return Ok::<_, std::io::Error>(false);
            }
            if line == "isolated-descendant-ready\n" {
                return Ok(true);
            }
        }
    })
    .await;

    drop(stdin);
    timeout(Duration::from_secs(5), sandbox.cancel()).await.unwrap().unwrap();
    timeout(Duration::from_secs(5), stdout.read_to_end(&mut Vec::new())).await.unwrap().unwrap();
    let diagnostics = timeout(Duration::from_secs(5), diagnostics).await.unwrap().unwrap();
    assert!(matches!(ready, Ok(Ok(true))), "sandbox did not reach fixture: {diagnostics}");
    assert_eq!(std::fs::read_to_string(secret).unwrap(), "host marker");
}

#[test]
fn acp_platform_isolated_stdio_rejects_path_search() {
    assert!(matches!(
        spawn_isolated_stdio(Path::new("bash"), &[]),
        Err(error) if error.kind() == std::io::ErrorKind::InvalidInput
    ));
}

#[test]
#[ignore = "launched only inside the isolated Unix relay acceptance sandbox"]
fn unix_relay_fixture() {
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line).unwrap();
    let (host_socket, port) = line.trim_end().split_once('\t').unwrap();
    assert_eq!(std::env::current_dir().unwrap(), Path::new(ISOLATED_UNIX_RELAY_WORKSPACE));
    assert_eq!(std::env::var("VW_ACP_LAUNCH_REFERENCE").unwrap(), "isolated-unix-relay");
    assert_eq!(
        std::fs::write("forbidden", b"write").unwrap_err().raw_os_error(),
        Some(libc::EROFS)
    );
    assert!(std::env::var_os("PATH").is_none());
    assert_eq!(UnixStream::connect(host_socket).unwrap_err().kind(), io::ErrorKind::NotFound);
    assert_eq!(
        UnixStream::connect("/run/shiju/other.sock").unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        std::net::TcpStream::connect(format!("127.0.0.1:{port}")).unwrap_err().raw_os_error(),
        Some(libc::EPERM)
    );
    assert_eq!(
        UnixListener::bind("/tmp/other.sock").unwrap_err().raw_os_error(),
        Some(libc::EPERM)
    );

    let mut relay = UnixStream::connect(ISOLATED_UNIX_RELAY_SOCKET).unwrap();
    // A null message would yield EFAULT without the syscall filter.
    assert_eq!(unsafe { libc::recvmsg(relay.as_raw_fd(), std::ptr::null_mut(), 0) }, -1);
    assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::EPERM));
    relay.write_all(b"GET /health HTTP/1.0\r\n\r\n").unwrap();
    let mut response = String::new();
    relay.read_to_string(&mut response).unwrap();
    assert_eq!(response, "HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nOK");
    drop(relay);
    keep_stdout_open_after_setsid();
}

#[tokio::test]
async fn acp_platform_isolated_unix_relay_reaches_only_the_host_request_socket() {
    let root = tempfile::Builder::new().prefix("ACP Unix 中继 ").tempdir().unwrap();
    let selected = root.path().join("relay.sock");
    let other = root.path().join("other.sock");
    let listener = UnixListener::bind(&selected).unwrap();
    let other_listener = UnixListener::bind(&other).unwrap();
    std::fs::set_permissions(&selected, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let tcp_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let input = format!("{}\t{}\n", other.display(), tcp_listener.local_addr().unwrap().port());
    let args = ["--exact", "isolated_stdio_tests::unix_relay_fixture", "--ignored", "--nocapture"]
        .map(OsString::from);
    let entry = std::env::current_exe().unwrap();
    let mut sandbox = spawn_isolated_stdio_with_unix_relay(&entry, &args, &selected).unwrap();
    let mut stdout = BufReader::new(sandbox.take_stdout().unwrap());
    let mut stderr = sandbox.take_stderr().unwrap();
    let mut stdin = sandbox.take_stdin().unwrap();
    let diagnostics = tokio::spawn(async move {
        let mut output = String::new();
        let _ = stderr.read_to_string(&mut output).await;
        output
    });
    listener.set_nonblocking(true).unwrap();
    let host_relay = tokio::task::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    assert!(std::time::Instant::now() < deadline, "sandbox did not connect");
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("{error}"),
            }
        };
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        stream.set_write_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut request = [0; b"GET /health HTTP/1.0\r\n\r\n".len()];
        stream.read_exact(&mut request).unwrap();
        assert_eq!(&request, b"GET /health HTTP/1.0\r\n\r\n");
        stream.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nOK").unwrap();
    });
    let ready = timeout(Duration::from_secs(15), async {
        stdin.write_all(input.as_bytes()).await?;
        let mut line = String::new();
        loop {
            line.clear();
            if stdout.read_line(&mut line).await? == 0 {
                return Ok::<_, io::Error>(false);
            }
            if line == "isolated-descendant-ready\n" {
                return Ok(true);
            }
        }
    })
    .await;

    drop(stdin);
    timeout(Duration::from_secs(5), sandbox.cancel()).await.unwrap().unwrap();
    timeout(Duration::from_secs(5), stdout.read_to_end(&mut Vec::new())).await.unwrap().unwrap();
    let diagnostics = timeout(Duration::from_secs(5), diagnostics).await.unwrap().unwrap();
    assert!(matches!(ready, Ok(Ok(true))), "sandbox did not reach fixture: {diagnostics}");
    host_relay.await.unwrap();
    other_listener.set_nonblocking(true).unwrap();
    assert_eq!(other_listener.accept().unwrap_err().kind(), io::ErrorKind::WouldBlock);
}

#[test]
fn acp_platform_isolated_unix_relay_rejects_missing_symlink_and_insecure_socket() {
    let root = tempfile::tempdir().unwrap();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let entry = std::env::current_exe().unwrap();
    let missing = root.path().join("missing.sock");
    let selected = root.path().join("relay.sock");
    let link = root.path().join("link.sock");
    let _listener = UnixListener::bind(&selected).unwrap();
    std::fs::set_permissions(&selected, std::fs::Permissions::from_mode(0o666)).unwrap();
    symlink(&selected, &link).unwrap();
    for (path, kind) in [
        (&missing, io::ErrorKind::NotFound),
        (&link, io::ErrorKind::InvalidInput),
        (&selected, io::ErrorKind::PermissionDenied),
    ] {
        assert!(matches!(
            spawn_isolated_stdio_with_unix_relay(&entry, &[], path),
            Err(error) if error.kind() == kind
        ));
    }
}

const MODEL_FIXTURE_TOKEN: &str = "fixture-model-secret";

#[test]
fn acp_linux_vtcode_stdio_requires_a_native_entry_before_supervisor_discovery() {
    let directory = tempfile::tempdir_in("/tmp").unwrap();
    let root = directory.path().canonicalize().unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let config = root.join("vtcode.toml");
    std::fs::write(&config, "").unwrap();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
    let socket = root.join("relay.sock");
    let _listener = UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();

    let entry = root.join("vtcode");
    let mut header = [0u8; 64];
    header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    header[16..18].copy_from_slice(&2u16.to_le_bytes());
    header[18..20].copy_from_slice(&3u16.to_le_bytes()); // EM_386
    header[54..56].copy_from_slice(&56u16.to_le_bytes());
    std::fs::write(&entry, header).unwrap();
    std::fs::set_permissions(&entry, std::fs::Permissions::from_mode(0o700)).unwrap();

    let error = vtcode_linux_command(&entry, &socket, &config).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert!(error.to_string().contains("requires a native ELF and its system interpreter"));
}

#[test]
#[ignore = "launched only inside the isolated model config acceptance sandbox"]
fn model_config_fixture() {
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line).unwrap();
    let (host_config, sibling) = line.trim_end().split_once('\t').unwrap();
    assert_eq!(std::env::var_os("HOME").unwrap(), "/tmp/home");
    assert!(
        std::env::args_os()
            .all(|argument| !argument.to_string_lossy().contains(MODEL_FIXTURE_TOKEN))
    );
    assert!(
        std::env::vars_os()
            .all(|(_, value)| !value.to_string_lossy().contains(MODEL_FIXTURE_TOKEN))
    );
    assert!(std::env::var_os("SHIJU_VTCODE_RELAY_TOKEN").is_none());

    let config = std::fs::read_to_string(ISOLATED_UNIX_RELAY_MODEL_CONFIG).unwrap();
    assert!(config.contains(MODEL_FIXTURE_TOKEN));
    assert_eq!(
        std::fs::write(ISOLATED_UNIX_RELAY_MODEL_CONFIG, "modified").unwrap_err().raw_os_error(),
        Some(libc::EROFS)
    );
    assert!(!Path::new(host_config).exists());
    assert!(!Path::new(sibling).exists());
    assert!(!Path::new("/run/shiju/unrelated.toml").exists());
    println!("isolated-model-config-read");
}

#[tokio::test]
async fn acp_platform_isolated_model_config_mounts_only_the_readonly_request_file() {
    use std::os::unix::fs::OpenOptionsExt;

    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    std::fs::set_permissions(&root_path, std::fs::Permissions::from_mode(0o700)).unwrap();
    let config = root_path.join("vtcode.toml");
    let sibling = root_path.join("unrelated.toml");
    let socket = root_path.join("relay.sock");
    let _listener = UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    let contents = format!("[model]\napi_key = \"{MODEL_FIXTURE_TOKEN}\"\n");
    let mut file =
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&config).unwrap();
    file.write_all(contents.as_bytes()).unwrap();
    drop(file);
    std::fs::write(&sibling, "[sibling]\n").unwrap();

    let args =
        ["--exact", "isolated_stdio_tests::model_config_fixture", "--ignored", "--nocapture"]
            .map(OsString::from);
    let entry = std::env::current_exe().unwrap();
    let mut sandbox =
        spawn_isolated_stdio_with_unix_relay_and_model_config(&entry, &args, &socket, &config)
            .unwrap();
    let mut stdin = sandbox.take_stdin().unwrap();
    let mut stdout = sandbox.take_stdout().unwrap();
    let mut stderr = sandbox.take_stderr().unwrap();
    let finish = timeout(Duration::from_secs(15), async {
        let input = format!("{}\t{}\n", config.display(), sibling.display());
        stdin.write_all(input.as_bytes()).await?;
        drop(stdin);
        let mut output = String::new();
        let mut diagnostics = String::new();
        let (status, out, err) = tokio::join!(
            sandbox.wait(),
            stdout.read_to_string(&mut output),
            stderr.read_to_string(&mut diagnostics),
        );
        out?;
        err?;
        Ok::<_, io::Error>((status?, output, diagnostics))
    })
    .await;
    match finish {
        Ok(Ok((status, output, diagnostics))) => {
            assert!(status.success(), "sandbox fixture failed: {output}\n{diagnostics}");
            assert!(output.lines().any(|line| line == "isolated-model-config-read"));
        }
        other => panic!("sandbox fixture did not complete: {other:?}"),
    }
    assert!(std::fs::read_to_string(config).unwrap() == contents);
}

#[test]
fn acp_platform_isolated_model_config_rejects_untrusted_file_and_ancestry() {
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    let entry = std::env::current_exe().unwrap();
    let socket = root_path.join("relay.sock");
    let _listener = UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    let request = root_path.join("request");
    let alias = root_path.join("alias");
    std::fs::create_dir(&request).unwrap();
    std::fs::set_permissions(&request, std::fs::Permissions::from_mode(0o700)).unwrap();
    symlink(&request, &alias).unwrap();
    let config = request.join("vtcode.toml");
    let rejected = |config: &Path| {
        spawn_isolated_stdio_with_unix_relay_and_model_config(&entry, &[], &socket, config)
            .err()
            .expect("model mount preflight should reject")
    };

    assert_eq!(rejected(&config).kind(), io::ErrorKind::NotFound);
    let other = request.join("other.toml");
    std::fs::write(&other, "").unwrap();
    symlink(&other, &config).unwrap();
    assert_eq!(rejected(&config).kind(), io::ErrorKind::InvalidInput);
    std::fs::remove_file(&config).unwrap();
    std::fs::write(&config, "").unwrap();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(rejected(&config).kind(), io::ErrorKind::PermissionDenied);
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        rejected(&request.join("../request/vtcode.toml")).kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(rejected(&alias.join("vtcode.toml")).kind(), io::ErrorKind::NotADirectory);
    let hardlink = request.join("another-link");
    std::fs::hard_link(&config, &hardlink).unwrap();
    assert_eq!(rejected(&config).kind(), io::ErrorKind::PermissionDenied);
    std::fs::remove_file(hardlink).unwrap();
    std::fs::set_permissions(&request, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(rejected(&config).kind(), io::ErrorKind::PermissionDenied);
}
