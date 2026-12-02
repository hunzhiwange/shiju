//! Fixed upstream Goose on Linux. The patched candidate is exercised separately.

use super::{
    LINUX_GNU, Stage, installed_runtime_exists,
    linux_profiles::{Profile, Reviewed},
    publish_linux_runtime, root,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

const MANIFEST: &str =
    include_str!("../../../../../patches/acp-model-source/goose/linux-artifacts.json");
const ARGS: &[&str] = &["acp"];

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    // Private model and mounted tools require per-architecture gateway evidence.
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    version: String,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    archive_sha256: String,
    executable_sha256: String,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Goose Linux artifact contract".into())
}

fn supports_target() -> bool {
    LINUX_GNU
        && manifest().is_ok_and(|manifest| manifest.targets.contains_key(std::env::consts::ARCH))
}

fn directory(version: &str, arch: &str) -> String {
    format!("goose-{version}-linux-{arch}-native")
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    if !LINUX_GNU {
        return Ok(None);
    }
    let manifest = manifest()?;
    let arch = std::env::consts::ARCH;
    let Some(target) = manifest.targets.get(arch) else { return Ok(None) };
    let directory = root.join(directory(&manifest.version, arch));
    if !installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let executable = verify(&directory, arch, &target.executable_sha256)?;
    let command = executable.to_str().ok_or("Invalid Goose executable path")?;
    Ok(Some((command.into(), vec!["acp".into()])))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let version = manifest()?.version;
    let native = format!("goose-{version}-linux-");
    let patched = format!("goose-{version}-model-source-");
    let owned = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|relative| relative.components().next())
            .and_then(|part| part.as_os_str().to_str())
            .is_some_and(|name| name.starts_with(&native) || name.starts_with(&patched))
    };
    if !owned(command, root)
        && !root.canonicalize().is_ok_and(|root| {
            owned(command, &root) || command.canonicalize().is_ok_and(|path| owned(&path, &root))
        })
    {
        return Ok(());
    }
    if !supports_target() || args != ARGS {
        return Err("Unsupported fixed Goose Linux launch".into());
    }
    let (expected, _) = discover(root)?.ok_or("Fixed Goose Linux executable is missing")?;
    let configured = root.join(directory(&version, std::env::consts::ARCH)).join("goose");
    if command != Path::new(&expected) && command != configured {
        return Err("Unexpected fixed Goose Linux executable path".into());
    }
    Ok(())
}

fn verify(directory: &Path, arch: &str, expected_sha256: &str) -> Result<PathBuf, String> {
    // SAFETY: geteuid has no preconditions and identifies the gateway user.
    let uid = unsafe { libc::geteuid() };
    let metadata = directory.symlink_metadata().map_err(|_| "Missing Goose installation")?;
    if !metadata.is_dir() || metadata.uid() != uid || metadata.permissions().mode() & 0o022 != 0 {
        return Err("Goose installation is redirected or writable by other users".into());
    }
    let directory = directory.canonicalize().map_err(|_| "Missing Goose installation")?;
    let executable = directory.join("goose");
    let metadata = executable.symlink_metadata().map_err(|_| "Missing Goose executable")?;
    let mode = metadata.permissions().mode();
    if !metadata.is_file() || metadata.uid() != uid || mode & 0o022 != 0 || mode & 0o100 == 0 {
        return Err("Goose executable is redirected, insecurely writable or not executable".into());
    }
    let mut file = File::open(&executable).map_err(|_| "Cannot open Goose executable")?;
    let mut header = [0; 20];
    file.read_exact(&mut header).map_err(|_| "Missing Goose ELF header")?;
    let machine = match arch {
        "x86_64" => 62,
        "aarch64" => 183,
        _ => return Err("Unsupported Goose architecture".into()),
    };
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || !matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
        || u16::from_le_bytes([header[18], header[19]]) != machine
    {
        return Err("Goose managed artifact has an unexpected ELF target".into());
    }
    let mut digest = Sha256::new();
    digest.update(header);
    let mut buffer = [0; 64 * 1024];
    loop {
        let size = file.read(&mut buffer).map_err(|_| "Cannot hash Goose executable")?;
        if size == 0 {
            break;
        }
        digest.update(&buffer[..size]);
    }
    if hex::encode(digest.finalize()) != expected_sha256 {
        return Err("Goose executable checksum differs from the fixed release".into());
    }
    Ok(executable)
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root("goose")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let manifest = manifest()?;
    let arch = std::env::consts::ARCH;
    let target =
        manifest.targets.get(arch).ok_or("No fixed Goose Linux release for this target")?;
    let stage = Stage::new("goose", &root)?;
    let assets = stage.0.canonicalize().map_err(|_| "Cannot resolve Goose install stage")?;
    let download = assets.join("linux-download");
    let url = format!(
        "https://github.com/aaif-goose/goose/releases/download/{}/goose-{arch}-unknown-linux-gnu.tar.gz",
        manifest.version,
    );
    crate::install::run_installer(
        log,
        "下载 Goose Linux 固定制品",
        "/usr/bin/curl",
        &[
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "240",
            "--output",
            download.to_str().ok_or("Invalid Goose download path")?,
            &url,
        ],
    )
    .await?;
    let installer = assets.join("install.py");
    fs::write(&installer, include_str!("install.py"))
        .map_err(|_| "Cannot stage Goose installer")?;
    let revision = directory(&manifest.version, arch);
    let staged = assets.join(&revision);
    crate::install::run_installer(
        log,
        "校验并解包 Goose Linux 制品",
        "python3",
        &[
            "-I",
            installer.to_str().ok_or("Invalid Goose installer path")?,
            assets.to_str().ok_or("Invalid Goose staging path")?,
            staged.to_str().ok_or("Invalid Goose runtime path")?,
            "goose",
            "--linux-cli",
            &target.archive_sha256,
            "./goose",
            "goose",
            &target.executable_sha256,
        ],
    )
    .await?;
    verify(&staged, arch, &target.executable_sha256)?;
    publish_linux_runtime(&staged, &root.join(revision))?;
    discover(&root)?.ok_or("Published Goose Linux executable is unavailable")?;
    Ok(())
}

#[cfg(test)]
#[path = "goose_linux_tests.rs"]
mod tests;
