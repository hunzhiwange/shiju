use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "macos", windows))]
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use url::Url;

#[derive(Clone, Deserialize, PartialEq, Eq, Serialize)]
pub struct DownloadRecord {
    #[serde(skip)]
    pub id: String,
    pub name: Option<String>,
    path: Option<PathBuf>,
    pub finished_at_ms: u64,
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link: Option<String>,
}

impl std::fmt::Debug for DownloadRecord {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("DownloadRecord").field("id", &self.id).finish_non_exhaustive()
    }
}

impl DownloadRecord {
    pub fn available(&self) -> bool {
        self.saved_path().is_some_and(Path::is_file)
    }

    pub fn reveal(&self) -> bool {
        self.saved_path().is_some_and(|path| path.is_file() && reveal(path))
    }

    pub fn open(&self) -> bool {
        self.saved_path().is_some_and(|path| path.is_file() && open::that(path).is_ok())
    }

    pub fn link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    fn saved_path(&self) -> Option<&Path> {
        self.path.as_deref().filter(|path| self.success && path.is_absolute())
    }
}

fn history_directory() -> PathBuf {
    crate::webview_data_dir().join("downloads")
}

pub fn download_directory() -> Option<PathBuf> {
    directories::UserDirs::new()
        .and_then(|dirs| dirs.download_dir().map(Path::to_path_buf))
        .or_else(|| std::env::current_dir().ok())
}

pub fn open_folder() -> bool {
    download_directory().is_some_and(|path| path.is_dir() && open::that(path).is_ok())
}

fn reveal(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    return Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .status()
        .is_ok_and(|status| status.success());
    #[cfg(windows)]
    return Command::new("explorer.exe").arg("/select,").arg(path).spawn().is_ok();
    #[cfg(all(unix, not(target_os = "macos")))]
    path.parent().is_some_and(|folder| open::that(folder).is_ok())
}

fn source_metadata(source: &str) -> (Option<String>, Option<String>) {
    let address = source.strip_prefix("blob:").unwrap_or(source);
    if address.len() > 4096 || !(address.starts_with("https://") || address.starts_with("http://"))
    {
        return (None, None);
    }
    let Ok(url) = Url::parse(address) else { return (None, None) };
    if !url.has_host() {
        return (None, None);
    }
    let origin = Some(url.origin().ascii_serialization());
    // Blob URLs expire with the page. Query strings and user info may contain credentials.
    let link = (address == source
        && url.query().is_none()
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.to_string());
    (origin, link)
}

pub fn record(path: Option<&Path>, success: bool, source: Option<&str>) -> io::Result<()> {
    let directory = history_directory();
    fs::create_dir_all(&directory)?;
    let (origin, link) = source.map(source_metadata).unwrap_or_default();
    let entry = DownloadRecord {
        id: String::new(),
        name: path.and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned()),
        path: path.filter(|path| success && path.is_absolute()).map(Path::to_path_buf),
        finished_at_ms: SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis()
            as u64,
        success,
        origin,
        link,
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
            if !valid_record_id(id) {
                return None;
            }
            let id = id.to_owned();
            let mut record =
                serde_json::from_slice::<DownloadRecord>(&fs::read(path).ok()?).ok()?;
            if record.finished_at_ms > 8_640_000_000_000_000 {
                return None;
            }
            record.id = id;
            record.link = record.link.as_deref().and_then(|link| source_metadata(link).1);
            Some(record)
        })
        .collect::<Vec<_>>();
    records.sort_by(|left, right| {
        right.finished_at_ms.cmp(&left.finished_at_ms).then_with(|| left.id.cmp(&right.id))
    });
    Ok(records)
}

fn valid_record_id(id: &str) -> bool {
    id.strip_prefix("download-").is_some_and(|suffix| {
        !suffix.is_empty()
            && suffix.len() <= 64
            && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

pub fn remove_records(ids: &[String]) -> io::Result<()> {
    let directory = history_directory();
    for id in ids {
        if !valid_record_id(id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid download record ID"));
        }
        match fs::remove_file(directory.join(format!("{id}.json"))) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
