use agent_context::context;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::Mutex;

type Vars = HashMap<String, String>;

fn snapshot() -> Vars {
    std::env::vars_os()
        .map(|(k, v)| (k.to_string_lossy().to_string(), v.to_string_lossy().to_string()))
        .collect()
}

static ENV_CONTEXT: LazyLock<context::Context<Mutex<Vars>>> =
    LazyLock::new(|| context::create("env"));
static DEFAULT: LazyLock<Mutex<Vars>> = LazyLock::new(|| Mutex::new(snapshot()));

fn with_env<R>(f: impl FnOnce(&Mutex<Vars>) -> R) -> R {
    if let Ok(v) = ENV_CONTEXT.use_value() {
        return f(&v);
    }
    f(&DEFAULT)
}

pub fn provide<R>(f: impl FnOnce() -> R) -> R {
    ENV_CONTEXT.provide(Mutex::new(snapshot()), f)
}

pub fn provide_with<R>(vars: Vars, f: impl FnOnce() -> R) -> R {
    ENV_CONTEXT.provide(Mutex::new(vars), f)
}

pub fn get(key: &str) -> Option<String> {
    with_env(|m| m.lock().ok().and_then(|env| env.get(key).cloned()))
}

pub fn all() -> Vars {
    with_env(|m| m.lock().ok().map(|env| env.clone()).unwrap_or_default())
}

pub fn set(key: impl Into<String>, value: impl Into<String>) {
    let key = key.into();
    let value = value.into();
    with_env(|m| {
        if let Ok(mut env) = m.lock() {
            env.insert(key, value);
        }
    });
}

pub fn remove(key: &str) {
    with_env(|m| {
        if let Ok(mut env) = m.lock() {
            env.remove(key);
        }
    });
}

#[cfg(test)]
mod tests;
