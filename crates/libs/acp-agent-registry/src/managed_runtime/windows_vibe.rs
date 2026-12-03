//! Vibe's unmodified PyInstaller tree already contains its fixed Python runtime.
use super::*;

const URL: &str = "https://github.com/mistralai/mistral-vibe/releases/download/v3.0.4/vibe-acp-windows-x86_64-3.0.4.zip";
const SHA: &str = "e853cc56f586bf3e618d2d82eca5659db2f781f070252b24ea273f6c156b5aec";

pub(super) fn is_stock(artifact: &NativeArtifact) -> bool {
    artifact.contract.package == "mistral-vibe"
        && artifact.contract.version == "3.0.4"
        && artifact.contract.bin == "vibe-acp.exe"
        && artifact.archive_url == URL
        && artifact.archive_sha256 == SHA
        && artifact.archive_size == Some(68_150_586)
        && artifact.contract.files.len() == 423
        && matches!(artifact.archive_format, ArchiveFormat::Zip)
        && artifact.args.is_empty()
        && !artifact.cli_local
        && !artifact.session_model
}

pub(super) fn is_engine(artifact: &NativeArtifact, engine: &str) -> bool {
    is_stock(artifact) && engine == "_internal/mistralai_vibe_local_harness/_native.pyd"
}

pub(super) fn stock_path(path: &str) -> bool {
    // The single upstream resource with an internal space remains an exact pin.
    relative_file(path) || path == "_internal/setuptools/_vendor/jaraco/text/Lorem ipsum.txt"
}

pub(super) fn verify_images(
    root: &Path,
    artifact: &NativeArtifact,
    arch: &str,
) -> Result<(), String> {
    for name in artifact.contract.files.keys() {
        let extension = Path::new(name).extension().and_then(|ext| ext.to_str());
        match extension {
            Some("exe") => verify_pe_image(&root.join(name), arch, false)?,
            Some("pyd" | "dll") => verify_pe_image(&root.join(name), arch, true)?,
            _ => {}
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(super) async fn install(
    root: &Path,
    artifact: &NativeArtifact,
    json: &[u8],
    log: &mut crate::install::InstallLog,
) -> Result<(), String> {
    use config_runtime_paths::windows_private_dir::{
        DirectoryGuard, PrivateTempDir, open_credential_file,
    };
    use std::process::Stdio;
    use std::time::Duration;

    if !is_stock(artifact) || ARCH != "x86_64" {
        return Err("Vibe Windows stock target is not reviewed".into());
    }
    let _root =
        DirectoryGuard::open_private(root, false).map_err(|_| "Unsafe Vibe runtime root")?;
    let lock = open_credential_file(&root.join("vibe-install.lock"), true)
        .map_err(|_| "Unsafe Vibe installation lock")?;
    lock.try_lock().map_err(|_| "Vibe installation is already in use")?;
    let destination = native_directory(root, "vibe", artifact);
    match destination.symlink_metadata() {
        Ok(_) => return verify_native(&destination, artifact, ARCH).map(|_| ()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("Cannot inspect Vibe installation".into()),
    }
    let stage = PrivateTempDir::new_in(root, "vibe-stage-")
        .map_err(|_| "Cannot create private Vibe stage")?;
    let manifest = stage.path().join("contract.json");
    std::fs::write(&manifest, json).map_err(|_| "Cannot stage Vibe contract")?;
    let runtime = stage.path().join("runtime");
    let runtime_guard = DirectoryGuard::open_private(&runtime, true)
        .map_err(|_| "Cannot create private Vibe payload")?;
    let system_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("Missing Windows system directory")?;
    let powershell = system_root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    log.step("下载并展开 Vibe 固定原包");
    let job = acp_host_io::windows_job::WindowsJob::new()
        .map_err(|_| "Cannot create Vibe installation job")?;
    let mut command = tokio::process::Command::new(powershell);
    command
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(include_str!("../../../../../patches/acp-model-source/vibe/prepare-windows.ps1"))
        .env_clear()
        .env("SystemRoot", system_root)
        .env("TEMP", stage.path())
        .env("TMP", stage.path())
        .env("SHIJU_VIBE_CONTRACT", manifest)
        .env("SHIJU_VIBE_STAGE", stage.path())
        .current_dir(stage.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = job.spawn(&mut command).map_err(|_| "Cannot start Vibe native installer")?;
    let result = tokio::time::timeout(Duration::from_secs(180), child.wait()).await;
    if result.is_err() {
        let _ = child.start_kill();
    }
    job.shutdown(Duration::from_secs(8)).await.map_err(|_| "Cannot reap Vibe native installer")?;
    let status = result
        .map_err(|_| "Vibe native installation timed out")?
        .map_err(|_| "Cannot wait for Vibe native installer")?;
    if !status.success() {
        return Err("Cannot prepare Vibe fixed Windows archive".into());
    }
    log.step("校验托管运行时");
    verify_native(&runtime, artifact, ARCH)?;
    drop(runtime_guard);
    log.step("发布托管运行时");
    // Windows rename does not replace an existing directory; never repair an
    // invalid installation or overwrite another installer's publication.
    std::fs::rename(&runtime, &destination).map_err(|_| "Cannot publish Vibe native runtime")?;
    verify_native(&destination, artifact, ARCH).map(|_| ())
}

#[cfg(test)]
#[path = "windows_vibe_tests.rs"]
mod tests;
