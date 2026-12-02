//! Pinned DimCode Linux installation for CLI-local sessions.
use super::{Profile, Reviewed};
use crate::managed_runtime::{self, Stage};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/dimcode/linux-artifacts.json");
const INSTALLER: &str =
    include_str!("../../../../../../patches/acp-model-source/dimcode/install_linux.py");
const PATCH: &str = include_str!("../../../../../../patches/acp-model-source/dimcode/apply.py");
const ARGS: &[&str] = &["acp"];

pub(super) const PROFILE: Profile = Profile::ReviewedLocal(&Reviewed {
    supports_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    version: String,
    revision: String,
    bin: String,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    managed_sha256: String,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid DimCode Linux artifact manifest".into())
}

fn supports_target() -> bool {
    managed_runtime::LINUX_GNU
        && manifest().is_ok_and(|manifest| manifest.targets.contains_key(std::env::consts::ARCH))
}

fn verified_entry(directory: &Path, manifest: &Manifest, arch: &str) -> Result<PathBuf, String> {
    let target = manifest.targets.get(arch).ok_or("Unsupported DimCode Linux architecture")?;
    let entry = directory.join(&manifest.bin);
    if !fs::symlink_metadata(&entry)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
    {
        return Err("DimCode Linux entry must be a regular executable".into());
    }
    let mut contract = managed_runtime::contract("dimcode").ok_or("Missing DimCode contract")?;
    if contract.version != manifest.version || contract.bin != manifest.bin {
        return Err("DimCode Linux manifest differs from the fixed release".into());
    }
    contract.files = BTreeMap::from([(manifest.bin.clone(), target.managed_sha256.clone())]);
    managed_runtime::verify(directory, &contract)
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = manifest()?;
    let directory = root.join(&manifest.revision);
    if !managed_runtime::installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let entry = verified_entry(&directory, &manifest, std::env::consts::ARCH)?;
    let command = entry.to_str().ok_or("DimCode executable path is not Unicode")?;
    Ok(Some((command.into(), ARGS.iter().map(|arg| (*arg).into()).collect())))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let manifest = manifest()?;
    let directory = root.join(&manifest.revision);
    let resolved = command.canonicalize().ok();
    let canonical_directory = root.canonicalize().ok().map(|root| root.join(&manifest.revision));
    let belongs_to = |path: &Path| {
        command.starts_with(path) || resolved.as_ref().is_some_and(|entry| entry.starts_with(path))
    };
    if !belongs_to(&directory) && !canonical_directory.as_deref().is_some_and(belongs_to) {
        return Ok(());
    }
    if !supports_target() || args != ARGS {
        return Err("Unsupported fixed DimCode Linux launch".into());
    }
    let (expected, _) = discover(root)?.ok_or("Fixed DimCode Linux executable is missing")?;
    let expected = Path::new(&expected);
    let canonical_entry = canonical_directory.map(|directory| directory.join(&manifest.bin));
    if command != expected && canonical_entry.as_deref() != Some(command) {
        return Err("Unexpected fixed DimCode Linux executable path".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = managed_runtime::root("dimcode")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let manifest = manifest()?;
    let arch = std::env::consts::ARCH;
    let stage = Stage::new("dimcode", &root)?;
    let runtime = stage.0.join(&manifest.revision);
    for (name, contents) in
        [("linux-artifacts.json", MANIFEST), ("install_linux.py", INSTALLER), ("apply.py", PATCH)]
    {
        fs::write(stage.0.join(name), contents)
            .map_err(|_| "Cannot stage DimCode Linux installer")?;
    }
    let script = stage.0.join("install_linux.py");
    crate::install::run_installer(
        log,
        "运行 DimCode Linux 安装脚本",
        "python3",
        &[
            "-I",
            script.to_str().ok_or("Invalid DimCode installer path")?,
            runtime.to_str().ok_or("Invalid DimCode staging path")?,
            arch,
        ],
    )
    .await?;
    verified_entry(&runtime, &manifest, arch)?;
    managed_runtime::publish_linux_runtime(&runtime, &root.join(&manifest.revision))?;
    discover(&root)?.ok_or("Published DimCode Linux runtime is unavailable")?;
    Ok(())
}

#[cfg(test)]
#[path = "dimcode_linux_tests.rs"]
mod tests;
