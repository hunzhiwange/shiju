use agent_bus as bus;
use agent_project::instance;
use agent_snapshot as snapshot;
use agent_storage as storage;
use agent_log as log;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::fmt;
use std::path::PathBuf;
use std::sync::LazyLock;

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("session.summary".to_string()));
        m
    }))
});

#[derive(Debug)]
pub enum Error {
    Session(crate::session_lifecycle::Error),
    Snapshot(snapshot::Error),
    Llm(llm_runtime::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Session(e) => write!(f, "{}", e),
            Error::Snapshot(e) => write!(f, "{}", e),
            Error::Llm(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<crate::session_lifecycle::Error> for Error {
    fn from(value: crate::session_lifecycle::Error) -> Self {
        Error::Session(value)
    }
}

impl From<snapshot::Error> for Error {
    fn from(value: snapshot::Error) -> Self {
        Error::Snapshot(value)
    }
}

impl From<llm_runtime::Error> for Error {
    fn from(value: llm_runtime::Error) -> Self {
        Error::Llm(value)
    }
}

impl From<storage::Error> for Error {
    fn from(value: storage::Error) -> Self {
        Error::Session(crate::session_lifecycle::Error::Storage(value))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummarizeInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "messageID")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}

fn instance_directory_opt() -> Option<String> {
    let d = instance::directory();
    if d.is_empty() { None } else { Some(d) }
}

fn worktree_path() -> PathBuf {
    let wt = instance::worktree();
    if wt.is_empty() { PathBuf::from(".") } else { PathBuf::from(wt) }
}

pub async fn summarize<H: crate::session_io::SessionIo>(input: SummarizeInput) -> Result<(), Error> {
    let _history = crate::message::lock_history(&input.session_id).await;
    let mut all = crate::message::messages(&input.session_id, None).await?;
    all.sort_by(|a, b| a.info.id().cmp(b.info.id()));

    summarize_session::<H>(&input.session_id, &all).await?;
    summarize_message(&input.session_id, &input.message_id, &all).await?;
    Ok(())
}

async fn summarize_session<H: crate::session_io::SessionIo>(
    session_id: &str,
    messages: &[crate::message::WithParts],
) -> Result<(), Error> {
    let diffs = compute_diff_inner(messages)?;
    let summary = summary_from_persisted_patch_stats(messages);
    persist_session_diff_summary::<H>(session_id, diffs, summary).await?;
    Ok(())
}

fn summary_from_diffs(diffs: &[snapshot::FileDiff]) -> crate::session_lifecycle::Summary {
    crate::session_lifecycle::Summary {
        additions: diffs.iter().map(|x| x.additions).sum(),
        deletions: diffs.iter().map(|x| x.deletions).sum(),
        files: diffs.len() as i64,
        diffs: None,
    }
}

fn summary_from_persisted_patch_stats(
    messages: &[crate::message::WithParts],
) -> Option<crate::session_lifecycle::Summary> {
    summary_from_patch_parts(messages.iter().flat_map(|message| &message.parts))
}

fn summary_from_patch_parts<'a>(
    parts: impl IntoIterator<Item = &'a crate::message::Part>,
) -> Option<crate::session_lifecycle::Summary> {
    let mut additions = 0_i64;
    let mut deletions = 0_i64;
    let mut files = HashSet::<&str>::new();
    let mut has_complete_stats = false;

    for part in parts {
        let crate::message::Part::Patch(patch) = part else {
            continue;
        };
        let (Some(patch_additions), Some(patch_deletions)) = (patch.additions, patch.deletions)
        else {
            continue;
        };

        has_complete_stats = true;
        additions = additions.saturating_add(patch_additions);
        deletions = deletions.saturating_add(patch_deletions);
        files.extend(patch.files.iter().map(String::as_str));
    }
    has_complete_stats.then_some(crate::session_lifecycle::Summary {
        additions,
        deletions,
        files: files.len() as i64,
        diffs: None,
    })
}

pub async fn refresh_stream_diff_summary<H: crate::session_io::SessionIo>(
    session_id: &str,
    parts: &[crate::message::Part],
) -> Result<Option<crate::session_lifecycle::Summary>, Error> {
    let messages = crate::message::messages(session_id, None).await?;
    let summary =
        summary_from_patch_parts(messages.iter().flat_map(|message| &message.parts).chain(parts));
    if let Some(summary) = &summary {
        H::update(session_id, |draft| {
            draft.summary = Some(summary.clone());
        })
        .await?;
    }
    Ok(summary)
}

async fn persist_session_diff_summary<H: crate::session_io::SessionIo>(
    session_id: &str,
    diffs: Vec<snapshot::FileDiff>,
    summary: Option<crate::session_lifecycle::Summary>,
) -> Result<crate::session_lifecycle::Summary, Error> {
    let summary = summary.unwrap_or_else(|| summary_from_diffs(&diffs));

    let summary_for_session = summary.clone();
    let _ = H::update(session_id, |draft| {
        draft.summary = Some(summary_for_session.clone());
    })
    .await?;

    storage::write(&["session_diff", session_id], &diffs).await?;
    let _ = bus::publish(
        crate::session_lifecycle::event::DIFF,
        json!({ "sessionID": session_id, "diff": diffs }),
        instance_directory_opt(),
    );

    Ok(summary)
}

pub async fn refresh_session_diff_summary<H: crate::session_io::SessionIo>(
    session_id: &str,
) -> Result<crate::session_lifecycle::Summary, Error> {
    let mut all = crate::message::messages(session_id, None).await?;
    all.sort_by(|a, b| a.info.id().cmp(b.info.id()));
    let diffs = compute_diff_inner(&all)?;
    let summary = summary_from_persisted_patch_stats(&all);
    persist_session_diff_summary::<H>(session_id, diffs, summary).await
}

async fn summarize_message(
    session_id: &str,
    message_id: &str,
    messages: &[crate::message::WithParts],
) -> Result<(), Error> {
    let related = messages
        .iter()
        .filter(|m| {
            if m.info.id() == message_id {
                return true;
            }
            match &m.info {
                crate::message::Info::Assistant(a) => a.parent_id == message_id,
                _ => false,
            }
        })
        .cloned()
        .collect::<Vec<_>>();

    let mut msg_with_parts = related.iter().find(|m| m.info.id() == message_id).cloned();
    let Some(msg_with_parts) = msg_with_parts.take() else { return Ok(()) };

    let crate::message::Info::User(user) = msg_with_parts.info.clone() else { return Ok(()) };
    let mut user = *user;

    let diffs = compute_diff_inner(&related)?;

    let mut summary = user.summary.clone().unwrap_or(crate::message::FileDiffSummary {
        title: None,
        body: None,
        diffs: Vec::new(),
    });
    summary.diffs = diffs;
    user.summary = Some(summary);

    crate::message::update_message(&crate::message::Info::User(Box::new(user.clone()))).await?;

    let text_part = msg_with_parts.parts.iter().find_map(|p| match p {
        crate::message::Part::Text(t) if t.synthetic != Some(true) => Some(t.text.clone()),
        _ => None,
    });

    if user.summary.as_ref().and_then(|s| s.title.as_ref()).is_none() {
        let Some(text) = text_part else { return Ok(()) };
        let title = crate::title::generate_message_title(session_id, user.clone(), text).await?;

        if let Some(title) = title {
            if let Some(s) = user.summary.as_mut() {
                s.title = Some(title.clone());
            }
            LOGGER.info("title", Some(extra([("title", Value::String(title))])));
            crate::message::update_message(&crate::message::Info::User(Box::new(user))).await?;
        }
    }

    Ok(())
}

pub async fn diff(input: DiffInput) -> Vec<snapshot::FileDiff> {
    let cached = storage::read::<Vec<snapshot::FileDiff>>(&["session_diff", &input.session_id])
        .await
        .unwrap_or_default();

    let (diffs, from_cache) = match recompute_session_diff_for_read(&input.session_id).await {
        Ok(computed) if !computed.is_empty() => (computed, false),
        Ok(_) => (cached, true),
        Err(err) => {
            LOGGER.warn(
                "session diff read recompute failed",
                Some(extra([
                    ("sessionID", Value::String(input.session_id.clone())),
                    ("error", Value::String(err.to_string())),
                ])),
            );
            (cached, true)
        }
    };

    let next = diffs
        .iter()
        .map(|item| {
            let file = unquote_git_path(&item.file);
            if file == item.file {
                item.clone()
            } else {
                let mut cloned = item.clone();
                cloned.file = file;
                cloned
            }
        })
        .collect::<Vec<_>>();

    let changed = next.iter().zip(diffs.iter()).any(|(a, b)| a.file != b.file);
    if from_cache && changed {
        let _ = storage::write(&["session_diff", &input.session_id], &next).await;
    }
    next
}

async fn recompute_session_diff_for_read(
    session_id: &str,
) -> Result<Vec<snapshot::FileDiff>, Error> {
    let mut all = crate::message::messages(session_id, None).await?;
    all.sort_by(|a, b| a.info.id().cmp(b.info.id()));
    Ok(compute_diff_inner(&all)?)
}

pub fn compute_diff(input: &[crate::message::WithParts]) -> Result<Vec<snapshot::FileDiff>, Error> {
    Ok(compute_diff_inner(input)?)
}

fn compute_diff_inner(
    messages: &[crate::message::WithParts],
) -> Result<Vec<snapshot::FileDiff>, snapshot::Error> {
    let mut from: Option<String> = None;
    let mut to: Option<String> = None;

    for item in messages {
        if from.is_none() {
            for part in &item.parts {
                if let crate::message::Part::StepStart(p) = part
                    && let Some(s) = p.snapshot.as_ref() {
                        from = Some(s.clone());
                        break;
                    }
            }
        }
        for part in &item.parts {
            if let crate::message::Part::StepFinish(p) = part
                && let Some(s) = p.snapshot.as_ref() {
                    to = Some(s.clone());
                }
        }
    }

    if let (Some(from), Some(to)) = (from, to) {
        let worktree = worktree_path();
        let diffs = snapshot::diff_full(&worktree, &from, &to)?;
        if !diffs.is_empty() {
            return Ok(diffs);
        }
    }
    Ok(file_diffs_from_message_summaries(messages))
}

fn file_diffs_from_patch_parts(messages: &[crate::message::WithParts]) -> Vec<snapshot::FileDiff> {
    let mut files = Vec::<String>::new();
    for item in messages {
        for part in &item.parts {
            let crate::message::Part::Patch(patch) = part else {
                continue;
            };
            for file in &patch.files {
                if !files.iter().any(|existing| existing == file) {
                    files.push(file.clone());
                }
            }
        }
    }
    files
        .into_iter()
        .map(|file| snapshot::FileDiff {
            file,
            before: String::new(),
            after: String::new(),
            additions: 0,
            deletions: 0,
            status: Some(snapshot::DiffStatus::Modified),
        })
        .collect()
}

fn file_diffs_from_message_summaries(
    messages: &[crate::message::WithParts],
) -> Vec<snapshot::FileDiff> {
    let mut diffs = Vec::<snapshot::FileDiff>::new();
    for item in messages {
        let crate::message::Info::User(user) = &item.info else {
            continue;
        };
        let Some(summary) = &user.summary else {
            continue;
        };
        for diff in &summary.diffs {
            merge_file_diff(&mut diffs, diff);
        }
    }

    for diff in file_diffs_from_patch_parts(messages) {
        if !diffs.iter().any(|existing| existing.file == diff.file) {
            diffs.push(diff);
        }
    }

    diffs
}

fn merge_file_diff(diffs: &mut Vec<snapshot::FileDiff>, diff: &snapshot::FileDiff) {
    if let Some(existing) = diffs.iter_mut().find(|existing| existing.file == diff.file) {
        existing.additions += diff.additions;
        existing.deletions += diff.deletions;
        if existing.before.is_empty() && !diff.before.is_empty() {
            existing.before = diff.before.clone();
        }
        if !diff.after.is_empty() {
            existing.after = diff.after.clone();
        }
        if existing.status.is_none() {
            existing.status = diff.status.clone();
        }
        return;
    }
    diffs.push(diff.clone());
}

fn unquote_git_path(input: &str) -> String {
    let s = input.trim();

    if !s.starts_with('"') || !s.ends_with('"') || s.len() < 2 {
        return input.to_string();
    }

    let body = &s[1..s.len() - 1];
    let mut bytes: Vec<u8> = Vec::new();
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0usize;

    while i < chars.len() {
        let c = chars[i];

        if c != '\\' {
            let mut buf = [0u8; 4];
            let out = c.encode_utf8(&mut buf);
            bytes.extend_from_slice(out.as_bytes());
            i += 1;
            continue;
        }

        let next = chars.get(i + 1).copied();
        let Some(next) = next else {
            bytes.push(b'\\');
            i += 1;
            continue;
        };

        if ('0'..='7').contains(&next) {
            let mut j = i + 1;
            let mut oct = String::new();
            while j < chars.len() && oct.len() < 3 {
                let ch = chars[j];
                if !('0'..='7').contains(&ch) {
                    break;
                }
                oct.push(ch);
                j += 1;
            }
            if let Ok(v) = u8::from_str_radix(&oct, 8) {
                bytes.push(v);
                i = i + 1 + oct.len();
                continue;
            }
        }

        let escaped = match next {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'b' => '\u{0008}',
            'f' => '\u{000c}',
            'v' => '\u{000b}',
            '\\' => '\\',
            '"' => '"',
            other => other,
        };
        let mut buf = [0u8; 4];
        let out = escaped.encode_utf8(&mut buf);
        bytes.extend_from_slice(out.as_bytes());
        i += 2;
    }

    String::from_utf8(bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(&e.into_bytes()).to_string())
}

fn extra<const N: usize>(pairs: [(&'static str, Value); N]) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    m
}
#[cfg(test)]
#[path = "summary_tests.rs"]
mod summary_tests;
