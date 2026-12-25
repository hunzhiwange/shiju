use std::future::Future;
use std::io::{self, Write as _};
use std::process::ExitCode;

const RELAX_GATEWAY_PORT_CONFLICT: u8 = 69;

fn main() -> ExitCode {
    #[cfg(unix)]
    if let Some(code) = vw_cli::try_run_workbench_pty_host() {
        return ExitCode::from(code);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        vw_cli::exclude_model_relay_from_proxy()
    };
    run_main()
}

#[tokio::main]
async fn run_main() -> ExitCode {
    let result = run_cli(vw_cli::run).await;
    let cleanup = tokio::task::spawn_blocking(cli_bootstrap::shutdown_shell_processes).await;
    let result = cleanup.map_err(anyhow::Error::from).and_then(|cleanup| result.and(cleanup));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "Error: {error:?}");
            if cli_bootstrap::is_relax_gateway_port_conflict(&error) {
                ExitCode::from(RELAX_GATEWAY_PORT_CONFLICT)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

async fn run_cli<Run, Fut>(run: Run) -> anyhow::Result<()>
where
    Run: FnOnce() -> Fut,
    Fut: Future<Output = anyhow::Result<()>>,
{
    run().await
}
#[cfg(test)]
#[path = "main_tests.rs"]
mod main_tests;
