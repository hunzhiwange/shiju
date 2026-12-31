use super::{content_file::safe_join, source::ValidatedSource};
use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::SystemTime,
};
use vw_api_external_session::{
    ContentRef, DiffSummary, ExternalSessionIdentity, ImageRef, ImageSource, MessageMeta,
    SessionBlock, SessionMessage, SessionProvider,
};

pub const MAX_ENTRIES: usize = 8;
pub const MAX_TOTAL_BYTES: usize = 96 * 1024 * 1024;
const MAX_FINGERPRINT_FILES: usize = 100_000;

#[derive(Debug)]
pub struct Transcript {
    messages: Vec<SessionMessage>,
    message_bytes: Vec<usize>,
    approx_bytes: usize,
}
impl Transcript {
    pub fn new(messages: Vec<SessionMessage>) -> Result<Self, String> {
        let mut message_bytes = Vec::with_capacity(messages.len());
        let mut approx_bytes = 0usize;
        for message in &messages {
            let size = estimate_message_bytes(message);
            approx_bytes =
                approx_bytes.checked_add(size).ok_or("session transcript is too large")?;
            message_bytes.push(size);
        }
        Ok(Self { messages, message_bytes, approx_bytes })
    }
    pub fn messages(&self) -> &[SessionMessage] {
        &self.messages
    }
    pub fn message_bytes(&self) -> &[usize] {
        &self.message_bytes
    }
    pub fn approx_bytes(&self) -> usize {
        self.approx_bytes
    }
}

fn opt_str_bytes(value: Option<&str>, overhead: usize) -> usize {
    value.map_or(0, |text| overhead.saturating_add(text.len()))
}

fn estimate_content_ref_bytes(content: &ContentRef) -> usize {
    match content {
        ContentRef::Jsonl { pointer, .. } => 48usize.saturating_add(pointer.len()),
        ContentRef::Sqlite { table, id, column, pointer } => 64usize
            .saturating_add(table.len())
            .saturating_add(id.len())
            .saturating_add(column.len())
            .saturating_add(pointer.len()),
        ContentRef::File { rel_path, pointer } => {
            40usize.saturating_add(rel_path.len()).saturating_add(pointer.len())
        }
        ContentRef::Sidecar { rel_path } => 32usize.saturating_add(rel_path.len()),
    }
}

fn opt_content_ref_bytes(content: Option<&ContentRef>) -> usize {
    content.map_or(0, estimate_content_ref_bytes)
}

fn estimate_image_source_bytes(source: &ImageSource) -> usize {
    match source {
        ImageSource::Inline { content } => {
            28usize.saturating_add(estimate_content_ref_bytes(content))
        }
        ImageSource::LocalFile { path } => 32usize.saturating_add(path.len()),
    }
}

fn estimate_image_ref_bytes(image: &ImageRef) -> usize {
    40usize
        .saturating_add(image.media_type.len())
        .saturating_add(opt_str_bytes(image.alt.as_deref(), 9))
        .saturating_add(estimate_image_source_bytes(&image.source))
}

fn estimate_diff_bytes(diff: &DiffSummary) -> usize {
    let files_bytes = diff
        .files
        .iter()
        .fold(0usize, |sum, file| sum.saturating_add(48).saturating_add(file.path.len()));
    48usize.saturating_add(files_bytes).saturating_add(opt_content_ref_bytes(diff.full.as_ref()))
}

