//! Application-owned shell processes. No caller runtime owns a child or its I/O.
use anyhow::{Context, bail};
use tool_context::host::ContextHost;
type UseLease = fn(&Path) -> anyhow::Result<Option<std::fs::File>>;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::sync::{Notify, mpsc, oneshot};
#[path = "output.rs"]
mod output;
#[path = "termination.rs"]
pub mod termination;
#[path = "docker_container.rs"]
mod docker_container;
pub(super) use docker_container::DockerContainer;
use output::{OutputBuffer, OutputDecoder};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

static HOST: OnceLock<Result<ShellProcesses, String>> = OnceLock::new();

const SESSION_LIMIT: usize = 32;
const GLOBAL_LIMIT: usize = 128;
const TERMINAL_LIMIT: usize = 512;
const RETENTION: Duration = Duration::from_secs(600);

/// Must be captured from trusted ingress before crossing into the host thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellProcessScope {
    tenant: String,
    workspace: PathBuf,
    session: String,
}

impl ShellProcessScope {
    pub fn new(tenant: String, workspace: &Path, session: String) -> anyhow::Result<Self> {
        if tenant.is_empty() || session.is_empty() {
            bail!("Shell process requires a trusted tenant and session");
        }
        let workspace = workspace.canonicalize().context("Invalid shell process workspace")?;
        if !workspace.is_dir() {
            bail!("Shell process workspace must be a directory");
        }
        Ok(Self { tenant, workspace, session })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellProcessState {
    Running,
    Exited,
    Cancelled,
    TimedOut,
}

#[derive(Debug, Clone)]
pub struct ShellProcessSnapshot {
    pub process_id: String,
    pub state: ShellProcessState,
    pub exit_code: Option<i32>,
    pub output: String,
    pub next_cursor: u64,
    pub truncated: bool,
    /// Total evicted display bytes when the requested cursor has a gap.
    pub dropped_bytes: u64,
}

struct Entry {
    scope: ShellProcessScope,
    snapshot: ShellProcessSnapshot,
    started: Instant,
    finished: Option<Instant>,
    output: Arc<Mutex<OutputBuffer>>,
    changed: Arc<Notify>,
    cancel: CancellationToken,
}

type Records = Arc<Mutex<HashMap<String, Entry>>>;
pub(super) enum ManagedCommand {
    Local(tokio::process::Command),
    Docker { create: tokio::process::Command, container: DockerContainer },
}

type BuildCommand = Box<dyn FnOnce() -> anyhow::Result<ManagedCommand> + Send>;

struct Start {
    use_lease: UseLease,
    scope: ShellProcessScope,
    build: BuildCommand,
    timeout: Option<Duration>,
    reply: oneshot::Sender<anyhow::Result<ShellProcessSnapshot>>,
}

/// Own this at application scope, independently of transient tool instances.
/// Drop and shutdown both join the host thread after all children are reaped.
pub struct ShellProcesses {
    use_lease: UseLease,
    sender: mpsc::Sender<Start>,
    records: Records,
    stopping: CancellationToken,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl ShellProcesses {
    #[cfg(any(test, feature = "test-support"))]
    pub fn records_empty_for_test(&self) -> bool { self.records.lock().is_empty() }

    #[cfg(any(test, feature = "test-support"))]
    pub fn expire_for_test(&self, id: &str) {
        self.records.lock().get_mut(id).expect("known process").finished = Some(Instant::now() - RETENTION);
    }

    pub fn new<H: ContextHost>() -> anyhow::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let records = Records::default();
        let stopping = CancellationToken::new();
        let (sender, receiver) = mpsc::channel(128);
        let host_records = records.clone();
        let host_stopping = stopping.clone();
        let thread =
            std::thread::Builder::new().name("shell-processes".into()).spawn(move || {
                runtime.block_on(serve(receiver, host_records, host_stopping));
            })?;
        Ok(Self { use_lease: H::use_lease, sender, records, stopping, thread: Mutex::new(Some(thread)) })
    }

    /// Shared by rebuilt toolsets; explicit shutdown remains available to the app.
    pub fn shared<H: ContextHost>() -> anyhow::Result<&'static Self> {
        HOST.get_or_init(|| Self::new::<H>().map_err(|error| error.to_string()))
            .as_ref()
            .map_err(|error| anyhow::anyhow!("Shell process host unavailable: {error}"))
    }

    pub fn existing() -> Option<&'static Self> {
        HOST.get().and_then(|host| host.as_ref().ok())
    }

