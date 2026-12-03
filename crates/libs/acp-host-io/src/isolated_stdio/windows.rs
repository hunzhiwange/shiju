use crate::windows_job::WindowsJob;
use process_sandbox::windows::{AppContainerProfile, Launch};
use std::ffi::OsString;
use std::io;
use std::os::windows::io::{AsRawHandle, IntoRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::windows::named_pipe::NamedPipeServer;
use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

#[path = "session_pipe.rs"]
mod session_pipe;
#[path = "mimo_session_pipe.rs"]
mod mimo_session_pipe;
#[path = "omp_session_pipe.rs"]
mod omp_session_pipe;
pub use omp_session_pipe::run_omp_session_with_started;
pub use mimo_session_pipe::{MimoToolCall, MimoToolChannel, MimoToolDispatch, run_mimo_session_with_started};
pub use session_pipe::{run_stakpak_session, run_stakpak_session_with_started};

const CLEANUP_TIMEOUT: Duration = Duration::from_secs(5);

/// An offline, brokered process. Dropping the job revokes process and pipe access.
/// Use `wait` or `cancel` to confirm exit and remove the per-launch profile.
pub struct IsolatedStdio {
    job: Option<WindowsJob>,
    process: OwnedHandle,
    stdin: Option<NamedPipeServer>,
    stdout: Option<NamedPipeServer>,
    stderr: Option<NamedPipeServer>,
    session_pipe: Option<NamedPipeServer>,
    workspace: Option<PathBuf>,
    profile: Option<AppContainerProfile>,
}

/// Start a reviewed native binary with private standard handles in an LPAC.
/// Run in a Tokio runtime with I/O and time enabled. The caller authorizes all
/// protocol requests, including any brokered file reads or model access.
pub fn spawn_isolated_stdio(executable: &Path, args: &[OsString]) -> io::Result<IsolatedStdio> {
    spawn(executable, args, false, false)
}

/// Start a reviewed binary with a request-local scratch cwd and private stdio.
pub fn spawn_isolated_stdio_with_scratch(
    executable: &Path,
    args: &[OsString],
) -> io::Result<IsolatedStdio> {
    spawn(executable, args, true, false)
}

/// Start with a scratch cwd and a separate, inherited session pipe.
pub fn spawn_isolated_stdio_with_session_pipe(
    executable: &Path,
    args: &[OsString],
) -> io::Result<IsolatedStdio> {
    spawn(executable, args, true, true)
}

fn spawn(executable: &Path, args: &[OsString], scratch: bool, with_session_pipe: bool) -> io::Result<IsolatedStdio> {
    let job = WindowsJob::new()?;
    let Launch { process, stdin, stdout, stderr, session_pipe, workspace, profile } = if with_session_pipe {
        process_sandbox::windows::spawn_with_session_pipe(job.handle(), executable, args)?
    } else if scratch {
        process_sandbox::windows::spawn_with_scratch(job.handle(), executable, args)?
    } else {
        process_sandbox::windows::spawn(job.handle(), executable, args)?
    };
    // Build the owner before registering I/O so any registration failure also
    // closes the job before attempting profile cleanup.
    let mut child = IsolatedStdio {
        job: Some(job),
        process,
        stdin: None,
        stdout: None,
        stderr: None,
        session_pipe: None,
        workspace,
        profile: Some(profile),
    };
    child.stdin = Some(register_pipe(stdin)?);
    child.stdout = Some(register_pipe(stdout)?);
    child.stderr = Some(register_pipe(stderr)?);
    child.session_pipe = session_pipe.map(register_pipe).transpose()?;
    Ok(child)
}

fn register_pipe(pipe: OwnedHandle) -> io::Result<NamedPipeServer> {
    // The backend created this server end for overlapped I/O. Ownership transfers once.
    unsafe { NamedPipeServer::from_raw_handle(pipe.into_raw_handle()) }
}

impl IsolatedStdio {
    pub fn take_stdin(&mut self) -> Option<impl AsyncWrite + Unpin + Send + use<>> {
        self.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<impl AsyncRead + Unpin + Send + use<>> {
        self.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<impl AsyncRead + Unpin + Send + use<>> {
        self.stderr.take()
    }

    pub fn take_session_pipe(&mut self) -> Option<impl AsyncRead + AsyncWrite + Unpin + Send + use<>> {
        self.session_pipe.take()
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.stdin.take();
        let status = self.wait_for_exit().await?;
        self.finish().await?;
        Ok(status)
    }

    pub async fn cancel(&mut self) -> io::Result<()> {
        self.stdin.take();
        self.finish().await
    }

    pub(super) fn process_id(&self) -> u32 {
        unsafe { windows_sys::Win32::System::Threading::GetProcessId(self.process.as_raw_handle()) }
    }

    async fn finish(&mut self) -> io::Result<()> {
        self.session_pipe.take();
        if let Some(job) = self.job.take() {
            job.shutdown(CLEANUP_TIMEOUT).await?;
        }
        // A previous shutdown future may have been dropped after taking the job.
        tokio::time::timeout(CLEANUP_TIMEOUT, self.wait_for_exit()).await??;
        if let Some(profile) = self.profile.take() {
            profile.close()?;
        }
        Ok(())
    }

    async fn wait_for_exit(&mut self) -> io::Result<ExitStatus> {
        loop {
            match unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) } {
                WAIT_OBJECT_0 => {
                    let mut code = 0;
                    if unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) } == 0 {
                        return Err(io::Error::last_os_error());
                    }
                    return Ok(ExitStatus::from_raw(code));
                }
                WAIT_TIMEOUT => tokio::time::sleep(Duration::from_millis(20)).await,
                _ => return Err(io::Error::last_os_error()),
            }
        }
    }
}