fn estimate_block_bytes(block: &SessionBlock) -> usize {
    match block {
        SessionBlock::Text { text, full } => {
            28usize.saturating_add(text.len()).saturating_add(opt_content_ref_bytes(full.as_ref()))
        }
        SessionBlock::Thinking { text, summary, redacted, duration_ms, full } => 32usize
            .saturating_add(text.len())
            .saturating_add(opt_str_bytes(summary.as_deref(), 13))
            .saturating_add(if *redacted { 16 } else { 0 })
            .saturating_add(if duration_ms.is_some() { 24 } else { 0 })
            .saturating_add(opt_content_ref_bytes(full.as_ref())),
        SessionBlock::ToolCall {
            id,
            raw_name,
            kind: _,
            title,
            detail,
            server,
            input_preview,
            input_total_len: _,
            input_full,
            diff,
            by_user,
        } => 128usize
            .saturating_add(id.len())
            .saturating_add(raw_name.len())
            .saturating_add(title.len())
            .saturating_add(opt_str_bytes(detail.as_deref(), 12))
            .saturating_add(opt_str_bytes(server.as_deref(), 12))
            .saturating_add(input_preview.len())
            .saturating_add(opt_content_ref_bytes(input_full.as_ref()))
            .saturating_add(diff.as_ref().map_or(0, estimate_diff_bytes))
            .saturating_add(if *by_user { 14 } else { 0 }),
        SessionBlock::ToolResult {
            call_id,
            status: _,
            preview,
            total_len: _,
            line_count: _,
            truncated: _,
            full,
            exit_code,
            duration_ms,
            images,
            saved_path,
        } => {
            let images_bytes = images
                .iter()
                .fold(0usize, |sum, image| sum.saturating_add(estimate_image_ref_bytes(image)));
            120usize
                .saturating_add(call_id.len())
                .saturating_add(preview.len())
                .saturating_add(opt_content_ref_bytes(full.as_ref()))
                .saturating_add(if exit_code.is_some() { 16 } else { 0 })
                .saturating_add(if duration_ms.is_some() { 24 } else { 0 })
                .saturating_add(images_bytes)
                .saturating_add(opt_str_bytes(saved_path.as_deref(), 15))
        }
        SessionBlock::Image { image } => 28usize.saturating_add(estimate_image_ref_bytes(image)),
        SessionBlock::Event { kind: _, text, url, full } => 36usize
            .saturating_add(opt_str_bytes(text.as_deref(), 10))
            .saturating_add(opt_str_bytes(url.as_deref(), 9))
            .saturating_add(opt_content_ref_bytes(full.as_ref())),
        SessionBlock::Step { phase: _, tokens, cost_usd, reason } => 32usize
            .saturating_add(if tokens.is_some() { 20 } else { 0 })
            .saturating_add(if cost_usd.is_some() { 24 } else { 0 })
            .saturating_add(opt_str_bytes(reason.as_deref(), 12)),
    }
}

fn estimate_meta_bytes(meta: &MessageMeta) -> usize {
    12usize
        .saturating_add(opt_str_bytes(meta.model.as_deref(), 11))
        .saturating_add(if meta.input_tokens.is_some() { 24 } else { 0 })
        .saturating_add(if meta.output_tokens.is_some() { 25 } else { 0 })
        .saturating_add(if meta.cache_read_tokens.is_some() { 28 } else { 0 })
        .saturating_add(if meta.cache_write_tokens.is_some() { 29 } else { 0 })
        .saturating_add(if meta.reasoning_tokens.is_some() { 28 } else { 0 })
        .saturating_add(if meta.cost_usd.is_some() { 24 } else { 0 })
        .saturating_add(if meta.duration_ms.is_some() { 24 } else { 0 })
        .saturating_add(opt_str_bytes(meta.stop_reason.as_deref(), 16))
}

fn estimate_message_bytes(message: &SessionMessage) -> usize {
    let body_bytes = if message.blocks.is_empty() {
        13usize.saturating_add(message.content.len())
    } else {
        message
            .blocks
            .iter()
            .fold(12usize, |sum, block| sum.saturating_add(estimate_block_bytes(block)))
    };
    24usize
        .saturating_add(message.role.len())
        .saturating_add(body_bytes)
        .saturating_add(if message.ts.is_some() { 20 } else { 0 })
        .saturating_add(opt_str_bytes(message.id.as_deref(), 8))
        .saturating_add(opt_str_bytes(message.turn_id.as_deref(), 12))
        .saturating_add(if message.injected { 16 } else { 0 })
        .saturating_add(message.meta.as_ref().map_or(0, estimate_meta_bytes))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint(Vec<FileStamp>);
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    path: PathBuf,
    modified: SystemTime,
    len: u64,
    directory: bool,
}

