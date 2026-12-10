//! Fixed upstream Linux executables for native accounts and models.
use super::{Stage, linux_profiles, publish_linux_runtime, root};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, io::Read, os::unix::fs::PermissionsExt, path::Path};

#[derive(Deserialize)]
pub(super) struct Manifest {
    pub(super) version: String,
    #[serde(alias = "native_revision")]
    pub(super) directory: Option<String>,
    #[serde(default, alias = "entry")]
    pub(super) bin: String,
    #[serde(default)]
    pub(super) args: Vec<String>,
    pub(super) archive_entry: Option<String>,
    #[serde(alias = "artifacts")]
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
pub(super) struct Target {
    #[serde(alias = "archive", alias = "artifact_url", alias = "upstream_url")]
    url: String,
    #[serde(alias = "upstream_sha256")]
    archive_sha256: Option<String>,
    pub(super) archive_member: Option<String>,
    #[serde(alias = "sha256", alias = "native_sha256", alias = "upstream_entry_sha256")]
    executable_sha256: String,
}

pub(super) struct Artifact {
    pub(super) version: String,
    pub(super) directory: String,
    pub(super) bin: String,
    pub(super) args: Vec<String>,
    pub(super) archive_entry: Option<String>,
    pub(super) url: String,
    pub(super) archive_sha256: Option<String>,
    pub(super) executable_sha256: String,
    pub(super) installer_assets: &'static [(&'static str, &'static str)],
}

pub(super) fn contract(agent: &str, arch: &str) -> Result<Option<Artifact>, String> {
    if !matches!(arch, "x86_64" | "aarch64") {
        return Ok(None);
    }
    let artifact = linux_profiles::artifact(agent, arch)?;
    if let Some(artifact) = &artifact {
        for name in [&artifact.directory, &artifact.bin] {
            if !matches!(Path::new(name).file_name(), Some(component) if component == name.as_str())
            {
                return Err("Invalid Linux ACP installation path".into());
            }
        }
    }
    Ok(artifact)
}

pub(super) fn manifest_artifact(
    manifest: &str,
    target: &str,
    configure: impl FnOnce(&mut Manifest, &mut Target),
) -> Result<Option<Artifact>, String> {
    let mut manifest: Manifest =
        serde_json::from_str(manifest).map_err(|_| "Invalid fixed Linux CLI contract")?;
    let Some(mut target) = manifest.targets.remove(target) else { return Ok(None) };
    configure(&mut manifest, &mut target);
    Ok(Some(Artifact {
        version: manifest.version,
        directory: manifest.directory.ok_or("Missing Linux CLI installation directory")?,
        bin: manifest.bin,
        args: manifest.args,
        archive_entry: manifest.archive_entry,
        url: target.url,
        archive_sha256: target.archive_sha256,
        executable_sha256: target.executable_sha256,
        installer_assets: &[],
    }))
}

pub(super) fn discover(agent: &str, root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let Some(artifact) = contract(agent, std::env::consts::ARCH)? else {
        return Ok(None);
    };
    discover_artifact(agent, root, &artifact)
}

fn discover_artifact(
    agent: &str,
    root: &Path,
    artifact: &Artifact,
) -> Result<Option<(String, Vec<String>)>, String> {
    match agent {
        "stakpak" => return super::stakpak::cli_local_command(root),
        "vtcode" => return super::vtcode::cli_local_command(root),
        _ => {}
    }
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve Linux ACP installation root".into()),
    };
    let directory = root.join(&artifact.directory);
    match directory.symlink_metadata() {
        Ok(metadata) if metadata.is_dir() => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        _ => return Err("Linux ACP installation directory is invalid".into()),
    }
    let executable = if agent == "omp" {
        super::omp::verify(&directory)?
    } else {
        let executable = directory.join(&artifact.bin);
        let metadata = executable.symlink_metadata().map_err(|_| "Missing fixed ACP executable")?;
        if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
            return Err("Fixed Linux ACP executable must be a regular executable".into());
        }
        let mut file =
            fs::File::open(&executable).map_err(|_| "Cannot read fixed ACP executable")?;
        let mut digest = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        loop {
            let count = file.read(&mut buffer).map_err(|_| "Cannot hash fixed ACP executable")?;
            if count == 0 {
                break;
            }
            digest.update(&buffer[..count]);
        }
        if hex::encode(digest.finalize()) != artifact.executable_sha256 {
            return Err("Fixed Linux ACP executable checksum mismatch".into());
        }
        executable
    };
    let command = executable.to_str().ok_or("Linux ACP executable path is not Unicode")?;
    Ok(Some((command.into(), artifact.args.clone())))
}

