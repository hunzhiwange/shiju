//! Fixed CPython material, pinned until the request and its native child finish.
use super::AcpLaunchProfile;
use config_runtime_paths::windows_private_dir::{
    DirectoryGuard, PrivateTempDir, open_credential_file,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

#[derive(serde::Deserialize, serde::Serialize)]
pub(super) struct PythonArtifact {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    pub files: BTreeMap<String, String>,
}

pub(super) fn artifact(arch: &str) -> anyhow::Result<PythonArtifact> {
    let mut targets: BTreeMap<String, PythonArtifact> = serde_json::from_str(include_str!(
        "../../../../../../../patches/acp-model-source/grok/windows-python.json"
    ))?;
    targets
        .remove(arch)
        .ok_or_else(|| anyhow::anyhow!("Grok Python has no reviewed native architecture"))
}

pub(in crate::acp::model_source::drivers) fn validate_launch(
    config: &agent_config::schema::AcpAgentConfig,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        config.env.is_empty(),
        "Windows Grok requires a gateway-owned launch environment"
    );
    acp_agent_registry::verify_windows_acp_installation("grok", &config.command, &config.args)
        .map_err(anyhow::Error::msg)
}

pub(super) fn private_directory(path: &Path) -> anyhow::Result<DirectoryGuard> {
    Ok(DirectoryGuard::open_private(path, true)?)
}

/// Pin every loader input, not just python.exe. No site imports or writable DLL search path.
pub(super) fn verify_python(
    root: &Path,
    artifact: &PythonArtifact,
) -> anyhow::Result<(DirectoryGuard, Vec<File>)> {
    let directory = DirectoryGuard::open_private(root, false)?;
    anyhow::ensure!(
        std::fs::read_dir(root)?.count() == artifact.files.len(),
        "unexpected Grok Python runtime files"
    );
    let mut files = Vec::new();
    for (name, expected) in &artifact.files {
        config_runtime_paths::windows_private_dir::validate_file_name(name.as_ref())?;
        let mut file = open_credential_file(&root.join(name), false)?;
        let mut digest = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            digest.update(&buffer[..count]);
        }
        anyhow::ensure!(
            hex::encode(digest.finalize()) == *expected,
            "Grok Python runtime identity mismatch"
        );
        files.push(file);
    }
    Ok((directory, files))
}

pub(super) fn prepare(profile: &mut AcpLaunchProfile) -> anyhow::Result<PathBuf> {
    let artifact = artifact(std::env::consts::ARCH)?;
    let root = config_runtime_paths::root_config_dir();
    // Do not change ACLs on an existing user configuration directory.
    let parent = DirectoryGuard::open(&root)?;
    let runtime = root.join("acp-grok-python");
    let namespace = private_directory(&runtime)?;
    let destination = runtime.join(format!("{}-{}", artifact.version, std::env::consts::ARCH));
    let (directory, files) = install_python(&runtime, &destination, &artifact, |payload| {
        let manifest = payload.parent().unwrap().join("manifest.json");
        std::fs::write(&manifest, serde_json::to_vec(&artifact)?)?;
        prepare_python(payload, &manifest)
    })?;
    let executable = Path::new(&profile.config().command);
    let entry_directory = DirectoryGuard::open_private(
        executable.parent().ok_or_else(|| anyhow::anyhow!("missing Grok executable parent"))?,
        false,
    )?;
    let mut files = files;
    files.push(open_credential_file(executable, false)?);
    acp_agent_registry::verify_windows_acp_installation(
        "grok",
        &profile.config().command,
        &profile.config().args,
    )
    .map_err(anyhow::Error::msg)?;
    profile.hold_grok_windows_material(vec![parent, namespace, directory, entry_directory], files);
    Ok(destination.join("python.exe"))
}

fn install_python(
    runtime: &Path,
    destination: &Path,
    artifact: &PythonArtifact,
    populate: impl FnOnce(&Path) -> anyhow::Result<()>,
) -> anyhow::Result<(DirectoryGuard, Vec<File>)> {
    install_python_with_publish(runtime, destination, artifact, populate, publish_python)
}