pub fn source_fingerprint(source: &ValidatedSource) -> io::Result<Fingerprint> {
    let mut stamps = Vec::new();
    stamp(source.root(), source.path(), false, &mut stamps)?;
    if source.record_id().is_some() {
        let name = source.path().file_name().ok_or_else(invalid)?.to_os_string();
        let mut wal = name;
        wal.push("-wal");
        stamp(source.root(), &source.path().with_file_name(wal), true, &mut stamps)?;
    } else {
        match source.identity().provider {
            SessionProvider::Grokbuild => stamp(
                source.root(),
                &source.path().with_file_name("chat_history.jsonl"),
                true,
                &mut stamps,
            )?,
            SessionProvider::Opencode if source.path().is_dir() => {
                for entry in fs::read_dir(source.path())? {
                    let path = entry?.path();
                    if path.extension().and_then(|v| v.to_str()) == Some("json") {
                        let id = path.file_stem().ok_or_else(invalid)?;
                        stamp(
                            source.root(),
                            &source.root().join("part").join(id),
                            true,
                            &mut stamps,
                        )?;
                    }
                }
            }
            _ => {}
        }
    }
    stamps.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Fingerprint(stamps))
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid session cache source")
}
fn stamp(root: &Path, path: &Path, optional: bool, stamps: &mut Vec<FileStamp>) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if optional && e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
        Ok(_) => {}
    }
    let relative = path.strip_prefix(root).map_err(|_| invalid())?.to_str().ok_or_else(invalid)?;
    if Path::new(relative).components().count() > 64 {
        return Err(invalid());
    }
    let checked = safe_join(root, relative).map_err(|_| invalid())?;
    let meta = fs::metadata(&checked)?;
    if stamps.len() >= MAX_FINGERPRINT_FILES || (!meta.is_file() && !meta.is_dir()) {
        return Err(invalid());
    }
    stamps.push(FileStamp {
        path: checked.clone(),
        modified: meta.modified()?,
        len: meta.len(),
        directory: meta.is_dir(),
    });
    if meta.is_dir() {
        for entry in fs::read_dir(checked)? {
            stamp(root, &entry?.path(), false, stamps)?;
        }
    }
    Ok(())
}

struct Entry {
    identity: ExternalSessionIdentity,
    root: PathBuf,
    path: PathBuf,
    fingerprint: Fingerprint,
    transcript: Arc<Transcript>,
}
#[derive(Default)]
pub struct TranscriptCache {
    entries: Mutex<VecDeque<Entry>>,
}
impl TranscriptCache {
    pub fn get_or_load<F>(
        &self,
        source: &ValidatedSource,
        load: F,
    ) -> Result<(Arc<Transcript>, bool), String>
    where
        F: FnOnce() -> Result<Vec<SessionMessage>, String>,
    {
        let before = source_fingerprint(source).map_err(|_| "cannot fingerprint session source")?;
        {
            let mut entries = self.entries.lock().map_err(|_| "session cache lock poisoned")?;
            if let Some(index) = entries.iter().position(|e| &e.identity == source.identity())
                && let Some(entry) = entries.remove(index)
                && entry.root == source.root()
                && entry.path == source.path()
                && entry.fingerprint == before
            {
                let value = Arc::clone(&entry.transcript);
                entries.push_back(entry);
                return Ok((value, true));
            }
        }
        let value = Arc::new(Transcript::new(load()?)?);
        let after = source_fingerprint(source).map_err(|_| "cannot fingerprint session source")?;
        if before != after {
            return Err("session changed while reading; retry".into());
        }
        let mut entries = self.entries.lock().map_err(|_| "session cache lock poisoned")?;
        entries.retain(|e| &e.identity != source.identity());
        if value.approx_bytes <= MAX_TOTAL_BYTES {
            while entries.len() >= MAX_ENTRIES
                || entries.iter().map(|e| e.transcript.approx_bytes).sum::<usize>()
                    > MAX_TOTAL_BYTES - value.approx_bytes
            {
                if entries.pop_front().is_none() {
                    break;
                }
            }
            entries.push_back(Entry {
                identity: source.identity().clone(),
                root: source.root().to_owned(),
                path: source.path().to_owned(),
                fingerprint: after,
                transcript: Arc::clone(&value),
            });
        }
        Ok((value, false))
    }
    pub fn remove(&self, identity: &ExternalSessionIdentity) -> Result<(), String> {
        self.entries
            .lock()
            .map_err(|_| "session cache lock poisoned")?
            .retain(|e| &e.identity != identity);
        Ok(())
    }
}
static GLOBAL: LazyLock<TranscriptCache> = LazyLock::new(TranscriptCache::default);
pub fn global() -> &'static TranscriptCache {
    &GLOBAL
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod cache_tests;
