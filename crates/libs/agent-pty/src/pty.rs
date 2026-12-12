use agent_bus as bus;
use ordered_id as id;
use crate::host as instance;
use shell_command as shell;
use agent_log as log;
use portable_pty::{CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::{Arc, Mutex};

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("pty".to_string()));
        m
    }))
});

const BUFFER_LIMIT: usize = 1024 * 1024 * 2;

pub mod event {
    use agent_bus as bus;

    pub const CREATED: bus::Definition = bus::Definition { r#type: "pty.created" };

    pub const UPDATED: bus::Definition = bus::Definition { r#type: "pty.updated" };

    pub const EXITED: bus::Definition = bus::Definition { r#type: "pty.exited" };

    pub const DELETED: bus::Definition = bus::Definition { r#type: "pty.deleted" };

    pub const DATA: bus::Definition = bus::Definition { r#type: "pty.data" };
}

#[derive(Debug)]
pub enum Error {
    Invalid(String),
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Invalid(e) => write!(f, "{}", e),
            Error::Io(e) => write!(f, "{}", e),
            Error::Json(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Error::Io(value)
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Error::Json(value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    Exited,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub id: String,
    pub title: String,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub status: Status,
    pub pid: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub env: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Size {
    pub rows: u16,
    pub cols: u16,
}

struct BufferState {
    bytes: Vec<u8>,
    buffer_cursor: usize,
    cursor: usize,
}

impl BufferState {
    fn new() -> Self {
        Self { bytes: Vec::new(), buffer_cursor: 0, cursor: 0 }
    }

    fn push(&mut self, chunk: &[u8]) {
        self.cursor = self.cursor.saturating_add(chunk.len());
        self.bytes.extend_from_slice(chunk);

        if self.bytes.len() <= BUFFER_LIMIT {
            return;
        }

        let excess = self.bytes.len() - BUFFER_LIMIT;
        self.bytes.drain(0..excess);
        self.buffer_cursor = self.buffer_cursor.saturating_add(excess);
    }

    fn slice_from(&self, cursor: i64) -> (Vec<u8>, usize, usize) {
        let start = self.buffer_cursor;
        let end = self.cursor;

        let from = if cursor == -1 {
            end
        } else if cursor >= 0 {
            cursor as usize
        } else {
            0
        };

        if from >= end {
            return (Vec::new(), start, end);
        }

        let offset = from.saturating_sub(start);

        if offset >= self.bytes.len() {
            return (Vec::new(), start, end);
        }

        (self.bytes[offset..].to_vec(), start, end)
    }
}

struct Session {
    info: Mutex<Info>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn portable_pty::Child + Send>>,
    buffer: Mutex<BufferState>,
}

type Sessions = Arc<Mutex<HashMap<String, Arc<Session>>>>;

fn instance_sessions() -> impl Fn() -> crate::host::BoxFuture<Arc<State>> {
    || instance::state()
}

#[derive(Default)]
pub struct State {
    sessions: Sessions,
}

impl State {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn dispose(&self) {
        let entries = {
            let mut lock = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            let values = lock.values().cloned().collect::<Vec<_>>();
            lock.clear();
            values
        };
        for session in entries {
            let _ = kill_session(&session);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub async fn list() -> Vec<Info> {
    Vec::new()
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn list() -> Vec<Info> {
    let sessions = instance_sessions()().await;
    let lock = sessions.sessions.lock().unwrap_or_else(|e| e.into_inner());
    lock.values().filter_map(|s| s.info.lock().ok().map(|i| i.clone())).collect::<Vec<_>>()
}

#[cfg(target_arch = "wasm32")]
pub async fn get(_id: &str) -> Option<Info> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn get(id: &str) -> Option<Info> {
    let sessions = instance_sessions()().await;
    let lock = sessions.sessions.lock().ok()?;
    let s = lock.get(id)?.clone();
    s.info.lock().ok().map(|i| i.clone())
}

#[cfg(target_arch = "wasm32")]
pub async fn create(_input: CreateInput) -> Result<Info, Error> {
    Err(Error::Invalid("pty 在 Web 版本不可用".to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn create(input: CreateInput) -> Result<Info, Error> {
    let id = id::create(id::Prefix::Pty, false, None).map_err(|e| Error::Invalid(e.to_string()))?;

    let mut command = input.command.unwrap_or_else(|| shell::ACCEPTABLE.clone());
    let mut args = input.args.unwrap_or_default();

    if command.ends_with("sh") {
        args.push("-l".to_string());
    }

    if command.is_empty() {
        command = shell::ACCEPTABLE.clone();
    }

    let cwd = input.cwd.unwrap_or_else(instance::directory);
    if cwd.trim().is_empty() {
        return Err(Error::Invalid("missing cwd".to_string()));
    }

    let mut env: HashMap<String, String> = std::env::vars().collect();
    if let Some(extra) = input.env {
        for (k, v) in extra {
            env.insert(k, v);
        }
    }

    env.insert("TERM".to_string(), "xterm-256color".to_string());
    env.insert("VIBEWINDOW_TERMINAL".to_string(), "1".to_string());

    #[cfg(windows)]
    {
        env.insert("LC_ALL".to_string(), "C.UTF-8".to_string());
        env.insert("LC_CTYPE".to_string(), "C.UTF-8".to_string());
        env.insert("LANG".to_string(), "C.UTF-8".to_string());
    }

    LOGGER.info(
        "creating session",
        Some({
            let mut m = Map::new();
            m.insert("id".to_string(), Value::String(id.clone()));
            m.insert("cmd".to_string(), Value::String(command.clone()));
            m.insert("cwd".to_string(), Value::String(cwd.clone()));
            m
        }),
    );

    let pty_system = portable_pty::native_pty_system();
    let pair = pty_system
        .openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| Error::Invalid(e.to_string()))?;

    let mut cmd = CommandBuilder::new(command.clone());
    cmd.args(args.clone());
    cmd.cwd(PathBuf::from(cwd.clone()));
    for (k, v) in env {
        cmd.env(k, v);
    }

    let child = pair.slave.spawn_command(cmd).map_err(|e| Error::Invalid(format!("{e:?}")))?;
    drop(pair.slave);

    let pid = child.process_id().unwrap_or(0);

    let title =
        input.title.unwrap_or_else(|| format!("Terminal {}", &id[id.len().saturating_sub(4)..]));

    let info = Info {
        id: id.clone(),
        title,
        command,
        args,
        cwd: cwd.clone(),
        status: Status::Running,
        pid,
    };

    let mut reader = pair.master.try_clone_reader().map_err(|e| Error::Invalid(e.to_string()))?;
    let writer = pair.master.take_writer().map_err(|e| Error::Invalid(e.to_string()))?;
    let master: Box<dyn MasterPty + Send> = pair.master;

    let session = Arc::new(Session {
        info: Mutex::new(info.clone()),
        master: Mutex::new(master),
        writer: Mutex::new(writer),
        child: Mutex::new(child),
        buffer: Mutex::new(BufferState::new()),
    });

    let sessions = instance_sessions()().await;
    sessions.sessions.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), session.clone());

    let directory = cwd.clone();
    let id2 = id.clone();
    let session2 = session.clone();

    std::thread::spawn(move || {
        loop {
            let mut buf = [0u8; 8192];
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(_) => break,
            };
            let chunk = &buf[..n];

            if let Ok(mut b) = session2.buffer.lock() {
                b.push(chunk);
                let cursor = b.cursor;
                let text = String::from_utf8_lossy(chunk).to_string();
                let _ = bus::publish(
                    event::DATA,
                    serde_json::json!({ "id": id2, "data": text, "cursor": cursor }),
                    Some(directory.clone()),
                );
            }
        }
    });

    let sessions2 = sessions.clone();
    let id3 = id.clone();
    let directory2 = cwd.clone();
    std::thread::spawn(move || {
        let exit_code = wait_exit_code(&session);

        if let Ok(mut info) = session.info.lock() {
            info.status = Status::Exited;
        }

        let _ = bus::publish(
            event::EXITED,
            serde_json::json!({ "id": id3, "exitCode": exit_code }),
            Some(directory2.clone()),
        );

        sessions2.sessions.lock().unwrap_or_else(|e| e.into_inner()).remove(&id3);
    });

    let _ = bus::publish(event::CREATED, serde_json::json!({ "info": info }), Some(cwd));
    Ok(info)
}

#[cfg(target_arch = "wasm32")]
pub async fn update(_id: &str, _input: UpdateInput) -> Result<Option<Info>, Error> {
    Ok(None)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn update(id: &str, input: UpdateInput) -> Result<Option<Info>, Error> {
    let sessions = instance_sessions()().await;
    let s = {
        let lock = sessions.sessions.lock().unwrap_or_else(|e| e.into_inner());
        lock.get(id).cloned()
    };
    let Some(session) = s else { return Ok(None) };

    if let Some(title) = input.title
        && let Ok(mut info) = session.info.lock() {
            info.title = title;
        }

    if let Some(size) = input.size
        && let Ok(m) = session.master.lock() {
            let _ = m.resize(PtySize {
                rows: size.rows,
                cols: size.cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }

    let info = session.info.lock().ok().map(|i| i.clone());
    if let Some(info) = info.clone() {
        let _ = bus::publish(event::UPDATED, serde_json::json!({ "info": info }), None);
    }
    Ok(info)
}

#[cfg(target_arch = "wasm32")]
pub async fn remove(_id: &str) -> Result<bool, Error> {
    Ok(true)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn remove(id: &str) -> Result<bool, Error> {
    let sessions = instance_sessions()().await;
    let removed = sessions.sessions.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    let Some(session) = removed else { return Ok(true) };

    LOGGER.info(
        "removing session",
        Some({
            let mut m = Map::new();
            m.insert("id".to_string(), Value::String(id.to_string()));
            m
        }),
    );

    let _ = kill_session(&session);

    let _ = bus::publish(event::DELETED, serde_json::json!({ "id": id }), None);
    Ok(true)
}

#[cfg(target_arch = "wasm32")]
pub async fn resize(_id: &str, _cols: u16, _rows: u16) {}

#[cfg(not(target_arch = "wasm32"))]
pub async fn resize(id: &str, cols: u16, rows: u16) {
    let _ = update(id, UpdateInput { title: None, size: Some(Size { rows, cols }) }).await;
}

#[cfg(target_arch = "wasm32")]
pub async fn write(_id: &str, _data: &str) {}

#[cfg(not(target_arch = "wasm32"))]
pub async fn write(id: &str, data: &str) {
    let sessions = instance_sessions()().await;
    let sessions = match sessions.sessions.lock() {
        Ok(lock) => lock,
        Err(e) => e.into_inner(),
    };
    let Some(session) = sessions.get(id).cloned() else { return };

    if let Ok(info) = session.info.lock()
        && info.status != Status::Running {
            return;
        }

    if let Ok(mut w) = session.writer.lock() {
        let _ = w.write_all(data.as_bytes());
        let _ = w.flush();
    }
}

#[cfg(target_arch = "wasm32")]
pub async fn read(_id: &str, _cursor: i64) -> Option<(String, usize)> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn read(id: &str, cursor: i64) -> Option<(String, usize)> {
    let sessions = instance_sessions()().await;
    let lock = sessions.sessions.lock().ok()?;
    let s = lock.get(id)?.clone();
    let buf = s.buffer.lock().ok()?;
    let (bytes, _start, end) = buf.slice_from(cursor);
    Some((String::from_utf8_lossy(&bytes).to_string(), end))
}

#[cfg(not(target_arch = "wasm32"))]
fn kill_session(session: &Arc<Session>) -> bool {
    if let Ok(mut child) = session.child.lock() {
        let _ = child.kill();
    }
    true
}

#[cfg(not(target_arch = "wasm32"))]
fn wait_exit_code(session: &Arc<Session>) -> i32 {
    let status = session.child.lock().ok().and_then(|mut c| c.wait().ok());
    status.map(|s| s.exit_code() as i32).unwrap_or(-1)
}

#[cfg(test)]
#[path = "pty_tests.rs"]
mod pty_tests;
