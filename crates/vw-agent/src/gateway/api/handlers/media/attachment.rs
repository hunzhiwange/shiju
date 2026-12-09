//! Session-scoped local file access for direct media turns.

use std::{
    borrow::Cow,
    path::{Path, PathBuf},
};

use agent_gateway::api::media::MAX_MEDIA_UPLOAD_BYTES;
use serde_json::json;
use session_engine::{processor_clock::now_ms, processor_events::StreamEvent};
use session_port::llm_raw::LlmRawArtifact;
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;

use super::{Code, Identity, MediaOperation};

pub(super) fn parse(query: &str) -> Result<(&str, Cow<'_, Path>), Code> {
    let query = query.trim();
    let (prompt, marker) = if query.starts_with("[DOCUMENT:") {
        ("", query)
    } else {
        query.rsplit_once("\n\n").ok_or(Code::InvalidRequest)?
    };
    if prompt.contains("[DOCUMENT:") || prompt.contains("[IMAGE:") {
        return Err(Code::UnsupportedMedia);
    }
    let path = marker
        .strip_prefix("[DOCUMENT:")
        .and_then(|marker| marker.strip_suffix(']'))
        .ok_or(Code::UnsupportedMedia)?;
    // Typed and dropped file mentions can reach the gateway inside a document marker.
    let path = match path.strip_prefix('@') {
        Some(mention) if mention.starts_with('"') => Cow::Owned(PathBuf::from(
            serde_json::from_str::<String>(mention).map_err(|_| Code::InvalidRequest)?,
        )),
        Some(mention) => Cow::Borrowed(Path::new(mention)),
        None => Cow::Borrowed(Path::new(path)),
    };
    if path.as_os_str().is_empty() || path.to_str().is_some_and(|p| p.contains(['\n', '\r', '\0'])) {
        return Err(Code::UnsupportedMedia);
    }
    Ok((prompt, path))
}

pub(super) async fn resolve_path(
    identity: &Identity,
    directory: &Path,
    source: &Path,
) -> Result<PathBuf, Code> {
    let path = directory.join(source);
    let native = identity.principal() == super::native_media_principal();
    let root = if native {
        None
    } else {
        let root = tokio::fs::canonicalize(directory).await.map_err(|_| Code::NotFound)?;
        if (!path.starts_with(directory) && !path.starts_with(&root))
            || source.components().any(|component| component == std::path::Component::ParentDir)
        {
            return Err(Code::Forbidden);
        }
        Some(root)
    };
    let path = tokio::fs::canonicalize(path).await.map_err(|_| Code::NotFound)?;
    if root.is_some_and(|root| !path.starts_with(root)) {
        return Err(Code::Forbidden);
    }
    if !tokio::fs::metadata(&path).await.map_err(|_| Code::NotFound)?.is_file() {
        return Err(Code::UnsupportedMedia);
    }
    Ok(path)
}

pub(super) async fn read(path: &Path) -> Result<Vec<u8>, Code> {
    let mut bytes = Vec::new();
    tokio::fs::File::open(path)
        .await
        .map_err(|_| Code::NotFound)?
        .take((MAX_MEDIA_UPLOAD_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .await
        .map_err(|_| Code::Unavailable)?;
    if bytes.len() > MAX_MEDIA_UPLOAD_BYTES {
        return Err(Code::PayloadTooLarge);
    }
    if bytes.is_empty() {
        return Err(Code::UnsupportedMedia);
    }
    Ok(bytes)
}

pub(super) fn emit_result(
    session: &str,
    turn_id: &str,
    model: String,
    operation: MediaOperation,
    text: Result<String, Code>,
    cancel: &CancellationToken,
    emit: &mut impl FnMut(StreamEvent) -> bool,
) -> Result<(), String> {
    // Keep the provider step inspectable without duplicating the media or its analysis.
    let raw = LlmRawArtifact::from_full_raw_rounds(
        turn_id,
        &[json!({
            "session_id": session,
            "step_index": 0,
            "model": model,
            "system": [],
            "request": { "tools": [], "config": { "operation": operation } },
            "messages": [],
            "message_sources": [],
            "output": { "finish_reason": if text.is_ok() { "stop" } else { "error" } },
        })],
    )
    .map_err(|_| Code::Unavailable.message())?;
    if !emit(StreamEvent::LlmRawArtifact(Box::new(raw))) {
        return Ok(());
    }
    let usage = session_port::ui_types::TokenUsage::default();
    if let Ok(text) = &text
        && !emit(StreamEvent::Delta(text.clone()))
    {
        return Ok(());
    }
    if emit(StreamEvent::StepFinish {
        step_index: 0,
        finished_ms: now_ms(),
        usage: usage.clone(),
        finish_reason: Some("media".into()),
        model: Some(model),
    }) {
        text.map_err(|code| if cancel.is_cancelled() { "cancelled" } else { code.message() })?;
        emit(StreamEvent::Done(usage));
    }
    Ok(())
}
