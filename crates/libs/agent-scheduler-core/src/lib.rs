use agent_log as log;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    let mut tags = Map::new();
    tags.insert("service".to_string(), Value::String("scheduler".to_string()));
    log::create(Some(tags))
});

pub type RunFuture = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'static>>;

pub type RunFn = Arc<dyn Fn() -> RunFuture + Send + Sync + 'static>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Instance(String),

    Global,
}

#[derive(Clone)]
pub struct Task {
    pub id: String,

    pub interval: Duration,

    pub run: RunFn,

    pub scope: Scope,
}

impl Task {
    pub fn new(id: impl Into<String>, interval: Duration, run: RunFn) -> Self {
        Self { id: id.into(), interval, run, scope: Scope::Instance(String::new()) }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct TaskHandle(tokio::task::JoinHandle<()>);

#[cfg(target_arch = "wasm32")]
pub struct TaskHandle;

impl TaskHandle {
    pub fn abort(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.0.abort();
    }
}

struct Entry {
    tasks: HashMap<String, Task>,

    timers: HashMap<String, TaskHandle>,
}

impl Entry {
    fn new() -> Self {
        Self { tasks: HashMap::new(), timers: HashMap::new() }
    }
}

static GLOBAL: LazyLock<Mutex<Entry>> = LazyLock::new(|| Mutex::new(Entry::new()));

static INSTANCES: LazyLock<Mutex<HashMap<String, Entry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(not(target_arch = "wasm32"))]
fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(8)
            .enable_all()
            .build()
            .unwrap_or_else(|_| tokio::runtime::Runtime::new().expect("create tokio runtime"))
    })
}

fn spawn(fut: impl Future<Output = ()> + Send + 'static) -> TaskHandle {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            return TaskHandle(handle.spawn(fut));
        }
        TaskHandle(runtime().spawn(fut))
    }
    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::spawn_local(fut);
        TaskHandle
    }
}

pub fn reset_instance(instance: &str) {
    let mut instances = INSTANCES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut entry) = instances.remove(instance) else {
        return;
    };
    for (_, handle) in entry.timers.drain() {
        handle.abort();
    }
    entry.tasks.clear();
}

pub fn register(task: Task) {
    match task.scope.clone() {
        Scope::Global => register_in_global(task),
        Scope::Instance(instance) => register_in_instance(&instance, task),
    }
}

fn register_in_global(task: Task) {
    let mut entry = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    if entry.timers.contains_key(&task.id) {
        return;
    }
    install(&mut entry, task);
}

fn register_in_instance(instance: &str, task: Task) {
    let mut instances = INSTANCES.lock().unwrap_or_else(|e| e.into_inner());
    let entry = instances.entry(instance.to_string()).or_insert_with(Entry::new);
    if let Some(existing) = entry.timers.remove(&task.id) {
        existing.abort();
    }
    install(entry, task);
}

fn install(entry: &mut Entry, task: Task) {
    entry.tasks.insert(task.id.clone(), task.clone());

    spawn(run_once(task.clone()));

    let id = task.id.clone();
    let interval = task.interval;
    let runner = task.run.clone();

    let handle = spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.tick().await;
        loop {
            ticker.tick().await;

            let id2 = id.clone();
            let runner2 = runner.clone();

            spawn(async move {
                run_inner(&id2, runner2).await;
            });
        }
    });

    entry.timers.insert(task.id, handle);
}

async fn run_once(task: Task) {
    run_inner(&task.id, task.run).await;
}

async fn run_inner(id: &str, run: RunFn) {
    LOGGER.info("run", Some(extra([("id", Value::String(id.to_string()))])));

    match (run)().await {
        Ok(()) => {
        }
        Err(error) => {
            LOGGER.error(
                "run failed",
                Some(extra([
                    ("id", Value::String(id.to_string())),
                    ("error", Value::String(error)),
                ])),
            );
        }
    }
}

fn extra<const N: usize>(pairs: [(&'static str, Value); N]) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    m
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
