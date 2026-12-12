use crate::*;
use agent_security::SecurityPolicy;
use std::sync::Arc;
use tool_types::Tool;
use agent_config::runtime::Config;
use agent_cron::{add_job, get_job};
use agent_security::AutonomyLevel;
use serde_json::json;
use tempfile::TempDir;

async fn test_config(tmp: &TempDir) -> Arc<Config> {
    let config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    tokio::fs::create_dir_all(&config.workspace_dir).await.unwrap();
    Arc::new(config)
}

fn test_security(cfg: &Config) -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy::from_config(&cfg.autonomy, &cfg.workspace_dir))
}

#[tokio::test]
async fn updates_enabled_flag() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let job = add_job(&cfg, "*/5 * * * *", "echo ok").unwrap();
    let tool = CronUpdateTool::new(cfg.clone(), test_security(&cfg));

    let result = tool
        .execute(json!({
            "job_id": job.id,
            "patch": { "enabled": false }
        }))
        .await
        .unwrap();

    assert!(result.success, "{:?}", result.error);
    assert!(result.output.contains("\"enabled\": false"));
}

#[tokio::test]
async fn blocks_disallowed_command_updates() {
    let tmp = TempDir::new().unwrap();
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.autonomy.allowed_commands = vec!["echo".into()];
    tokio::fs::create_dir_all(&config.workspace_dir).await.unwrap();
    let cfg = Arc::new(config);
    let job = add_job(&cfg, "*/5 * * * *", "echo ok").unwrap();
    let tool = CronUpdateTool::new(cfg.clone(), test_security(&cfg));

    let result = tool
        .execute(json!({
            "job_id": job.id,
            "patch": { "command": "curl https://example.com" }
        }))
        .await
        .unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap_or_default().contains("not allowed"));
}

#[tokio::test]
async fn blocks_mutation_in_read_only_mode() {
    let tmp = TempDir::new().unwrap();
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.autonomy.level = AutonomyLevel::ReadOnly;
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let cfg = Arc::new(config);
    let job = add_job(&cfg, "*/5 * * * *", "echo ok").unwrap();
    let tool = CronUpdateTool::new(cfg.clone(), test_security(&cfg));

    let result = tool
        .execute(json!({
            "job_id": job.id,
            "patch": { "enabled": false }
        }))
        .await
        .unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap_or_default().contains("read-only"));
}

#[tokio::test]
async fn medium_risk_shell_update_requires_approval() {
    let tmp = TempDir::new().unwrap();
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.autonomy.level = AutonomyLevel::Supervised;
    config.autonomy.require_approval_for_medium_risk = true;
    config.autonomy.allowed_commands = vec!["echo".into(), "touch".into()];
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let cfg = Arc::new(config);
    let job = add_job(&cfg, "*/5 * * * *", "echo ok").unwrap();
    let tool = CronUpdateTool::new(cfg.clone(), test_security(&cfg));

    let denied = tool
        .execute(json!({
            "job_id": job.id,
            "patch": { "command": "touch cron-update-approval-test" }
        }))
        .await
        .unwrap();
    assert!(!denied.success);
    assert!(denied.error.unwrap_or_default().contains("explicit approval"));

    let approved = tool
        .execute(json!({
            "job_id": job.id,
            "patch": { "command": "touch cron-update-approval-test" },
            "approved": true
        }))
        .await
        .unwrap();
    assert!(approved.success, "{:?}", approved.error);
}

#[tokio::test]
async fn disabled_cron_rejects_update_before_parsing_patch() {
    let tmp = TempDir::new().unwrap();
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.cron.enabled = false;
    tokio::fs::create_dir_all(&config.workspace_dir).await.unwrap();
    let cfg = Arc::new(config);
    let tool = CronUpdateTool::new(cfg.clone(), test_security(&cfg));

    let result = tool.execute(json!({"job_id": "job-1"})).await.unwrap();

    assert!(!result.success);
    assert_eq!(result.error.as_deref(), Some("cron is disabled by config (cron.enabled=false)"));
}

#[tokio::test]
async fn wb_schedule_tool_updates_timezone_and_clears_window() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let job = add_job(&cfg, "0 9 * * *", "echo ok").unwrap();
    let tool = CronUpdateTool::new(cfg.clone(), test_security(&cfg));
    let result = tool.execute(json!({"job_id":job.id,"patch":{"starts_at":"2096-01-01T00:00:00Z","ends_at":"2097-01-01T00:00:00Z","schedule":{"kind":"cron","expr":"0 9 * * MON,WED,FRI","tz":"Asia/Shanghai"}}})).await.unwrap();
    assert!(result.success, "{:?}", result.error);
    assert_eq!(get_job(&cfg, &job.id).unwrap().next_run.to_rfc3339(), "2096-01-02T01:00:00+00:00");
    let result =
        tool.execute(json!({"job_id":job.id,"patch":{"name":"retained window"}})).await.unwrap();
    assert!(result.success, "{:?}", result.error);
    assert!(get_job(&cfg, &job.id).unwrap().starts_at.is_some());
    let result = tool
        .execute(json!({"job_id":job.id,"patch":{"starts_at":null,"ends_at":null}}))
        .await
        .unwrap();
    assert!(result.success, "{:?}", result.error);
    let saved = get_job(&cfg, &job.id).unwrap();
    assert!(saved.starts_at.is_none());
    assert!(saved.ends_at.is_none());
    assert_eq!(serde_json::to_value(saved.schedule).unwrap()["tz"], "Asia/Shanghai");
}

#[tokio::test]
async fn wb_schedule_tool_rejects_calendar_update_in_read_only_mode() {
    let tmp = TempDir::new().unwrap();
    let mut cfg = (*test_config(&tmp).await).clone();
    cfg.autonomy.level = AutonomyLevel::ReadOnly;
    let cfg = Arc::new(cfg);
    let job = add_job(&cfg, "0 9 * * *", "echo ok").unwrap();
    let tool = CronUpdateTool::new(cfg.clone(), test_security(&cfg));
    let result = tool
        .execute(json!({"job_id":job.id,"patch":{"starts_at":"2096-01-01T00:00:00Z"}}))
        .await
        .unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("read-only"));
    assert!(get_job(&cfg, &job.id).unwrap().starts_at.is_none());
}
