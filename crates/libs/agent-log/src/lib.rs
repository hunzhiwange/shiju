use agent_paths as global;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    fn priority(self) -> usize {
        match self {
            Level::Debug => 0,
            Level::Info => 1,
            Level::Warn => 2,
            Level::Error => 3,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO ",
            Level::Warn => "WARN ",
            Level::Error => "ERROR",
        }
    }
}

#[derive(Debug, Clone)]
pub struct InitOptions {
    pub print: bool,

    pub dev: bool,

    pub level: Option<Level>,
}

static LEVEL: AtomicUsize = AtomicUsize::new(Level::Info as usize);

static LAST_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn should_log(input: Level) -> bool {
    let cur = LEVEL.load(Ordering::Relaxed);
    input.priority() >= cur
}

enum Writer {
    Stderr,
    File(Arc<Mutex<BufWriter<File>>>),
}

static WRITER: LazyLock<Mutex<Writer>> = LazyLock::new(|| Mutex::new(Writer::Stderr));

static LOG_PATH: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(|| Mutex::new(None));

pub fn file() -> Option<PathBuf> {
    LOG_PATH.lock().ok().and_then(|p| p.clone())
}

fn write_line(line: &str) {
    let mut lock = match WRITER.lock() {
        Ok(l) => l,
        Err(_) => return,
    };
    match &mut *lock {
        Writer::Stderr => {
            let _ = std::io::stderr().write_all(line.as_bytes());
        }
        Writer::File(f) => {
            let mut file_lock = match f.lock() {
                Ok(l) => l,
                Err(_) => return,
            };
            let _ = file_lock.write_all(line.as_bytes());
            let _ = file_lock.flush();
        }
    }
}

fn log_dir() -> PathBuf {
    global::paths().log.clone()
}

pub fn init(options: InitOptions) {
    let dir = log_dir();
    init_in_dir(options, &dir);
}

fn init_in_dir(options: InitOptions, dir: &Path) {
    if let Some(lv) = options.level {
        LEVEL.store(lv.priority(), Ordering::Relaxed);
    }

    cleanup(dir);

    if options.print {
        if let Ok(mut w) = WRITER.lock() {
            *w = Writer::Stderr;
        }
        if let Ok(mut p) = LOG_PATH.lock() {
            *p = None;
        }
        return;
    }

    let name =
        if options.dev { "dev.log".to_string() } else { format!("{}.log", iso_file_stamp_utc()) };
    let path = dir.join(name);

    let _ = std::fs::create_dir_all(dir);

    let _ = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(&path);

    let file = match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(f) => f,
        Err(_) => return,
    };

    let writer = Arc::new(Mutex::new(BufWriter::new(file)));

    if let Ok(mut w) = WRITER.lock() {
        *w = Writer::File(writer);
    }

    if let Ok(mut p) = LOG_PATH.lock() {
        *p = Some(path);
    }
}

fn iso_seconds_utc() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as i64;

    #[cfg(not(target_arch = "wasm32"))]
    {
        use time::{OffsetDateTime, UtcOffset, format_description};
        let fmt = format_description::parse_borrowed::<2>(
            "[year]-[month]-[day]T[hour]:[minute]:[second]",
        )
        .unwrap_or_default();
        let dt = OffsetDateTime::from_unix_timestamp(secs)
            .unwrap_or(OffsetDateTime::UNIX_EPOCH)
            .to_offset(UtcOffset::UTC);
        dt.format(&fmt).unwrap_or_else(|_| "1970-01-01T00:00:00".to_string())
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = secs;
        "1970-01-01T00:00:00".to_string()
    }
}

fn iso_file_stamp_utc() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as i64;

    #[cfg(not(target_arch = "wasm32"))]
    {
        use time::{OffsetDateTime, UtcOffset, format_description};
        let fmt =
            format_description::parse_borrowed::<2>("[year]-[month]-[day]T[hour][minute][second]")
                .unwrap_or_default();
        let dt = OffsetDateTime::from_unix_timestamp(secs)
            .unwrap_or(OffsetDateTime::UNIX_EPOCH)
            .to_offset(UtcOffset::UTC);
        dt.format(&fmt).unwrap_or_else(|_| "1970-01-01T000000".to_string())
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = secs;
        "1970-01-01T000000".to_string()
    }
}

fn cleanup(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|s| s.to_str()).map(is_timestamp_log_name).unwrap_or(false)
        })
        .collect();

    files.sort();

    if files.len() <= 5 {
        return;
    }

    let delete_count = files.len().saturating_sub(10);
    if delete_count == 0 {
        return;
    }

    for p in files.into_iter().take(delete_count) {
        let _ = std::fs::remove_file(p);
    }
}

fn is_timestamp_log_name(name: &str) -> bool {
    let bytes = name.as_bytes();

    if bytes.len() != "0000-00-00T000000.log".len() {
        return false;
    }

    let check_digit = |i: usize| bytes.get(i).map(|b| b.is_ascii_digit()).unwrap_or(false);

    for i in [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 13, 14, 15, 16] {
        if !check_digit(i) {
            return false;
        }
    }

    name.get(4..5) == Some("-")
        && name.get(7..8) == Some("-")
        && name.get(10..11) == Some("T")
        && name.ends_with(".log")
}

