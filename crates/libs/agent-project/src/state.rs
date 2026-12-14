use super::BoxFuture;
use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::sync::LazyLock;
use std::sync::{Arc, Mutex};
use tokio::sync::OnceCell;

type AnyArc = Arc<dyn Any + Send + Sync>;
type DisposeFn = Arc<dyn Fn(AnyArc) -> BoxFuture<()> + Send + Sync + 'static>;

struct Entry {
    cell: Arc<OnceCell<AnyArc>>,
    dispose: Option<DisposeFn>,
}

#[derive(Default)]
struct State {
    records: HashMap<String, HashMap<&'static str, Entry>>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

pub fn create<S, Root, Init, InitFut, Dispose, DisposeFut>(
    root: Root,
    name: &'static str,
    init: Init,
    dispose: Option<Dispose>,
) -> impl Fn() -> BoxFuture<Arc<S>> + Send + Sync + 'static
where
    S: Send + Sync + 'static,
    Root: Fn() -> String + Send + Sync + 'static,
    Init: Fn() -> InitFut + Send + Sync + 'static,
    InitFut: Future<Output = S> + Send + 'static,
    Dispose: Fn(Arc<S>) -> DisposeFut + Send + Sync + 'static,
    DisposeFut: Future<Output = ()> + Send + 'static,
{
    let root = Arc::new(root);
    let init = Arc::new(init);
    let dispose: Option<DisposeFn> = dispose.map(|d| {
        let d = Arc::new(d);
        let f: DisposeFn = Arc::new(move |v: AnyArc| {
            let d = d.clone();
            Box::pin(async move {
                if let Ok(v) = v.downcast::<S>() {
                    (d)(v).await;
                }
            })
        });
        f
    });

    move || {
        let root = root.clone();
        let init = init.clone();
        let dispose = dispose.clone();
        Box::pin(async move {
            let key = (root)();
            let cell = {
                let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
                let entry = lock.records.entry(key).or_default().entry(name).or_insert_with(|| {
                    Entry { cell: Arc::new(OnceCell::new()), dispose: dispose.clone() }
                });
                entry.cell.clone()
            };

            let any = cell
                .get_or_init(|| async move { Arc::new((init)().await) as AnyArc })
                .await
                .clone();

            any.downcast::<S>().unwrap()
        })
    }
}

pub async fn dispose(key: &str) {
    let entries = {
        let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.records.remove(key)
    };
    let Some(entries) = entries else {
        return;
    };

    let mut tasks: Vec<BoxFuture<()>> = Vec::new();
    for (_, entry) in entries {
        let Some(dispose) = entry.dispose else {
            continue;
        };
        if let Some(v) = entry.cell.get() {
            tasks.push((dispose)(v.clone()));
        }
    }

    for task in tasks {
        task.await;
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod state_tests;
