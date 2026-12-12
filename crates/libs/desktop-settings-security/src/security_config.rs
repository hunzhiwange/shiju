use crate::security_state::SecuritySettingsState;
use config_security::SecurityConfig;

pub fn apply_security_settings_to_config(security: &mut SecurityConfig, s: &SecuritySettingsState) {
    let bash = s.bash.clone();
    let resources_max_memory_mb = s.resources_max_memory_mb.clamp(32, 65_536);
    let resources_max_cpu_time_seconds = s.resources_max_cpu_time_seconds.clamp(1, 86_400);
    let resources_max_subprocesses = s.resources_max_subprocesses.clamp(1, 10_000);
    let resources_memory_monitoring = s.resources_memory_monitoring;
    let audit_enabled = s.audit_enabled;
    let audit_max_size_mb = s.audit_max_size_mb.clamp(1, 10_000);
    let audit_sign_events = s.audit_sign_events;
    let syscall_anomaly_enabled = s.syscall_anomaly_enabled;
    let syscall_anomaly_strict_mode = s.syscall_anomaly_strict_mode;
    let syscall_anomaly_alert_on_unknown_syscall = s.syscall_anomaly_alert_on_unknown_syscall;
    let syscall_anomaly_max_denied_events_per_minute =
        s.syscall_anomaly_max_denied_events_per_minute.clamp(1, 10_000);
    let syscall_anomaly_max_total_events_per_minute =
        s.syscall_anomaly_max_total_events_per_minute.clamp(1, 100_000);
    let syscall_anomaly_max_alerts_per_minute =
        s.syscall_anomaly_max_alerts_per_minute.clamp(1, 10_000);
    let syscall_anomaly_alert_cooldown_secs = s.syscall_anomaly_alert_cooldown_secs.clamp(1, 3600);
    let syscall_anomaly_baseline_syscalls = s.syscall_anomaly_baseline_syscalls.clone();

    let audit_log_path = s.audit_log_path.trim().to_string();
    let syscall_anomaly_log_path = s.syscall_anomaly_log_path.trim().to_string();

    security.bash = bash;

    security.sandbox.docker = s.docker.clone();
    if security.sandbox.docker.image.trim().is_empty() {
        security.sandbox.docker.image = config_security::DockerSandboxConfig::default().image;
    }
    security.sandbox.enabled = s.sandbox_enabled;

    security.resources.max_memory_mb = resources_max_memory_mb;
    security.resources.max_cpu_time_seconds = resources_max_cpu_time_seconds;
    security.resources.max_subprocesses = resources_max_subprocesses;
    security.resources.memory_monitoring = resources_memory_monitoring;

    security.audit.enabled = audit_enabled;
    security.audit.log_path =
        if audit_log_path.is_empty() { "audit.log".to_string() } else { audit_log_path };
    security.audit.max_size_mb = audit_max_size_mb;
    security.audit.sign_events = audit_sign_events;

    security.syscall_anomaly.enabled = syscall_anomaly_enabled;
    security.syscall_anomaly.strict_mode = syscall_anomaly_strict_mode;
    security.syscall_anomaly.alert_on_unknown_syscall = syscall_anomaly_alert_on_unknown_syscall;

    security.syscall_anomaly.max_denied_events_per_minute =
        syscall_anomaly_max_denied_events_per_minute;
    security.syscall_anomaly.max_total_events_per_minute =
        syscall_anomaly_max_total_events_per_minute;
    security.syscall_anomaly.max_alerts_per_minute = syscall_anomaly_max_alerts_per_minute;
    security.syscall_anomaly.alert_cooldown_secs = syscall_anomaly_alert_cooldown_secs;

    security.syscall_anomaly.log_path = if syscall_anomaly_log_path.is_empty() {
        "syscall-anomalies.log".to_string()
    } else {
        syscall_anomaly_log_path
    };
    security.syscall_anomaly.baseline_syscalls = syscall_anomaly_baseline_syscalls;
}
