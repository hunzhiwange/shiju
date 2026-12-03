//! Request-owned launch of the unchanged, pinned Junie JRE and application JAR.
use config_runtime_paths::windows_private_dir::{DirectoryGuard, open_credential_file};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

pub const CONFIG_ENV: &str = "SHIJU_JUNIE_CONFIG";
const REFERENCE_ENV: &str = "VW_ACP_LAUNCH_REFERENCE";
const MAIN: &str = "com.intellij.ml.llm.matterhorn.ej.app.cli.standalone.MainKt";

/// Grant values must come from the current host session, never supplier flags.
pub fn validate_access(
    full_access: bool,
    mode: acp_types::PermissionMode,
    workspace: bool,
    mcp: bool,
    skills: bool,
) -> Result<(), String> {
    if !full_access || mode != acp_types::PermissionMode::ApproveAll || !workspace || mcp || skills
    {
        return Err("Junie Windows requires a current workspace full access grant without MCP or skill mounts".into());
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Configuration {
    reference: String,
    model: String,
    endpoint: String,
    token: String,
    context: u64,
    workspace: PathBuf,
}

/// Hold private material against replacement through child shutdown.
pub struct LaunchLease {
    command: PathBuf,
    arguments: Vec<String>,
    workspace: PathBuf,
    state: PathBuf,
    _files: Vec<File>,
    _directories: Vec<DirectoryGuard>,
}

impl LaunchLease {
    pub fn command(&self) -> &Path {
        &self.command
    }
    pub fn arguments(&self) -> &[String] {
        &self.arguments
    }
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }
    pub fn state(&self) -> &Path {
        &self.state
    }
}

/// Public sources stay gated until native acceptance. This check must remain at
/// the actual spawn boundary even when the host prepared a private profile.
pub fn verify(
    command: &str,
    args: &[String],
    env: &HashMap<String, String>,
) -> Result<LaunchLease, String> {
    crate::verify_windows_acp_launch("junie", command, args, true)?;
    let lease = verify_material(command, args, env)?;
    crate::verify_windows_acp_installation("junie", command, args)?;
    Ok(lease)
}

fn read_json(path: &Path, files: &mut Vec<File>) -> Result<serde_json::Value, String> {
    let mut file = open_credential_file(path, false).map_err(|_| "Unsafe Junie launch file")?;
    let mut bytes = Vec::new();
    (&mut file).take(65537).read_to_end(&mut bytes).map_err(|_| "Cannot read Junie launch file")?;
    if bytes.len() > 65536 {
        return Err("Junie launch file exceeds limit".into());
    }
    let value = serde_json::from_slice(&bytes).map_err(|_| "Invalid Junie launch file")?;
    files.push(file);
    Ok(value)
}

fn verify_material(
    command: &str,
    args: &[String],
    env: &HashMap<String, String>,
) -> Result<LaunchLease, String> {
    if args != ["--acp=true"]
        || env.len() != 2
        || !env.contains_key(REFERENCE_ENV)
        || !env.contains_key(CONFIG_ENV)
    {
        return Err("Invalid Junie Windows launch environment or arguments".into());
    }
    let config = Path::new(&env[CONFIG_ENV]);
    let root = config.parent().ok_or("Missing Junie request directory")?;
    if config.file_name().is_none_or(|name| name != "junie.json")
        || root
            .file_name()
            .and_then(|name| name.to_str())
            .is_none_or(|name| !name.starts_with("shiju-acp-launch-"))
    {
        return Err("Invalid Junie request directory".into());
    }
    let directory =
        DirectoryGuard::open_private(root, false).map_err(|_| "Unsafe Junie request directory")?;
    let mut files = Vec::new();
    let data: Configuration = serde_json::from_value(read_json(config, &mut files)?)
        .map_err(|_| "Invalid Junie configuration")?;
    validate_configuration(&data, &env[REFERENCE_ENV])?;
    let models = DirectoryGuard::open_private(&root.join("models"), false)
        .map_err(|_| "Unsafe Junie model directory")?;
    if read_json(&root.join("models/shiju.json"), &mut files)? != model_profile(&data) {
        return Err("Junie model profile differs from its binding".into());
    }
    let state = root.join("state");
    let state_directory =
        DirectoryGuard::open_private(&state, false).map_err(|_| "Unsafe Junie state directory")?;
    let workspace = DirectoryGuard::open(&data.workspace).map_err(|_| "Unsafe Junie workspace")?;
    let app = Path::new(command).parent().ok_or("Missing Junie runtime")?;
    let upstream = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "aarch64",
        _ => return Err("Unsupported Junie architecture".into()),
    };
    let jar = app.join(format!("app/junie-release-4100.5-windows-{upstream}.jar"));
    let mut arguments = vec![
        "-Djpackage.app-version=4100.5".into(),
        "--enable-native-access=ALL-UNNAMED".into(),
        format!("-Duser.home={}", state.display()),
        format!("-Djava.io.tmpdir={}", state.display()),
        "-cp".into(),
        jar.to_str().ok_or("Non-Unicode Junie JAR path")?.into(),
        MAIN.into(),
        "--acp=true".into(),
        "--model=custom:shiju".into(),
        format!("--model-location={}", root.join("models").display()),
    ];
    arguments.extend(
        [
            "--model-default-locations=false",
            "--config-default-locations=false",
            "--mcp-default-locations=false",
            "--skill-default-locations=false",
            "--command-default-location=false",
            "--agent-default-location=false",
            "--skip-update-check",
            "--share-anonymous-statistics=false",
        ]
        .map(str::to_owned),
    );
    arguments.push(format!("--extensions-default-location={}", state.join("extensions").display()));
    Ok(LaunchLease {
        command: app.join("runtime/bin/java.exe"),
        arguments,
        workspace: data.workspace,
        state,
        _files: files,
        _directories: vec![directory, models, state_directory, workspace],
    })
}

fn validate_configuration(data: &Configuration, reference: &str) -> Result<(), String> {
    let nonce = reference.strip_prefix("vw-session-model:").unwrap_or_default();
    let port = data
        .endpoint
        .strip_prefix("http://127.0.0.1:")
        .map(|port| port.strip_suffix('/').unwrap_or(port));
    if data.reference != reference
        || nonce.len() != 64
        || !nonce.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        || port.is_none_or(|port| {
            port.parse::<u16>().ok().is_none_or(|number| number == 0 || number.to_string() != port)
        })
        || data.model.trim().is_empty()
        || data.model.contains('\0')
        || data.token.is_empty()
        || data.token.contains(['\0', '\r', '\n'])
        || data.context == 0
        || !data.workspace.is_absolute()
        || !data.workspace.is_dir()
        || data.workspace.parent().is_none()
    {
        return Err("Invalid Junie model binding".into());
    }
    Ok(())
}

fn model_profile(data: &Configuration) -> serde_json::Value {
    serde_json::json!({
        "id": data.model, "baseUrl": format!("{}/v1/chat/completions", data.endpoint.trim_end_matches('/')),
        "apiType": "OpenAICompletion", "apiKey": data.token, "maxContextLength": data.context,
    })
}

#[cfg(test)]
#[path = "junie_windows_tests.rs"]
mod tests;
