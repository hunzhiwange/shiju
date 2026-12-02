//! Verify the extracted, architecture-specific Copilot ACP runtime on GNU Linux.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use super::{
    Contract, Stage, contract, installed_runtime_exists, linux_profiles::Reviewed,
    publish_linux_runtime, root,
};

const LINUX_ARTIFACTS: &str =
    include_str!("../../../../../patches/acp-model-source/copilot/linux-artifacts.json");
const ALIAS: &str = "node_modules/.bin/copilot";
const ARGS: [&str; 3] = ["--acp", "--stdio", "--no-auto-update"];

// The distribution is fixed; model and mount capability reviews are separate.
pub(super) const PROFILE: Reviewed = Reviewed {
    supports_target: supports_current_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
};

#[derive(Deserialize)]
struct Manifest {
    package: String,
    version: String,
    integrity: String,
    revision: String,
    bin: String,
    files: BTreeMap<String, String>,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    package: String,
    integrity: String,
    sea_sha256: String,
    files: BTreeMap<String, String>,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(LINUX_ARTIFACTS).map_err(|_| "Invalid Copilot Linux manifest".into())
}

fn supports_current_target() -> bool {
    cfg!(target_env = "gnu")
        && manifest().is_ok_and(|manifest| manifest.targets.contains_key(std::env::consts::ARCH))
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let directory = root.join(manifest()?.revision);
    if !supports_current_target() || !installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let contract = contract("copilot").ok_or("Missing Copilot package contract")?;
    let entry = verify(&directory, &contract)?;
    let command = entry.to_str().ok_or("Invalid Copilot Linux entry path")?;
    Ok(Some((command.into(), ARGS.map(String::from).to_vec())))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let revision = manifest()?.revision;
    let owned_directory = root.join(&revision);
    let canonical_root = root.canonicalize().ok();
    let canonical_command = command.canonicalize().ok();
    let owned = |path: &Path| {
        path.starts_with(&owned_directory)
            || canonical_root.as_ref().is_some_and(|root| path.starts_with(root.join(&revision)))
    };
    if !owned(command) && !canonical_command.as_deref().is_some_and(owned) {
        return Ok(());
    }
    if !supports_current_target() {
        return Err("No reviewed Copilot runtime for this Linux target".into());
    }
    if args != ARGS.as_slice() {
        return Err("Unexpected fixed Copilot Linux ACP arguments".into());
    }
    let (expected, _) = discover(root)?.ok_or("Fixed Copilot Linux executable is missing")?;
    if command != Path::new(&expected) && command != owned_directory.join(ALIAS) {
        return Err("Copilot Linux launch requires the fixed npm entry".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    log.step("检查 Copilot 托管运行时");
    let root = root("copilot")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let stage = Stage::new("copilot", &root)?;
    let stage_directory =
        stage.0.canonicalize().map_err(|_| "Cannot resolve Copilot Linux staging directory")?;
    let revision = manifest()?.revision;
    let runtime = stage_directory.join(&revision);
    for (name, body) in [
        ("linux-artifacts.json", LINUX_ARTIFACTS),
        (
            "install-linux.py",
            include_str!("../../../../../patches/acp-model-source/copilot/install-linux.py"),
        ),
        ("apply.py", include_str!("../../../../../patches/acp-model-source/copilot/apply.py")),
        ("patch.json", include_str!("../../../../../patches/acp-model-source/copilot/patch.json")),
    ] {
        fs::write(stage_directory.join(name), body)
            .map_err(|_| "Cannot stage Copilot Linux installer")?;
    }
    let installer = stage_directory.join("install-linux.py");
    crate::install::run_installer(
        log,
        "安装固定版本 Copilot",
        "python3",
        &[
            "-I",
            installer.to_str().ok_or("Invalid Copilot Linux installer path")?,
            runtime.to_str().ok_or("Invalid Copilot Linux runtime path")?,
            std::env::consts::ARCH,
        ],
    )
    .await?;
    log.step("校验并发布 Copilot 运行时");
    let contract = contract("copilot").ok_or("Missing Copilot package contract")?;
    verify(&runtime, &contract)?;
    publish_linux_runtime(&runtime, &root.join(revision))
}

/// Use for staging, discovery and managed launch. Return the fixed npm alias
/// because the model driver checks the Copilot executable name.
fn verify(directory: &Path, contract: &Contract) -> Result<PathBuf, String> {
    let manifest = manifest()?;
    if manifest.package != contract.package
        || manifest.version != contract.version
        || manifest.bin != contract.bin
    {
        return Err("Copilot Linux manifest differs from the reviewed package".into());
    }
    let target = manifest
        .targets
        .get(std::env::consts::ARCH)
        .ok_or("Unsupported Copilot Linux architecture")?;

    let parent = directory.parent().ok_or("Missing Copilot runtime parent")?;
    let name = directory.file_name().ok_or("Missing Copilot runtime directory")?;
    let root = parent.canonicalize().map_err(|_| "Missing Copilot runtime parent")?.join(name);
    let lock = root.join("package-lock.json");
    verify_path(&lock, false)?;
    let lock: serde_json::Value =
        serde_json::from_slice(&fs::read(lock).map_err(|_| "Missing Copilot npm lockfile")?)
            .map_err(|_| "Invalid Copilot npm lockfile")?;
    let packages = &lock["packages"];
    for (package, integrity) in
        [(&manifest.package, &manifest.integrity), (&target.package, &target.integrity)]
    {
        let key = format!("node_modules/{package}");
        let entry = &packages[key.as_str()];
        if entry["version"].as_str() != Some(manifest.version.as_str())
            || entry["integrity"].as_str() != Some(integrity.as_str())
        {
            return Err("Copilot Linux npm package identity differs".into());
        }
    }
    verify_file(
        &root.join("node_modules").join(&target.package).join("copilot"),
        &target.sea_sha256,
        true,
    )?;

    let package = root.join("node_modules").join(&contract.package);
    for (name, expected) in manifest.files.iter().chain(&target.files) {
        let executable = name == &manifest.bin
            || name.ends_with("/copilot-runtime")
            || name.ends_with("/rg")
            || name.ends_with("/tgrep");
        verify_file(&package.join(name), expected, executable)?;
    }
    let alias = root.join(ALIAS);
    let alias_dir = root.join("node_modules/.bin");
    let entry = package.join(&manifest.bin);
    if alias_dir.canonicalize().ok().as_deref() != Some(alias_dir.as_path())
        || alias.read_link().ok().as_deref()
            != Some(Path::new("../@github/copilot/embedded/index.js"))
        || alias.canonicalize().ok().as_deref() != Some(entry.as_path())
    {
        return Err("Copilot Linux executable does not resolve to its reviewed entry".into());
    }
    Ok(alias)
}

#[cfg(test)]
#[path = "copilot_linux_tests.rs"]
mod tests;

fn verify_path(path: &Path, executable: bool) -> Result<(), String> {
    if path.canonicalize().ok().as_deref() != Some(path) {
        return Err("Copilot Linux artifact is missing or redirected".into());
    }
    let metadata = path.metadata().map_err(|_| "Cannot stat Copilot Linux artifact")?;
    if !metadata.is_file() || (executable && metadata.permissions().mode() & 0o111 == 0) {
        return Err("Invalid Copilot Linux artifact permissions".into());
    }
    Ok(())
}

fn verify_file(path: &Path, expected: &str, executable: bool) -> Result<(), String> {
    verify_path(path, executable)?;
    let mut file = File::open(path).map_err(|_| "Cannot open Copilot Linux artifact")?;
    let mut hash = Sha256::new();
    let mut block = [0; 64 * 1024];
    loop {
        let size = file.read(&mut block).map_err(|_| "Cannot hash Copilot Linux artifact")?;
        if size == 0 {
            break;
        }
        hash.update(&block[..size]);
    }
    if hex::encode(hash.finalize()) != expected {
        return Err("Copilot Linux artifact checksum differs".into());
    }
    Ok(())
}
