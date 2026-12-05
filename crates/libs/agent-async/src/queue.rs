//! 提供异步队列和有限并发工作执行辅助。
//! 队列通过通知机制唤醒消费者，避免空队列时忙等。

use std::collections::VecDeque;
use std::future::Future;
use std::sync::Arc;
use tokio::sync::{Mutex, Notify};

struct Inner<T> {
    queue: Mutex<VecDeque<T>>,
    notify: Notify,
}

/// 通过通知唤醒消费者的共享异步队列。
#[derive(Clone)]
pub struct AsyncQueue<T> {
    inner: Arc<Inner<T>>,
}

impl<T> Default for AsyncQueue<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> AsyncQueue<T> {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner { queue: Mutex::new(VecDeque::new()), notify: Notify::new() }),
        }
    }

    pub async fn push(&self, item: T) {
        let mut q = self.inner.queue.lock().await;
        q.push_back(item);
        drop(q);
        self.inner.notify.notify_one();
    }

    pub async fn next(&self) -> T {
        loop {
            let mut q = self.inner.queue.lock().await;
            if let Some(item) = q.pop_front() {
                return item;
            }
            self.inner.notify.notified().await;
        }
    }
}

/// 以指定并发数处理所有 items，并等待全部完成。
pub async fn work<T, F, Fut>(concurrency: usize, items: Vec<T>, f: F)
where
    T: Send + 'static,
    F: Fn(T) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    use futures_util::StreamExt;
    futures_util::stream::iter(items).for_each_concurrent(concurrency, f).await;
}
