use std::future::Future;
use tokio::task::JoinError;

#[cfg(not(target_arch = "wasm32"))]
pub struct TaskSet<T> {
    inner: tokio::task::JoinSet<T>,
}

#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + 'static> Default for TaskSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Send + 'static> TaskSet<T> {
    pub fn new() -> Self {
        Self { inner: tokio::task::JoinSet::new() }
    }

    pub fn spawn<F>(&mut self, task: F) -> tokio::task::AbortHandle
    where
        F: Future<Output = T> + Send + 'static,
    {
        self.inner.spawn(task)
    }

    pub async fn join_next(&mut self) -> Option<Result<T, JoinError>> {
        self.inner.join_next().await
    }

    pub fn try_join_next(&mut self) -> Option<Result<T, JoinError>> {
        self.inner.try_join_next()
    }
}

#[cfg(target_arch = "wasm32")]
pub struct TaskSet<T> {
    inner: futures_util::stream::FuturesUnordered<tokio::task::JoinHandle<T>>,
}

#[cfg(target_arch = "wasm32")]
impl<T: 'static> TaskSet<T> {
    pub fn new() -> Self {
        Self { inner: futures_util::stream::FuturesUnordered::new() }
    }

    pub fn spawn<F>(&mut self, task: F)
    where
        F: Future<Output = T> + 'static,
    {
        self.inner.push(tokio::task::spawn_local(task));
    }

    pub async fn join_next(&mut self) -> Option<Result<T, JoinError>> {
        use futures_util::StreamExt;

        if self.inner.is_empty() {
            return None;
        }

        self.inner.next().await
    }

    pub fn try_join_next(&mut self) -> Option<Result<T, JoinError>> {
        use futures_util::FutureExt;
        use futures_util::StreamExt;

        if self.inner.is_empty() {
            return None;
        }

        self.inner.next().now_or_never().flatten()
    }
}
