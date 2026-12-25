use std::{
    ffi::CStr,
    mem::{MaybeUninit, size_of},
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::http::StatusCode;
use uuid::Uuid;
use vw_api_transport::ProjectScope;

use super::{
    super::super::recovery_store::{NativeSessionRef, ProcessIdentity, RecoveryStore},
    codex_resume::{Confirmation, process_identity},
};

const PROC_PIDFDVNODEPATHINFO: libc::c_int = 2;
const MAX_INSPECTED_FDS: usize = 4096;

#[repr(C)]
struct ProcFileInfo {
    fi_openflags: u32,
    fi_status: u32,
    fi_offset: libc::off_t,
    fi_type: i32,
    fi_guardflags: u32,
}

#[repr(C)]
struct VnodeFdInfoWithPath {
    pfi: ProcFileInfo,
    pvip: libc::vnode_info_path,
}

pub(super) struct Binding {
    pub scope: ProjectScope,
    pub session_id: String,
    pub generation: i64,
    pub store: Arc<RecoveryStore>,
    pub directory: PathBuf,
    pub history_root: PathBuf,
    pub installation_id: String,
    pub expected: Option<Uuid>,
    pub child: ProcessIdentity,
}

pub(super) struct Capture {
    binding: Binding,
    confirmed: Option<Uuid>,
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
        let Some(observed) =
            open_presence_conversation_id(self.binding.child.pid.get(), &self.binding.history_root)
        else {
            return;
        };
        if self.confirmed == Some(observed) && self.status == Confirmation::Confirmed {
            return;
        }
        if self.status == Confirmation::Starting
            && self.binding.expected.is_some_and(|expected| expected != observed)
        {
            self.status = Confirmation::Unavailable;
            return;
        }
        match gateway_agent_apps::launch::verify_agy_conversation(
            &self.binding.scope,
            &self.binding.history_root,
            observed,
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
        let reference = NativeSessionRef::Agy {
            id: observed,
            installation_id: self.binding.installation_id.clone(),
        };
        match self.binding.store.observe_agy_reference(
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

pub(super) fn open_presence_conversation_id(pid: u32, history_root: &Path) -> Option<Uuid> {
    let pid = i32::try_from(pid).ok()?;
    let presence_dir = history_root.join("presence");
    let needed =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return None;
    }
    let fd_size = size_of::<libc::proc_fdinfo>();
    let capacity = ((needed as usize) / fd_size + 16).min(MAX_INSPECTED_FDS);
    let mut fds = vec![libc::proc_fdinfo { proc_fd: 0, proc_fdtype: 0 }; capacity];
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDLISTFDS,
            0,
            fds.as_mut_ptr().cast(),
            (fds.len() * fd_size) as i32,
        )
    };
    if written <= 0 {
        return None;
    }
    let count = (written as usize / fd_size).min(fds.len());
    let mut found = None;
    let info_size = size_of::<VnodeFdInfoWithPath>() as i32;
    for entry in &fds[..count] {
        if entry.proc_fdtype != libc::PROX_FDTYPE_VNODE as u32 {
            continue;
        }
        let mut info = MaybeUninit::<VnodeFdInfoWithPath>::uninit();
        let bytes = unsafe {
            libc::proc_pidfdinfo(
                pid,
                entry.proc_fd,
                PROC_PIDFDVNODEPATHINFO,
                info.as_mut_ptr().cast(),
                info_size,
            )
        };
        if bytes != info_size {
            continue;
        }
        let info = unsafe { info.assume_init() };
        let raw: &[u8] = unsafe {
            std::slice::from_raw_parts(
                info.pvip.vip_path.as_ptr().cast::<u8>(),
                info.pvip.vip_path.len(),
            )
        };
        let Ok(cstr) = CStr::from_bytes_until_nul(raw) else { continue };
        let Ok(path_str) = cstr.to_str() else { continue };
        let path = Path::new(path_str);
        if path.parent() != Some(presence_dir.as_path()) {
            continue;
        }
        let Some(stem) =
            path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".lock"))
        else {
            continue;
        };
        let Ok(id) = Uuid::parse_str(stem) else { continue };
        if id.is_nil() {
            continue;
        }
        if found.is_some_and(|existing| existing != id) {
            return None;
        }
        found = Some(id);
    }
    found
}

#[cfg(test)]
#[path = "agy_resume_tests.rs"]
mod tests;
