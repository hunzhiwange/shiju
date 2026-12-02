//! Fixed Grok Build native entry. Managed model and mount capabilities require separate evidence.
use super::{Profile, Reviewed};
use crate::managed_runtime::{Stage, installed_runtime_exists, publish_linux_runtime, root};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const AGENT: &str = "grok";
const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/grok/linux-artifacts.json");
const INSTALLER: &str =
    include_str!("../../../../../../patches/acp-model-source/grok/install_linux.py");

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target: || {
        cfg!(target_env = "gnu") && manifest().is_ok_and(|value| value.target().is_ok())
    },
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    directory: String,
    bin: String,
    args: Vec<String>,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    sha256: String,
}

impl Manifest {
    fn target(&self) -> Result<&Target, String> {
        self.targets
            .get(std::env::consts::ARCH)
            .filter(|_| cfg!(target_env = "gnu"))
            .ok_or_else(|| "No fixed Grok Build executable for this Linux target".into())
    }
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Grok Build Linux manifest".into())
}

fn verified_entry(directory: &Path, bin: &str, digest: &str) -> Result<PathBuf, String> {
    let expected = directory
        .parent()
        .ok_or("Missing Grok Build runtime root")?
        .canonicalize()
        .map_err(|_| "Cannot resolve Grok Build runtime root")?
        .join(directory.file_name().ok_or("Missing Grok Build runtime directory")?);
    let executable = expected.join(bin);
    let bin_directory = executable.parent().ok_or("Missing Grok Build binary directory")?;
    let owner = unsafe { libc::geteuid() };
    for path in [expected.as_path(), bin_directory] {
        let metadata =
            path.symlink_metadata().map_err(|_| "Missing Grok Build runtime directory")?;
        if !metadata.is_dir() || metadata.uid() != owner || metadata.mode() & 0o022 != 0 {
            return Err("Unsafe Grok Build runtime directory".into());
        }
    }
    let metadata = executable.symlink_metadata().map_err(|_| "Missing Grok Build executable")?;
    if !metadata.is_file()
        || metadata.uid() != owner
        || metadata.nlink() != 1
        || metadata.mode() & 0o7022 != 0
        || metadata.mode() & 0o100 == 0
        || executable.canonicalize().ok().as_ref() != Some(&executable)
    {
        return Err("Unsafe fixed Grok Build executable".into());
    }
    let mut file = fs::File::open(&executable).map_err(|_| "Cannot read Grok Build executable")?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| "Cannot hash Grok Build executable")?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    if hex::encode(hash.finalize()) != digest {
        return Err("Fixed Grok Build executable checksum mismatch".into());
    }
    Ok(executable)
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = manifest()?;
    let target = manifest.target()?;
    let directory = root.join(&manifest.directory);
    if !installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let executable = verified_entry(&directory, &manifest.bin, &target.sha256)?;
    let command = executable.to_str().ok_or("Grok Build executable path is not Unicode")?;
    Ok(Some((command.into(), manifest.args)))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let manifest = manifest()?;
    let directory = root.join(&manifest.directory);
    let resolved = command.canonicalize().ok();
    let owned = |base: &Path| {
        command.starts_with(base) || resolved.as_ref().is_some_and(|path| path.starts_with(base))
    };
    let canonical = root.canonicalize().ok().map(|root| root.join(&manifest.directory));
    if !owned(&directory) && !canonical.as_deref().is_some_and(owned) {
        return Ok(());
    }
    let (entry, expected_args) = discover(root)?.ok_or("Fixed Grok Build executable is missing")?;
    if args != expected_args.as_slice()
        || (command != Path::new(&entry) && command != directory.join(&manifest.bin))
    {
        return Err("Unexpected fixed Grok Build launch".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root(AGENT)?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let manifest = manifest()?;
    let stage = Stage::new(AGENT, &root)?;
    let script = stage.0.join("install.py");
    let contract = stage.0.join("linux-artifacts.json");
    fs::write(&script, INSTALLER).map_err(|_| "Cannot stage Grok Build installer")?;
    fs::write(&contract, MANIFEST).map_err(|_| "Cannot stage Grok Build manifest")?;
    crate::install::run_installer(
        log,
        "安装 Grok Build 固定版本",
        "/usr/bin/python3",
        &[
            "-I",
            script.to_str().ok_or("Invalid Grok Build installer path")?,
            std::env::consts::ARCH,
        ],
    )
    .await?;
    discover(&stage.0)?.ok_or("Fixed Grok Build executable was not staged")?;
    publish_linux_runtime(&stage.0.join(&manifest.directory), &root.join(&manifest.directory))?;
    discover(&root)?.ok_or("Fixed Grok Build executable was not installed")?;
    Ok(())
}

#[cfg(test)]
#[path = "grok_linux_tests.rs"]
mod tests;
