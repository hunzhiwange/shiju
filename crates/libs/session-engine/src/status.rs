use agent_bus as bus;
use agent_project::instance;
use serde_json::json;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::Mutex;
use vw_api_transport::TenantScope;
use session_store::ui_store::current_tenant_scope;

pub mod event {
    use agent_bus as bus;

    pub const STATUS: bus::Definition = bus::Definition { r#type: "session.status" };

    pub const IDLE: bus::Definition = bus::Definition { r#type: "session.idle" };
}

pub use session_port::SessionStatus as Info;

static STATE: LazyLock<Mutex<HashMap<(TenantScope, String), Info>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn instance_directory_opt() -> Option<String> {
    let d = instance::directory();
    if d.is_empty() { None } else { Some(d) }
}

pub fn get(session_id: &str) -> Info {
    STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&(current_tenant_scope(), session_id.to_owned()))
        .cloned()
        .unwrap_or(Info::Idle)
}

pub fn list() -> HashMap<String, Info> {
    let tenant = current_tenant_scope();
    STATE.lock().unwrap_or_else(|e| e.into_inner()).iter()
        .filter(|((scope, _), _)| scope == &tenant)
        .map(|((_, id), status)| (id.clone(), status.clone()))
        .collect()
}

pub fn cleanup_snapshot() -> Result<HashMap<String, Info>, &'static str> {
    STATE.lock().map(|state| {
        state.iter().map(|((_, id), status)| (id.clone(), status.clone())).collect()
    }).map_err(|_| "Session runtime state is unavailable")
}

pub fn set(session_id: &str, status: Info) {
    let key = (current_tenant_scope(), session_id.to_owned());
    let _ = bus::publish(
        event::STATUS,
        json!({ "sessionID": session_id, "status": status }),
        instance_directory_opt(),
    );

    if matches!(status, Info::Idle) {
        let _ =
            bus::publish(event::IDLE, json!({ "sessionID": session_id }), instance_directory_opt());
        STATE.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
        return;
    }

    STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, status);
}
#[cfg(test)]
#[path = "status_tests.rs"]
mod status_tests;
