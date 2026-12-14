mod global;
mod misc;
mod agent_copy;
mod integrations;

fn global_async_env_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    &LOCK
}
