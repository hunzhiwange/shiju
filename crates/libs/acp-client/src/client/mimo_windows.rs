//! Request-owned Mimo transport plugged into the ordinary ACP actor.
use super::*;
use std::{future::Future, io};
use tokio::io::DuplexStream;

type Runner = dyn Fn(
        DuplexStream,
        oneshot::Sender<u32>,
        oneshot::Receiver<()>,
    ) -> Pin<Box<dyn Future<Output = io::Result<()>>>>
    + Send
    + Sync;

/// The gateway supplies the authorized model relay; the client owns cancellation
/// and waits for the runner to reclaim the isolated process before retiring it.
#[derive(Clone)]
pub struct MimoWindowsSession {
    reference: String,
    runner: Arc<Runner>,
}

impl MimoWindowsSession {
    pub fn new(reference: String, runner: Arc<Runner>) -> Self {
        Self { reference, runner }
    }
}

pub(super) struct SessionLease {
    pid: u32,
    cancel: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<io::Result<()>>,
}

impl SessionLease {
    pub(super) async fn start(
        session: &MimoWindowsSession,
    ) -> Result<(Self, DuplexStream), AcpError> {
        let (client, bridge) = tokio::io::duplex(64 * 1024);
        let (started, pid) = oneshot::channel();
        let (cancel, revoked) = oneshot::channel();
        let runner = (session.runner)(bridge, started, revoked);
        // Keep the task local: ACP and its bound relay need not be Send.
        let task = tokio::task::spawn_local(runner);
        match timeout(Duration::from_secs(30), pid).await {
            Ok(Ok(pid)) if pid != 0 => Ok((Self { pid, cancel: Some(cancel), task }, client)),
            _ => {
                let _ = cancel.send(());
                // A timeout requests shutdown, never proves that shutdown completed.
                let _ = task.await;
                Err(AcpError::Initialize("Windows Mimo isolated startup failed".into()))
            }
        }
    }

    pub(super) fn id(&self) -> Option<u32> {
        (!self.task.is_finished()).then_some(self.pid)
    }

    pub(super) async fn close(mut self) -> FinalizedChild {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
        if !matches!((&mut self.task).await, Ok(Ok(()))) {
            tracing::warn!(target: "vw_acp", "Windows Mimo session ended with a transport or cleanup error");
        }
        // Do not manufacture an OS exit code from a transport task's outcome.
        FinalizedChild::default()
    }
}

impl Drop for SessionLease {
    fn drop(&mut self) {
        // Dropping a JoinHandle detaches it. Signal its owned cleanup future
        // first; ordinary actor shutdown also joins it explicitly via close().
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
    }
}

impl AcpClient {
    pub fn bind_mimo_windows_session(
        &self,
        session: MimoWindowsSession,
    ) -> Result<(), AcpError> {
        self.validate_mimo_windows_session(&session)?;
        let state = self.actor_state.lock();
        let mut bound = self.mimo_windows.lock();
        if let Some(current) = bound.as_ref() {
            if current.reference == session.reference
                && Arc::ptr_eq(&current.runner, &session.runner)
            {
                return Ok(());
            }
            return Err(AcpError::Initialize(
                "Mimo transport already belongs to another request".into(),
            ));
        }
        if state.handle.is_some() {
            return Err(AcpError::Initialize(
                "Mimo transport must be bound before actor startup".into(),
            ));
        }
        *bound = Some(session);
        Ok(())
    }

    pub(super) fn validate_mimo_windows_session(
        &self,
        session: &MimoWindowsSession,
    ) -> Result<(), AcpError> {
        if !cfg!(windows)
            || self.agent_name != "mimo-code"
            || self.config.args != ["acp", "--pure"]
            || self.full_access
            || !self.mcp_servers.is_empty()
            || self.skill_mounts.as_ref().is_some_and(|mounts| !mounts.skills.is_empty())
            || self.config.env.len() != 1
            || self.config.env.get("VW_ACP_LAUNCH_REFERENCE") != Some(&session.reference)
        {
            return Err(AcpError::Initialize("Invalid Windows Mimo model-only session".into()));
        }
        #[cfg(windows)]
        acp_agent_registry::verify_windows_acp_launch(
            "mimo-code",
            &self.config.command,
            &self.config.args,
            true,
        )
        .map_err(AcpError::Initialize)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "mimo_windows_tests.rs"]
mod tests;
