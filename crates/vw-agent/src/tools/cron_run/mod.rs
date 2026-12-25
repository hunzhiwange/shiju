pub use tool_cron::cron_run::*;

use crate::app::agent::{config::Config, cron};

pub(crate) fn execute_job_now<'a>(
    config: &'a Config,
    job: &'a cron::CronJob,
) -> tool_cron::cron_run::JobExecutionFuture<'a> {
    Box::pin(cron::scheduler::execute_job_now(config, job))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
