use super::{
    CHANNEL_STALE_SECONDS, DAEMON_STALE_SECONDS, DiagItem, SCHEDULER_STALE_SECONDS,
    utils::parse_rfc3339,
};
use agent_config::runtime::Config;
use chrono::{DateTime, Utc};

pub(super) fn check_daemon_state(config: &Config, items: &mut Vec<DiagItem>) {
    let cat = "daemon";
    let state_file = agent_daemon::state_file_path(config);

    if !state_file.exists() {
        items.push(DiagItem::error(
            cat,
            format!("state file not found: {} — is the daemon running?", state_file.display()),
        ));
        return;
    }

    let raw = match std::fs::read_to_string(&state_file) {
        Ok(raw) => raw,
        Err(err) => {
            items.push(DiagItem::error(cat, format!("cannot read state file: {err}")));
            return;
        }
    };

    let snapshot: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(snapshot) => snapshot,
        Err(err) => {
            items.push(DiagItem::error(cat, format!("invalid state JSON: {err}")));
            return;
        }
    };

    let updated_at = snapshot.get("updated_at").and_then(serde_json::Value::as_str).unwrap_or("");
    if let Ok(timestamp) = DateTime::parse_from_rfc3339(updated_at) {
        let age = Utc::now().signed_duration_since(timestamp.with_timezone(&Utc)).num_seconds();
        if age <= DAEMON_STALE_SECONDS {
            items.push(DiagItem::ok(cat, format!("heartbeat fresh ({age}s ago)")));
        } else {
            items.push(DiagItem::error(cat, format!("heartbeat stale ({age}s ago)")));
        }
    } else {
        items.push(DiagItem::error(cat, format!("invalid daemon timestamp: {updated_at}")));
    }

    if let Some(components) = snapshot.get("components").and_then(serde_json::Value::as_object) {
        if let Some(scheduler) = components.get("scheduler") {
            let scheduler_ok = scheduler
                .get("status")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|status| status == "ok");
            let scheduler_age = scheduler
                .get("last_ok")
                .and_then(serde_json::Value::as_str)
                .and_then(parse_rfc3339)
                .map_or(i64::MAX, |dt| Utc::now().signed_duration_since(dt).num_seconds());

            if scheduler_ok && scheduler_age <= SCHEDULER_STALE_SECONDS {
                items.push(DiagItem::ok(
                    cat,
                    format!("scheduler healthy (last ok {scheduler_age}s ago)"),
                ));
            } else {
                items.push(DiagItem::error(
                    cat,
                    format!("scheduler unhealthy (ok={scheduler_ok}, age={scheduler_age}s)"),
                ));
            }
        } else {
            items.push(DiagItem::warn(cat, "scheduler component not tracked yet"));
        }

        let mut channel_count = 0u32;
        let mut stale = 0u32;
        for (name, component) in components {
            if !name.starts_with("channel:") {
                continue;
            }

            channel_count += 1;
            let status_ok = component
                .get("status")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|status| status == "ok");
            let age = component
                .get("last_ok")
                .and_then(serde_json::Value::as_str)
                .and_then(parse_rfc3339)
                .map_or(i64::MAX, |dt| Utc::now().signed_duration_since(dt).num_seconds());

            if status_ok && age <= CHANNEL_STALE_SECONDS {
                items.push(DiagItem::ok(cat, format!("{name} fresh ({age}s ago)")));
            } else {
                stale += 1;
                items.push(DiagItem::error(
                    cat,
                    format!("{name} stale (ok={status_ok}, age={age}s)"),
                ));
            }
        }

        if channel_count == 0 {
            items.push(DiagItem::warn(cat, "no channel components tracked yet"));
        } else if stale > 0 {
            items.push(DiagItem::warn(cat, format!("{channel_count} channels, {stale} stale")));
        }
    }
}
