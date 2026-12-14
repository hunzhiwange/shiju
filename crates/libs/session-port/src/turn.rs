use std::sync::{Arc, mpsc};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio_util::sync::CancellationToken;
use crate::{PromptEvent, PromptTermination};

pub trait PromptCleanup: std::fmt::Debug + Send + Sync {
    fn reap(&self, cutoff: Option<std::time::Instant>) -> anyhow::Result<()>;
}

#[derive(Debug, Clone)]
pub struct PromptCancelHandle {
    explicit: Arc<AtomicBool>,
    shell_cutoff: Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    cleanup: Arc<dyn PromptCleanup>,
    token: CancellationToken,
    terminal: Arc<AtomicBool>,
    events: mpsc::Sender<PromptEvent>,
}

impl PromptCancelHandle {
    pub fn new(
        token: CancellationToken,
        terminal: Arc<AtomicBool>,
        events: mpsc::Sender<PromptEvent>,
        cleanup: Arc<dyn PromptCleanup>,
    ) -> Self {
        Self {
            explicit: Arc::new(AtomicBool::new(false)),
            shell_cutoff: Arc::new(std::sync::Mutex::new(None)),
            token,
            terminal,
            events,
            cleanup,
        }
    }

    pub fn cancellation_token(&self) -> CancellationToken {
        self.token.clone()
    }

    pub fn is_explicit(&self) -> bool {
        self.explicit.load(Ordering::Acquire)
    }

    pub fn cancel(&self) -> bool {
        self.explicit.store(true, Ordering::Release);
        self.token.cancel();
        let cleanup = self.reap_shell_processes();
        if self.terminal.swap(true, Ordering::AcqRel) {
            return false;
        }
        let termination = match cleanup {
            Ok(()) => PromptTermination::Cancelled,
            Err(error) => PromptTermination::Failed(error.to_string()),
        };
        let _ = self.events.send(PromptEvent::Terminated(termination));
        true
    }

    pub fn interrupt(&self) {
        self.token.cancel();
    }

    pub fn finish_shell_range(&self) {
        self.shell_cutoff
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_or_insert_with(std::time::Instant::now);
    }

    pub fn reap_shell_processes(&self) -> anyhow::Result<()> {
        let cutoff =
            *self.shell_cutoff.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.cleanup.reap(cutoff)?;
        Ok(())
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
}

#[derive(Debug)]
pub struct PromptTurn {
    pub events: mpsc::Receiver<PromptEvent>,
    pub cancel: PromptCancelHandle,
    pub worker: std::thread::JoinHandle<Result<(), String>>,
}
