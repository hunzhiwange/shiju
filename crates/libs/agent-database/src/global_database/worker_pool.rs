use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::io;
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

const WORKER_THREAD_NAME: &str = "vibewindow-database";
const MAX_WORKERS: usize = 128;
#[cfg(any(test, feature = "test-support"))]
const MAX_IDLE_WORKERS: usize = 8;
#[cfg(not(any(test, feature = "test-support")))]
const MAX_IDLE_WORKERS: usize = 16;
const WORKER_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

static DATABASE_WORKER_POOL: LazyLock<DatabaseWorkerPool> = LazyLock::new(DatabaseWorkerPool::new);

enum WorkerJob {
    Owned(Box<dyn FnOnce() + Send + 'static>),
    Scoped { data: *mut (), run: fn(*mut ()) },
}

// SAFETY: `Owned` carries a `Send` closure. `Scoped` transfers exclusive access to
// a `Send` payload living on a caller thread that blocks until `run` signals completion.
unsafe impl Send for WorkerJob {}

impl WorkerJob {
    fn run(self) {
        match self {
            Self::Owned(job) => {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            }
            Self::Scoped { data, run } => {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || run(data)));
            }
        }
    }
}

struct PoolState {
    queue: VecDeque<WorkerJob>,
    idle_workers: usize,
    total_workers: usize,
}

struct DatabaseWorkerPool {
    state: Mutex<PoolState>,
    available: Condvar,
}

impl DatabaseWorkerPool {
    fn new() -> Self {
        Self {
            state: Mutex::new(PoolState {
                queue: VecDeque::new(),
                idle_workers: 0,
                total_workers: 0,
            }),
            available: Condvar::new(),
        }
    }

    fn submit(&'static self, job: WorkerJob) -> io::Result<()> {
        let mut state = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.idle_workers > state.queue.len() {
            state.queue.push_back(job);
            self.available.notify_one();
            return Ok(());
        }
        if state.total_workers < MAX_WORKERS {
            state.total_workers += 1;
            drop(state);
            return self.spawn_worker(job);
        }
        state.queue.push_back(job);
        self.available.notify_one();
        Ok(())
    }

    fn spawn_worker(&'static self, first_job: WorkerJob) -> io::Result<()> {
        let spawn_result = std::thread::Builder::new()
            .name(WORKER_THREAD_NAME.to_string())
            .spawn(move || self.worker_loop(first_job));
        if let Err(error) = spawn_result {
            let mut state = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            state.total_workers = state.total_workers.saturating_sub(1);
            return Err(error);
        }
        Ok(())
    }

    fn worker_loop(&'static self, first_job: WorkerJob) {
        struct PanicExitGuard {
            pool: &'static DatabaseWorkerPool,
            armed: bool,
        }
        impl Drop for PanicExitGuard {
            fn drop(&mut self) {
                if self.armed {
                    let mut state =
                        self.pool.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    state.total_workers = state.total_workers.saturating_sub(1);
                }
            }
        }

        let mut exit_guard = PanicExitGuard { pool: self, armed: true };
        let mut current_job = Some(first_job);

        loop {
            if let Some(job) = current_job.take() {
                job.run();
            }

            let mut state = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(job) = state.queue.pop_front() {
                current_job = Some(job);
                continue;
            }
            if state.idle_workers >= MAX_IDLE_WORKERS {
                state.total_workers = state.total_workers.saturating_sub(1);
                exit_guard.armed = false;
                return;
            }

            state.idle_workers += 1;
            let deadline = Instant::now() + WORKER_IDLE_TIMEOUT;
            loop {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    state.idle_workers -= 1;
                    if let Some(job) = state.queue.pop_front() {
                        current_job = Some(job);
                        break;
                    }
                    state.total_workers = state.total_workers.saturating_sub(1);
                    exit_guard.armed = false;
                    return;
                }

                let (guard, timeout_result) = self
                    .available
                    .wait_timeout(state, remaining)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                state = guard;

                if let Some(job) = state.queue.pop_front() {
                    state.idle_workers -= 1;
                    current_job = Some(job);
                    break;
                }
                if timeout_result.timed_out() {
                    state.idle_workers -= 1;
                    state.total_workers = state.total_workers.saturating_sub(1);
                    exit_guard.armed = false;
                    return;
                }
            }
        }
    }
}

pub(super) fn spawn_isolated(job: impl FnOnce() + Send + 'static) -> io::Result<()> {
    DATABASE_WORKER_POOL.submit(WorkerJob::Owned(Box::new(job)))
}

struct ScopedPayload<F, T> {
    operation: Option<F>,
    sender: Option<std::sync::mpsc::SyncSender<std::thread::Result<Result<T>>>>,
}

fn run_scoped_payload<F, T>(raw: *mut ())
where
    F: FnOnce() -> Result<T> + Send,
    T: Send,
{
    // SAFETY: `raw` points to an `UnsafeCell<ScopedPayload<F, T>>` on the caller's
    // stack frame, which remains blocked on `rx.recv()` until `sender` sends or drops.
    // Both fields are moved out before `operation` executes so `raw` is never touched again.
    let (operation, sender) = unsafe {
        let payload = &mut *(raw as *mut ScopedPayload<F, T>);
        (
            payload.operation.take().expect("scoped database operation must execute once"),
            payload.sender.take().expect("scoped database sender must exist"),
        )
    };
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation));
    let _ = sender.send(outcome);
}

pub(super) fn run_scoped<T, F>(operation: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send,
    T: Send,
{
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let slot = UnsafeCell::new(ScopedPayload { operation: Some(operation), sender: Some(sender) });
    let job = WorkerJob::Scoped { data: slot.get() as *mut (), run: run_scoped_payload::<F, T> };

    if let Err(error) = DATABASE_WORKER_POOL.submit(job) {
        return Err(error).context("spawn isolated synchronous database thread");
    }

    let result = match receiver.recv() {
        Ok(Ok(value)) => value,
        Ok(Err(_)) | Err(_) => {
            Err(anyhow::anyhow!("isolated synchronous database thread panicked"))
        }
    };
    drop(slot);
    result
}
