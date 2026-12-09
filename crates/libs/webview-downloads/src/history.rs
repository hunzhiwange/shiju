use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct DownloadRecord {
    #[serde(skip)]
    pub id: String,
    pub name: Option<String>,
    pub path: Option<PathBuf>,
    pub finished_at_ms: u64,
    pub success: bool,
}

fn history_directory() -> PathBuf {
    webview_storage::webview_data_dir().join("downloads")
}

pub fn download_directory() -> Option<PathBuf> {
    directories::UserDirs::new()
        .and_then(|dirs| dirs.download_dir().map(Path::to_path_buf))
        .or_else(|| std::env::current_dir().ok())
}

pub(super) fn record(path: Option<&Path>, success: bool) -> io::Result<()> {
    let directory = history_directory();
    fs::create_dir_all(&directory)?;
    let entry = DownloadRecord {
        id: String::new(),
        name: path.and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned()),
        path: path.filter(|path| success && path.is_absolute()).map(Path::to_path_buf),
        finished_at_ms: SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis()
            as u64,
        success,
    };
    let mut file = tempfile::Builder::new().prefix("download-").tempfile_in(&directory)?;
    serde_json::to_writer(file.as_file_mut(), &entry)?;
    file.flush()?;
    let destination = file.path().with_extension("json");
    // Each helper publishes one complete file per transfer, with no shared read-modify-write.
    file.persist_noclobber(destination).map_err(|error| error.error)?;
    Ok(())
}

pub fn read_history() -> io::Result<Vec<DownloadRecord>> {
    let entries = match fs::read_dir(history_directory()) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut records = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "json")
                || !entry.file_type().ok()?.is_file()
                || entry.metadata().ok()?.len() > 65_536
            {
                return None;
            }
            let id = path.file_stem()?.to_str()?;
            if !id.starts_with("download-") {
                return None;
            }
            let id = id.to_owned();
            let mut record =
                serde_json::from_slice::<DownloadRecord>(&fs::read(path).ok()?).ok()?;
            if record.finished_at_ms > 8_640_000_000_000_000 {
                return None;
            }
            record.id = id;
            Some(record)
        })
        .collect::<Vec<_>>();
    records.sort_by(|left, right| {
        right.finished_at_ms.cmp(&left.finished_at_ms).then_with(|| left.id.cmp(&right.id))
    });
    Ok(records)
}
