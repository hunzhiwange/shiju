//! Approval and descriptor-relative reads for a reviewed siGit Skill snapshot.
use super::{AcpEventClient, ActivePromptControl, PermissionMode, acp};
use std::{
    ffi::CString,
    fs::File,
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Component, Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) const CAPABILITY: &str = "shiju.sigit.skillSnapshot.v1";
const ROOT: &str = "/run/shiju/skills";
const LIMIT: usize = 64 * 1024;

/// Live, request-owned snapshot. Implementations must revalidate the selected
/// session and grant on every call and return a descriptor for the mounted tree.
pub trait SigitSkillSnapshot: Send + Sync {
    fn mount_source(&self) -> io::Result<&Path>;
    fn selected_sandbox_directories(&self) -> io::Result<Vec<PathBuf>>;
    fn resolve_read(&self, path: &Path) -> io::Result<(&File, PathBuf)>;
}

pub(super) struct SkillAccess {
    pub(super) snapshot: std::sync::Arc<dyn SigitSkillSnapshot>,
    session: Mutex<Option<String>>,
    revoked: AtomicBool,
}

impl SkillAccess {
    pub(super) fn new(snapshot: std::sync::Arc<dyn SigitSkillSnapshot>) -> Self {
        Self { snapshot, session: Mutex::new(None), revoked: AtomicBool::new(false) }
    }

    pub(super) fn bind_session(&self, session: &str) -> bool {
        !session.is_empty()
            && self.session.lock().is_ok_and(|mut current| {
                current.get_or_insert_with(|| session.to_owned()).as_str() == session
            })
    }

    pub(super) fn compatible_session(&self, session: &str) -> bool {
        self.session.lock().is_ok_and(|current| current.as_deref().is_none_or(|id| id == session))
    }

    fn resolve(&self, prompt: &ActivePromptControl, path: &Path) -> Option<(&File, PathBuf)> {
        if !self.revoked.load(Ordering::Acquire) {
            if let Ok(target) = self.snapshot.resolve_read(path) {
                return Some(target);
            }
            if self.snapshot.mount_source().is_err() {
                self.revoked.store(true, Ordering::Release);
                prompt.sigit_reads.lock().clear();
            }
        }
        None
    }

    fn owns_session(&self, session: &acp::SessionId) -> bool {
        self.session.lock().is_ok_and(|current| current.as_deref() == Some(session.0.as_ref()))
    }
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
}

fn valid_id(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= 256 && !id.chars().any(char::is_control)
}

fn snapshot_path(path: &str) -> Option<&Path> {
    let remainder = path.strip_prefix("/run/shiju/skills/")?;
    let (name, relative) = remainder.split_once('/')?;
    (path.len() <= 4096
        && valid_name(name)
        && !path.chars().any(|c| c.is_control() || c == '\\')
        && relative.split('/').all(|part| !matches!(part, "" | "." | "..")))
    .then(|| Path::new(path))
}

fn requested_path(title: &str, input: &serde_json::Value) -> Option<PathBuf> {
    if input.as_object()?.len() != 1 {
        return None;
    }
    match title {
        "skill" => {
            let name = input["name"].as_str().filter(|name| valid_name(name))?;
            Some(Path::new(ROOT).join(name).join("SKILL.md"))
        }
        "read_file" => {
            let path = snapshot_path(input["path"].as_str()?)?;
            let relative = path.strip_prefix(ROOT).ok()?;
            let mut parts = relative.components();
            parts.next()?;
            (parts.as_path() != Path::new("SKILL.md")).then(|| path.to_owned())
        }
        _ => None,
    }
}

fn read_selected(root: &File, relative: &Path, path: &Path) -> io::Result<String> {
    if Path::new(ROOT).join(relative).as_os_str() != path.as_os_str() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut directory = root.try_clone()?;
    let mut parts = relative.components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(io::ErrorKind::PermissionDenied.into());
        };
        let name = CString::new(name.as_bytes())?;
        let flags = libc::O_NOFOLLOW
            | libc::O_NONBLOCK
            | libc::O_CLOEXEC
            | if parts.peek().is_some() { libc::O_DIRECTORY } else { 0 };
        let fd = unsafe { libc::openat(directory.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        directory = unsafe { File::from_raw_fd(fd) };
    }
    let metadata = directory.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() > LIMIT as u64 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    directory.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    String::from_utf8(bytes).map_err(io::Error::other)
}

impl AcpEventClient {
    fn sigit_prompt(&self, session: &acp::SessionId) -> Option<ActivePromptControl> {
        if !self.owns_active_prompt(session) {
            return None;
        }
        self.active_prompt
            .lock()
            .as_ref()
            .filter(|prompt| prompt.session_id == session.0.as_ref() && prompt.accepts_approvals())
            .cloned()
    }

