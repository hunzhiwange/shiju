//! Install the pinned supplier executable for Cortex's native account flow.
use super::{Profile, Reviewed};
use crate::managed_runtime::{Stage, publish_linux_runtime, root};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const AGENT: &str = "cortex-code";
const RUNTIME_PREFIX: &str = "cortex-code-";
const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/cortex-code/linux-artifacts.json");

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    // The separate Provider composition has no reviewed Linux sandbox.
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    version: String,
    entry: String,
    args: Vec<String>,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    archive_url: String,
    archive_root: String,
    archive_sha256: String,
    native_sha256: String,
}

impl Manifest {
    fn load() -> Result<Self, String> {
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid Cortex Code Linux manifest".into())
    }

    fn target(&self) -> Result<&Target, String> {
        self.targets
            .get(std::env::consts::ARCH)
            .filter(|_| cfg!(target_env = "gnu"))
            .ok_or_else(|| "No reviewed Cortex Code artifact for this Linux target".into())
    }

    fn directory(&self, architecture: &str) -> String {
        format!("{AGENT}-{}-linux-{architecture}-native", self.version)
    }
}

fn supports_target() -> bool {
    Manifest::load().is_ok_and(|manifest| manifest.target().is_ok())
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = Manifest::load()?;
    let target = manifest.target()?;
    let directory = root.join(manifest.directory(std::env::consts::ARCH));
    match directory.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(metadata) if metadata.is_dir() && private_mode(&metadata, 0o700) => {}
        _ => return Err("Invalid Cortex Code runtime directory".into()),
    }
    let directory = directory.canonicalize().map_err(|_| "Cannot resolve Cortex Code runtime")?;
    let executable = directory.join(&manifest.entry);
    verify_executable(&executable, &target.native_sha256)?;
    let command = executable.to_str().ok_or("Cortex Code entry path is not Unicode")?;
    Ok(Some((command.into(), manifest.args)))
}

fn private_mode(metadata: &fs::Metadata, mode: u32) -> bool {
    metadata.uid() == unsafe { libc::geteuid() } && metadata.mode() & 0o7777 == mode
}

fn verify_executable(executable: &Path, expected_digest: &str) -> Result<(), String> {
    let metadata = executable.symlink_metadata().map_err(|_| "Missing Cortex Code executable")?;
    if !metadata.is_file() || !private_mode(&metadata, 0o700) || metadata.nlink() != 1 {
        return Err("Invalid Cortex Code executable".into());
    }
    let mut file = File::open(executable).map_err(|_| "Cannot open Cortex Code executable")?;
    let mut sha = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let size = file.read(&mut buffer).map_err(|_| "Cannot read Cortex Code executable")?;
        if size == 0 {
            break;
        }
        sha.update(&buffer[..size]);
    }
    if hex::encode(sha.finalize()) != expected_digest {
        return Err("Cortex Code executable checksum mismatch".into());
    }
    Ok(())
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let manifest = Manifest::load()?;
    let canonical_root = root.canonicalize().ok();
    let canonical_command = command.canonicalize().ok();
    let inside_runtime = |path: &Path, base: &Path| {
        path.strip_prefix(base)
            .ok()
            .and_then(|relative| relative.iter().next())
            .and_then(|directory| directory.to_str())
            .is_some_and(|directory| directory.starts_with(RUNTIME_PREFIX))
    };
    if !inside_runtime(command, root)
        && !canonical_root.as_ref().is_some_and(|base| {
            inside_runtime(command, base)
                || canonical_command.as_ref().is_some_and(|path| inside_runtime(path, base))
        })
    {
        return Ok(());
    }
    let relative = PathBuf::from(manifest.directory(std::env::consts::ARCH)).join(&manifest.entry);
    if (command != root.join(&relative)
        && !canonical_root.is_some_and(|base| command == base.join(&relative)))
        || args != manifest.args.as_slice()
    {
        return Err("Unexpected Cortex Code Linux ACP entry or arguments".into());
    }
    discover(root)?.ok_or("Missing fixed Cortex Code runtime")?;
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root(AGENT)?;
    if discover(&root)?.is_some() {
        return Ok(());
    }

    let manifest = Manifest::load()?;
    let target = manifest.target()?;
    let directory = manifest.directory(std::env::consts::ARCH);
    let stage = Stage::new(AGENT, &root)?;
    let path = |name: &str| stage.0.join(name);
    let archive = path("linux-download");
    let installer = path("install.py");
    let runtime = path(&directory);
    let member = format!("{}/{}", target.archive_root, manifest.entry);
    let path_arg = |path: PathBuf| path.into_os_string().into_string().map_err(|_| "Invalid path");
    fs::write(&installer, include_str!("../install.py"))
        .map_err(|_| "Cannot stage Cortex Code installer")?;
    crate::install::run_installer(
        log,
        "下载 Cortex Code Linux 制品",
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
            &path_arg(archive)?,
            &target.archive_url,
        ],
    )
    .await?;
    crate::install::run_installer(
        log,
        "校验并解包 Cortex Code Linux 制品",
        "python3",
        &[
            "-I",
            &path_arg(installer)?,
            &path_arg(stage.0.clone())?,
            &path_arg(runtime.clone())?,
            AGENT,
            "--linux-cli",
            &target.archive_sha256,
            &member,
            &manifest.entry,
            &target.native_sha256,
        ],
    )
    .await?;

    discover(&stage.0)?.ok_or("Missing staged Cortex Code runtime")?;
    publish_linux_runtime(&runtime, &root.join(directory))?;
    discover(&root)?.ok_or("Missing installed Cortex Code runtime")?;
    Ok(())
}

#[cfg(test)]
#[path = "cortex_code_tests.rs"]
mod tests;
