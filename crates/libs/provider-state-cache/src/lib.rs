use once_cell::sync::Lazy;
use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use tokio::sync::OnceCell;

type AnyArc = Arc<dyn Any + Send + Sync>;

struct Entry {
    cell: Arc<OnceCell<AnyArc>>,
}

struct GlobalState {
    records: HashMap<String, Entry>,
}

static STATE: Lazy<Mutex<GlobalState>> =
    Lazy::new(|| Mutex::new(GlobalState { records: HashMap::new() }));

pub async fn get_or_init<S, F, Fut>(key: &str, init: F) -> Arc<S>
where
    S: Send + Sync + 'static,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Arc<S>>,
{
    let cell = {
        let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.records
            .entry(key.to_string())
            .or_insert_with(|| Entry { cell: Arc::new(OnceCell::new()) })
            .cell
            .clone()
    };
    let any = cell.get_or_init(|| async { init().await as AnyArc }).await.clone();
    any.downcast::<S>().unwrap()
}

pub async fn invalidate(key: &str) {
    let _ = {
        let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.records.remove(key)
    };
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod cache_tests;