    /// The closure must capture validated policy and environment, never a live child.
    /// It runs inside the dedicated runtime, including command construction and spawn.
    pub async fn start(
        &self,
        scope: ShellProcessScope,
        build: impl FnOnce() -> anyhow::Result<tokio::process::Command> + Send + 'static,
    ) -> anyhow::Result<ShellProcessSnapshot> {
        self.start_with_timeout(scope, None, build).await
    }

    /// Hard execution budget measured at spawn; independent of each wait call.
    pub async fn start_with_timeout(
        &self,
        scope: ShellProcessScope,
        timeout: Option<Duration>,
        build: impl FnOnce() -> anyhow::Result<tokio::process::Command> + Send + 'static,
    ) -> anyhow::Result<ShellProcessSnapshot> {
        self.start_managed(scope, timeout, move || build().map(ManagedCommand::Local)).await
    }

    pub(super) async fn start_managed(
        &self,
        scope: ShellProcessScope,
        timeout: Option<Duration>,
        build: impl FnOnce() -> anyhow::Result<ManagedCommand> + Send + 'static,
    ) -> anyhow::Result<ShellProcessSnapshot> {
        let (reply, response) = oneshot::channel();
        self.sender
            .send(Start { use_lease: self.use_lease, scope, build: Box::new(build), timeout, reply })
            .await
            .map_err(|_| anyhow::anyhow!("Shell process host stopped"))?;
        response.await.context("Shell process host stopped")?
    }

    pub fn snapshot(
        &self,
        scope: &ShellProcessScope,
        process_id: &str,
    ) -> anyhow::Result<ShellProcessSnapshot> {
        let mut records = self.records.lock();
        prune(&mut records);
        match records.get(process_id) {
            Some(entry) if &entry.scope == scope => snapshot_output(entry, 0),
            _ => bail!("Shell process unavailable"),
        }
    }

    /// Cursor is an observed-chunk sequence number; zero starts at retained output.
    /// Numeric parsing belongs to the tool protocol boundary.
    pub async fn wait(
        &self,
        scope: &ShellProcessScope,
        process_id: &str,
        cursor: u64,
        yield_time: Duration,
    ) -> anyhow::Result<ShellProcessSnapshot> {
        let changed = {
            let records = self.records.lock();
            match records.get(process_id) {
                Some(entry) if &entry.scope == scope => entry.changed.clone(),
                _ => bail!("Shell process unavailable"),
            }
        };
        let deadline = tokio::time::Instant::now() + yield_time;
        loop {
            // Register before reading to avoid losing broadcasts between read and wait.
            let notified = changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let snapshot = {
                let mut records = self.records.lock();
                prune(&mut records);
                match records.get(process_id) {
                    Some(entry) if &entry.scope == scope => snapshot_output(entry, cursor)?,
                    _ => bail!("Shell process unavailable"),
                }
            };
            if snapshot.next_cursor != cursor
                || snapshot.state != ShellProcessState::Running
                || tokio::time::Instant::now() >= deadline
            {
                return Ok(snapshot);
            }
            let _ = tokio::time::timeout_at(deadline, notified).await;
        }
    }

    pub async fn cancel(
        &self,
        scope: &ShellProcessScope,
        process_id: &str,
    ) -> anyhow::Result<ShellProcessSnapshot> {
        let changed = {
            let records = self.records.lock();
            match records.get(process_id) {
                Some(entry) if &entry.scope == scope => {
                    entry.cancel.cancel();
                    entry.changed.clone()
                }
                _ => bail!("Shell process unavailable"),
            }
        };
        loop {
            let notified = changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let snapshot = self.snapshot(scope, process_id)?;
            if snapshot.state != ShellProcessState::Running {
                return Ok(snapshot);
            }
            notified.await;
        }
    }

    /// Cancel only this trusted session and wait for its children to be reaped.
    /// Uses the independent host runtime, so callers may be synchronous or async.
    pub fn cancel_scope(&self, scope: &ShellProcessScope) -> anyhow::Result<()> {
        self.cancel_scope_before(scope, None)
    }

