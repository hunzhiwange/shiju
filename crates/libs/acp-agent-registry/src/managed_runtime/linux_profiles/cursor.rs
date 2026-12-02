//! Discover only the fixed, unmodified Linux runtime for Cursor's native account flow.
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

const AGENT: &str = "cursor";
const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/cursor/linux-artifacts.json");
const MODEL_BRIDGE: &str = "dist-package/session-model.cjs";

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target: || Manifest::load().is_ok_and(|manifest| manifest.target().is_ok()),
    discover,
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
    version: String,
    bin: String,
    artifact_url: String,
    archive_sha256: String,
    original: BTreeMap<String, String>,
    files: BTreeMap<String, String>,
}

impl Manifest {
    fn load() -> Result<Self, String> {
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid Cursor Linux manifest".into())
    }

    fn target(&self) -> Result<&Target, String> {
        self.targets
            .get(std::env::consts::ARCH)
            .filter(|target| cfg!(target_env = "gnu") && target.version == self.version)
            .ok_or_else(|| "No reviewed Cursor artifact for this Linux target".into())
    }

    fn directory(&self) -> String {
        format!("{AGENT}-{}-linux-{}-native", self.version, std::env::consts::ARCH)
    }
}

fn native_files(target: &Target) -> BTreeMap<String, String> {
    let mut files = target.files.clone();
    files.remove(MODEL_BRIDGE);
    for (name, digest) in &target.original {
        files.insert(format!("dist-package/{name}"), digest.clone());
    }
    files
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = Manifest::load()?;
    let target = manifest.target()?;
    let directory = root.join(manifest.directory());
    match directory.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(metadata) if metadata.is_dir() && private_directory(&metadata) => {}
        _ => return Err("Invalid Cursor runtime directory".into()),
    }
    let directory = directory.canonicalize().map_err(|_| "Cannot resolve Cursor runtime")?;
    match directory.join(MODEL_BRIDGE).symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        _ => return Err("Cursor model bridge is not part of the native runtime".into()),
    }
    let mut buffer = [0; 64 * 1024];
    for (name, expected) in native_files(target) {
        let path = directory.join(&name);
        let metadata = path.symlink_metadata().map_err(|_| "Missing Cursor runtime file")?;
        if !metadata.is_file()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o7022 != 0
            || metadata.nlink() != 1
            || path.canonicalize().ok().as_ref() != Some(&path)
            || ((matches!(name.as_str(), "dist-package/node" | "dist-package/rg")
                || name == target.bin)
                && metadata.mode() & 0o100 == 0)
        {
            return Err("Invalid Cursor runtime file".into());
        }
        let mut file = File::open(&path).map_err(|_| "Cannot open Cursor runtime file")?;
        let mut digest = Sha256::new();
        loop {
            let size = file.read(&mut buffer).map_err(|_| "Cannot read Cursor runtime file")?;
            if size == 0 {
                break;
            }
            digest.update(&buffer[..size]);
        }
        if hex::encode(digest.finalize()) != expected {
            return Err("Cursor runtime checksum mismatch".into());
        }
    }
    let executable = directory.join(&target.bin);
    let command = executable.to_str().ok_or("Cursor entry path is not Unicode")?;
    Ok(Some((command.into(), vec!["acp".into()])))
}

fn private_directory(metadata: &fs::Metadata) -> bool {
    metadata.uid() == unsafe { libc::geteuid() } && metadata.mode() & 0o7777 == 0o700
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let canonical_root = root.canonicalize().ok();
    let inside_runtime = |path: &Path, base: &Path| {
        path.strip_prefix(base)
            .ok()
            .and_then(|relative| relative.iter().next())
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("cursor-"))
    };
    if !inside_runtime(command, root)
        && !canonical_root.as_ref().is_some_and(|base| {
            inside_runtime(command, base)
                || command.canonicalize().is_ok_and(|path| inside_runtime(&path, base))
        })
    {
        return Ok(());
    }
    let manifest = Manifest::load()?;
    let relative = PathBuf::from(manifest.directory()).join(&manifest.target()?.bin);
    if (command != root.join(&relative)
        && !canonical_root.is_some_and(|base| command == base.join(&relative)))
        || args != ["acp"]
    {
        return Err("Unexpected Cursor Linux ACP entry or arguments".into());
    }
    discover(root)?.ok_or("Missing fixed Cursor runtime")?;
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root(AGENT)?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let manifest = Manifest::load()?;
    let target = manifest.target()?;
    let stage = Stage::new(AGENT, &root)?;
    let script = stage.0.join("install_linux.py");
    let archive = stage.0.join("cursor.tar.gz");
    let runtime = stage.0.join(manifest.directory());
    fs::write(
        &script,
        include_str!("../../../../../../patches/acp-model-source/cursor/install_linux.py"),
    )
    .map_err(|_| "Cannot stage Cursor Linux installer")?;
    fs::write(stage.0.join("linux-artifacts.json"), MANIFEST)
        .map_err(|_| "Cannot stage Cursor Linux manifest")?;
    let archive = archive.to_str().ok_or("Invalid Cursor archive path")?;
    crate::install::run_installer(
        log,
        "下载 Cursor Linux 制品",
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
            archive,
            &target.artifact_url,
        ],
    )
    .await?;
    crate::install::run_installer(
        log,
        "校验并解包 Cursor Linux 制品",
        "python3",
        &[
            "-I",
            script.to_str().ok_or("Invalid Cursor installer path")?,
            archive,
            runtime.to_str().ok_or("Invalid Cursor runtime path")?,
            std::env::consts::ARCH,
        ],
    )
    .await?;
    discover(&stage.0)?.ok_or("Missing staged Cursor Linux runtime")?;
    publish_linux_runtime(&runtime, &root.join(manifest.directory()))?;
    discover(&root)?.ok_or("Missing installed Cursor Linux runtime")?;
    Ok(())
}

#[cfg(test)]
#[path = "cursor_tests.rs"]
mod tests;
