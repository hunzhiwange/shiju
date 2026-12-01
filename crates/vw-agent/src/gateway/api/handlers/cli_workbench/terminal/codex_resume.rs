//! Process-scoped Codex SessionStart capture for an authorized workbench attempt.
use std::{
    io,
    num::{NonZeroU32, NonZeroU64},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    time::Duration,
};

use gateway_pairing::pairing::{constant_time_eq, hash_skey};
use serde::Deserialize;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    sync::watch,
};
use uuid::Uuid;
use vw_agent_apps::sessions::providers::codex::native_reference;
use vw_api_transport::ProjectScope;

use super::super::super::{
    child_access::codex_reports::Listener,
    recovery_store::{NativeSessionRef, ProcessIdentity, RecoveryStore},
};

const REPORT_LIFETIME: Duration = Duration::from_secs(600);
const REPORT_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_REPORT_BYTES: u64 = 16 * 1024;
const SOCKET_ENV: &str = "SHIJU_CODEX_REPORT_SOCKET";
const TOKEN_ENV: &str = "SHIJU_CODEX_REPORT_TOKEN";

fn hook_command() -> String {
    format!(
        "exec /usr/bin/perl -e '{}'",
        include_str!("codex_session_start.pl").replace('\'', "'\\''"),
    )
}

fn hook_config(hook: &str) -> String {
    let hook = serde_json::to_string(hook).expect("encoding a string as JSON is infallible");
    format!(
        "hooks.SessionStart=[{{matcher=\"startup|resume\",hooks=[{{type=\"command\",command={hook},timeout=5}}]}}]"
    )
}

