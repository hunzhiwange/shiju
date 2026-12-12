use agent_bus as bus;
use agent_project::instance;
use agent_snapshot as snapshot;
use agent_storage as storage;
use agent_log as log;
use crate::session_io::SessionIo;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::fmt;
use std::path::PathBuf;
use std::sync::LazyLock;

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    let mut tags = Map::new();
    tags.insert("service".to_string(), Value::String("session.revert".to_string()));
    log::create(Some(tags))
});

#[derive(Debug)]
pub enum Error {
    Session(session_info::Error),
    Snapshot(snapshot::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Session(e) => write!(f, "{}", e),
            Error::Snapshot(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<session_info::Error> for Error {
    fn from(value: session_info::Error) -> Self {
        Error::Session(value)
    }
}

impl From<snapshot::Error> for Error {
    fn from(value: snapshot::Error) -> Self {
        Error::Snapshot(value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevertInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
    #[serde(rename = "partID")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
}

pub fn instance_directory_opt() -> Option<String> {
    let d = instance::directory();
    if d.is_empty() { None } else { Some(d) }
}

pub fn worktree_path() -> PathBuf {
    let wt = instance::worktree();
    if wt.is_empty() { PathBuf::from(".") } else { PathBuf::from(wt) }
}

pub fn collect_revert_plan(
    all: &[crate::message::WithParts],
    input: &RevertInput,
) -> Option<(session_info::RevertInfo, Vec<snapshot::Patch>)> {
    let mut last_user_id: Option<String> = None;
    let mut revert_info: Option<session_info::RevertInfo> = None;
    let mut patches: Vec<snapshot::Patch> = Vec::new();

    for msg in all {
        if matches!(msg.info, crate::message::Info::User(_)) {
            last_user_id = Some(msg.info.id().to_string());
        }

        let mut remaining_useful = false;
        for part in &msg.parts {
            if revert_info.is_some() {
                if let crate::message::Part::Patch(p) = part {
                    patches.push(snapshot::Patch { hash: p.hash.clone(), files: p.files.clone() });
                }
                continue;
            }

            let matches_target = (msg.info.id() == input.message_id && input.part_id.is_none())
                || input.part_id.as_deref() == Some(part.id());

            if matches_target {
                let part_id = if remaining_useful { input.part_id.clone() } else { None };
                let message_id = if part_id.is_none() {
                    last_user_id.clone().unwrap_or_else(|| msg.info.id().to_string())
                } else {
                    msg.info.id().to_string()
                };
                revert_info = Some(session_info::RevertInfo {
                    message_id,
                    part_id,
                    snapshot: None,
                    diff: None,
                });
            }

            if matches!(part, crate::message::Part::Text(_) | crate::message::Part::Tool(_)) {
                remaining_useful = true;
            }
        }
    }

    revert_info.map(|info| (info, patches))
}

pub async fn revert<H: SessionIo>(input: RevertInput) -> Result<session_info::Info, Error> {
    let _history = crate::message::lock_history(&input.session_id).await;
    let mut all = crate::message::messages(&input.session_id, None).await?;
    all.sort_by(|a, b| a.info.id().cmp(b.info.id()));

    let Some((mut revert_info, patches)) = collect_revert_plan(&all, &input) else {
        return Ok(H::get(&input.session_id).await?);
    };

    let session = H::get(&input.session_id).await?;
    let worktree = worktree_path();

    let snapshot_before =
        if let Some(existing) = session.revert.as_ref().and_then(|r| r.snapshot.clone()) {
            Some(existing)
        } else {
            snapshot::track(&worktree)?
        };

    revert_info.snapshot = snapshot_before.clone();
    snapshot::revert(&worktree, &patches)?;

    if let Some(snap) = snapshot_before.clone() {
        let d = snapshot::diff(&worktree, &snap)?;
        if !d.is_empty() {
            revert_info.diff = Some(d);
        }
    }

    let diffs: Vec<snapshot::FileDiff> = if let Some(from) = snapshot_before {
        let to = snapshot::track(&worktree)?;
        if let Some(to) = to { snapshot::diff_full(&worktree, &from, &to)? } else { Vec::new() }
    } else {
        Vec::new()
    };

    storage::write(&["session_diff", &input.session_id], &diffs)
        .await
        .map_err(|e| Error::Session(session_info::Error::Storage(e)))?;

    let _ = bus::publish(
        bus::Definition { r#type: "session.diff" },
        json!({ "sessionID": input.session_id, "diff": diffs }),
        instance_directory_opt(),
    );

    Ok(H::update(&input.session_id, |draft| {
        draft.revert = Some(revert_info);
        draft.summary = Some(session_info::Summary {
            additions: diffs.iter().map(|x| x.additions).sum(),
            deletions: diffs.iter().map(|x| x.deletions).sum(),
            files: diffs.len() as i64,
            diffs: None,
        });
    })
    .await?)
}

pub async fn unrevert<H: SessionIo>(session_id: &str) -> Result<session_info::Info, Error> {
    let _history = crate::message::lock_history(session_id).await;
    LOGGER.info("unreverting", Some(extra([("sessionID", Value::String(session_id.to_string()))])));

    let session = H::get(session_id).await?;

    let Some(revert) = session.revert.clone() else {
        return Ok(session);
    };

    if let Some(snapshot) = revert.snapshot {
        let worktree = worktree_path();
        snapshot::restore(&worktree, &snapshot)?;
    }

    Ok(H::update(session_id, |draft| {
        draft.revert = None;
    })
    .await?)
}

pub async fn cleanup<H: SessionIo>(session: &session_info::Info) -> Result<(), Error> {
    let Some(revert) = session.revert.as_ref() else {
        return Ok(());
    };

    let _history = crate::message::lock_history(&session.id).await;
    cleanup_message_range(&session.id, &revert.message_id, false).await?;

    if let Some(part_id) = revert.part_id.as_deref() {
        let session_id = session.id.as_str();
        let mut msgs = crate::message::messages(session_id, None).await?;
        msgs.sort_by(|a, b| a.info.id().cmp(b.info.id()));
        if let Some(last) = msgs.last() {
            let msg_id = last.info.id();
            let parts = crate::message::parts(session_id, msg_id).await?;
            let mut hit = false;

            for part in parts {
                if !hit && part.id() == part_id {
                    hit = true;
                }
                if hit {
                    crate::message::remove_part(session_id, msg_id, part.id()).await?;
                }
            }
        }
    }

    let _ = H::update(session.id.as_str(), |draft| {
        draft.revert = None;
    })
    .await?;

    Ok(())
}

pub async fn cleanup_from_message(session_id: &str, message_id: &str) -> Result<(), Error> {
    let _history = crate::message::lock_history(session_id).await;
    cleanup_message_range(session_id, message_id, true).await
}

pub async fn cleanup_after_message(session_id: &str, message_id: &str) -> Result<(), Error> {
    let _history = crate::message::lock_history(session_id).await;
    cleanup_message_range(session_id, message_id, false).await
}

pub fn collect_cleanup_messages(
    msgs: Vec<crate::message::WithParts>,
    message_id: &str,
    include_target: bool,
) -> Vec<crate::message::WithParts> {
    let mut remove = Vec::new();
    let mut hit = false;

    for msg in msgs {
        if !hit && msg.info.id() == message_id {
            hit = true;
            if !include_target {
                continue;
            }
        }
        if hit {
            remove.push(msg);
        }
    }

    remove
}

async fn cleanup_message_range(
    session_id: &str,
    message_id: &str,
    include_target: bool,
) -> Result<(), Error> {
    let mut msgs = crate::message::messages(session_id, None).await?;
    msgs.sort_by(|a, b| a.info.id().cmp(b.info.id()));
    let remove = collect_cleanup_messages(msgs, message_id, include_target);

    for msg in remove {
        let message_id = msg.info.id().to_string();
        for part in msg.parts {
            crate::message::remove_part(session_id, &message_id, part.id()).await?;
        }
        crate::message::remove_message(session_id, &message_id).await?;
    }

    Ok(())
}

pub fn extra<const N: usize>(pairs: [(&'static str, Value); N]) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    m
}

#[cfg(test)]
#[path = "revert_tests.rs"]
mod revert_tests;
