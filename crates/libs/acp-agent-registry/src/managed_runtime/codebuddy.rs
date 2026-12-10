//! Additional artifact checks for the fixed CodeBuddy npm runtime on Linux GNU.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use super::linux_profiles::{Profile, Reviewed};
use crate::managed_runtime::{self, Contract, Stage};

pub(super) const LINUX_ARTIFACTS: &str =
    include_str!("../../../../../patches/acp-model-source/codebuddy/linux-artifacts.json");
const INSTALLER: &str =
    include_str!("../../../../../patches/acp-model-source/codebuddy/install_linux.py");
pub(super) const REVISION: &str = "codebuddy-2.179.3-model-source-v2";

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    package: String,
    version: String,
    integrity: String,
    common_dependencies: Vec<Dependency>,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    package_files: BTreeMap<String, String>,
    package_executables: Vec<String>,
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    package: String,
    version: String,
    integrity: String,
    files: BTreeMap<String, String>,
    executables: Vec<String>,
}

fn supports_target() -> bool {
    managed_runtime::LINUX_GNU
        && serde_json::from_str::<Manifest>(LINUX_ARTIFACTS)
            .is_ok_and(|manifest| manifest.targets.contains_key(std::env::consts::ARCH))
}

fn command(directory: &Path) -> Result<PathBuf, String> {
    let contract = managed_runtime::contract("codebuddy").ok_or("Missing CodeBuddy runtime contract")?;
    verify(directory, &contract)?;
    managed_runtime::verify(directory, &contract)
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let directory = root.join(REVISION);
    if !supports_target() || !managed_runtime::installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let path = command(&directory)?;
    let path = path.to_str().ok_or("Invalid CodeBuddy launcher path")?;
    Ok(Some((path.into(), vec!["--acp".into()])))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let directory = root.join(REVISION);
    let resolved = command.canonicalize().ok();
    let canonical_directory = root.canonicalize().ok().map(|root| root.join(REVISION));
    let in_runtime = |root: &Path| {
        command.starts_with(root) || resolved.as_ref().is_some_and(|path| path.starts_with(root))
    };
    if !in_runtime(&directory)
        && !canonical_directory.as_deref().is_some_and(in_runtime)
    {
        return Ok(());
    }
    if !supports_target() || args != ["--acp"] {
        return Err("Unsupported fixed CodeBuddy Linux launch".into());
    }
    let (expected, _) = discover(root)?.ok_or("Fixed CodeBuddy Linux executable is missing")?;
    let expected = Path::new(&expected);
    if command != expected && resolved.as_deref() != expected.canonicalize().ok().as_deref() {
        return Err("CodeBuddy launcher does not resolve to the reviewed entry".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = managed_runtime::root("codebuddy")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let stage = Stage::new("codebuddy", &root)?;
    let runtime = stage.0.join(REVISION);
    for (name, body) in [
        ("linux-artifacts.json", LINUX_ARTIFACTS),
        ("install_linux.py", INSTALLER),
        ("apply.py", include_str!("../../../../../patches/acp-model-source/codebuddy/apply.py")),
        ("patch.json", include_str!("../../../../../patches/acp-model-source/codebuddy/patch.json")),
    ] {
        fs::write(stage.0.join(name), body).map_err(|_| "Cannot stage CodeBuddy installer")?;
    }
    let script = stage.0.join("install_linux.py");
    crate::install::run_installer(
        log,
        "运行 CodeBuddy 安装脚本",
        "python3",
        &[
            "-I",
            script.to_str().ok_or("Invalid CodeBuddy installer path")?,
            runtime.to_str().ok_or("Invalid CodeBuddy staging path")?,
        ],
    )
    .await?;
    command(&runtime)?;
    managed_runtime::publish_linux_runtime(&runtime, &root.join(REVISION))?;
    discover(&root)?.ok_or("Published CodeBuddy runtime is unavailable")?;
    Ok(())
}

/// Validate the Linux npm layout before checking the base patched bundle hashes.
pub(super) fn verify(directory: &Path, contract: &Contract) -> Result<(), String> {
    let manifest: Manifest =
        serde_json::from_str(LINUX_ARTIFACTS).map_err(|_| "Invalid CodeBuddy Linux manifest")?;
    let target = manifest
        .targets
        .get(std::env::consts::ARCH)
        .ok_or("Unsupported CodeBuddy Linux architecture")?;
    if (manifest.package.as_str(), manifest.version.as_str())
        != (contract.package.as_str(), contract.version.as_str())
    {
        return Err("CodeBuddy Linux manifest differs from the reviewed package".into());
    }
    let parent = directory.parent().ok_or("Missing CodeBuddy runtime parent")?;
    let name = directory.file_name().ok_or("Missing CodeBuddy runtime directory")?;
    let root = parent.canonicalize().map_err(|_| "Missing CodeBuddy runtime parent")?.join(name);
    let lock = root.join("package-lock.json");
    verify_path(&lock, false)?;
    let lock: serde_json::Value =
        serde_json::from_slice(&fs::read(lock).map_err(|_| "Missing CodeBuddy npm lockfile")?)
            .map_err(|_| "Invalid CodeBuddy npm lockfile")?;
    let packages = &lock["packages"];
    check_lock(packages, &manifest.package, &manifest.version, &manifest.integrity)?;

    let modules = root.join("node_modules");
    let package = modules.join(&manifest.package);
    for name in contract.files.keys() {
        verify_path(&package.join(name), name == &contract.bin)?;
    }
    for (name, hash) in &target.package_files {
        verify_file(&package.join(name), hash, target.package_executables.contains(name))?;
    }
    for dependency in manifest.common_dependencies.iter().chain(&target.dependencies) {
        check_lock(packages, &dependency.package, &dependency.version, &dependency.integrity)?;
        let path = modules.join(&dependency.package);
        for (name, hash) in &dependency.files {
            verify_file(&path.join(name), hash, dependency.executables.contains(name))?;
        }
    }
    // The reviewed npm layout resolves helpers from the installation root.
    for package in [package, modules.join("@lydell/node-pty")] {
        match fs::symlink_metadata(package.join("node_modules")) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err("Unexpected nested CodeBuddy dependency directory".into()),
        }
    }
    Ok(())
}

fn check_lock(
    packages: &serde_json::Value,
    package: &str,
    version: &str,
    integrity: &str,
) -> Result<(), String> {
    let key = format!("node_modules/{package}");
    let entry = &packages[key.as_str()];
    if entry["version"].as_str() != Some(version) || entry["integrity"].as_str() != Some(integrity)
    {
        return Err(format!("CodeBuddy Linux npm identity mismatch for {package}"));
    }
    Ok(())
}

fn verify_path(path: &Path, executable: bool) -> Result<(), String> {
    if path.canonicalize().ok().as_deref() != Some(path) {
        return Err("A reviewed CodeBuddy Linux artifact is missing or redirected".into());
    }
    let metadata = path.metadata().map_err(|_| "Cannot stat CodeBuddy Linux artifact")?;
    if !metadata.is_file() || (executable && metadata.permissions().mode() & 0o111 == 0) {
        return Err("Invalid CodeBuddy Linux artifact permissions".into());
    }
    Ok(())
}

fn verify_file(path: &Path, expected: &str, executable: bool) -> Result<(), String> {
    verify_path(path, executable)?;
    let mut file = File::open(path).map_err(|_| "Cannot open CodeBuddy Linux artifact")?;
    let mut hash = Sha256::new();
    let mut block = [0; 64 * 1024];
    loop {
        let size = file.read(&mut block).map_err(|_| "Cannot hash CodeBuddy Linux artifact")?;
        if size == 0 {
            break;
        }
        hash.update(&block[..size]);
    }
    if hex::encode(hash.finalize()) != expected {
        return Err("CodeBuddy Linux artifact checksum mismatch".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "codebuddy_linux_tests.rs"]
mod tests;
