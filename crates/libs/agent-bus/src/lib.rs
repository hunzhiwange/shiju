use agent_log as log;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy)]
pub struct Definition {
    pub r#type: &'static str,
}

pub mod event {
    use super::Definition;

    pub const INSTANCE_DISPOSED: Definition = Definition { r#type: "server.instance.disposed" };
}

type Subscription = Arc<dyn Fn(Value) + Send + Sync + 'static>;

type Unsubscribe = Arc<dyn Fn() + Send + Sync + 'static>;

#[derive(Default)]
struct BusState {
    subscriptions: HashMap<String, Vec<(u64, Subscription)>>,
}

static LOG: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("bus".to_string()));
        m
    }))
});

static SUB_ID: AtomicU64 = AtomicU64::new(1);

static STATE: LazyLock<Mutex<BusState>> = LazyLock::new(|| Mutex::new(BusState::default()));

#[derive(Debug, Clone, Serialize)]
pub struct GlobalEvent {
    pub directory: Option<String>,

    pub payload: Value,
}

type GlobalCallback = Arc<dyn Fn(GlobalEvent) + Send + Sync + 'static>;
type SharedGlobalCallback = Arc<dyn Fn(Arc<GlobalEvent>) + Send + Sync + 'static>;
type SerializedGlobalCallback = Arc<dyn Fn(Arc<str>) + Send + Sync + 'static>;

#[derive(Default)]
struct GlobalState {
    subscriptions: Vec<(u64, GlobalCallback)>,
    shared_subscriptions: Vec<(u64, SharedGlobalCallback)>,
    serialized_subscriptions: Vec<(u64, SerializedGlobalCallback)>,
}

#[derive(Serialize)]
struct WireGlobalEvent<'a> {
    directory: &'a str,
    payload: &'a Value,
}

static GLOBAL_STATE: LazyLock<Mutex<GlobalState>> =
    LazyLock::new(|| Mutex::new(GlobalState::default()));

#[cfg(test)]
mod tests;

