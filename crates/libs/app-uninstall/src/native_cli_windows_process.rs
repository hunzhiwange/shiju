//! No batch/shell invocation. Every child enters a private Job before it runs.
use super::*;
use acp_host_io::windows_job::WindowsJob;
use app_lifecycle::operations::{self, Phase};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

pub(super) fn block_on<T>(f: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Windows lifecycle runtime unavailable")?
        .block_on(f)
}

pub(crate) fn isolated(program: &Path, home: &Path, tools: &[PathBuf]) -> Result<Command, String> {
    let system = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|p| windows::local_path(p))
        .ok_or("Windows system root unavailable")?;
    let system32 = system.join("System32");
    let path = std::env::join_paths(tools.iter().chain([&system32, &system]))
        .map_err(|_| "invalid private PATH")?;
    let mut cmd = Command::new(program);
    cmd.env_clear()
        .current_dir(home)
        .env("SystemRoot", &system)
        .env("WINDIR", &system)
        .env("ComSpec", system32.join("cmd.exe"))
        .env("PATH", path)
        .env("PATHEXT", ".EXE;.CMD")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("TEMP", home)
        .env("TMP", home)
        .env("APPDATA", home)
        .env("LOCALAPPDATA", home)
        .env("JUNIE_SKIP_UPDATE_CHECK", "true")
        .env("NO_UPDATE_NOTIFIER", "1")
        .env("CI", "1");
    Ok(cmd)
}

pub(crate) fn execute(mut cmd: Command, install: bool, initialize: bool) -> Result<String, String> {
    let operation = operations::current();
    if operation.as_ref().is_some_and(|op| op.is_cancelled()) {
        return Err("operation cancelled".into());
    }
    if install {
        operations::phase(Phase::Executing);
    }
    let result = block_on(async {
        let job = WindowsJob::new().map_err(|_| "Windows Job unavailable")?;
        cmd.stdin(if initialize { Stdio::piped() } else { Stdio::null() })
            .stderr(Stdio::null())
            .stdout(if install { Stdio::null() } else { Stdio::piped() });
        let mut child = job.spawn(&mut cmd).map_err(|_| "Windows process could not start")?;
        let stdout = child.stdout.take();
        let work = async {
            let mut input = child.stdin.take();
            if let Some(input) = input.as_mut() {
                input.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":1,\"clientCapabilities\":{}}}\n")
                    .await.map_err(|_| "ACP version request failed")?;
            }
            let mut bytes = Vec::new();
            if let Some(stream) = stdout {
                let mut stream = stream.take(16385);
                if initialize {
                    // These servers may remain alive waiting for the next RPC.
                    // Keep stdin open until their response, then shut down the job.
                    BufReader::new(stream)
                        .read_until(b'\n', &mut bytes)
                        .await
                        .map_err(|_| "ACP version response failed")?;
                } else {
                    stream.read_to_end(&mut bytes).await.map_err(|_| "CLI probe failed")?;
                }
                if bytes.len() > 16384 {
                    return Err("CLI output too large".to_owned());
                }
            }
            if !initialize
                && !child.wait().await.map_err(|_| "Windows process wait failed")?.success()
            {
                return Err("Windows CLI process failed".into());
            }
            String::from_utf8(bytes).map_err(|_| "invalid CLI output".to_owned())
        };
        let timeout = Duration::from_secs(if install { 600 } else { 20 });
        let result = tokio::select! {
            result = work => result,
            _ = tokio::time::sleep(timeout) => Err("Windows process timed out".into()),
            _ = async {
                if let Some(op) = &operation { op.cancelled().await; }
                else { std::future::pending::<()>().await; }
            } => Err("operation cancelled".into()),
        };
        job.shutdown(Duration::from_secs(10)).await.map_err(|_| "Windows Job shutdown failed")?;
        child.wait().await.map_err(|_| "Windows process reap failed")?;
        result
    });
    if install && result.is_ok() {
        operations::phase(Phase::Postflight);
    }
    result
}

pub(super) fn probe(
    app: AppId,
    target: &Path,
    node: Option<&Path>,
    expected: Option<&str>,
) -> Result<String, String> {
    let temp = private::PrivateTempDir::new_in(&std::env::temp_dir(), "shiju-probe-")
        .map_err(|_| "private Windows probe directory unavailable")?;
    let is_pe = is_host_pe(target);
    if !is_pe
        && (target.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            || app_discovery::native::is_native_executable(target))
    {
        return Err("unexpected native executable architecture".into());
    }
    let program = if is_pe {
        target
    } else {
        node.filter(|n| is_host_pe(n)).ok_or("matching Node runtime required")?
    };
    let mut cmd =
        isolated(program, temp.path(), &[program.parent().ok_or("missing CLI directory")?.into()])?;
    if !is_pe {
        cmd.arg(target);
    }
    if app == AppId::Cursor {
        cmd.env("CURSOR_DISABLE_AUTO_UPDATE", "1");
    }
    let initialize = matches!(app, AppId::GlmAgent | AppId::CorustAgent);
    if !initialize {
        cmd.arg("--version");
    }
    let output = execute(cmd, false, initialize)?;
    let mut version = if initialize {
        let msg: serde_json::Value =
            serde_json::from_str(&output).map_err(|_| "invalid ACP response")?;
        let result = &msg["result"];
        if msg["jsonrpc"] != "2.0"
            || msg["id"] != 1
            || msg.get("error").is_some()
            || result["protocolVersion"] != 1
        {
            return Err("invalid ACP response".into());
        }
        let info = &result["agentInfo"];
        match (app, info["name"].as_str(), info["version"].as_str()) {
            (AppId::GlmAgent, Some("glm-acp-agent"), Some(v)) => Some(v.to_owned()),
            (AppId::CorustAgent, Some("corust-acp"), Some("0.1.0")) => expected.map(str::to_owned),
            _ => None,
        }
    } else if app == AppId::ShiJu {
        output.trim().strip_prefix("shiju ").and_then(identity::parse_version)
    } else {
        identity::parse_version(&output)
    }
    .ok_or("invalid Windows CLI version")?;
    if app == AppId::ShiJu {
        let mut help = isolated(program, temp.path(), &[])?;
        help.args(["employee-acp", "--help"]);
        if !execute(help, false, false)?
            .lines()
            .any(|line| line.starts_with("Usage: shiju employee-acp "))
        {
            return Err("unexpected employee CLI".into());
        }
        if version == "0.7.10" {
            let mut status = isolated(program, temp.path(), &[])?;
            status.arg("status").env("VIBEWINDOW_CONFIG_DIR", temp.path());
            version = execute(status, false, false)?
                .lines()
                .find_map(|line| identity::parse_version(line.strip_prefix("Version:")?))
                .ok_or("employee product version unavailable")?;
        }
    }
    if let Some(expected) = expected
        && version != expected
        && !(app == AppId::VtCode && version.split('+').next() == Some(expected))
    {
        return Err("Windows CLI version mismatch".into());
    }
    Ok(version)
}
