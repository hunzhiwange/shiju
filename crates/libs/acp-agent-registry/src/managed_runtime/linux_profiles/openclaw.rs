//! Pinned OpenClaw installation for the native ACP bridge.
use super::{Profile, Reviewed};
use crate::managed_runtime::{self, Stage};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const AGENT: &str = "openclaw";
const ENTRY: &str = "node_modules/.bin/openclaw";
const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/openclaw/linux.json");

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target: || target().is_ok(),
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Target {
    elf_machine: u16,
    native_packages: BTreeMap<String, NativePackage>,
}

#[derive(Deserialize)]
struct NativePackage {
    version: String,
    integrity: String,
    files: BTreeMap<String, String>,
}

fn target() -> Result<Target, String> {
    if !managed_runtime::LINUX_GNU {
        return Err("OpenClaw requires Linux GNU x86_64 or aarch64".into());
    }
    let mut manifest: PlatformManifest =
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid OpenClaw Linux manifest")?;
    manifest
        .targets
        .remove(&format!("{}-unknown-linux-gnu", std::env::consts::ARCH))
        .ok_or_else(|| "No fixed OpenClaw artifact for this architecture".into())
}

#[derive(Deserialize)]
struct PlatformManifest {
    targets: BTreeMap<String, Target>,
}

pub(in crate::managed_runtime) fn revision(contract: &managed_runtime::Contract) -> String {
    format!("openclaw-{}-linux-cli-v1", contract.version)
}

fn regular_file(directory: &Path, relative: &Path) -> Result<PathBuf, String> {
    let path = directory.join(relative);
    if !path.symlink_metadata().is_ok_and(|metadata| metadata.is_file())
        || path.canonicalize().ok().as_ref() != Some(&path)
    {
        return Err("OpenClaw Linux artifact is missing or redirected".into());
    }
    Ok(path)
}

fn read_json(directory: &Path, relative: &Path) -> Result<serde_json::Value, String> {
    let path = regular_file(directory, relative)?;
    let bytes = fs::read(path).map_err(|_| "Cannot read OpenClaw Linux package metadata")?;
    serde_json::from_slice(&bytes).map_err(|_| "Invalid OpenClaw Linux package metadata".into())
}

fn native_elf_matches(bytes: &[u8], machine: u16) -> bool {
    bytes.len() == 64
        && bytes.starts_with(b"\x7fELF\x02\x01\x01")
        && bytes[16..20] == [3, 0, machine as u8, (machine >> 8) as u8]
}

fn verify_native(directory: &Path, target: &Target) -> Result<(), String> {
    let lock = read_json(directory, Path::new("package-lock.json"))?;
    for (name, expected) in &target.native_packages {
        let relative = format!("node_modules/{name}");
        let package = Path::new(&relative);
        let metadata = read_json(directory, &package.join("package.json"))?;
        if metadata["name"].as_str() != Some(name.as_str())
            || metadata["version"].as_str() != Some(expected.version.as_str())
            || lock["packages"][relative.as_str()]["integrity"].as_str()
                != Some(expected.integrity.as_str())
        {
            return Err("OpenClaw Linux native package identity mismatch".into());
        }
        for (name, expected_sha) in &expected.files {
            let path = regular_file(directory, &package.join(name))?;
            let mut binary =
                fs::File::open(path).map_err(|_| "Cannot read OpenClaw Linux binary")?;
            let mut header = [0; 64];
            binary.read_exact(&mut header).map_err(|_| "Invalid OpenClaw Linux ELF header")?;
            if !native_elf_matches(&header, target.elf_machine) {
                return Err("OpenClaw Linux binary architecture mismatch".into());
            }
            let mut digest = Sha256::new();
            digest.update(header);
            let mut buffer = [0; 32 * 1024];
            loop {
                let count =
                    binary.read(&mut buffer).map_err(|_| "Cannot hash OpenClaw Linux binary")?;
                if count == 0 {
                    break;
                }
                digest.update(&buffer[..count]);
            }
            if hex::encode(digest.finalize()) != *expected_sha {
                return Err("OpenClaw Linux binary checksum mismatch".into());
            }
        }
    }
    Ok(())
}