pub fn define(r#type: &'static str) -> Definition {
    Definition { r#type }
}

pub fn publish<T: Serialize>(
    def: Definition,
    properties: T,
    directory: Option<String>,
) -> Result<(), serde_json::Error> {
    publish_value(def, serde_json::to_value(properties)?, directory);
    Ok(())
}

pub fn publish_value(def: Definition, properties: Value, directory: Option<String>) {
    let payload = json!({
        "type": def.r#type,
        "properties": properties
    });

    LOG.debug(
        "publishing",
        Some({
            let mut m = Map::new();
            m.insert("type".to_string(), Value::String(def.r#type.to_string()));
            m
        }),
    );

    let (typed, wildcard) = {
        let lock = STATE.lock().unwrap_or_else(|e| e.into_inner());

        let typed = lock
            .subscriptions
            .get(def.r#type)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|(_, f)| f)
            .collect::<Vec<_>>();

        let wildcard = lock
            .subscriptions
            .get("*")
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|(_, f)| f)
            .collect::<Vec<_>>();
        (typed, wildcard)
    };

    for sub in typed.into_iter().chain(wildcard) {
        sub(payload.clone());
    }

    emit_global(GlobalEvent { directory, payload });
}

pub fn subscribe(def: Definition, callback: impl Fn(Value) + Send + Sync + 'static) -> Unsubscribe {
    raw(def.r#type, callback)
}

pub fn subscribe_all(callback: impl Fn(Value) + Send + Sync + 'static) -> Unsubscribe {
    raw("*", callback)
}

pub fn once(def: Definition, callback: impl Fn(Value) -> bool + Send + Sync + 'static) {
    let slot: Arc<Mutex<Option<Unsubscribe>>> = Arc::new(Mutex::new(None));
    let slot2 = slot.clone();

    let unsub = subscribe(def, move |event| {
        if callback(event)
            && let Some(f) = slot2.lock().ok().and_then(|mut s| s.take())
        {
            f();
        }
    });

    if let Ok(mut s) = slot.lock() {
        *s = Some(unsub);
    }
}

fn raw(type_key: &str, callback: impl Fn(Value) + Send + Sync + 'static) -> Unsubscribe {
    LOG.info(
        "subscribing",
        Some({
            let mut m = Map::new();
            m.insert("type".to_string(), Value::String(type_key.to_string()));
            m
        }),
    );

    let id = SUB_ID.fetch_add(1, Ordering::Relaxed);

    let cb: Subscription = Arc::new(callback);

    {
        let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.subscriptions.entry(type_key.to_string()).or_default().push((id, cb));
    }

    let type_key = type_key.to_string();

    Arc::new(move || {
        LOG.info(
            "unsubscribing",
            Some({
                let mut m = Map::new();
                m.insert("type".to_string(), Value::String(type_key.clone()));
                m
            }),
        );

        let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(list) = lock.subscriptions.get_mut(&type_key) {
            list.retain(|(sub_id, _)| *sub_id != id);

            if list.is_empty() {
                lock.subscriptions.remove(&type_key);
            }
        }
    })
}

pub fn global_subscribe(callback: impl Fn(GlobalEvent) + Send + Sync + 'static) -> Unsubscribe {
    let id = SUB_ID.fetch_add(1, Ordering::Relaxed);

    let cb: GlobalCallback = Arc::new(callback);

    {
        let mut lock = GLOBAL_STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.subscriptions.push((id, cb));
    }

    Arc::new(move || {
        let mut lock = GLOBAL_STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.subscriptions.retain(|(sub_id, _)| *sub_id != id);
    })
}

pub fn global_subscribe_shared(
    callback: impl Fn(Arc<GlobalEvent>) + Send + Sync + 'static,
) -> Unsubscribe {
    let id = SUB_ID.fetch_add(1, Ordering::Relaxed);
    let cb: SharedGlobalCallback = Arc::new(callback);

    {
        let mut lock = GLOBAL_STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.shared_subscriptions.push((id, cb));
    }

    Arc::new(move || {
        let mut lock = GLOBAL_STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.shared_subscriptions.retain(|(sub_id, _)| *sub_id != id);
    })
}

pub fn global_subscribe_serialized(
    callback: impl Fn(Arc<str>) + Send + Sync + 'static,
) -> Unsubscribe {
    let id = SUB_ID.fetch_add(1, Ordering::Relaxed);
    let cb: SerializedGlobalCallback = Arc::new(callback);

    {
        let mut lock = GLOBAL_STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.serialized_subscriptions.push((id, cb));
    }

    Arc::new(move || {
        let mut lock = GLOBAL_STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.serialized_subscriptions.retain(|(sub_id, _)| *sub_id != id);
    })
}

fn emit_global(event: GlobalEvent) {
    let (legacy_subs, shared_subs, serialized_subs) = {
        let lock = GLOBAL_STATE.lock().unwrap_or_else(|e| e.into_inner());
        if lock.subscriptions.is_empty()
            && lock.shared_subscriptions.is_empty()
            && lock.serialized_subscriptions.is_empty()
        {
            return;
        }
        (
            lock.subscriptions.iter().map(|(_, f)| f.clone()).collect::<Vec<_>>(),
            lock.shared_subscriptions.iter().map(|(_, f)| f.clone()).collect::<Vec<_>>(),
            lock.serialized_subscriptions.iter().map(|(_, f)| f.clone()).collect::<Vec<_>>(),
        )
    };

    if !serialized_subs.is_empty() {
        let wire = WireGlobalEvent {
            directory: event.directory.as_deref().unwrap_or("global"),
            payload: &event.payload,
        };
        if let Ok(json) = serde_json::to_string(&wire) {
            let shared_json: Arc<str> = Arc::from(json);
            for f in serialized_subs {
                f(Arc::clone(&shared_json));
            }
        }
    }

    if !shared_subs.is_empty() {
        let shared_event = if legacy_subs.is_empty() {
            Arc::new(event)
        } else {
            let cloned = Arc::new(event.clone());
            let mut iter = legacy_subs.into_iter().peekable();
            let mut event = Some(event);
            while let Some(f) = iter.next() {
                if iter.peek().is_none() {
                    if let Some(ev) = event.take() {
                        f(ev);
                    }
                } else if let Some(ev) = event.as_ref() {
                    f(ev.clone());
                }
            }
            for f in shared_subs {
                f(Arc::clone(&cloned));
            }
            return;
        };
        for f in shared_subs {
            f(Arc::clone(&shared_event));
        }
        return;
    }

    let mut iter = legacy_subs.into_iter().peekable();
    let mut event = Some(event);
    while let Some(f) = iter.next() {
        if iter.peek().is_none() {
            if let Some(ev) = event.take() {
                f(ev);
            }
        } else if let Some(ev) = event.as_ref() {
            f(ev.clone());
        }
    }
}
