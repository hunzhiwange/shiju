use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::Instant;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

#[derive(Debug, Clone, Serialize)]
pub struct ComponentHealth {
    pub status: String,

    pub updated_at: String,

    pub last_ok: Option<String>,

    pub last_error: Option<String>,

    pub restart_count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthSnapshot {
    pub pid: u32,

    pub updated_at: String,

    pub uptime_seconds: u64,

    pub components: BTreeMap<String, ComponentHealth>,
}

struct HealthRegistry {
    started_at: Instant,

    components: Mutex<BTreeMap<String, ComponentHealth>>,
}

static REGISTRY: OnceLock<HealthRegistry> = OnceLock::new();
static RUNTIME_BUILD_ID: OnceLock<String> = OnceLock::new();

pub fn initialize_runtime_build_id() -> Result<&'static str, String> {
    if let Some(build_id) = RUNTIME_BUILD_ID.get() {
        return Ok(build_id);
    }

    let build_id = build_identity::current_executable_build_id()
        .map_err(|error| format!("failed to calculate runtime build identity: {error}"))?;
    let _ = RUNTIME_BUILD_ID.set(build_id);
    RUNTIME_BUILD_ID
        .get()
        .map(String::as_str)
        .ok_or_else(|| "failed to store runtime build identity".to_string())
}

pub fn runtime_build_id() -> Option<&'static str> {
    RUNTIME_BUILD_ID.get().map(String::as_str)
}

fn registry() -> &'static HealthRegistry {
    REGISTRY.get_or_init(|| HealthRegistry {
        started_at: Instant::now(),
        components: Mutex::new(BTreeMap::new()),
    })
}

fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}

fn upsert_component<F>(component: &str, update: F)
where
    F: FnOnce(&mut ComponentHealth),
{
    let mut map = registry().components.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    let now = now_rfc3339();

    let entry = map.entry(component.to_string()).or_insert_with(|| ComponentHealth {
        status: "starting".into(),
        updated_at: now.clone(),
        last_ok: None,
        last_error: None,
        restart_count: 0,
    });

    update(entry);

    entry.updated_at = now;
}

pub fn mark_component_ok(component: &str) {
    upsert_component(component, |entry| {
        entry.status = "ok".into();
        entry.last_ok = Some(now_rfc3339());
        entry.last_error = None;
    });
}

pub fn mark_component_error(component: &str, error: impl ToString) {
    let err = error.to_string();
    upsert_component(component, move |entry| {
        entry.status = "error".into();
        entry.last_error = Some(err);
    });
}

pub fn bump_component_restart(component: &str) {
    upsert_component(component, |entry| {
        entry.restart_count = entry.restart_count.saturating_add(1);
    });
}

pub fn snapshot() -> HealthSnapshot {
    let components =
        registry().components.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();

    HealthSnapshot {
        pid: std::process::id(),
        updated_at: now_rfc3339(),
        uptime_seconds: registry().started_at.elapsed().as_secs(),
        components,
    }
}

pub fn snapshot_json() -> serde_json::Value {
    serde_json::to_value(snapshot()).unwrap_or_else(|_| {
        serde_json::json!({
            "status": "error",
            "message": "failed to serialize health snapshot"
        })
    })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