    pub fn cancel_scope_before(
        &self,
        scope: &ShellProcessScope,
        cutoff: Option<Instant>,
    ) -> anyhow::Result<()> {
        let ids: Vec<String> = {
            let records = self.records.lock();
            records
                .iter()
                .filter_map(|(id, entry)| {
                    if &entry.scope == scope
                        && entry.snapshot.state == ShellProcessState::Running
                        && cutoff.is_none_or(|cutoff| entry.started <= cutoff)
                    {
                        entry.cancel.cancel();
                        Some(id.clone())
                    } else {
                        None
                    }
                })
                .collect()
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let running = {
                let records = self.records.lock();
                ids.iter().any(|id| {
                    records
                        .get(id)
                        .is_some_and(|entry| entry.snapshot.state == ShellProcessState::Running)
                })
            };
            if !running {
                return Ok(());
            }
            if Instant::now() >= deadline {
                bail!("Shell session process cleanup timed out");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn shutdown(&self) -> anyhow::Result<()> {
        self.stopping.cancel();
        if let Some(thread) = self.thread.lock().take() {
            thread.join().map_err(|_| anyhow::anyhow!("Shell process host panicked"))?;
        }
        Ok(())
    }
}

impl Drop for ShellProcesses {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn prune(records: &mut HashMap<String, Entry>) {
    records.retain(|_, entry| entry.finished.is_none_or(|time| time.elapsed() < RETENTION));
    let mut terminal: Vec<_> = records
        .iter()
        .filter_map(|(id, entry)| entry.finished.map(|time| (id.clone(), time)))
        .collect();
    if terminal.len() > TERMINAL_LIMIT {
        terminal.sort_unstable_by_key(|(_, time)| *time);
        let excess = terminal.len() - TERMINAL_LIMIT;
        for (id, _) in terminal.into_iter().take(excess) {
            records.remove(&id);
        }
    }
}

async fn serve(mut receiver: mpsc::Receiver<Start>, records: Records, stopping: CancellationToken) {
    let mut tasks = JoinSet::new();
    let mut cleanup = tokio::time::interval(Duration::from_secs(60));
    loop {
        tokio::select! {
            biased;
            _ = stopping.cancelled() => break,
            Some(_) = tasks.join_next(), if !tasks.is_empty() => {},
            _ = cleanup.tick() => prune(&mut records.lock()),
            request = receiver.recv() => {
                let Some(request) = request else { break };
                let result = start_child(request.use_lease, &request.scope, request.build, request.timeout, &records, &stopping, &mut tasks);
                if let Err(Ok(snapshot)) = request.reply.send(result) {
                    // Detached callers retain their scope and application-owned cleanup.
                    tracing::debug!(process_id = %snapshot.process_id, "shell start caller detached");
                }
            }
        }
    }
    receiver.close();
    stopping.cancel();
    while tasks.join_next().await.is_some() {}
}

fn start_child(
    use_lease: UseLease,
    scope: &ShellProcessScope,
    build: BuildCommand,
    timeout: Option<Duration>,
    records: &Records,
    stopping: &CancellationToken,
    tasks: &mut JoinSet<()>,
) -> anyhow::Result<ShellProcessSnapshot> {
    {
        let mut entries = records.lock();
        prune(&mut entries);
        let running = entries.values().filter(|entry| entry.finished.is_none());
        if running.clone().count() >= GLOBAL_LIMIT
            || running.filter(|entry| &entry.scope == scope).count() >= SESSION_LIMIT
        {
            bail!("Shell process capacity reached");
        }
    }
    let worktree_use = use_lease(&scope.workspace)?;
    let (mut command, container) = match build().context("Failed to build shell process")? {
        ManagedCommand::Local(command) => (command, None),
        ManagedCommand::Docker { create, container } => (create, Some(container)),
    };
    let command_use =
        command.as_std().get_current_dir().map(use_lease).transpose()?;
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let (child, process_tree) = if container.is_some() {
        command.stdout(Stdio::null());
        termination::spawn_local(&mut command).context("Failed to launch Docker sandbox")?
    } else {
        termination::spawn(&mut command)?
    };
    let started_at = tokio::time::Instant::now();
    let snapshot = ShellProcessSnapshot {
        process_id: uuid::Uuid::new_v4().to_string(),
        state: ShellProcessState::Running,
        exit_code: None,
        output: String::new(),
        next_cursor: 0,
        truncated: false,
        dropped_bytes: 0,
    };
    let output = Arc::new(Mutex::new(OutputBuffer::default()));
    let changed = Arc::new(Notify::new());
    let cancel = CancellationToken::new();
    records.lock().insert(
        snapshot.process_id.clone(),
        Entry {
            scope: scope.clone(),
            snapshot: snapshot.clone(),
            started: Instant::now(),
            finished: None,
            output: output.clone(),
            changed: changed.clone(),
            cancel: cancel.clone(),
        },
    );
    let records = records.clone();
    let stopping = stopping.clone();
    let id = snapshot.process_id.clone();
    tasks.spawn(async move {
        let _worktree_use = (worktree_use, command_use);
        let deadline = || async {
            match timeout {
                Some(limit) => tokio::time::sleep_until(started_at + limit).await,
                None => std::future::pending::<()>().await,
            }
        };
        let interrupted = || async {
            tokio::select! {
                _ = stopping.cancelled() => ShellProcessState::Cancelled,
                _ = cancel.cancelled() => ShellProcessState::Cancelled,
                _ = deadline() => ShellProcessState::TimedOut,
            }
        };
        let mut result = wait_child(child, process_tree, &output, &changed, interrupted()).await;
        if let Some(container) = container {
            // Only start after create succeeds. A cancelled create cannot run user code.
            if result.0 == ShellProcessState::Exited && result.1.as_ref().is_ok_and(|s| s.success()) {
                result = tokio::select! {
                    biased;
                    reason = interrupted() => (reason, result.1),
                    next = async { container.start() } => match next {
                        Ok((child, tree)) => wait_child(child, tree, &output, &changed, interrupted()).await,
                        Err(error) => (ShellProcessState::Exited, Err(std::io::Error::other(error))),
                    },
                };
            } else if result.0 == ShellProcessState::Exited {
                result.1 = Err(std::io::Error::other("Failed to create Docker sandbox"));
            }
            if let Err(error) = container.remove().await {
                result.1 = Err(std::io::Error::other(format!("Docker sandbox cleanup failed: {error:#}")));
            }
        }
        let (state, status) = result;
        if let Err(error) = &status {
            output.lock().push(format!("\nShell process error: {error}").as_bytes());
        }
        let mut entries = records.lock();
        if let Some(entry) = entries.get_mut(&id) {
            entry.snapshot.state = state;
            entry.snapshot.exit_code = status.ok().and_then(|status| status.code());
            entry.finished = Some(Instant::now());
        }
        prune(&mut entries);
        changed.notify_waiters();
    });
    Ok(snapshot)
}

async fn wait_child(
    mut child: tokio::process::Child,
    tree: termination::ProcessTree,
    output: &Arc<Mutex<OutputBuffer>>,
    changed: &Arc<Notify>,
    interrupted: impl std::future::Future<Output = ShellProcessState>,
) -> (ShellProcessState, std::io::Result<std::process::ExitStatus>) {
    let stdout = tokio::spawn(drain(child.stdout.take(), output.clone(), changed.clone()));
    let stderr = tokio::spawn(drain(child.stderr.take(), output.clone(), changed.clone()));
    let result = tokio::select! {
        biased;
        status = child.wait() => (ShellProcessState::Exited, status),
        reason = interrupted => match child.try_wait() {
            Ok(Some(status)) => (ShellProcessState::Exited, Ok(status)),
            _ => (reason, tree.terminate(&mut child).await),
        },
    };
    drop(tree);
    let _ = stdout.await;
    let _ = stderr.await;
    result
}

fn snapshot_output(entry: &Entry, cursor: u64) -> anyhow::Result<ShellProcessSnapshot> {
    let read = entry.output.lock().read(cursor)?;
    let mut snapshot = entry.snapshot.clone();
    snapshot.output = read.output;
    snapshot.next_cursor = read.next_cursor;
    snapshot.truncated = read.truncated;
    snapshot.dropped_bytes = read.dropped_bytes;
    Ok(snapshot)
}

async fn drain(
    pipe: Option<impl tokio::io::AsyncRead + Unpin>,
    output: Arc<Mutex<OutputBuffer>>,
    changed: Arc<Notify>,
) {
    let Some(mut pipe) = pipe else { return };
    let mut decoder = OutputDecoder::default();
    let mut bytes = [0; 8192];
    loop {
        match pipe.read(&mut bytes).await {
            Ok(0) | Err(_) => {
                decoder.push(&[], true, &mut output.lock());
                changed.notify_waiters();
                break;
            }
            Ok(count) => {
                decoder.push(&bytes[..count], false, &mut output.lock());
                changed.notify_waiters();
            }
        }
    }
}


#[cfg(test)]
#[path = "output_tests.rs"]
mod output_tests;

/// Reap an existing session without initializing an unused process service.
pub fn cancel_session(tenant: &str, workspace: &Path, session: &str) -> anyhow::Result<()> {
    if let Some(Ok(host)) = HOST.get() {
        host.cancel_scope(&ShellProcessScope::new(
            tenant.to_string(),
            workspace,
            session.to_string(),
        )?)?;
    }
    Ok(())
}

/// Explicit application shutdown; static destructors are not an ownership boundary.
pub fn shutdown_shell_processes() -> anyhow::Result<()> {
    if let Some(Ok(host)) = HOST.get() {
        host.shutdown()?;
    }
    Ok(())
}