    fn sigit_prompt_is_current(
        &self,
        session: &acp::SessionId,
        original: &ActivePromptControl,
    ) -> bool {
        self.owns_active_prompt(session)
            && super::event_client::prompt_is_current(&self.active_prompt, original)
    }

    pub(super) async fn approve_sigit_skill(
        &self,
        access: &SkillAccess,
        request: &acp::RequestPermissionRequest,
    ) -> acp::RequestPermissionResponse {
        use super::client_error::cancelled_permission_response;
        use crate::permissions::resolve_host_confirmation;
        use acp::PermissionOptionKind::{AllowOnce, RejectOnce};

        let rejected = || cancelled_permission_response();
        let options = &request.options;
        if self.permission_mode != PermissionMode::ApproveReads
            || self.non_interactive_permissions.is_some()
            || options.len() != 2
            || options.iter().filter(|option| option.kind == AllowOnce).count() != 1
            || options.iter().filter(|option| option.kind == RejectOnce).count() != 1
        {
            return rejected();
        }
        let session = &request.session_id;
        let Some(prompt) = self.sigit_prompt(session) else { return rejected() };
        let Some(confirm) = self.permission_confirmation.as_ref() else { return rejected() };
        let id = request.tool_call.tool_call_id.0.as_ref();
        let fields = &request.tool_call.fields;
        let Some((title, input, path)) = fields
            .title
            .as_deref()
            .zip(fields.raw_input.as_ref())
            .and_then(|(title, input)| Some((title, input, requested_path(title, input)?)))
        else {
            return rejected();
        };
        if !self.sigit_prompt_is_current(session, &prompt)
            || !valid_id(id)
            || !access.owns_session(session)
            || access.resolve(&prompt, &path).is_none()
            || !prompt.approval_calls.lock().insert(id.into())
        {
            return rejected();
        }
        let mut cancelled = prompt.cancel_tx.subscribe();
        let mut completed = prompt.completed_rx.clone();
        if *cancelled.borrow() || *completed.borrow() {
            return rejected();
        }
        let approved = tokio::select! {
            biased;
            _ = cancelled.changed() => return rejected(),
            _ = completed.changed() => return rejected(),
            approved = confirm(title.into(), input.clone()) => approved,
        };
        if !self.sigit_prompt_is_current(session, &prompt)
            || access.resolve(&prompt, &path).is_none()
        {
            prompt.sigit_reads.lock().clear();
            return rejected();
        }
        if approved {
            prompt.sigit_reads.lock().insert(id.into(), path);
            if !self.sigit_prompt_is_current(session, &prompt)
                || access.revoked.load(Ordering::Acquire)
            {
                prompt.sigit_reads.lock().clear();
                return rejected();
            }
        }
        resolve_host_confirmation(request, approved)
    }

    pub(super) fn read_sigit_skill(
        &self,
        access: &SkillAccess,
        request: &acp::ReadTextFileRequest,
    ) -> acp::Result<acp::ReadTextFileResponse> {
        let denied =
            || acp::Error::invalid_params().data("Skill read has no current one-time approval");
        if request.line.is_some() || request.limit.is_some() {
            return Err(denied());
        }
        let id = request
            .meta
            .as_ref()
            .filter(|meta| meta.len() == 1)
            .and_then(|meta| meta.get("shijuCallId"))
            .and_then(serde_json::Value::as_str)
            .filter(|id| valid_id(id))
            .ok_or_else(denied)?;
        let path = request.path.to_str().and_then(snapshot_path).ok_or_else(denied)?;
        let session = &request.session_id;
        let prompt = self.sigit_prompt(session).ok_or_else(denied)?;
        if !self.sigit_prompt_is_current(session, &prompt) || !access.owns_session(session) {
            return Err(denied());
        }
        let (root, relative) = access.resolve(&prompt, path).ok_or_else(denied)?;
        {
            let mut reads = prompt.sigit_reads.lock();
            if reads.get(id).is_none_or(|approved| approved.as_os_str() != path.as_os_str()) {
                return Err(denied());
            }
            reads.remove(id);
        }
        if !self.sigit_prompt_is_current(session, &prompt) || access.revoked.load(Ordering::Acquire)
        {
            return Err(denied());
        }
        let text = read_selected(root, &relative, path).map_err(|_| denied())?;
        if !self.sigit_prompt_is_current(session, &prompt)
            || access.resolve(&prompt, path).is_none()
        {
            prompt.sigit_reads.lock().clear();
            return Err(denied());
        }
        Ok(acp::ReadTextFileResponse::new(text))
    }
}

#[cfg(test)]
#[path = "sigit_skill_tests.rs"]
mod tests;
