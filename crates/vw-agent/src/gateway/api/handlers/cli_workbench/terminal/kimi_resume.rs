use std::{
    fs,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use axum::http::StatusCode;
use serde::Deserialize;
use vw_api_transport::ProjectScope;

use super::{
    super::super::recovery_store::{NativeSessionRef, ProcessIdentity, RecoveryStore},
    codex_resume::{Confirmation, process_identity, same_or_descendant_of},
};

const MAX_LOCK_FILE_BYTES: u64 = 16 * 1024;
const MAX_LOCK_FILES: usize = 4096;

#[derive(Deserialize)]
struct KimiLockHolder {
    pid: u32,
}

pub(super) struct Binding {
    pub scope: ProjectScope,
    pub session_id: String,
    pub generation: i64,
    pub store: Arc<RecoveryStore>,
    pub directory: PathBuf,
    pub history_root: PathBuf,
    pub installation_id: String,
    pub expected: Option<String>,
    pub child: ProcessIdentity,
}

pub(super) struct Capture {
    binding: Binding,
    confirmed: Option<String>,
    status: Confirmation,
}

impl Capture {
    pub fn new(binding: Binding) -> Self {
        let status = if binding.expected.is_some() {
            Confirmation::Starting
        } else {
            Confirmation::Confirmed
        };
        Self { binding, confirmed: None, status }
    }

    pub fn status(&self) -> Confirmation {
        self.status
    }

    pub fn poll(&mut self) {
        if process_identity(self.binding.child.pid.get()) != Some(self.binding.child) {
            if self.status == Confirmation::Starting {
                self.status = Confirmation::Unavailable;
            }
            return;
        }
        let Some(observed) = locked_kimi_session_id(self.binding.child, &self.binding.history_root)
        else {
            return;
        };
        if self.confirmed.as_deref() == Some(observed.as_str())
            && self.status == Confirmation::Confirmed
        {
            return;
        }
        if self.status == Confirmation::Starting
            && self.binding.expected.as_deref().is_some_and(|expected| expected != observed)
        {
            self.status = Confirmation::Unavailable;
            return;
        }
        match gateway_agent_apps::launch::verify_kimi_session(
            &self.binding.scope,
            &self.binding.history_root,
            &observed,
            &self.binding.directory,
        ) {
            Ok(()) => {}
            Err(StatusCode::UNPROCESSABLE_ENTITY) => {
                if self.status == Confirmation::Starting {
                    self.status = Confirmation::Unavailable;
                }
                return;
            }
            Err(_) => return,
        }
        let reference = NativeSessionRef::NativeCli {
            app_id: "kimi".into(),
            id: observed.clone(),
            installation_id: self.binding.installation_id.clone(),
        };
        match self.binding.store.observe_runtime_native_reference(
            &self.binding.scope,
            &self.binding.session_id,
            self.binding.generation,
            self.binding.child,
            reference,
        ) {
            Ok(_) => {
                self.confirmed = Some(observed);
                self.status = Confirmation::Confirmed;
            }
            Err(_) if self.status == Confirmation::Starting => {
                self.status = Confirmation::Unavailable;
            }
            Err(_) => {}
        }
    }
}

pub(super) fn locked_kimi_session_id(
    child: ProcessIdentity,
    history_root: &Path,
) -> Option<String> {
    if !history_root.is_absolute()
        || history_root.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return None;
    }
    let lock_dir = history_root.join("locks/sessions");
    let mut check = PathBuf::new();
    for part in lock_dir.components() {
        check.push(part);
        let meta = fs::symlink_metadata(&check).ok()?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return None;
        }
    }
    let entries = fs::read_dir(&lock_dir).ok()?;
    let mut found: Option<String> = None;
    for (index, entry) in entries.enumerate() {
        if index >= MAX_LOCK_FILES {
            return None;
        }
        let entry = entry.ok()?;
        let kind = entry.file_type().ok()?;
        if kind.is_symlink() || !kind.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(stem) = name.to_str().and_then(|s| s.strip_suffix(".lock")) else {
            continue;
        };
        if stem.is_empty()
            || stem.len() > 256
            || !stem.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if !meta.is_file() || meta.len() > MAX_LOCK_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(holder) = serde_json::from_slice::<KimiLockHolder>(&bytes) else { continue };
        if holder.pid == 0 || !same_or_descendant_of(holder.pid, child) {
            continue;
        }
        if found.as_deref().is_some_and(|existing| existing != stem) {
            return None;
        }
        found = Some(stem.to_owned());
    }
    found
}

#[cfg(test)]
#[path = "kimi_resume_tests.rs"]
mod tests;