#[derive(Clone)]
pub struct Logger {
    inner: Arc<LoggerInner>,
}

struct LoggerInner {
    tags: Mutex<Map<String, Value>>,
}

static LOGGERS: LazyLock<Mutex<HashMap<String, Logger>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub static DEFAULT: LazyLock<Logger> = LazyLock::new(|| {
    create(Some(map_from_pairs([("service", Value::String("default".to_string()))])))
});

pub fn create(tags: Option<Map<String, Value>>) -> Logger {
    let tags = tags.unwrap_or_default();

    if let Some(service) = tags.get("service").and_then(|v| v.as_str()).map(str::to_string)
        && let Ok(mut lock) = LOGGERS.lock()
    {
        if let Some(cached) = lock.get(&service) {
            return cached.clone();
        }

        let logger = Logger { inner: Arc::new(LoggerInner { tags: Mutex::new(tags) }) };
        lock.insert(service, logger.clone());
        return logger;
    }

    Logger { inner: Arc::new(LoggerInner { tags: Mutex::new(tags) }) }
}

fn map_from_pairs<const N: usize>(pairs: [(&'static str, Value); N]) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    m
}

impl Logger {
    pub fn tag(&self, key: &str, value: &str) -> Self {
        if let Ok(mut lock) = self.inner.tags.lock() {
            lock.insert(key.to_string(), Value::String(value.to_string()));
        }
        self.clone()
    }

    pub fn clone_logger(&self) -> Self {
        let snap = self.tags_snapshot();
        Logger { inner: Arc::new(LoggerInner { tags: Mutex::new(snap) }) }
    }

    pub fn debug(&self, message: impl ToString, extra: Option<Map<String, Value>>) {
        self.log(Level::Debug, message.to_string(), extra);
    }

    pub fn info(&self, message: impl ToString, extra: Option<Map<String, Value>>) {
        self.log(Level::Info, message.to_string(), extra);
    }

    pub fn warn(&self, message: impl ToString, extra: Option<Map<String, Value>>) {
        self.log(Level::Warn, message.to_string(), extra);
    }

    pub fn error(&self, message: impl ToString, extra: Option<Map<String, Value>>) {
        self.log(Level::Error, message.to_string(), extra);
    }

    pub fn time(&self, message: impl ToString, extra: Option<Map<String, Value>>) -> Timer {
        let msg = message.to_string();

        let mut started_extra = extra.clone().unwrap_or_default();
        started_extra.insert("status".to_string(), Value::String("started".to_string()));
        self.info(msg.clone(), Some(started_extra));

        Timer {
            stopped: AtomicBool::new(false),
            logger: self.clone(),
            message: msg,
            start_ms: now_ms(),
            extra,
        }
    }

    fn log(&self, level: Level, message: String, extra: Option<Map<String, Value>>) {
        if !should_log(level) {
            return;
        }

        let line = self.build(level, &message, extra.as_ref());
        write_line(&line);
    }

    fn tags_snapshot(&self) -> Map<String, Value> {
        self.inner.tags.lock().ok().map(|t| t.clone()).unwrap_or_default()
    }

    fn build(&self, level: Level, message: &str, extra: Option<&Map<String, Value>>) -> String {
        let mut merged = self.tags_snapshot();
        if let Some(extra) = extra {
            for (k, v) in extra {
                merged.insert(k.clone(), v.clone());
            }
        }

        merged.retain(|_, v| !v.is_null());

        let prefix = merged
            .iter()
            .map(|(k, v)| {
                let mut out = String::new();
                out.push_str(k);
                out.push('=');
                match v {
                    Value::String(s) => out.push_str(s),
                    _ => out.push_str(
                        &serde_json::to_string(v).unwrap_or_else(|_| "\"?\"".to_string()),
                    ),
                }
                out
            })
            .collect::<Vec<_>>()
            .join(" ");

        let now = now_ms();
        let last = LAST_MS.swap(now, Ordering::Relaxed);
        let diff = if last == 0 { 0 } else { now.saturating_sub(last) };

        let ts = iso_seconds_utc();

        let mut parts: Vec<String> = Vec::new();
        parts.push(level.label().to_string());
        parts.push(ts);
        parts.push(format!("+{}ms", diff));
        if !prefix.is_empty() {
            parts.push(prefix);
        }
        if !message.is_empty() {
            parts.push(message.to_string());
        }

        parts.join(" ") + "\n"
    }
}

pub struct Timer {
    stopped: AtomicBool,
    logger: Logger,
    message: String,
    start_ms: u64,
    extra: Option<Map<String, Value>>,
}

impl Timer {
    pub fn stop(&self) {
        if self.stopped.swap(true, Ordering::Relaxed) {
            return;
        }

        let mut completed_extra = self.extra.clone().unwrap_or_default();
        completed_extra.insert("status".to_string(), Value::String("completed".to_string()));
        completed_extra.insert(
            "duration".to_string(),
            Value::Number(serde_json::Number::from(now_ms().saturating_sub(self.start_ms))),
        );

        self.logger.info(self.message.clone(), Some(completed_extra));
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod log_tests;