fn verified_command(
    directory: &Path,
    contract: &managed_runtime::Contract,
) -> Result<(String, Vec<String>), String> {
    // The runtime itself may not be redirected, even if its parent is an alias.
    if !managed_runtime::installed_runtime_exists(directory)? {
        return Err("Fixed OpenClaw Linux runtime is absent".into());
    }
    let canonical =
        directory.canonicalize().map_err(|_| "Cannot resolve OpenClaw Linux runtime")?;
    let package = Path::new("node_modules").join(&contract.package);
    regular_file(&canonical, &package.join("package.json"))?;
    for file in contract.files.keys() {
        regular_file(&canonical, &package.join(file))?;
    }
    let entry = canonical.join(ENTRY);
    let bin = canonical.join("node_modules/.bin");
    let expected_link = Path::new("..").join(&contract.package).join(&contract.bin);
    if bin.canonicalize().ok().as_ref() != Some(&bin)
        || fs::read_link(&entry).ok().as_ref() != Some(&expected_link)
        || !entry.metadata().is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
    {
        return Err("Invalid fixed OpenClaw Linux launcher".into());
    }
    verify_native(&canonical, &target()?)?;
    managed_runtime::reviewed_command_at(AGENT, directory, contract)
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let contract = managed_runtime::contract(AGENT).ok_or("Missing OpenClaw release contract")?;
    let directory = root.join(revision(&contract));
    if !managed_runtime::installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    verified_command(&directory, &contract).map(Some)
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let contract = managed_runtime::contract(AGENT).ok_or("Missing OpenClaw release contract")?;
    let revision = revision(&contract);
    let directory = root.join(&revision);
    let canonical = root.canonicalize().ok().map(|root| root.join(&revision));
    let resolved = command.canonicalize().ok();
    let directories = [Some(directory.as_path()), canonical.as_deref()];
    if !directories.into_iter().flatten().any(|base| {
        command.starts_with(base) || resolved.as_ref().is_some_and(|path| path.starts_with(base))
    }) {
        return Ok(());
    }
    if args != ["acp"] || !directories.into_iter().flatten().any(|base| command == base.join(ENTRY))
    {
        return Err("Unexpected fixed OpenClaw Linux launch".into());
    }
    verified_command(&directory, &contract).map(|_| ())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = managed_runtime::root(AGENT)?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let contract = managed_runtime::contract(AGENT).ok_or("Missing OpenClaw release contract")?;
    let stage = Stage::new(AGENT, &root)?;
    let assets = &stage.0;
    let stage_runtime = assets.join(revision(&contract));
    fs::create_dir(assets.join(AGENT)).map_err(|_| "Cannot stage OpenClaw Linux assets")?;
    for (path, payload) in [
        ("contracts.json", include_str!("../contracts.json")),
        ("install.py", include_str!("../install.py")),
        ("openclaw/linux.json", MANIFEST),
        (
            "openclaw/install-linux.py",
            include_str!("../../../../../../patches/acp-model-source/openclaw/install-linux.py"),
        ),
        (
            "openclaw/apply.py",
            include_str!("../../../../../../patches/acp-model-source/openclaw/apply.py"),
        ),
        (
            "openclaw/patch.json",
            include_str!("../../../../../../patches/acp-model-source/openclaw/patch.json"),
        ),
        (
            "openclaw/coexistence-candidate.json",
            include_str!(
                "../../../../../../patches/acp-model-source/openclaw/coexistence-candidate.json"
            ),
        ),
    ] {
        fs::write(assets.join(path), payload).map_err(|_| "Cannot stage OpenClaw Linux assets")?;
    }
    let script = assets.join("openclaw/install-linux.py");
    crate::install::run_installer(
        log,
        "安装 OpenClaw Linux 固定版本",
        "python3",
        &[
            "-I",
            script.to_str().ok_or("Invalid OpenClaw installer path")?,
            assets.to_str().ok_or("Invalid OpenClaw staging path")?,
            stage_runtime.to_str().ok_or("Invalid OpenClaw runtime path")?,
        ],
    )
    .await?;
    verified_command(&stage_runtime, &contract)?;
    managed_runtime::publish_linux_runtime(&stage_runtime, &root.join(revision(&contract)))?;
    discover(&root)?.ok_or("Published OpenClaw Linux runtime is missing")?;
    Ok(())
}

#[cfg(test)]
#[path = "openclaw_linux_tests.rs"]
mod tests;
