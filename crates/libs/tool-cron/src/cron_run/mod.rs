use agent_config::runtime::Config;
use agent_cron::{self as cron, JobType};
use agent_security::SecurityPolicy;
use async_trait::async_trait;
use chrono::Utc;
use serde_json::json;
use std::sync::Arc;
use tool_types::{Tool, ToolResult};

#[cfg(not(target_arch = "wasm32"))]
pub type JobExecutionFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = (bool, String)> + Send + 'a>>;
#[cfg(target_arch = "wasm32")]
pub type JobExecutionFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = (bool, String)> + 'a>>;
pub type ExecuteJobNow = for<'a> fn(&'a Config, &'a cron::CronJob) -> JobExecutionFuture<'a>;

pub struct CronRunTool {
    config: Arc<Config>,
    security: Arc<SecurityPolicy>,
    execute_job: ExecuteJobNow,
}

impl CronRunTool {
    pub fn new(
        config: Arc<Config>,
        security: Arc<SecurityPolicy>,
        execute_job: ExecuteJobNow,
    ) -> Self {
        Self { config, security, execute_job }
    }

    fn authorized_job(
        &self,
        job_id: &str,
        full_access_allowed: bool,
    ) -> Result<cron::CronJob, String> {
        if !self.config.cron.enabled {
            return Err("cron is disabled by config (cron.enabled=false)".into());
        }
        if !self.security.can_act() {
            return Err("Security policy: read-only mode, cannot perform 'cron_run'".into());
        }
        let job = cron::get_job(&self.config, job_id).map_err(|error| error.to_string())?;
        if job.full_access && !full_access_allowed {
            return Err("A scheduled task cannot exceed the session's access level".into());
        }
        if matches!(job.job_type, JobType::Shell) {
            self.security.validate_command_execution(&job.command, false)?;
        }
        Ok(job)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn prepare_background_run(
        self,
        job_id: &str,
    ) -> Result<impl std::future::Future<Output = ()> + Send + 'static + use<>, String> {
        let job = self.authorized_job(job_id, true)?;
        let (started_at, active) = self.start_run(&job)?;
        Ok(async move {
            let _active = active;
            self.run_job(&job, started_at).await;
        })
    }

    fn start_run(
        &self,
        job: &cron::CronJob,
    ) -> Result<(chrono::DateTime<Utc>, cron::active_runs::ActiveRunGuard), String> {
        let started_at = Utc::now();
        if let Some(error) = job.window_error(started_at) {
            return Err(error.into());
        }
        let active = cron::active_runs::register_if_idle(&self.config, job, started_at)
            .ok_or_else(|| "This scheduled task is already running".to_string())?;
        Ok((started_at, active))
    }

    async fn run_job(
        &self,
        job: &cron::CronJob,
        started_at: chrono::DateTime<Utc>,
    ) -> (bool, String, i64) {
        let (success, output) = (self.execute_job)(&self.config, job).await;
        let finished_at = Utc::now();
        let duration_ms = (finished_at - started_at).num_milliseconds();
        let status = if success { "ok" } else { "error" };
        let _ = cron::record_run(
            &self.config,
            &job.id,
            started_at,
            finished_at,
            status,
            Some(&output),
            duration_ms,
        );
        let _ = cron::record_last_run(&self.config, &job.id, finished_at, success, &output);
        (success, output, duration_ms)
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for CronRunTool {
    fn name(&self) -> &str {
        "cron_run"
    }

    fn description(&self) -> &str {
        "Run a scheduled task immediately within its execution window and record the result without advancing the next planned run"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "job_id": { "type": "string" }
            },
            "required": ["job_id"]
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let Some(job_id) = args
            .get("job_id")
            .and_then(serde_json::Value::as_str)
            .filter(|id| !id.trim().is_empty())
        else {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some(
                    if self.config.cron.enabled {
                        "Missing 'job_id' parameter"
                    } else {
                        "cron is disabled by config (cron.enabled=false)"
                    }
                    .into(),
                ),
            });
        };
        let full_access_allowed =
            self.security.autonomy == agent_security::AutonomyLevel::Full
                && !self.security.workspace_only;
        let job = match self.authorized_job(job_id, full_access_allowed) {
            Ok(job) => job,
            Err(error) => {
                return Ok(ToolResult { success: false, output: String::new(), error: Some(error) });
            }
        };
        let (started_at, _active_run) = match self.start_run(&job) {
            Ok(run) => run,
            Err(error) => return Ok(super::failure(error)),
        };
        let (success, output, duration_ms) = self.run_job(&job, started_at).await;
        let status = if success { "ok" } else { "error" };

        Ok(ToolResult {
            success,
            output: serde_json::to_string_pretty(&json!({
                "job_id": job.id,
                "status": status,
                "duration_ms": duration_ms,
                "output": output
            }))?,
            error: if success { None } else { Some("cron job execution failed".to_string()) },
        })
    }
}
