use super::BoxFuture;
use super::{Error, Info};
use agent_bus as bus;
use agent_bus::event as bus_event;
use crate as project;
use crate::state;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::LazyLock;
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
pub struct Context {
    pub directory: String,
    pub worktree: String,
    pub project: Info,
}

tokio::task_local! {
    static CONTEXT: Context;
}

static CACHE: LazyLock<Mutex<HashMap<String, Arc<Context>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub async fn provide<R>(
    directory: impl AsRef<Path>,
    init: Option<Box<dyn FnOnce() -> BoxFuture<()> + Send + 'static>>,
    f: impl FnOnce() -> BoxFuture<R> + Send + 'static,
) -> Result<R, Error> {
    let directory = directory.as_ref().to_path_buf();
    let key = directory.to_string_lossy().to_string();

    let existing = { CACHE.lock().await.get(&key).cloned() };
    let ctx = if let Some(ctx) = existing {
        ctx
    } else {
        let tenant = project::default_tenant_scope();
        let (project, sandbox) = project::from_directory(&tenant, &directory).await?;
        let ctx = Arc::new(Context { directory: key.clone(), worktree: sandbox, project });
        if let Some(init) = init {
            let ctx2 = ctx.clone();
            CONTEXT
                .scope((*ctx2).clone(), async move {
                    (init)().await;
                })
                .await;
        }
        CACHE.lock().await.insert(key.clone(), ctx.clone());
        ctx
    };

    Ok(CONTEXT.scope((*ctx).clone(), async move { f().await }).await)
}

pub async fn provide_context<R>(
    context: Context,
    future: impl std::future::Future<Output = R>,
) -> R {
    CONTEXT.scope(context, future).await
}

pub fn provide_context_sync<R>(context: Context, operation: impl FnOnce() -> R) -> R {
    CONTEXT.sync_scope(context, operation)
}

pub fn directory() -> String {
    CONTEXT.try_with(|c| c.directory.clone()).unwrap_or_default()
}

pub fn worktree() -> String {
    CONTEXT.try_with(|c| c.worktree.clone()).unwrap_or_default()
}

pub fn project() -> Option<Info> {
    CONTEXT.try_with(|c| c.project.clone()).ok()
}

pub fn contains_path(filepath: impl AsRef<Path>) -> bool {
    let filepath = filepath.as_ref();
    let dir = PathBuf::from(directory());
    if dir.as_os_str().is_empty() {
        return false;
    }
    if filepath.starts_with(&dir) {
        return true;
    }
    let wt = PathBuf::from(worktree());
    if wt.as_os_str() == "/" {
        return false;
    }
    filepath.starts_with(&wt)
}

pub fn state<S, Init, InitFut, Dispose, DisposeFut>(
    name: &'static str,
    init: Init,
    dispose: Option<Dispose>,
) -> impl Fn() -> BoxFuture<Arc<S>> + Send + Sync + 'static
where
    S: Send + Sync + 'static,
    Init: Fn() -> InitFut + Send + Sync + 'static,
    InitFut: std::future::Future<Output = S> + Send + 'static,
    Dispose: Fn(Arc<S>) -> DisposeFut + Send + Sync + 'static,
    DisposeFut: std::future::Future<Output = ()> + Send + 'static,
{
    state::create(directory, name, init, dispose)
}

pub async fn dispose() {
    let dir = directory();
    if dir.is_empty() {
        return;
    }
    state::dispose(&dir).await;
    CACHE.lock().await.remove(&dir);
    let _ = bus::publish(
        bus_event::INSTANCE_DISPOSED,
        serde_json::json!({ "directory": dir }),
        Some(dir),
    );
}

pub async fn dispose_all() {
    let keys = { CACHE.lock().await.keys().cloned().collect::<Vec<_>>() };
    for key in keys {
        let ctx = { CACHE.lock().await.get(&key).cloned() };
        let Some(ctx) = ctx else {
            continue;
        };
        let _ = CONTEXT
            .scope((*ctx).clone(), async move {
                let _ = dispose().await;
            })
            .await;
    }
}

#[cfg(test)]
#[path = "instance_tests.rs"]
mod instance_tests;
