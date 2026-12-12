use crate::terminal_session::{ChildGroup, open_pty};
use std::{
    collections::VecDeque,
    fs::{File, Permissions},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, RawFd},
        unix::fs::PermissionsExt,
    },
    path::Path,
    process::{Command, ExitStatus},
    sync::{Arc, Condvar, Mutex, Weak, mpsc},
    thread::{self, JoinHandle},
    time::Duration,
};

mod opencode;

pub const REPLAY_CAPACITY: usize = 256 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Clone, Copy, Debug)]
pub struct PtySize {
    pub rows: u16,
    pub cols: u16,
}

impl PtySize {
    fn validate(self) -> io::Result<()> {
        if self.rows == 0 || self.cols == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty terminal size"));
        }
        Ok(())
    }
}

pub struct WorkbenchPty {
    pid: u32,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

pub struct PtyAttachment {
    session: Weak<Shared>,
    cursor: u64,
}

impl PtyAttachment {
    pub fn cursor(&self) -> u64 {
        self.cursor
    }

    pub fn detach(self) {}
}

#[derive(Debug)]
pub struct PtyOutput {
    pub bytes: Vec<u8>,
    pub start: u64,
    pub next: u64,
    pub truncated: bool,
    pub finished: bool,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    master: Option<File>,
    size: PtySize,
    replay: VecDeque<u8>,
    metadata: TerminalMetadata,
    next: u64,
    stopping: bool,
    exit: Option<io::Result<ExitStatus>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramStatus {
    Idle,
    Working,
    Blocked,
}

#[derive(Default)]
struct TerminalMetadata {
    title: Option<String>,
    opencode: opencode::Activity,
    sequence: OscSequence,
    payload: Vec<u8>,
}

#[derive(Clone, Copy, Default)]
enum OscSequence {
    #[default]
    Text,
    Escape,
    Command,
    Payload(OscCommand),
    PayloadEscape(OscCommand),
}

#[derive(Clone, Copy)]
enum OscCommand {
    Title,
    ProgramStatus,
}

impl TerminalMetadata {
    fn observe(&mut self, output: &[u8]) {
        use OscSequence::{Command, Escape, Payload, PayloadEscape, Text};

        for &byte in output {
            self.sequence = match (self.sequence, byte) {
                (Payload(command), 0x07) | (PayloadEscape(command), b'\\') => {
                    self.finish(command);
                    Text
                }
                (_, 0x18 | 0x1a) => Text,
                (Payload(command), 0x1b) => PayloadEscape(command),
                (_, 0x1b) => Escape,
                (Escape | PayloadEscape(_), b']') => {
                    self.payload.clear();
                    Command
                }
                (Command, b'0'..=b'9') if self.payload.len() < 4 => {
                    self.payload.push(byte);
                    Command
                }
                (Command, b';') => {
                    let next = match self.payload.as_slice() {
                        b"0" | b"2" => Payload(OscCommand::Title),
                        b"7501" => Payload(OscCommand::ProgramStatus),
                        _ => Text,
                    };
                    self.payload.clear();
                    next
                }
                (Payload(command), _) => {
                    let limit = match command {
                        OscCommand::Title => 1024,
                        OscCommand::ProgramStatus => 4096,
                    };
                    if self.payload.len() < limit {
                        self.payload.push(byte);
                        Payload(command)
                    } else {
                        Text
                    }
                }
                _ => Text,
            };
        }
    }

    fn finish(&mut self, command: OscCommand) {
        let payload = std::str::from_utf8(&self.payload).ok();
        match command {
            OscCommand::Title => {
                self.title = payload.filter(|title| !title.trim().is_empty()).map(str::to_owned);
            }
            OscCommand::ProgramStatus => {
                if let Some(payload) = payload {
                    self.opencode.report(payload);
                }
            }
        }
    }
}

impl WorkbenchPty {
    pub fn spawn(command: Command, runtime_root: &Path, size: PtySize) -> io::Result<Self> {
        Self::spawn_with_owner(command, runtime_root, size, ())
    }

