//! Python used to run ACP installation scripts on the gateway host.

use crate::install::{InstallLog, ensure_uv, installed_uv, run_installer};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const MANAGED_VERSION: &str = "3.12";
const MINIMUM_MINOR: u32 = 9;
// When a running gateway first sees Python become available, require a fresh service process.
static PYTHON_WAS_MISSING: AtomicBool = AtomicBool::new(false);

pub struct Interpreter {
    pub executable: String,
    pub version: String,
}

pub fn install_supported() -> bool {
    cfg!(all(
        any(target_os = "macos", target_os = "linux", windows),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))
}

pub fn restart_required() -> bool {
    PYTHON_WAS_MISSING.load(Ordering::Acquire)
}

async fn probe_output(executable: &str, args: &[&str]) -> Option<String> {
    let mut command = acp_host_io::spawn_command_options::build_spawn_command(
        executable,
        args,
        None,
        &Default::default(),
    )
    .ok()?;
    command.stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(3), command.output()).await.ok()?.ok()?;
    output.status.success().then_some(())?;
    Some(String::from_utf8(output.stdout).ok()?.trim().to_owned())
}

async fn probe(executable: &Path) -> Option<Interpreter> {
    if !executable.is_absolute() {
        return None;
    }
    // The macOS developer-tools shim can open an installer UI.
    #[cfg(target_os = "macos")]
    if executable == Path::new("/usr/bin/python3")
        && probe_output("/usr/bin/xcode-select", &["-p"]).await.is_none()
    {
        return None;
    }
    let executable = executable.to_str()?;
    let version = probe_output(
        executable,
        &["-I", "-S", "-c", "import sys; print('.'.join(map(str, sys.version_info[:3])))"],
    )
    .await?;
    let mut numbers = version.split('.').map(str::parse::<u32>);
    let (Some(Ok(3)), Some(Ok(minor)), Some(Ok(_)), None) =
        (numbers.next(), numbers.next(), numbers.next(), numbers.next())
    else {
        return None;
    };
    (minor >= MINIMUM_MINOR).then(|| Interpreter { executable: executable.to_owned(), version })
}

#[cfg(windows)]
fn system_executable(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    // Use the launcher's lookup so a Store alias does not hide a later real executable.
    shell_command::windows_path::executable_candidates(
        Path::new(name),
        std::env::split_paths(&path),
        None,
    )
    .next()
}

#[cfg(not(windows))]
fn system_executable(name: &str) -> Option<PathBuf> {
    shell_command::resolve_executable(name)
}

pub async fn check_environment() -> Option<Interpreter> {
    let interpreter = discover_python().await;
    if interpreter.is_none() {
        PYTHON_WAS_MISSING.store(true, Ordering::Release);
    }
    interpreter
}

async fn discover_python() -> Option<Interpreter> {
    // Prefer Linux's system interpreter when present, as several reviewed installers use it.
    let candidates: &[&str] = if cfg!(windows) {
        &["python.exe", "python3.exe"]
    } else if cfg!(target_os = "linux") {
        &["/usr/bin/python3", "python3"]
    } else if cfg!(target_os = "macos") {
        &["python3", "/opt/homebrew/bin/python3", "/usr/local/bin/python3"]
    } else {
        &["python3"]
    };
    let mut previous = None;
    for candidate in candidates.iter().filter_map(|name| system_executable(name)) {
        if previous.as_ref() != Some(&candidate)
            && let Some(interpreter) = probe(&candidate).await
        {
            return Some(interpreter);
        }
        previous = Some(candidate);
    }

    let uv = installed_uv().or_else(|| {
        system_executable(if cfg!(windows) { "uv.exe" } else { "uv" })
            .and_then(|path| path.into_os_string().into_string().ok())
    })?;
    let path = probe_output(
        &uv,
        &[
            "python",
            "find",
            "--managed-python",
            "--no-project",
            "--no-config",
            "--no-python-downloads",
            MANAGED_VERSION,
        ],
    )
    .await?;
    probe(Path::new(&path)).await
}

pub async fn install_python(log: &mut InstallLog) -> Result<(), String> {
    log.step("检测网关 Python 环境");
    if check_environment().await.is_some() {
        return Ok(());
    }
    if !install_supported() {
        return Err("当前网关平台需要手动安装 Python".into());
    }
    let uv = ensure_uv(log).await?;
    let mut args = vec!["python", "install", "--no-config", "--no-bin"];
    if cfg!(windows) {
        args.push("--no-registry");
    }
    args.push(MANAGED_VERSION);
    run_installer(log, "下载并安装 Python", &uv, &args).await?;
    log.step("验证网关 Python 环境");
    discover_python().await.ok_or("安装后未检测到可用的 Python")?;
    Ok(())
}

pub(crate) async fn require_python() -> Result<String, String> {
    let python = check_environment()
        .await
        .ok_or("网关未检测到可用的 Python，请先在 ACP 页面配置 Python 环境")?;
    if restart_required() {
        return Err("Python 已安装，请重启网关后再安装 ACP".into());
    }
    Ok(python.executable)
}

pub(crate) async fn run_python_installer(
    log: &mut InstallLog,
    label: &str,
    args: &[&str],
) -> Result<(), String> {
    let executable = require_python().await?;
    run_installer(log, label, &executable, args).await
}
