//! Pinned executable identity for the Linux Droid runtime.
use super::linux_profiles::{Profile, Reviewed};
use super::{Stage, publish_linux_runtime, root};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const MANIFEST: &str = include_str!("../../../../../patches/acp-model-source/droid/linux.json");
const INSTALLER: &str =
    include_str!("../../../../../patches/acp-model-source/droid/install_linux.py");
const ARGS: [&str; 3] = ["exec", "--output-format", "acp"];

pub(super) const PROFILE: Profile = Profile::ReviewedLocal(&Reviewed {
    supports_target: || {
        Manifest::load().is_ok_and(|manifest| manifest.targets.contains_key(std::env::consts::ARCH))
    },
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    revision: String,
    native_revision: String,
    bin: String,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    source_sha256: String,
}

impl Manifest {
    fn load() -> Result<Self, String> {
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid Droid Linux artifact manifest".into())
    }

    fn target(&self) -> Result<&Target, String> {
        self.targets
            .get(std::env::consts::ARCH)
            .ok_or_else(|| "Missing reviewed Droid Linux target".into())
    }
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = Manifest::load()?;
    discover_native(root, &manifest)
}

fn discover_native(
    root: &Path,
    manifest: &Manifest,
) -> Result<Option<(String, Vec<String>)>, String> {
    let directory = root.join(&manifest.native_revision);
    match directory.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Cannot inspect Droid Linux runtime directory".into()),
        Ok(_) => {
            let entry = verify(&directory, &manifest.bin, &manifest.target()?.source_sha256)?;
            let command = entry.to_str().ok_or("Droid Linux executable path is not Unicode")?;
            Ok(Some((command.into(), ARGS.map(String::from).to_vec())))
        }
    }
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let manifest = Manifest::load()?;
    verify_native_launch(root, &manifest, command, args)
}

fn verify_native_launch(
    root: &Path,
    manifest: &Manifest,
    command: &Path,
    args: &[String],
) -> Result<(), String> {
    let resolved = command.canonicalize().ok();
    let canonical_root = root.canonicalize().ok();
    let owns = |revision: &str| {
        command.starts_with(root.join(revision))
            || canonical_root.as_ref().is_some_and(|root| {
                let directory = root.join(revision);
                command.starts_with(&directory)
                    || resolved.as_ref().is_some_and(|path| path.starts_with(&directory))
            })
    };
    if owns(&manifest.revision) {
        return Err("Droid Linux patched candidate requires verified host isolation".into());
    }
    if owns(&manifest.native_revision) {
        let (expected, _) =
            discover_native(root, manifest)?.ok_or("Fixed Droid Linux executable is missing")?;
        if args != ARGS || resolved.as_deref() != Some(Path::new(&expected)) {
            return Err("Droid Linux launch differs from the fixed native entry".into());
        }
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    log.step("检查 Droid 托管运行时");
    let root = root("droid")?;
    let manifest = Manifest::load()?;
    if discover_native(&root, &manifest)?.is_some() {
        return Ok(());
    }
    log.step("准备 Droid 安装目录");
    let stage = Stage::new("droid", &root)?;
    for (name, content) in [("linux.json", MANIFEST), ("install_linux.py", INSTALLER)] {
        fs::write(stage.0.join(name), content).map_err(|_| "Cannot stage Droid Linux installer")?;
    }
    let runtime = stage.0.join(&manifest.native_revision);
    let script = stage.0.join("install_linux.py");
    crate::install::run_installer(
        log,
        "运行 Droid 安装脚本",
        "python3",
        &[
            "-E",
            "-s",
            "-B",
            script.to_str().ok_or("Invalid Droid Linux installer path")?,
            "--original",
            runtime.to_str().ok_or("Invalid Droid Linux staging path")?,
        ],
    )
    .await?;
    log.step("校验并发布 Droid 运行时");
    verify(&runtime, &manifest.bin, &manifest.target()?.source_sha256)?;
    publish_linux_runtime(&runtime, &root.join(&manifest.native_revision))?;
    discover_native(&root, &manifest)?.ok_or("Droid Linux runtime was not installed")?;
    Ok(())
}

fn verify(directory: &Path, bin: &str, expected_sha256: &str) -> Result<PathBuf, String> {
    let name = directory.file_name().ok_or("Unexpected Droid Linux runtime directory")?;
    let parent = directory
        .parent()
        .ok_or("Missing Droid Linux runtime parent")?
        .canonicalize()
        .map_err(|_| "Missing Droid Linux runtime parent")?;
    let path = parent.join(name).join(bin);
    if path.canonicalize().ok().as_deref() != Some(path.as_path()) {
        return Err("Droid Linux executable is missing or redirected".into());
    }
    let metadata = path.metadata().map_err(|_| "Cannot stat Droid Linux executable")?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err("Invalid Droid Linux executable permissions".into());
    }
    let mut file = File::open(&path).map_err(|_| "Cannot open Droid Linux executable")?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| "Cannot hash Droid Linux executable")?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    if hex::encode(digest.finalize()) != expected_sha256 {
        return Err("Droid Linux executable checksum mismatch".into());
    }
    Ok(path)
}

#[cfg(test)]
#[path = "droid_linux_tests.rs"]
mod tests;
