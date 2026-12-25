use super::{coordinator::ToolLifecycleCoordinator, native_primary::InstallEnvironment, update};
use app_versions::node::NodeRequirement;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use vw_api_app_identity::{AppId, AppInstallationReport};

#[derive(Debug)]
pub struct ProcessResult {
    pub exit_code: Option<i32>,
    pub output: String,
    pub installations: AppInstallationReport,
}

pub async fn install<G, P>(
    app: AppId,
    environment: InstallEnvironment,
    gate: G,
    probe: P,
) -> Result<ProcessResult, String>
where
    G: FnOnce() -> Result<NodeRequirement, String> + Send + 'static,
    P: FnOnce() -> Result<AppInstallationReport, String> + Send + 'static,
{
    ToolLifecycleCoordinator
        .run(vec![app], move || {
            match environment {
                InstallEnvironment::Windows if !cfg!(windows) => {
                    return Err("Windows executor required".into());
                }
                InstallEnvironment::Posix if cfg!(windows) => {
                    return Err("POSIX executor required".into());
                }
                InstallEnvironment::Wsl if !cfg!(target_os = "linux") => {
                    return Err("executor inside authorized WSL distro required".into());
                }
                _ => {}
            }
            let recipe = install_recipe(app, environment)?;
            check_node(gate()?)?;
            let command = command(recipe.program, &recipe.args, &[], None)?;
            finish(command, app, probe)
        })
        .await
}

pub async fn upgrade<R, G, P>(
    app: AppId,
    preview: update::UpdatePlan,
    confirmed: bool,
    refresh: R,
    gate: G,
    probe: P,
) -> Result<ProcessResult, String>
where
    R: FnOnce() -> Result<(AppInstallationReport, Vec<String>), String> + Send + 'static,
    G: FnOnce() -> Result<NodeRequirement, String> + Send + 'static,
    P: FnOnce() -> Result<AppInstallationReport, String> + Send + 'static,
{
    ToolLifecycleCoordinator
        .run(vec![app], move || {
            if preview.app_id() != app {
                return Err("plan application mismatch".into());
            }
            let (report, companions) = refresh()?;
            preview.revalidate(&report, &companions, confirmed).map_err(str::to_owned)?;
            check_node(gate()?)?;
            let c = &preview.command;
            finish(command(&c.program, &c.args, &c.env, Some(&c.path_prefix))?, app, || {
                let report = probe()?;
                if !preview.verify_result(&report) {
                    return Err("selected installation postcondition failed".into());
                }
                Ok(report)
            })
        })
        .await
}

fn check_node(requirement: NodeRequirement) -> Result<(), String> {
    if matches!(requirement, NodeRequirement::Gap { .. }) {
        return Err("Node upgrade required".into());
    }
    Ok(())
}

pub fn command(
    program: &str,
    args: &[String],
    env: &[(String, String)],
    prefix: Option<&str>,
) -> Result<Command, String> {
    let mut command = Command::new(if program == "bash" { "/bin/bash" } else { program });
    if program == "bash" || program == "/bin/bash" {
        command.args(["-o", "pipefail"]);
    }
    command.args(args).envs(env.iter().cloned());
    if let Some(prefix) = prefix {
        let mut paths = vec![PathBuf::from(prefix)];
        paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
        command.env("PATH", std::env::join_paths(paths).map_err(|_| "invalid host PATH")?);
    }
    Ok(command)
}

#[cfg(any(windows, test))]
pub(super) fn windows_batch(program: &str, args: &[String]) -> Result<String, String> {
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

fn drain(mut reader: impl Read) -> std::io::Result<usize> {
    let mut buffer = [0; 4096];
    let mut retained = 0;
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            return Ok(retained);
        }
        retained = (retained + n).min(8192);
    }
}

fn finish(
    command: Command,
    app: AppId,
    probe: impl FnOnce() -> Result<AppInstallationReport, String>,
) -> Result<ProcessResult, String> {
    execute(command, app, probe)
}

pub(super) fn execute(
    command: Command,
    app: AppId,
    probe: impl FnOnce() -> Result<AppInstallationReport, String>,
) -> Result<ProcessResult, String> {
    let (exit_code, output) = run_command(command)?;
    let installations = probe()?;
    if !installations
        .installations
        .iter()
        .any(|i| i.runtime_status == vw_api_app_identity::AppInstallationRuntimeStatus::Runnable)
        || installations.installations.iter().any(|i| i.app_id != app)
    {
        return Err("installation postcondition failed".into());
    }
    Ok(ProcessResult { exit_code, output, installations })
}

