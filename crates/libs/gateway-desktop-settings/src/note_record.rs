use crate::{
    CreatedNote,
    memos::{self, Body},
    note_files::Attachment,
    stickies::{self, Folder, Paper},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::HashMap;

pub const MEMOS_NAMESPACE: &str = "desktop.memos";
pub const STICKIES_NAMESPACE: &str = "desktop.stickies";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateNoteError {
    EmptyText,
    InvalidData,
    InvalidRevision,
}

#[derive(Serialize, Deserialize)]
struct Stored<N> {
    revision: u64,
    notes: Vec<N>,
    #[serde(default)]
    last_change: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pending: HashMap<String, (Attachment, u64)>,
}

impl<N> Default for Stored<N> {
    fn default() -> Self {
        Self {
            revision: 0,
            notes: Vec::new(),
            last_change: String::new(),
            pending: HashMap::new(),
        }
    }
}

pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(i64::MAX)
        .max(1)
}

pub fn normalize_memo_title(title: Option<&str>) -> String {
    title
        .map(|raw| {
            raw.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

pub fn create_in_raw<N: Clone + Serialize + DeserializeOwned>(
    raw: Option<&str>,
    build: impl FnOnce(&[N]) -> Result<N, CreateNoteError>,
) -> Result<(CreatedNote<N>, String), CreateNoteError> {
    let mut current = raw
        .map(serde_json::from_str::<Stored<N>>)
        .transpose()
        .map_err(|_| CreateNoteError::InvalidData)?
        .unwrap_or_default();
    let next = current.revision.checked_add(1).ok_or(CreateNoteError::InvalidRevision)?;
    let note = build(&current.notes)?;
    current.notes.insert(0, note.clone());
    current.revision = next;
    current.last_change.clear();
    let encoded = serde_json::to_string(&current).map_err(|_| CreateNoteError::InvalidData)?;
    Ok((CreatedNote { revision: next, note }, encoded))
}

pub fn create_text_memo_in_raw(
    raw: Option<&str>,
    title: Option<&str>,
    text: String,
) -> Result<(CreatedNote<memos::Note>, String), CreateNoteError> {
    if text.trim().is_empty() {
        return Err(CreateNoteError::EmptyText);
    }
    let title = normalize_memo_title(title);
    create_in_raw(raw, |_| {
        Ok(memos::Note {
            placement: Default::default(),
            attachments: Vec::new(),
            title,
            modified: now_millis(),
            body: Body::Text(text),
        })
    })
}

pub fn create_sticky_in_raw(
    raw: Option<&str>,
    text: String,
) -> Result<(CreatedNote<stickies::Note>, String), CreateNoteError> {
    if text.trim().is_empty() {
        return Err(CreateNoteError::EmptyText);
    }
    create_in_raw(raw, |notes| {
        let now = now_millis();
        Ok(stickies::Note {
            text,
            paper: Paper::cycle(notes.len()),
            created: now,
            modified: now,
            folder: Folder::Board,
            ..stickies::Note::default()
        })
    })
}
