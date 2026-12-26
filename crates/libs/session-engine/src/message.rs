pub use message_types::*;

use agent_bus as bus;
use agent_project::instance;
use agent_storage as storage;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, Weak};

type HistoryLock = tokio::sync::Mutex<()>;
static HISTORY_LOCKS: LazyLock<Mutex<HashMap<String, Weak<HistoryLock>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub async fn lock_history(session_id: &str) -> tokio::sync::OwnedMutexGuard<()> {
    lock_history_key(session_id).await
}

pub async fn lock_stream_prompt(
    tenant: &vw_api_transport::TenantScope,
    project_id: &str,
    session_id: &str,
) -> tokio::sync::OwnedMutexGuard<()> {
    let scope = json!([tenant, project_id, session_id]);
    lock_history_key(&format!("stream-prompt/{scope}")).await
}

pub fn try_lock_stream_prompt(
    tenant: &vw_api_transport::TenantScope,
    project_id: &str,
    session_id: &str,
) -> Option<tokio::sync::OwnedMutexGuard<()>> {
    let scope = json!([tenant, project_id, session_id]);
    history_lock(&format!("stream-prompt/{scope}")).try_lock_owned().ok()
}

async fn lock_history_key(session_id: &str) -> tokio::sync::OwnedMutexGuard<()> {
    history_lock(session_id).lock_owned().await
}

fn history_lock(session_id: &str) -> Arc<HistoryLock> {
    let mut locks = HISTORY_LOCKS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(lock) = locks.get(session_id).and_then(Weak::upgrade) {
        return lock;
    }
    locks.retain(|_, lock| lock.strong_count() > 0);
    let lock = Arc::new(HistoryLock::new(()));
    locks.insert(session_id.to_string(), Arc::downgrade(&lock));
    lock
}

pub mod event {

    use agent_bus as bus;

    pub const UPDATED: bus::Definition = bus::Definition { r#type: "message.updated" };
    pub const REMOVED: bus::Definition = bus::Definition { r#type: "message.removed" };
    pub const PART_UPDATED: bus::Definition = bus::Definition { r#type: "message.part.updated" };
    pub const PART_REMOVED: bus::Definition = bus::Definition { r#type: "message.part.removed" };
}

fn instance_directory_opt() -> Option<String> {
    let d = instance::directory();
    if d.is_empty() { None } else { Some(d) }
}

pub async fn update_message(info: &Info) -> Result<(), session_info::Error> {
    write_message(info).await?;
    let _ = bus::publish(event::UPDATED, json!({ "info": info }), instance_directory_opt());
    Ok(())
}

pub async fn write_message(info: &Info) -> Result<(), session_info::Error> {
    storage::write(
        &[
            "message",
            match info {
                Info::User(u) => &u.session_id,
                Info::Assistant(a) => &a.session_id,
            },
            info.id(),
        ],
        info,
    )
    .await?;
    Ok(())
}

pub async fn remove_message(
    session_id: &str,
    message_id: &str,
) -> Result<(), session_info::Error> {
    storage::remove(&["message", session_id, message_id]).await?;
    let _ = bus::publish(
        event::REMOVED,
        json!({ "sessionID": session_id, "messageID": message_id }),
        instance_directory_opt(),
    );
    Ok(())
}

pub async fn update_part(part: &Part) -> Result<(), session_info::Error> {
    write_part(part).await?;
    let _ = bus::publish(event::PART_UPDATED, json!({ "part": part }), instance_directory_opt());
    Ok(())
}

pub async fn write_part(part: &Part) -> Result<(), session_info::Error> {
    storage::write(&["part", part.message_id(), part.id()], part).await?;
    Ok(())
}

pub async fn remove_part(
    session_id: &str,
    message_id: &str,
    part_id: &str,
) -> Result<(), session_info::Error> {
    storage::remove(&["part", message_id, part_id]).await?;
    let _ = storage::remove(&["part", session_id, message_id, part_id]).await;
    let _ = bus::publish(
        event::PART_REMOVED,
        json!({ "sessionID": session_id, "messageID": message_id, "partID": part_id }),
        instance_directory_opt(),
    );
    Ok(())
}

async fn read_parts_from_prefix(
    prefix: &[&str],
    strict: bool,
) -> Result<Vec<Part>, session_info::Error> {
    let mut out = Vec::new();
    for key in storage::list(prefix).await? {
        let key_refs = key.iter().map(|s| s.as_str()).collect::<Vec<_>>();
        match storage::read::<Part>(&key_refs).await {
            Ok(part) => out.push(part),
            Err(error) if strict => return Err(error.into()),
            Err(_) => {}
        }
    }
    Ok(out)
}

pub async fn parts(session_id: &str, message_id: &str) -> Result<Vec<Part>, session_info::Error> {
    read_parts(session_id, message_id, false).await
}

async fn read_parts(
    session_id: &str,
    message_id: &str,
    strict: bool,
) -> Result<Vec<Part>, session_info::Error> {
    let mut out = read_parts_from_prefix(&["part", message_id], strict).await?;

    if out.is_empty() {
        out = read_parts_from_prefix(&["part", session_id, message_id], strict).await?;
    }

    out.sort_by(|a, b| a.id().cmp(b.id()));
    Ok(out)
}

pub async fn get(session_id: &str, message_id: &str) -> Result<WithParts, session_info::Error> {
    read_message(session_id, message_id, false).await
}

async fn read_message(
    session_id: &str,
    message_id: &str,
    strict: bool,
) -> Result<WithParts, session_info::Error> {
    let info = storage::read::<Info>(&["message", session_id, message_id]).await?;
    let parts = read_parts(session_id, message_id, strict).await?;
    Ok(WithParts { info, parts })
}

pub async fn messages(
    session_id: &str,
    limit: Option<usize>,
) -> Result<Vec<WithParts>, session_info::Error> {
    read_messages(session_id, limit, false).await
}

pub async fn fork_snapshot(
    session_id: &str,
) -> Result<Vec<WithParts>, session_info::Error> {
    read_messages(session_id, None, true).await
}

async fn read_messages(
    session_id: &str,
    limit: Option<usize>,
    strict: bool,
) -> Result<Vec<WithParts>, session_info::Error> {
    let mut keys = storage::list(&["message", session_id]).await?;
    keys.sort();
    let mut out = Vec::new();
    for key in keys.into_iter().rev() {
        if let Some(limit) = limit
            && out.len() >= limit {
                break;
            }
        if key.len() != 3 {
            continue;
        }
        let msg_id = key[2].clone();
        match read_message(session_id, &msg_id, strict).await {
            Ok(msg) => out.push(msg),
            Err(error) if limit.is_none() => return Err(error),
            Err(_) => {}
        }
    }
    Ok(out)
}
#[cfg(test)]
#[path = "message_tests.rs"]
mod message_tests;
