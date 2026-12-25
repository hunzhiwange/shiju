use super::request::LaunchMaterial;
use std::{
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            fs::{OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
            process::CommandExt,
        },
    },
    path::Path,
    process::{Command, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub struct TerminalSession {
    stream: UnixStream,
    private: tempfile::TempDir,
}
impl TerminalSession {
    pub fn connect_with(
        root: &Path,
        launch: impl FnOnce(&Path, &LaunchMaterial) -> Result<(), String>,
    ) -> Result<Self, String> {
        let private = tempfile::Builder::new()
            .prefix("sj-tty-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in(root)
            .map_err(|_| "cannot create private terminal session")?;
        let socket = private.path().join("io");
        let listener =
            UnixListener::bind(&socket).map_err(|_| "cannot bind private terminal session")?;
        listener.set_nonblocking(true).map_err(|_| "cannot configure terminal session")?;
        let nc = ["/usr/bin/nc", "/bin/nc"]
            .into_iter()
            .find(|p| Path::new(p).is_file())
            .ok_or("Unix socket terminal client is unavailable")?;
        let quote = |value: &str| format!("'{}'", value.replace('\'', "'\\''"));
        let socket_text = socket
            .to_str()
            .filter(|s| !s.chars().any(char::is_control))
            .ok_or("invalid terminal session path")?;
        let script = private.path().join("attach.sh");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o700)
            .open(&script)
            .map_err(|_| "cannot create terminal attach script")?;
        writeln!(file, "#!/bin/sh\nsaved=$(stty -g) || exit 1\ntrap 'stty \"$saved\"' EXIT\ntrap 'exit 1' HUP INT TERM\nstty raw -echo || exit 1\n{} -U {}", quote(nc), quote(socket_text)).map_err(|_| "cannot write terminal attach script")?;
        drop(file);
        let material = LaunchMaterial {
            program: "/bin/sh".into(),
            cwd: private.path().into(),
            args: vec![script.to_str().ok_or("invalid terminal client path")?.into()],
            skip_permissions: false,
        };
        launch(&socket, &material)?;
        let deadline = Instant::now() + Duration::from_secs(30);
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                _ => return Err("terminal did not attach; CLI was not started".into()),
            }
        };
        drop(listener);
        Ok(Self { stream, private })
    }
    pub fn run(self, command: &mut Command, started: impl FnOnce()) -> io::Result<ExitStatus> {
        let Self { stream, private } = self;
        let (master, slave) = open_pty(24, 80)?;
        command
            .env("TMPDIR", private.path())
            .env("TERM", "xterm-256color")
            .env("COLUMNS", "80")
            .env("LINES", "24");
        stream.set_read_timeout(Some(Duration::from_millis(100)))?;
        stream.set_write_timeout(Some(Duration::from_millis(100)))?;
        let input_socket = stream.try_clone()?;
        let input_master = master.try_clone()?;
        let output_socket = stream.try_clone()?;
        let output_master = master.try_clone()?;
        let mut child = ChildGroup::spawn(command, slave)?;
        let done = Arc::new(AtomicBool::new(false));
        let disconnected = Arc::new(AtomicBool::new(false));
        started();
        let input = pump(input_socket, input_master, true, done.clone(), disconnected.clone());
        let output = pump(output_master, output_socket, false, done.clone(), disconnected.clone());
        let outcome = loop {
            match child.has_exited() {
                Ok(false) => {}
                Ok(true) => break Ok(()),
                Err(error) => break Err(error),
            }
            if disconnected.load(Ordering::SeqCst) {
                break Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        child.terminate();
        let result = child.reap();
        std::thread::sleep(Duration::from_millis(40));
        done.store(true, Ordering::SeqCst);
        let _ = stream.shutdown(std::net::Shutdown::Both);
        let _ = input.join();
        let _ = output.join();
        drop(master);
        drop(stream);
        private.close()?;
        outcome?;
        result
    }
}
pub(crate) fn open_pty(rows: u16, cols: u16) -> io::Result<(File, File)> {
    let mut master = -1;
    let mut slave = -1;
    let mut size = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
    if unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    let pair = unsafe { (File::from_raw_fd(master), File::from_raw_fd(slave)) };
    if unsafe { libc::fchmod(slave, 0o600) } < 0 {
        return Err(io::Error::last_os_error());
    }
    for fd in [master, slave] {
        if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    if unsafe { libc::fcntl(master, libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(pair)
}
fn configure_pty_child(command: &mut Command, slave: &File) -> io::Result<()> {
    command
        .stdin(Stdio::from(slave.try_clone()?))
        .stdout(Stdio::from(slave.try_clone()?))
        .stderr(Stdio::from(slave.try_clone()?));
    let slave_fd = slave.as_raw_fd();
    unsafe {
        command.pre_exec(move || {
            libc::signal(libc::SIGHUP, libc::SIG_DFL);
            libc::signal(libc::SIGPIPE, libc::SIG_DFL);
            if libc::setsid() < 0 || libc::ioctl(slave_fd, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(())
}

fn pump(
    mut reader: impl Read + Send + 'static,
    mut writer: impl Write + Send + 'static,
    socket_reader: bool,
    done: Arc<AtomicBool>,
    disconnected: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut bytes = [0; 8192];
        while !done.load(Ordering::SeqCst) {
            let count = match reader.read(&mut bytes) {
                Ok(0) => {
                    if socket_reader {
                        disconnected.store(true, Ordering::SeqCst);
                    }
                    return;
                }
                Ok(n) => n,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                Err(_) => {
                    if socket_reader {
                        disconnected.store(true, Ordering::SeqCst);
                    }
                    return;
                }
            };
            let mut written = 0;
            while written < count && !done.load(Ordering::SeqCst) {
                match writer.write(&bytes[written..count]) {
                    Ok(0) => {
                        if !socket_reader {
                            disconnected.store(true, Ordering::SeqCst);
                        }
                        return;
                    }
                    Ok(n) => written += n,
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock
                                | io::ErrorKind::TimedOut
                                | io::ErrorKind::Interrupted
                        ) =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(_) => {
                        if !socket_reader {
                            disconnected.store(true, Ordering::SeqCst);
                        }
                        return;
                    }
                }
            }
        }
    })
}

pub(crate) struct ChildGroup {
    child: std::process::Child,
    active: bool,
}

impl ChildGroup {
    pub(crate) fn spawn(command: &mut Command, slave: File) -> io::Result<Self> {
        configure_pty_child(command, &slave)?;
        let spawned = command.spawn();
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        drop(slave);
        Ok(Self { child: spawned?, active: true })
    }

    pub(crate) fn id(&self) -> u32 {
        self.child.id()
    }

    pub(crate) fn has_exited(&self) -> io::Result<bool> {
        loop {
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let result = unsafe {
                libc::waitid(
                    libc::P_PID,
                    self.id(),
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                )
            };
            if result == 0 {
                return Ok(info.si_signo != 0);
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    pub(crate) fn terminate(&self) {
        let child_pid = self.id();
        if child_pid == 0 {
            return;
        }
        let mut pids = session_processes(child_pid);
        if pids.is_empty() {
            pids.push(child_pid);
        }
        pids.sort_unstable();
        pids.dedup();

        let grace = Duration::from_millis(250);
        for signal in [libc::SIGHUP, libc::SIGTERM, libc::SIGKILL] {
            signal_processes(&pids, child_pid, signal);
            if wait_for_processes_to_exit(
                &pids,
                child_pid,
                || self.has_exited().unwrap_or(false),
                grace,
            ) {
                return;
            }
        }
    }

    pub(crate) fn reap(&mut self) -> io::Result<ExitStatus> {
        let result = self.child.wait();
        self.active = false;
        result
    }
}

impl Drop for ChildGroup {
    fn drop(&mut self) {
        if self.active {
            self.terminate();
            let _ = self.reap();
        }
    }
}

fn signal_processes(pids: &[u32], leader_pid: u32, signal: libc::c_int) {
    if leader_pid > 1 {
        unsafe {
            libc::kill(-(leader_pid as libc::pid_t), signal);
        }
    }
    for &pid in pids {
        if pid == 0 {
            continue;
        }
        unsafe {
            libc::kill(pid as libc::pid_t, signal);
        }
    }
}

fn wait_for_processes_to_exit(
    pids: &[u32],
    child_pid: u32,
    mut child_exited: impl FnMut() -> bool,
    timeout: Duration,
) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let exited = child_exited();
        if pids.iter().all(
            |&pid| {
                if pid == child_pid && exited { true } else { !process_exists(pid) }
            },
        ) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn process_exists(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(target_os = "linux")]
    if linux_process_is_zombie(pid) {
        return false;
    }
    let result = unsafe { libc::kill(pid as libc::pid_t, 0) };
    if result == 0 { true } else { io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
}

#[cfg(target_os = "linux")]
fn linux_process_is_zombie(pid: u32) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some(close) = stat.rfind(')') else {
        return false;
    };
    stat.get(close + 2..)
        .and_then(|rest| rest.split_whitespace().next())
        .is_some_and(|state| matches!(state, "Z" | "X" | "x"))
}

fn session_processes(child_pid: u32) -> Vec<u32> {
    if child_pid == 0 {
        return Vec::new();
    }
    let target_session = unsafe { libc::getsid(child_pid as libc::pid_t) };
    let target_session = if target_session > 0 { target_session } else { child_pid as libc::pid_t };

    #[cfg(target_os = "macos")]
    {
        macos_all_pids()
            .into_iter()
            .filter(|&pid| unsafe { libc::getsid(pid as libc::pid_t) } == target_session)
            .collect()
    }
    #[cfg(target_os = "linux")]
    {
        let mut pids = Vec::new();
        for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let file_name = entry.file_name();
            let Some(pid_str) = file_name.to_str() else { continue };
            if !pid_str.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let Ok(pid) = pid_str.parse::<u32>() else { continue };
            if unsafe { libc::getsid(pid as libc::pid_t) } == target_session {
                pids.push(pid);
            }
        }
        pids
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = target_session;
        vec![child_pid]
    }
}

#[cfg(target_os = "macos")]
fn macos_all_pids() -> Vec<u32> {
    let initial_count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    let mut capacity = if initial_count > 0 { initial_count as usize + 128 } else { 4096 };
    for _ in 0..8 {
        let mut pids = vec![0 as libc::pid_t; capacity];
        let count = unsafe {
            libc::proc_listallpids(
                pids.as_mut_ptr().cast(),
                (pids.len() * std::mem::size_of::<libc::pid_t>()) as libc::c_int,
            )
        };
        if count <= 0 {
            return Vec::new();
        }
        let count = count as usize;
        if count < capacity {
            return pids
                .into_iter()
                .take(count)
                .filter(|&pid| pid > 0)
                .map(|pid| pid as u32)
                .collect();
        }
        capacity = capacity.saturating_mul(2);
    }
    Vec::new()
}
