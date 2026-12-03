//! Attestation of Grok's request-owned Windows projection, independent of installation.
use config_runtime_paths::windows_private_dir::{DirectoryGuard, open_credential_file};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

pub struct LaunchLease {
    command: PathBuf,
    _files: Vec<File>,
    _directories: Vec<DirectoryGuard>,
}
impl LaunchLease {
    pub fn command(&self) -> &Path {
        &self.command
    }
}

fn checked_file(path: &Path, expected: &str, files: &mut Vec<File>) -> Result<(), String> {
    let mut file =
        open_credential_file(path, false).map_err(|_| "Unsafe Windows Grok launch file")?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let n = file.read(&mut buffer).map_err(|_| "Cannot read Windows Grok launch file")?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    if hex::encode(digest.finalize()) != expected {
        return Err("Windows Grok launch file identity mismatch".into());
    }
    files.push(file);
    Ok(())
}

/// Called at the actual spawn boundary. Possessing argv or a launch-reference
/// string alone never bypasses capability, artifact or request-file checks.
pub fn verify(
    command: &str,
    args: &[String],
    env: &HashMap<String, String>,
) -> Result<LaunchLease, String> {
    if !crate::windows_acp_model_sources("grok").1 {
        return Err("Windows ACP has no reviewed launch for the selected model source".into());
    }
    verify_material(command, args, env)
}

fn verify_material(
    command: &str,
    args: &[String],
    env: &HashMap<String, String>,
) -> Result<LaunchLease, String> {
    let [isolated, script, template, port, executable, agent, stdio] = args else {
        return Err("Invalid Windows Grok projection arguments".into());
    };
    let request = Path::new(script).parent().ok_or("Missing Windows Grok request directory")?;
    let number = port.parse::<u16>().map_err(|_| "Invalid Windows Grok relay port")?;
    if isolated != "-I"
        || agent != "agent"
        || stdio != "stdio"
        || number == 0
        || number.to_string() != *port
        || request
            .file_name()
            .and_then(|v| v.to_str())
            .is_none_or(|v| !v.starts_with("shiju-acp-launch-"))
        || Path::new(script) != request.join("grok-projection.py")
        || Path::new(template).parent() != Some(request)
    {
        return Err("Invalid Windows Grok request scope".into());
    }
    let reference = env
        .get("VW_ACP_LAUNCH_REFERENCE")
        .and_then(|v| v.strip_prefix("vw-session-model:"))
        .filter(|v| v.len() == 64 && v.bytes().all(|v| v.is_ascii_hexdigit()))
        .ok_or("Missing Windows Grok request identity")?;
    let home = env.get("GROK_HOME").map(Path::new).ok_or("Missing Windows Grok private state")?;
    if home.file_name().and_then(|v| v.to_str()) != Some(reference)
        || home.parent().and_then(Path::file_name) != Some("acp-grok-state".as_ref())
        || env.get("GROK_DEFAULT_MODEL").map(String::as_str) != Some("shiju-session")
        || env.get("SHIJU_GROK_RELAY_KEY").is_none_or(|v| v.len() < 32)
        || env.keys().any(|key| {
            matches!(key.to_ascii_uppercase().as_str(), "GROK_CONFIG" | "GROK_CONFIG_PATH")
        })
    {
        return Err("Windows Grok model binding differs from the request".into());
    }
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../patches/acp-model-source/grok/windows-python.json"
    ))
    .map_err(|_| "Invalid Windows Grok Python manifest")?;
    let artifact = &manifest[std::env::consts::ARCH];
    let version = artifact["version"].as_str().ok_or("Missing native Windows Grok Python")?;
    let python_root = config_runtime_paths::root_config_dir()
        .join("acp-grok-python")
        .join(format!("{version}-{}", std::env::consts::ARCH));
    if Path::new(command) != python_root.join("python.exe") {
        return Err("Windows Grok requires the fixed private Python entry".into());
    }
    let mut directories = Vec::new();
    for path in [python_root.as_path(), request, home] {
        directories.push(
            DirectoryGuard::open_private(path, false)
                .map_err(|_| "Unsafe Windows Grok private directory")?,
        );
    }
    let mut files = Vec::new();
    let artifacts =
        artifact["files"].as_object().ok_or("Missing Windows Grok Python file identities")?;
    if std::fs::read_dir(&python_root).map_err(|_| "Missing Windows Grok Python runtime")?.count()
        != artifacts.len()
    {
        return Err("Unexpected Windows Grok Python runtime files".into());
    }
    for (name, digest) in artifacts {
        checked_file(
            &python_root.join(name),
            digest.as_str().ok_or("Invalid Windows Grok Python digest")?,
            &mut files,
        )?;
    }
    checked_file(
        Path::new(script),
        &hex::encode(Sha256::digest(include_bytes!(
            "../../../../patches/acp-model-source/grok/projection.py"
        ))),
        &mut files,
    )?;
    checked_file(
        &request.join("windows_io.py"),
        &hex::encode(Sha256::digest(include_bytes!(
            "../../../../patches/acp-model-source/grok/windows_io.py"
        ))),
        &mut files,
    )?;
    checked_file(
        Path::new(template),
        env.get("SHIJU_GROK_TEMPLATE_SHA256").ok_or("Missing Windows Grok template identity")?,
        &mut files,
    )?;
    let executable = Path::new(executable);
    directories.push(
        DirectoryGuard::open_private(
            executable.parent().ok_or("Missing Windows Grok executable parent")?,
            false,
        )
        .map_err(|_| "Unsafe Windows Grok executable directory")?,
    );
    let native: serde_json::Value =
        serde_json::from_str(include_str!("managed_runtime/windows/grok.json"))
            .map_err(|_| "Invalid Windows Grok native manifest")?;
    checked_file(
        executable,
        native[std::env::consts::ARCH]["archive_sha256"]
            .as_str()
            .ok_or("Missing Windows Grok executable digest")?,
        &mut files,
    )?;
    crate::verify_windows_acp_installation(
        "grok",
        executable.to_str().ok_or("Invalid Windows Grok executable path")?,
        &["agent".into(), "stdio".into()],
    )?;
    Ok(LaunchLease { command: PathBuf::from(command), _files: files, _directories: directories })
}

#[cfg(test)]
#[path = "grok_windows_tests.rs"]
mod tests;
