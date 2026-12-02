//! 提供 vw-cli 主入口。
//! 入口负责进程级初始化并委托 CLI 模块处理具体命令。

use std::future::Future;
use std::io::{self, Write as _};
use std::process::ExitCode;

// EX_UNAVAILABLE tells scripts/relax_dev.py that retrying cannot acquire the port.
const RELAX_GATEWAY_PORT_CONFLICT: u8 = 69;

fn main() -> ExitCode {
    #[cfg(target_os = "macos")]
    // SAFETY: This runs before starting the Tokio runtime or any other threads.
    unsafe { vw_cli::exclude_model_relay_from_proxy() };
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
