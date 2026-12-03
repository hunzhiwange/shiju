//! Pinned KiloCode GNU/Linux entry with a host-owned model-only launch.
use super::{Profile, Reviewed};
use crate::managed_runtime::{self, Stage};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/kilocode/linux.json");
const PATCHER: &str =
    include_str!("../../../../../../patches/acp-model-source/kilocode/apply_linux.py");
const INSTALLER: &str =
    include_str!("../../../../../../patches/acp-model-source/kilocode/install_linux.py");
const ARGS: &[&str] = &["acp", "--pure"];

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    discover_host: Some(discover),
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    revision: String,
    entry: String,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    rust_arch: String,
    machine: u16,
    tarball: String,
    patched_sha256: String,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Kilocode Linux manifest".into())
}

fn target<'a>(manifest: &'a Manifest, arch: &str) -> Option<(&'static str, &'a Target)> {
    let key = match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return None,
    };
    manifest.targets.get(key).filter(|target| target.rust_arch == arch).map(|target| (key, target))
}

fn supports_target() -> bool {
    managed_runtime::LINUX_GNU
        && manifest().is_ok_and(|manifest| target(&manifest, std::env::consts::ARCH).is_some())
}

fn verified_entry(
    root: &Path,
    manifest: &Manifest,
    target: &Target,
) -> Result<Option<PathBuf>, String> {
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve Kilocode Linux runtime root".into()),
    };
    let runtime = root.join(&manifest.revision);
    match runtime.symlink_metadata() {
        Ok(metadata) if metadata.is_dir() => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        _ => return Err("Invalid Kilocode Linux runtime directory".into()),
    }
    let entry = runtime.join(&manifest.entry);
    let metadata = entry.symlink_metadata().map_err(|_| "Missing Kilocode Linux executable")?;
    if !metadata.is_file()
        || metadata.permissions().mode() & 0o111 == 0
        || entry.canonicalize().ok().as_ref() != Some(&entry)
    {
        return Err("Invalid Kilocode Linux executable path or permissions".into());
    }
    let mut executable =
        fs::File::open(&entry).map_err(|_| "Cannot open Kilocode Linux executable")?;
    let mut header = [0u8; 20];
    executable.read_exact(&mut header).map_err(|_| "Invalid Kilocode Linux ELF header")?;
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || u16::from_le_bytes([header[18], header[19]]) != target.machine
    {
        return Err("Kilocode Linux executable architecture mismatch".into());
    }
    let mut digest = Sha256::new();
    digest.update(header);
    let mut buffer = [0; 64 * 1024];
    loop {
        let count =
            executable.read(&mut buffer).map_err(|_| "Cannot hash Kilocode Linux executable")?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    if hex::encode(digest.finalize()) != target.patched_sha256 {
        return Err("Kilocode Linux executable checksum mismatch".into());
    }
    Ok(Some(entry))
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = manifest()?;
    let (_, target) = target(&manifest, std::env::consts::ARCH)
        .ok_or("Unsupported Kilocode Linux architecture")?;
    verified_entry(root, &manifest, target)?
        .map(|entry| {
            Ok((
                entry.to_str().ok_or("Invalid Kilocode Linux entry path")?.into(),
                ARGS.iter().map(|arg| (*arg).into()).collect(),
            ))
        })
        .transpose()
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let managed_path = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|path| path.iter().next())
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("kilocode-"))
    };
    let canonical_root = root.canonicalize().ok();
    if !managed_path(command, root)
        && !canonical_root.as_ref().is_some_and(|root| {
            managed_path(command, root)
                || command.canonicalize().is_ok_and(|command| managed_path(&command, root))
        })
    {
        return Ok(());
    }
    if !args.iter().map(String::as_str).eq(ARGS.iter().copied()) {
        return Err("Unexpected Kilocode Linux launch arguments".into());
    }
    if !supports_target() {
        return Err("Unsupported Kilocode Linux target".into());
    }
    let (entry, _) = discover(root)?.ok_or("Missing Kilocode Linux installation")?;
    let manifest = manifest()?;
    if command != Path::new(&entry) && command != root.join(manifest.revision).join(manifest.entry)
    {
        return Err("Unexpected Kilocode Linux launch path".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    log.step("检查 Kilocode Linux 托管运行时");
    let root = managed_runtime::root("kilocode")?;
    let manifest = manifest()?;
    let (platform, target) = target(&manifest, std::env::consts::ARCH)
        .ok_or("Unsupported Kilocode Linux architecture")?;
    if verified_entry(&root, &manifest, target)?.is_some() {
        return Ok(());
    }
    let stage = Stage::new("kilocode", &root)?;
    let staged = &stage.0;
    for (name, contents) in
        [("linux.json", MANIFEST), ("apply_linux.py", PATCHER), ("install_linux.py", INSTALLER)]
    {
        fs::write(staged.join(name), contents)
            .map_err(|_| "Cannot stage Kilocode Linux installer")?;
    }
    let path_text = |path: PathBuf| {
        path.into_os_string().into_string().map_err(|_| "Invalid Kilocode Linux staging path")
    };
    let archive = path_text(staged.join("release.tgz"))?;
    let script = path_text(staged.join("install_linux.py"))?;
    let runtime = staged.join(&manifest.revision);
    let entry = path_text(runtime.join(&manifest.entry))?;
    crate::install::run_installer(
        log,
        "下载 Kilocode Linux 制品",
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
            "--retry",
            "2",
            "--max-time",
            "240",
            "--output",
            &archive,
            &target.tarball,
        ],
    )
    .await?;
    crate::install::run_installer(
        log,
        "校验并修补 Kilocode Linux 制品",
        "python3",
        &["-I", &script, platform, &archive, &entry],
    )
    .await?;
    verified_entry(staged, &manifest, target)?.ok_or("Missing staged Kilocode Linux executable")?;
    managed_runtime::publish_linux_runtime(&runtime, &root.join(&manifest.revision))?;
    verified_entry(&root, &manifest, target)?
        .ok_or("Missing installed Kilocode Linux executable")?;
    Ok(())
}

#[cfg(test)]
#[path = "kilocode_linux_tests.rs"]
mod tests;
