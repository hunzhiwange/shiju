use std::future::Future;

fn main() -> anyhow::Result<()> {
    #[cfg(unix)]
    if let Some(code) = vw_cli::try_run_workbench_pty_host() {
        if code == 0 {
            return Ok(());
        }
        anyhow::bail!("workbench PTY host exited with status {code}");
    }
    #[cfg(target_os = "macos")]
    unsafe {
        vw_cli::exclude_model_relay_from_proxy()
    };
    run_main()
}

#[tokio::main]
async fn run_main() -> anyhow::Result<()> {
    run_cli(vw_cli::run).await
}

async fn run_cli<Run, Fut>(run: Run) -> anyhow::Result<()>
where
    Run: FnOnce() -> Fut,
    Fut: Future<Output = anyhow::Result<()>>,
{
    run().await
}

#[cfg(test)]
#[path = "vibe-agent_tests.rs"]
mod vibe_agent_tests;
