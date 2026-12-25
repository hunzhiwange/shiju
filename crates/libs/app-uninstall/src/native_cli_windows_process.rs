use super::*;
use acp_host_io::windows_job::WindowsJob;
use app_lifecycle::{
    operations::{self, Phase},
    process::HostProcessEnvironment,
};
use config_runtime_paths::windows_private_dir as private;
use std::{future::Future, io::Write, process::Stdio, time::Duration};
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

fn windows_batch(program: &str, args: &[String]) -> Result<String, String> {
    let quote = |s: &str| {
        if s.contains(['%', '!', '^', '&', '|', '<', '>', '\"', '\r', '\n', '\0']) {
            Err("unsafe Windows batch argument".to_owned())
        } else {
            Ok(format!("\"{s}\""))
        }
    };
    let mut line = format!("@echo off\r\nchcp 65001 >nul\r\ncall {}", quote(program)?);
    for arg in args {
        line.push(' ');
        line.push_str(&quote(arg)?);
    }
    line.push_str("\r\nexit /b %errorlevel%\r\n");
    Ok(line)
}

pub(super) fn run_host_command(
    program: &str,
    args: &[String],
    extra_env: &[(String, String)],
    path_prefix: Option<&str>,
    env: &LocalReadEnvironment,
) -> Result<(), String> {
    let mut std_cmd = app_lifecycle::process::command(program, args, extra_env, path_prefix)?;
    HostProcessEnvironment::new(env.home.clone(), env.search_paths.clone()).apply(&mut std_cmd)?;

    let lower = program.to_ascii_lowercase();
    let _batch_guard;
    let mut tokio_cmd = if lower.ends_with(".cmd") || lower.ends_with(".bat") || lower == "npm" {
        let script = windows_batch(program, args)?;
        let mut file = tempfile::Builder::new()
            .suffix(".bat")
            .tempfile()
            .map_err(|_| "Windows batch creation failed")?;
        file.write_all(script.as_bytes()).map_err(|_| "Windows batch write failed")?;
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/D", "/C"]).arg(file.path());
        _batch_guard = Some(file);
        cmd
    } else {
        _batch_guard = None;
        let mut cmd = Command::new(std_cmd.get_program());
        cmd.args(std_cmd.get_args());
        cmd
    };

    tokio_cmd.env_clear();
    for (key, value) in std_cmd.get_envs() {
        if let Some(value) = value {
            tokio_cmd.env(key, value);
        }
    }
    if let Some(dir) = std_cmd.get_current_dir() {
        tokio_cmd.current_dir(dir);
    }
    execute(tokio_cmd, true, false).map(|_| ())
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
                input
                    .write_all(
                        b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":1,\"clientCapabilities\":{}}}\n",
                    )
                    .await
                    .map_err(|_| "ACP version request failed")?;
            }
            let mut bytes = Vec::new();
            if let Some(stream) = stdout {
                let mut stream = stream.take(16385);
                if initialize {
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
    entry_path: &Path,
    real_target: &Path,
    node: Option<&Path>,
) -> Result<String, String> {
    let temp = private::PrivateTempDir::new_in(&std::env::temp_dir(), "shiju-probe-")
        .map_err(|_| "private Windows probe directory unavailable")?;
    let ext = real_target.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let entry_ext = entry_path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let initialize = matches!(app, AppId::GlmAgent | AppId::CorustAgent);

    let mut cmd = if ext.eq_ignore_ascii_case("js")
        || ext.eq_ignore_ascii_case("mjs")
        || ext.eq_ignore_ascii_case("cjs")
    {
        let node = node.filter(|n| regular(n)).ok_or("matching Node runtime required")?;
        let mut c =
            isolated(node, temp.path(), &[node.parent().ok_or("missing Node directory")?.into()])?;
        c.arg(real_target);
        if !initialize {
            c.arg("--version");
        }
        c
    } else if entry_ext.eq_ignore_ascii_case("cmd") || entry_ext.eq_ignore_ascii_case("bat") {
        let system = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .filter(|p| windows::local_path(p))
            .ok_or("Windows system root unavailable")?;
        let mut tools = Vec::new();
        if let Some(dir) = entry_path.parent() {
            tools.push(dir.to_path_buf());
        }
        if let Some(node_dir) = node.and_then(Path::parent) {
            tools.push(node_dir.to_path_buf());
        }
        let mut c = isolated(&system.join("System32\\cmd.exe"), temp.path(), &tools)?;
        c.args(["/d", "/c"]).arg(entry_path);
        if !initialize {
            c.arg("--version");
        }
        c
    } else {
        let mut c = isolated(
            real_target,
            temp.path(),
            &[real_target.parent().ok_or("missing CLI directory")?.into()],
        )?;
        if !initialize {
            c.arg("--version");
        }
        c
    };

    if app == AppId::Cursor {
        cmd.env("CURSOR_DISABLE_AUTO_UPDATE", "1");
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
            (AppId::GlmAgent, Some("glm-acp-agent"), Some(v)) => identity::parse_version(v),
            (
                AppId::CorustAgent,
                Some("corust-acp" | "corust-agent" | "corust-agent-acp"),
                Some(v),
            ) => identity::parse_version(v),
            _ => None,
        }
    } else if app == AppId::ShiJu {
        output.trim().strip_prefix("shiju ").and_then(identity::parse_version)
    } else {
        identity::parse_version(&output)
    }
    .ok_or("invalid Windows CLI version")?;

    if app == AppId::ShiJu {
        let mut help = isolated(real_target, temp.path(), &[])?;
        help.args(["employee-acp", "--help"]);
        if !execute(help, false, false)?
            .lines()
            .any(|line| line.starts_with("Usage: shiju employee-acp "))
        {
            return Err("unexpected employee CLI".into());
        }
        if version == "0.7.10" {
            let mut status = isolated(real_target, temp.path(), &[])?;
            status.arg("status").env("VIBEWINDOW_CONFIG_DIR", temp.path());
            version = execute(status, false, false)?
                .lines()
                .find_map(|line| identity::parse_version(line.strip_prefix("Version:")?))
                .ok_or("employee product version unavailable")?;
        }
    }
    Ok(version)
}