pub(super) fn verify_launch(
    agent: &str,
    root: &Path,
    command: &Path,
    args: &[String],
) -> Result<(), String> {
    let arch = std::env::consts::ARCH;
    let current = contract(agent, arch)?;
    if let Some(artifact) = &current
        && is_fixed_command(root, command, artifact)
    {
        return verify_artifact_launch(agent, root, command, args, artifact);
    }
    let other_arch = if arch == "x86_64" { "aarch64" } else { "x86_64" };
    if let Some(artifact) = contract(agent, other_arch)?
        && is_fixed_command(root, command, &artifact)
    {
        return Err("Fixed Linux ACP executable belongs to a different architecture".into());
    }
    Ok(())
}

fn is_fixed_command(root: &Path, command: &Path, artifact: &Artifact) -> bool {
    let directory = root.join(&artifact.directory);
    command.starts_with(&directory)
        || root.canonicalize().is_ok_and(|root| {
            let directory = root.join(&artifact.directory);
            command.starts_with(&directory)
                || command.canonicalize().is_ok_and(|path| path.starts_with(&directory))
        })
}

fn verify_artifact_launch(
    agent: &str,
    root: &Path,
    command: &Path,
    args: &[String],
    artifact: &Artifact,
) -> Result<(), String> {
    let fixed_directory = root.join(&artifact.directory);
    let canonical_directory = root.canonicalize().ok().map(|root| root.join(&artifact.directory));
    if command != fixed_directory.join(&artifact.bin)
        && !canonical_directory.is_some_and(|directory| command == directory.join(&artifact.bin))
    {
        return Err("Unexpected fixed Linux ACP executable path".into());
    }
    let (_, reviewed_args) =
        discover_artifact(agent, root, artifact)?.ok_or("Fixed Linux ACP executable is missing")?;
    if args != reviewed_args.as_slice() {
        return Err("Unexpected fixed Linux ACP arguments".into());
    }
    Ok(())
}

pub(super) async fn install(
    agent: &str,
    log: &mut crate::install::InstallLog,
) -> Result<(), String> {
    log.step("检查 Linux ACP 托管运行时");
    let artifact = contract(agent, std::env::consts::ARCH)?
        .ok_or("No fixed ACP executable for this Linux architecture")?;
    let root = root(agent)?;
    install_artifact(agent, &root, &artifact, log, download_artifact).await
}

async fn install_artifact(
    agent: &str,
    root: &Path,
    artifact: &Artifact,
    log: &mut crate::install::InstallLog,
    download: impl for<'a> AsyncFnOnce(
        &'a mut crate::install::InstallLog,
        &'a Artifact,
        &'a Path,
        &'a str,
    ) -> Result<(), String>,
) -> Result<(), String> {
    if discover_artifact(agent, root, artifact)?.is_some() {
        return Ok(());
    }
    log.step("准备 Linux ACP 安装目录");
    fs::create_dir_all(root).map_err(|_| "Cannot create ACP runtime root")?;
    let root = root.canonicalize().map_err(|_| "Cannot resolve Linux ACP installation root")?;
    let stage = Stage::new(agent, &root)?;
    let staging_root = &stage.0;
    let runtime = staging_root.join(&artifact.directory);
    for &(name, content) in
        [("install.py", include_str!("install.py"))].iter().chain(artifact.installer_assets)
    {
        fs::write(staging_root.join(name), content)
            .map_err(|_| "Cannot stage embedded Linux ACP installer")?;
    }
    download(log, artifact, &staging_root.join("linux-download"), agent).await?;
    let script = staging_root.join("install.py");
    crate::install::run_installer(
        log,
        "运行 Linux ACP 安装脚本",
        "python3",
        &[
            "-I",
            script.to_str().ok_or("Invalid installer path")?,
            staging_root.to_str().ok_or("Invalid installation stage path")?,
            runtime.to_str().ok_or("Invalid runtime path")?,
            agent,
            "--linux-cli",
            artifact.archive_sha256.as_deref().unwrap_or_default(),
            artifact.archive_entry.as_deref().unwrap_or_default(),
            &artifact.bin,
            &artifact.executable_sha256,
        ],
    )
    .await?;
    log.step("校验并发布 Linux ACP 运行时");
    discover_artifact(agent, staging_root, artifact)?.ok_or("Fixed ACP runtime was not staged")?;
    publish_linux_runtime(&runtime, &root.join(&artifact.directory))?;
    discover_artifact(agent, &root, artifact)?.ok_or("Fixed ACP runtime was not installed")?;
    Ok(())
}

async fn download_artifact(
    log: &mut crate::install::InstallLog,
    artifact: &Artifact,
    path: &Path,
    agent: &str,
) -> Result<(), String> {
    let mut args = vec![
        "--disable",
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--retry",
        "2",
        "--max-time",
        "240",
    ];
    if agent == "corust-agent" {
        args.extend(["--header", "Accept: application/octet-stream"]);
    }
    args.extend([
        "--output",
        path.to_str().ok_or("Invalid Linux ACP download path")?,
        &artifact.url,
    ]);
    crate::install::run_installer(log, "下载 Linux ACP 制品", "/usr/bin/curl", &args).await
}

#[cfg(test)]
#[path = "linux_cli_tests.rs"]
mod tests;