/// Query the selected CLI's effective hook configuration without opening a thread.
/// A new launch can use Codex's own trust review, while recovery requires trust
/// already granted to the exact command.
pub(super) async fn check_recovery(
    command: &Command,
    resume: Option<(Uuid, &Path)>,
    ephemeral_auth: bool,
) -> Result<(), PreflightError> {
    let hook = hook_command();
    let cwd = command
        .get_current_dir()
        .and_then(|path| path.to_str())
        .ok_or(PreflightError::Unavailable)?;
    let mut probe = tokio::process::Command::new(command.get_program());
    probe
        .env_clear()
        .current_dir(cwd)
        .envs(command.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .args(["-c", &hook_config(&hook)]);
    if ephemeral_auth {
        probe
            .env_remove("SHIJU_CODEX_RELAY_TOKEN")
            .args(["-c", "cli_auth_credentials_store='ephemeral'"]);
    }
    probe.args(["app-server", "--listen", "stdio://"])
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = probe.spawn().map_err(|_| PreflightError::Unavailable)?;
    let mut input = child.stdin.take().ok_or(PreflightError::Unavailable)?;
    let output = child.stdout.take().ok_or(PreflightError::Unavailable)?;
    let result = tokio::time::timeout(Duration::from_secs(5), async {
        for message in [
            serde_json::json!({"id":0,"method":"initialize","params":{"clientInfo":{
                "name":"shiju-workbench","version":"1.0"
            }}}),
            serde_json::json!({"method":"initialized"}),
            serde_json::json!({"id":1,"method":"hooks/list","params":{"cwds":[cwd]}}),
        ] {
            input
                .write_all(format!("{message}\n").as_bytes())
                .await
                .map_err(|_| PreflightError::Unavailable)?;
        }
        let mut lines = BufReader::new(output).take(1024 * 1024).lines();
        while let Some(line) = lines.next_line().await.map_err(|_| PreflightError::Unavailable)? {
            let response: serde_json::Value =
                serde_json::from_str(&line).map_err(|_| PreflightError::Unavailable)?;
            match response["id"].as_u64() {
                Some(1) => {
                    check_hook_inventory(
                        &response,
                        command.get_current_dir(),
                        &hook,
                        resume.is_some(),
                    )?;
                    let Some((id, _)) = resume else { return Ok(()) };
                    // Codex can resolve an exact UUID via its state index. Confirm it
                    // selects the same history we verified before opening a PTY.
                    let request = serde_json::json!({
                        "id":2,"method":"thread/read","params":{"threadId":id,"includeTurns":false}
                    });
                    input
                        .write_all(format!("{request}\n").as_bytes())
                        .await
                        .map_err(|_| PreflightError::Unavailable)?;
                }
                Some(2) => {
                    let (id, path) = resume.ok_or(PreflightError::Unavailable)?;
                    let thread = &response["result"]["thread"];
                    if thread["id"].as_str().and_then(|value| value.parse().ok()) == Some(id)
                        && thread["path"].as_str().map(Path::new) == Some(path)
                    {
                        return Ok(());
                    }
                    return Err(PreflightError::HistoryMismatch);
                }
                _ => continue,
            }
        }
        Err(PreflightError::Unavailable)
    })
    .await
    .unwrap_or(Err(PreflightError::Unavailable));
    let _ = child.kill().await;
    result
}

fn check_hook_inventory(
    response: &serde_json::Value,
    cwd: Option<&Path>,
    hook: &str,
    resuming: bool,
) -> Result<(), PreflightError> {
    let entries = response["result"]["data"].as_array().ok_or(PreflightError::Unavailable)?;
    let hooks = entries
        .iter()
        .find(|entry| {
            entry["cwd"]
                .as_str()
                .and_then(|path| PathBuf::from(path).canonicalize().ok())
                .as_deref()
                == cwd
        })
        .and_then(|entry| entry["hooks"].as_array())
        .ok_or(PreflightError::Unavailable)?;
    let mut candidates = hooks.iter().filter(|entry| {
        entry["source"] == "sessionFlags"
            && entry["eventName"] == "sessionStart"
            && entry["command"].as_str() == Some(hook)
            && entry["matcher"] == "startup|resume"
    });
    let entry = candidates.next().ok_or(PreflightError::Unavailable)?;
    if candidates.next().is_some() || entry["enabled"] != true {
        return Err(PreflightError::Unavailable);
    }
    match entry["trustStatus"].as_str() {
        Some("trusted") => Ok(()),
        Some("untrusted" | "modified") if !resuming => Ok(()),
        Some("untrusted" | "modified") => Err(PreflightError::ApprovalRequired),
        _ => Err(PreflightError::Unavailable),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PreflightError {
    Unavailable,
    ApprovalRequired,
    HistoryMismatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super::super) enum Confirmation {
    Starting,
    Confirmed,
    Unavailable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    credential: String,
    hook_event_name: String,
    source: String,
    session_id: Uuid,
    transcript_path: PathBuf,
    cwd: PathBuf,
}

pub(super) struct Capture {
    server: tokio::task::JoinHandle<()>,
    process: watch::Sender<Option<ProcessIdentity>>,
    confirmation: watch::Receiver<Confirmation>,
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
}

impl Capture {
    pub fn bind(command: &mut Command, binding: Binding) -> io::Result<Self> {
        let listener = Listener::bind()?;
        let token = Uuid::new_v4().to_string();
        let token_hash = hash_skey(&token);
        command
            .arg("-c")
            .arg(hook_config(&hook_command()))
            .args(["-c", "shell_environment_policy.set.SHIJU_CODEX_REPORT_TOKEN=''"])
            .args(["-c", "shell_environment_policy.set.SHIJU_CODEX_REPORT_SOCKET=''"])
            .env(SOCKET_ENV, listener.address())
            .env(TOKEN_ENV, token);

        let (process, mut registered) = watch::channel(None);
        let (confirmation, receiver) = watch::channel(Confirmation::Starting);
        let binding = Arc::new(binding);
        let server = tokio::spawn(async move {
            let deadline = tokio::time::Instant::now() + REPORT_LIFETIME;
            let mut status = Confirmation::Unavailable;
            while let Ok(Ok((mut socket, peer))) =
                tokio::time::timeout_at(deadline, listener.accept()).await
            {
                let report = tokio::time::timeout_at(
                    deadline.min(tokio::time::Instant::now() + REPORT_TIMEOUT),
                    async {
                        let peer_start = process_identity(peer)?;
                        if !is_relay_process(peer) {
                            return None;
                        }
                        let mut line = Vec::new();
                        BufReader::new(&mut socket)
                            .take(MAX_REPORT_BYTES)
                            .read_until(b'\n', &mut line)
                            .await
                            .ok()?;
                        if line.last() != Some(&b'\n') {
                            return None;
                        }
                        let report: Report = serde_json::from_slice(&line).ok()?;
                        if !constant_time_eq(&token_hash, &hash_skey(&report.credential)) {
                            return None;
                        }
                        let process = (*registered.wait_for(Option::is_some).await.ok()?)?;
                        (process_identity(peer) == Some(peer_start) && descends_from(peer, process))
                            .then_some((report, process))
                    },
                )
                .await;
                if let Ok(Some((report, process))) = report {
                    let binding = binding.clone();
                    if matches!(
                        tokio::task::spawn_blocking(move || binding.confirm(report, process)).await,
                        Ok(Ok(()))
                    ) {
                        let _ = socket.write_all(b"1").await;
                        status = Confirmation::Confirmed;
                        break;
                    }
                }
            }
            confirmation.send_replace(status);
        });
        Ok(Self { server, process, confirmation: receiver })
    }

    pub fn register(&self, process: ProcessIdentity) {
        self.process.send_replace(Some(process));
    }

    pub fn status(&self) -> Confirmation {
        *self.confirmation.borrow()
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Binding {
    fn confirm(&self, report: Report, process: ProcessIdentity) -> io::Result<()> {
        let expected_source = if self.expected.is_some() { "resume" } else { "startup" };
        if report.hook_event_name != "SessionStart"
            || report.source != expected_source
            || self.expected.is_some_and(|id| id != report.session_id)
            || !report.cwd.is_absolute()
            || report.cwd.canonicalize()? != self.directory
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        native_reference::verify(
            &self.history_root,
            &report.transcript_path,
            report.session_id,
            &self.directory,
        )?;
        let rejected = |_| io::Error::other("Codex report no longer matches the launch attempt");
        self.store
            .confirm_native_start(
                &self.scope,
                &self.session_id,
                self.generation,
                process,
                NativeSessionRef::Codex {
                    id: report.session_id,
                    installation_id: self.installation_id.clone(),
                },
            )
            .map_err(rejected)?;
        Ok(())
    }
}

pub(in super::super::super) fn process_identity(pid: u32) -> Option<ProcessIdentity> {
    source_identity(pid).map(|(identity, _)| identity)
}

fn source_identity(pid: u32) -> Option<(ProcessIdentity, u32)> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    // PROC_PIDTBSDINFO supplies the process birth timestamp and current parent.
    let result = unsafe {
        libc::proc_pidinfo(
            i32::try_from(pid).ok()?,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if result != size {
        return None;
    }
    let info = unsafe { info.assume_init() };
    if info.pbi_pid != pid {
        return None;
    }
    let started_at =
        info.pbi_start_tvsec.checked_mul(1_000_000)?.checked_add(info.pbi_start_tvusec)?;
    Some((
        ProcessIdentity { pid: NonZeroU32::new(pid)?, started_at: NonZeroU64::new(started_at)? },
        info.pbi_ppid,
    ))
}

fn is_relay_process(pid: u32) -> bool {
    let Ok(pid) = i32::try_from(pid) else { return false };
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // Resolve the executable of the kernel-identified socket peer, not its argv.
    let length = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    length > 0
        && std::ffi::CStr::from_bytes_until_nul(&path)
            .is_ok_and(|path| path.to_bytes() == b"/usr/bin/perl")
}

fn descends_from(peer: u32, process: ProcessIdentity) -> bool {
    if peer == process.pid.get() {
        return false;
    }
    let mut pid = peer;
    let mut child_start = u64::MAX;
    for _ in 0..16 {
        let Some((identity, parent)) = source_identity(pid) else { return false };
        if identity.started_at.get() > child_start {
            return false;
        }
        if pid == process.pid.get() {
            return identity == process;
        }
        child_start = identity.started_at.get();
        pid = parent;
    }
    false
}

#[cfg(test)]
#[path = "codex_resume_tests.rs"]
mod tests;