    pub fn spawn_with_owner(
        mut command: Command,
        runtime_root: &Path,
        size: PtySize,
        owner: impl Send + 'static,
    ) -> io::Result<Self> {
        size.validate()?;
        if !command.get_current_dir().is_some_and(|cwd| cwd.is_absolute() && cwd.is_dir()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "validated launch cwd required",
            ));
        }
        let private = tempfile::Builder::new()
            .prefix("sj-workbench-")
            .permissions(Permissions::from_mode(0o700))
            .tempdir_in(runtime_root)?;
        let (master, slave) = open_pty(size.rows, size.cols)?;
        command.env("TMPDIR", private.path()).env("TERM", "xterm-256color");
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                master: Some(master),
                size,
                replay: VecDeque::new(),
                metadata: TerminalMetadata::default(),
                next: 0,
                stopping: false,
                exit: None,
            }),
            changed: Condvar::new(),
        });
        let worker_state = Arc::clone(&shared);
        let (started, startup) = mpsc::sync_channel(1);
        let worker = thread::Builder::new().name("workbench-pty".into()).spawn(move || {
            let _owner = owner;
            match ChildGroup::spawn(&mut command, slave) {
                Ok(child) => {
                    let _ = started.send(Ok(child.id()));
                    run(child, &worker_state, private);
                }
                Err(error) => {
                    let _ = started.send(Err(error));
                }
            }
        })?;
        let pid = match startup.recv() {
            Ok(Ok(pid)) => pid,
            result => {
                let _ = worker.join();
                return Err(result
                    .ok()
                    .and_then(Result::err)
                    .unwrap_or_else(|| io::Error::other("PTY worker exited during startup")));
            }
        };
        Ok(Self { pid, shared, worker: Some(worker) })
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn terminal_title(&self) -> Option<String> {
        self.shared.state.lock().unwrap().metadata.title.clone()
    }

    pub fn opencode_status(&self) -> Option<ProgramStatus> {
        let mut state = self.shared.state.lock().unwrap();
        let State { metadata, size, replay, .. } = &mut *state;
        metadata.opencode.status(*size, replay)
    }

    pub fn attach(&self, cursor: u64) -> io::Result<PtyAttachment> {
        if cursor > self.shared.state.lock().unwrap().next {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "PTY cursor is ahead of output",
            ));
        }
        Ok(PtyAttachment { session: Arc::downgrade(&self.shared), cursor })
    }

    pub fn read(&self, attachment: &mut PtyAttachment, timeout: Duration) -> io::Result<PtyOutput> {
        self.check_attachment(attachment)?;
        let state = self.shared.state.lock().unwrap();
        let (state, _) = self
            .shared
            .changed
            .wait_timeout_while(state, timeout, |state| {
                state.next == attachment.cursor && state.exit.is_none()
            })
            .unwrap();
        let oldest = state.next - state.replay.len() as u64;
        let start = attachment.cursor.max(oldest);
        let truncated = start != attachment.cursor;
        let bytes = state.replay.range((start - oldest) as usize..).copied().collect();
        attachment.cursor = state.next;
        Ok(PtyOutput { bytes, start, next: state.next, truncated, finished: state.exit.is_some() })
    }

    pub fn write(&self, attachment: &PtyAttachment, bytes: &[u8]) -> io::Result<usize> {
        self.check_attachment(attachment)?;
        let state = self.shared.state.lock().unwrap();
        let mut master = state.live_master()?;
        master.write(bytes).map_err(closed_terminal)
    }

    pub fn resize(&self, attachment: &PtyAttachment, size: PtySize) -> io::Result<()> {
        self.check_attachment(attachment)?;
        size.validate()?;
        let mut state = self.shared.state.lock().unwrap();
        let master = state.live_master()?;
        let winsize =
            libc::winsize { ws_row: size.rows, ws_col: size.cols, ws_xpixel: 0, ws_ypixel: 0 };
        if unsafe { libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ as _, &winsize) } < 0 {
            return Err(closed_terminal(io::Error::last_os_error()));
        }
        state.size = size;
        state.metadata.opencode.resize(size);
        Ok(())
    }

    pub fn exit_status(&self) -> io::Result<Option<ExitStatus>> {
        let state = self.shared.state.lock().unwrap();
        state.exit.as_ref().map(copy_exit).transpose()
    }

    pub fn stop(&self) -> io::Result<ExitStatus> {
        self.request_stop();
        let state = self.shared.state.lock().unwrap();
        let state = self.shared.changed.wait_while(state, |state| state.exit.is_none()).unwrap();
        copy_exit(state.exit.as_ref().unwrap())
    }

    fn request_stop(&self) {
        self.shared.state.lock().unwrap().stopping = true;
    }

    fn check_attachment(&self, attachment: &PtyAttachment) -> io::Result<()> {
        if !Weak::ptr_eq(&attachment.session, &Arc::downgrade(&self.shared)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "attachment belongs to another PTY session",
            ));
        }
        Ok(())
    }
}

