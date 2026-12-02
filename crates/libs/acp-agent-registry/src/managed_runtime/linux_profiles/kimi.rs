//! Pinned upstream Kimi for CLI-local use on GNU Linux.
use super::{Profile, Reviewed};
use crate::managed_runtime::{Stage, installed_runtime_exists, publish_linux_runtime, root};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::Path,
};

const AGENT: &str = "kimi";
const MANIFEST: &str = include_str!("../../../../../../patches/acp-model-source/kimi/linux.json");
const INSTALLER: &str =
    include_str!("../../../../../../patches/acp-model-source/kimi/install_linux.py");

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target: || {
        manifest().is_ok_and(|item| item.targets.contains_key(std::env::consts::ARCH))
    },
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    version: String,
    args: Vec<String>,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    sha256: String,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Kimi Linux manifest".into())
}

fn directory(version: &str, arch: &str) -> String {
    format!("kimi-{version}-linux-cli-{arch}")
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let item = manifest()?;
    let arch = std::env::consts::ARCH;
    let target = item
        .targets
        .get(arch)
        .filter(|_| cfg!(target_env = "gnu"))
        .ok_or("No fixed Kimi executable for this Linux target")?;
    let path = root.join(directory(&item.version, arch));
    if !installed_runtime_exists(&path)? {
        return Ok(None);
    }
    let canonical_root = root.canonicalize().map_err(|_| "Cannot resolve Kimi runtime root")?;
    let entry = canonical_root.join(directory(&item.version, arch)).join("kimi");
    verify_entry(entry.parent().ok_or("Missing Kimi runtime directory")?, &entry, &target.sha256)?;
    let command = entry.to_str().ok_or("Kimi executable path is not Unicode")?;
    Ok(Some((command.into(), item.args)))
}

fn verify_entry(directory: &Path, entry: &Path, expected_sha256: &str) -> Result<(), String> {
    // SAFETY: geteuid takes no arguments and reads the current effective user.
    let owner = unsafe { libc::geteuid() };
    let parent = directory.symlink_metadata().map_err(|_| "Missing Kimi runtime directory")?;
    let executable = entry.symlink_metadata().map_err(|_| "Missing fixed Kimi executable")?;
    if !parent.is_dir()
        || parent.uid() != owner
        || parent.mode() & 0o022 != 0
        || !executable.is_file()
        || executable.uid() != owner
        || executable.nlink() != 1
        || executable.mode() & 0o7022 != 0
        || executable.mode() & 0o100 == 0
    {
        return Err("Unsafe fixed Kimi executable or runtime directory".into());
    }
    // Kimi may replace and re-exec its binary before parsing the ACP command.
    match directory.join(".staging").symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        _ => return Err("Fixed Kimi runtime has an unexpected update staging directory".into()),
    }
    let mut file = fs::File::open(entry).map_err(|_| "Cannot open fixed Kimi executable")?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| "Cannot hash fixed Kimi executable")?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    if hex::encode(digest.finalize()) != expected_sha256 {
        return Err("Fixed Kimi executable checksum mismatch".into());
    }
    Ok(())
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let item = manifest()?;
    let root_resolved = root.canonicalize().ok();
    let command_resolved = command.canonicalize().ok();
    for arch in item.targets.keys() {
        let name = directory(&item.version, arch);
        let owned = root.join(&name);
        let canonical = root_resolved.as_ref().map(|root| root.join(&name));
        if !command.starts_with(&owned)
            && !canonical.as_ref().is_some_and(|base| {
                command.starts_with(base)
                    || command_resolved.as_ref().is_some_and(|entry| entry.starts_with(base))
            })
        {
            continue;
        }
        if arch != std::env::consts::ARCH || !cfg!(target_env = "gnu") {
            return Err("Fixed Kimi executable belongs to a different Linux target".into());
        }
        let (entry, expected) = discover(root)?.ok_or("Fixed Kimi executable is missing")?;
        if args != expected.as_slice()
            || (command != Path::new(&entry) && command != owned.join("kimi"))
        {
            return Err("Unexpected fixed Kimi executable or arguments".into());
        }
        return Ok(());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root(AGENT)?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let item = manifest()?;
    let arch = std::env::consts::ARCH;
    let runtime = directory(&item.version, arch);
    let stage = Stage::new(AGENT, &root)?;
    let script = stage.0.join("install.py");
    fs::write(&script, INSTALLER).map_err(|_| "Cannot stage Kimi installer")?;
    fs::write(stage.0.join("linux.json"), MANIFEST).map_err(|_| "Cannot stage Kimi manifest")?;
    crate::install::run_installer(
        log,
        "安装 Kimi Linux 固定版本",
        "/usr/bin/python3",
        &["-I", script.to_str().ok_or("Invalid Kimi installer path")?, arch, &runtime],
    )
    .await?;
    discover(&stage.0)?.ok_or("Fixed Kimi executable was not staged")?;
    publish_linux_runtime(&stage.0.join(&runtime), &root.join(runtime))?;
    discover(&root)?.ok_or("Fixed Kimi executable was not installed")?;
    Ok(())
}

#[cfg(test)]
#[path = "kimi_tests.rs"]
mod tests;