pub fn run_command(mut command: Command) -> Result<(Option<i32>, String), String> {
    #[cfg(windows)]
    let _batch = {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        let program = command.get_program().to_str().ok_or("invalid Windows program")?;
        if program.to_ascii_lowercase().ends_with(".cmd") || program == "npm" {
            let args = command
                .get_args()
                .map(|a| a.to_str().map(str::to_owned).ok_or("invalid Windows argument"))
                .collect::<Result<Vec<_>, _>>()?;
            let script = windows_batch(program, &args)?;
            let mut file = tempfile::Builder::new()
                .suffix(".bat")
                .tempfile()
                .map_err(|_| "batch creation failed")?;
            file.write_all(script.as_bytes()).map_err(|_| "batch write failed")?;
            let env = command
                .get_envs()
                .map(|(k, v)| (k.to_owned(), v.map(|v| v.to_owned())))
                .collect::<Vec<_>>();
            let current_dir = command.get_current_dir().map(PathBuf::from);
            let mut wrapper = Command::new("cmd.exe");
            wrapper.args(["/D", "/C"]).arg(file.path()).creation_flags(0x08000000);
            if let Some(dir) = current_dir {
                wrapper.current_dir(dir);
            }
            for (k, v) in env {
                if let Some(v) = v {
                    wrapper.env(k, v);
                } else {
                    wrapper.env_remove(k);
                }
            }
            command = wrapper;
            Some(file)
        } else {
            None
        }
    };
    let operation = super::operations::current();
    if operation.as_ref().is_some_and(|op| op.is_cancelled()) {
        return Err("operation cancelled".into());
    }
    #[cfg(not(unix))]
    if operation.is_some() {
        return Err("cancellable lifecycle execution requires a process-tree executor".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    super::operations::phase(super::operations::Phase::Executing);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "installer could not start")?;
    let stdout = child.stdout.take().ok_or("installer stdout unavailable")?;
    let stderr = child.stderr.take().ok_or("installer stderr unavailable")?;
    std::thread::scope(|scope| {
        let out = scope.spawn(|| drain(stdout));
        let err = scope.spawn(|| drain(stderr));
        let mut cancelled = false;
        let mut exited = None;
        let status = loop {
            if !cancelled && operation.as_ref().is_some_and(|op| op.is_cancelled()) {
                cancelled = true;
                #[cfg(unix)]
                {
                    let result = unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
                    if result != 0
                        && std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
                    {
                        let _ = child.kill();
                    }
                }
            }
            if exited.is_none() {
                exited = child.try_wait().map_err(|_| "installer wait failed")?;
            }
            if out.is_finished()
                && err.is_finished()
                && let Some(status) = exited
            {
                break status;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let out = out
            .join()
            .map_err(|_| "installer output reader failed")?
            .map_err(|_| "installer output read failed")?;
        let err = err
            .join()
            .map_err(|_| "installer output reader failed")?
            .map_err(|_| "installer output read failed")?;
        if cancelled {
            return Err("operation cancelled".into());
        }
        super::operations::phase(super::operations::Phase::Postflight);
        if !status.success() {
            return Err(format!("installer failed (exit {:?}; output redacted)", status.code()));
        }
        Ok((status.code(), format!("stdout: {out} bytes; stderr: {err} bytes (redacted, capped)")))
    })
}

pub(super) fn install_recipe(
    app: AppId,
    environment: InstallEnvironment,
) -> Result<super::native_primary::InstallCommand, String> {
    super::native_cli::official_install_command(app, environment)
        .ok_or_else(|| "application has no reviewed official installation recipe".to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostProcessEnvironment {
    pub home: PathBuf,
    pub search_paths: Vec<PathBuf>,
}

impl HostProcessEnvironment {
    pub fn new(home: PathBuf, search_paths: Vec<PathBuf>) -> Self {
        Self { home, search_paths }
    }

    pub fn apply(&self, command: &mut Command) -> Result<(), String> {
        if !self.home.is_absolute() {
            return Err("absolute host HOME required".into());
        }
        let mut prior_path = None;
        let mut prior_envs = Vec::new();
        for (key, value) in command.get_envs() {
            let Some(value) = value else { continue };
            let name = key.to_string_lossy();
            if name.eq_ignore_ascii_case("npm_config_prefix")
                || name.eq_ignore_ascii_case("npm_config_userconfig")
                || name.eq_ignore_ascii_case("npm_config_globalconfig")
            {
                continue;
            }
            if name.eq_ignore_ascii_case("PATH") {
                prior_path = Some(value.to_owned());
            } else {
                prior_envs.push((key.to_owned(), value.to_owned()));
            }
        }

        command.env_clear();

        for key in [
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "SYSTEMROOT",
            "SystemRoot",
            "WINDIR",
            "COMSPEC",
            "ComSpec",
            "TEMP",
            "TMP",
            "PATHEXT",
            "TMPDIR",
            "LANG",
            "LC_ALL",
            "LC_CTYPE",
            "SSL_CERT_FILE",
            "SSL_CERT_DIR",
            "NODE_EXTRA_CA_CERTS",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "NO_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
            "no_proxy",
            "SHELL",
            "USER",
            "LOGNAME",
        ] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }

        #[cfg(windows)]
        if std::env::var_os("USERPROFILE").map(PathBuf::from).as_ref() != Some(&self.home) {
            command
                .env("USERPROFILE", &self.home)
                .env("APPDATA", self.home.join("AppData").join("Roaming"))
                .env("LOCALAPPDATA", self.home.join("AppData").join("Local"));
        }

        command.env("HOME", &self.home);

        let mut paths = Vec::new();
        let mut push = |candidate: PathBuf| {
            if !candidate.as_os_str().is_empty() && !paths.contains(&candidate) {
                paths.push(candidate);
            }
        };
        if let Some(prior) = &prior_path
            && let Some(first) = std::env::split_paths(prior).next()
        {
            push(first);
        }
        for entry in &self.search_paths {
            push(entry.clone());
        }
        #[cfg(unix)]
        for base in ["/usr/bin", "/bin"] {
            push(PathBuf::from(base));
        }
        #[cfg(windows)]
        if let Some(root) =
            std::env::var_os("SYSTEMROOT").or_else(|| std::env::var_os("SystemRoot"))
        {
            let root = PathBuf::from(root);
            push(root.join("System32"));
            push(root.clone());
            push(root.join("System32").join("WindowsPowerShell").join("v1.0"));
        }
        command.env("PATH", std::env::join_paths(paths).map_err(|_| "invalid PATH")?);

        for (key, value) in prior_envs {
            command.env(key, value);
        }
        command.current_dir(&self.home);
        Ok(())
    }
}
