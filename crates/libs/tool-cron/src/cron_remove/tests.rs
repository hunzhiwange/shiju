use crate::*;
use agent_security::SecurityPolicy;
use std::sync::Arc;
use tool_types::Tool;
use agent_config::runtime::Config;
use agent_cron::{add_job, list_jobs};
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
async fn tool_metadata_declares_cron_remove_contract() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let tool = CronRemoveTool::new(cfg.clone(), test_security(&cfg));

    assert_eq!(tool.name(), "cron_remove");
    assert_eq!(tool.description(), "Remove a scheduled task by ID");
    assert_eq!(
        tool.parameters_schema(),
        json!({
            "type": "object",
            "properties": {
                "job_id": { "type": "string" }
            },
            "required": ["job_id"]
        })
    );
}

#[tokio::test]
async fn removes_existing_job() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let job = add_job(&cfg, "*/5 * * * *", "echo ok").unwrap();
    let tool = CronRemoveTool::new(cfg.clone(), test_security(&cfg));

    let result = tool.execute(json!({"job_id": job.id})).await.unwrap();
    assert!(result.success);
    assert!(list_jobs(&cfg).unwrap().is_empty());
}

#[tokio::test]
async fn errors_when_job_id_missing() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let tool = CronRemoveTool::new(cfg.clone(), test_security(&cfg));

    let result = tool.execute(json!({})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap_or_default().contains("Missing 'job_id'"));
}

#[tokio::test]
async fn blocks_remove_in_read_only_mode() {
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
    let tool = CronRemoveTool::new(cfg.clone(), test_security(&cfg));

    let result = tool.execute(json!({"job_id": job.id})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap_or_default().contains("read-only"));
}

#[tokio::test]
async fn disabled_cron_rejects_remove_before_mutation() {
    let tmp = TempDir::new().unwrap();
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.cron.enabled = false;
    tokio::fs::create_dir_all(&config.workspace_dir).await.unwrap();
    let cfg = Arc::new(config);
    let tool = CronRemoveTool::new(cfg.clone(), test_security(&cfg));

    let result = tool.execute(json!({"job_id": "job-1"})).await.unwrap();

    assert!(!result.success);
    assert_eq!(result.error.as_deref(), Some("cron is disabled by config (cron.enabled=false)"));
}