impl Drop for WorkbenchPty {
    fn drop(&mut self) {
        self.request_stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl State {
    fn live_master(&self) -> io::Result<&File> {
        self.master.as_ref().filter(|_| !self.stopping).ok_or_else(|| {
            io::Error::new(io::ErrorKind::BrokenPipe, "PTY session ended or is stopping")
        })
    }
}

fn copy_exit(exit: &io::Result<ExitStatus>) -> io::Result<ExitStatus> {
    match exit {
        Ok(status) => Ok(*status),
        Err(error) => Err(io::Error::new(error.kind(), error.to_string())),
    }
}

fn closed_terminal(error: io::Error) -> io::Error {
    if error.raw_os_error() == Some(libc::EIO) {
        io::Error::new(io::ErrorKind::BrokenPipe, "PTY terminal closed")
    } else {
        error
    }
}

fn run(mut child: ChildGroup, shared: &Shared, private: tempfile::TempDir) {
    let outcome = monitor(&child, shared);

    let mut master = shared.state.lock().unwrap().master.take().unwrap();
    child.terminate();
    let tail = {
        let mut state = shared.state.lock().unwrap();
        drain(&mut master, &mut state)
    };
    drop(master);
    let status = child.reap();
    let cleanup = private.close();
    let result = outcome.and(status).and_then(|status| tail.and(cleanup).map(|_| status));
    shared.state.lock().unwrap().exit = Some(result);
    shared.changed.notify_all();
}

fn monitor(child: &ChildGroup, shared: &Shared) -> io::Result<()> {
    loop {
        let (fd, full) = {
            let mut state = shared.state.lock().unwrap();
            if state.stopping || child.has_exited()? {
                return Ok(());
            }
            let mut master = state.master.take().unwrap();
            let fd = master.as_raw_fd();
            let before = state.next;
            let full = drain(&mut master, &mut state);
            state.master = Some(master);
            if state.next != before {
                shared.changed.notify_all();
            }
            (fd, full?)
        };
        if full {
            thread::yield_now();
        } else {
            wait_readable(fd)?;
        }
    }
}

fn wait_readable(fd: RawFd) -> io::Result<()> {
    let mut ready = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    let result = unsafe { libc::poll(&mut ready, 1, POLL_INTERVAL.as_millis() as _) };
    if result < 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    } else if ready.revents & (libc::POLLHUP | libc::POLLERR) != 0 {
        thread::sleep(POLL_INTERVAL);
    }
    Ok(())
}

fn drain(master: &mut File, state: &mut State) -> io::Result<bool> {
    let mut bytes = [0; 8192];
    for _ in 0..8 {
        let count = match master.read(&mut bytes) {
            Ok(0) => return Ok(false),
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.raw_os_error() == Some(libc::EIO) =>
            {
                return Ok(false);
            }
            Err(error) => return Err(error),
        };
        let output = &bytes[..count];
        state.metadata.observe(output);
        state.metadata.opencode.observe(output);
        let discard = (state.replay.len() + count).saturating_sub(REPLAY_CAPACITY);
        state.replay.drain(..discard);
        state.replay.extend(output);
        state.next += count as u64;
    }
    Ok(true)
}