fn install_python_with_publish(
    runtime: &Path,
    destination: &Path,
    artifact: &PythonArtifact,
    populate: impl FnOnce(&Path) -> anyhow::Result<()>,
    publish: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> anyhow::Result<(DirectoryGuard, Vec<File>)> {
    anyhow::ensure!(destination.parent() == Some(runtime), "invalid Grok Python destination");
    let _namespace = DirectoryGuard::open_private(runtime, false)?;
    let install_lock = open_credential_file(&runtime.join("install.lock"), true)?;
    install_lock
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Grok Python installation is already in use"))?;
    match destination.symlink_metadata() {
        // Existing directories, files and dangling reparse points are never repaired.
        Ok(_) => return verify_python(destination, artifact),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let stage = PrivateTempDir::new_in(runtime, "stage-")?;
    let payload = stage.path().join("payload");
    let payload_guard = private_directory(&payload)?;
    populate(&payload)?;
    let (verified_directory, files) = verify_python(&payload, artifact)?;
    // Release only the payload's file and leaf-directory handles. The outer
    // private stage, namespace, all their ancestors and install lock stay held.
    drop(files);
    drop(verified_directory);
    drop(payload_guard);
    // The version path first appears as a complete tree. On failure only stage
    // is ours to remove; a concurrently created destination is left untouched.
    publish(&payload, destination)?;
    verify_python(destination, artifact)
}

fn publish_python(payload: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, destination: *const u16, flags: u32) -> i32;
    }

    let encode = |path: &Path| -> std::io::Result<Vec<u16>> {
        let mut value: Vec<_> = path.as_os_str().encode_wide().collect();
        if value.contains(&0) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid Grok Python path",
            ));
        }
        value.push(0);
        Ok(value)
    };
    let payload = encode(payload)?;
    let destination = encode(destination)?;
    // Neither REPLACE_EXISTING nor COPY_ALLOWED: same-volume, no-overwrite rename.
    // SAFETY: both UTF-16 paths are NUL terminated and remain live for the call.
    if unsafe { MoveFileExW(payload.as_ptr(), destination.as_ptr(), 0) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

fn prepare_python(stage: &Path, manifest: &Path) -> anyhow::Result<()> {
    let system_root = PathBuf::from(
        std::env::var_os("SystemRoot")
            .ok_or_else(|| anyhow::anyhow!("missing Windows system directory"))?,
    );
    anyhow::ensure!(system_root.is_absolute(), "invalid Windows system directory");
    let executable = system_root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    // Fixed system helper, fixed script and audited archive; never a PATH interpreter.
    // No model, proxy or authentication environment reaches this bootstrap process.
    let stage = stage.to_path_buf();
    let manifest = manifest.to_path_buf();
    std::thread::spawn(move || -> anyhow::Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        runtime.block_on(async move {
            let job = acp_host_io::windows_job::WindowsJob::new()?;
            let mut command = tokio::process::Command::new(executable);
            command
                .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
                .arg(include_str!(
                    "../../../../../../../patches/acp-model-source/grok/prepare-windows.ps1"
                ))
                .env_clear()
                .env("SystemRoot", &system_root)
                .env("TEMP", &stage)
                .env("TMP", &stage)
                .env("SHIJU_GROK_PYTHON_MANIFEST", manifest)
                .env("SHIJU_GROK_PYTHON_STAGE", &stage)
                .current_dir(&stage)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let mut child = job.spawn(&mut command)?;
            let outcome = tokio::time::timeout(Duration::from_secs(90), child.wait()).await;
            if outcome.is_err() {
                let _ = child.start_kill();
            }
            job.shutdown(Duration::from_secs(8)).await?;
            let status =
                outcome.map_err(|_| anyhow::anyhow!("Grok Python preparation timed out"))??;
            anyhow::ensure!(status.success(), "cannot prepare pinned Grok Python runtime");
            Ok(())
        })
    })
    .join()
    .map_err(|_| anyhow::anyhow!("Grok Python bootstrap failed"))?
}

pub(super) fn reject_inherited_configuration() -> anyhow::Result<()> {
    anyhow::ensure!(
        !std::env::vars_os().any(|(key, _)| {
            key.to_str().is_some_and(|key| {
                matches!(key.to_ascii_uppercase().as_str(), "GROK_CONFIG" | "GROK_CONFIG_PATH")
            })
        }),
        "Windows Grok rejects inherited configuration overrides"
    );
    Ok(())
}

pub(super) fn pin_projection_files(
    profile: &mut AcpLaunchProfile,
    paths: &[&Path],
) -> anyhow::Result<()> {
    let mut files = Vec::new();
    for path in paths {
        files.push(open_credential_file(path, false)?);
    }
    files.push(open_credential_file(&profile.directory().join("windows_io.py"), false)?);
    profile.hold_grok_windows_material(Vec::new(), files);
    Ok(())
}

pub(in crate::acp::model_source::drivers) fn verify_python_entry(
    command: &str,
) -> anyhow::Result<()> {
    let artifact = artifact(std::env::consts::ARCH)?;
    let root = config_runtime_paths::root_config_dir().join("acp-grok-python").join(format!(
        "{}-{}",
        artifact.version,
        std::env::consts::ARCH
    ));
    anyhow::ensure!(
        Path::new(command) == root.join("python.exe"),
        "Grok requires its pinned Python entry"
    );
    verify_python(&root, &artifact)?;
    Ok(())
}

#[cfg(test)]
#[path = "grok_windows_install_tests.rs"]
mod install_tests;
