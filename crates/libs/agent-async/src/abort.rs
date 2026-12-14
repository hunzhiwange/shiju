use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

#[derive(Clone)]
pub struct AbortController {
    tx: watch::Sender<bool>,
}

#[derive(Clone)]
pub struct AbortSignal {
    rx: watch::Receiver<bool>,
}

impl AbortController {
    pub fn new() -> (Self, AbortSignal) {
        let (tx, rx) = watch::channel(false);
        (Self { tx }, AbortSignal { rx })
    }

    pub fn abort(&self) {
        let _ = self.tx.send(true);
    }

    pub fn signal(&self) -> AbortSignal {
        AbortSignal { rx: self.tx.subscribe() }
    }
}

impl AbortSignal {
    pub fn aborted(&self) -> bool {
        *self.rx.borrow()
    }

    pub async fn cancelled(&mut self) {
        if *self.rx.borrow() {
            return;
        }
        while self.rx.changed().await.is_ok() {
            if *self.rx.borrow() {
                break;
            }
        }
    }

    pub fn any(signals: impl IntoIterator<Item = AbortSignal>) -> AbortSignal {
        let (tx, rx) = watch::channel(false);
        let tx = Arc::new(tx);

        for mut signal in signals {
            let tx = tx.clone();
            let future = async move {
                signal.cancelled().await;
                let _ = tx.send(true);
            };

            #[cfg(not(target_arch = "wasm32"))]
            tokio::spawn(future);

            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(future);
        }
        AbortSignal { rx }
    }
}

pub struct AbortAfter {
    pub controller: AbortController,
    pub signal: AbortSignal,
    #[cfg(not(target_arch = "wasm32"))]
    handle: Option<tokio::task::JoinHandle<()>>,
    #[cfg(target_arch = "wasm32")]
    cancelled: Arc<std::sync::atomic::AtomicBool>,
}

impl AbortAfter {
    pub fn clear_timeout(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }

        #[cfg(target_arch = "wasm32")]
        self.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn abort_after(ms: u64) -> AbortAfter {
    let (controller, signal) = AbortController::new();
    let controller_for_task = controller.clone();

    #[cfg(not(target_arch = "wasm32"))]
    {
        let handle = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            controller_for_task.abort();
        });
        AbortAfter { controller, signal, handle: Some(handle) }
    }

    #[cfg(target_arch = "wasm32")]
    {
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancelled_clone = cancelled.clone();
        wasm_bindgen_futures::spawn_local(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            if !cancelled_clone.load(std::sync::atomic::Ordering::Relaxed) {
                controller_for_task.abort();
            }
        });
        AbortAfter { controller, signal, cancelled }
    }
}

pub struct AbortAfterAny {
    pub signal: AbortSignal,
    timeout: AbortAfter,
}

impl AbortAfterAny {
    pub fn clear_timeout(&mut self) {
        self.timeout.clear_timeout();
    }
}

pub fn abort_after_any(ms: u64, signals: impl IntoIterator<Item = AbortSignal>) -> AbortAfterAny {
    let timeout = abort_after(ms);
    let signal = AbortSignal::any(std::iter::once(timeout.signal.clone()).chain(signals));
    AbortAfterAny { signal, timeout }
}
