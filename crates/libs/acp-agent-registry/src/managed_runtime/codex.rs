//! Linux-only verification for the pinned Codex bridge and its engine.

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
    CONTRACTS, Stage, installed_runtime_exists,
    linux_profiles::{Profile, Reviewed},
    publish_linux_runtime, root,
};

const REVISION: &str = "codex-2.5.0-linux-cli-v1";
const LAUNCHER: &str = "codex-acp";
const INSTALLER: &str =
    include_str!("../../../../../patches/acp-model-source/codex/install_linux.py");
const MODEL_PATCH: &str = include_str!(
    "../../../../../patches/acp-model-source/codex/codex-acp-2.5.0-model-source.patch"
);
const ENGINE_PATCH: &str = include_str!(
    "../../../../../patches/acp-model-source/codex/codex-acp-2.5.0-linux-engine.patch"
);

pub(super) const PROFILE: Profile = Profile::ReviewedLocal(&Reviewed {
    supports_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

const MANIFEST: &str =
    include_str!("../../../../../patches/acp-model-source/codex/linux-engine.json");
const BRIDGE: &str = "@agentclientprotocol/codex-acp/dist/index.js";
const WRAPPER: &str = "@openai/codex/bin/codex.js";

#[derive(Deserialize)]
struct Manifest {
    bridge_sha256: String,
    wrapper_sha256: String,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    package: String,
    vendor: String,
    files: BTreeMap<String, String>,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST)
        .map_err(|_| "Invalid reviewed Codex Linux artifact manifest".into())
}

fn supports_target() -> bool {
    super::LINUX_GNU
        && manifest().is_ok_and(|manifest| {
            manifest.targets.contains_key(&format!("{}-unknown-linux-gnu", std::env::consts::ARCH))
        })
}

fn launcher() -> Result<String, String> {
    let manifest = manifest()?;
    let target = manifest
        .targets
        .get(&format!("{}-unknown-linux-gnu", std::env::consts::ARCH))
        .ok_or("Missing reviewed Codex Linux target")?;
    // The upstream bridge honors CODEX_PATH in CLI-local mode. Pin it only
    // for the owned launcher so explicit external CLI configurations stay intact.
    Ok(format!(
        "#!/bin/sh\nset -eu\nbase=${{0%/*}}\nunset NODE_OPTIONS NODE_PATH\nexport CODEX_PATH=\"$base/node_modules/{}/{}/bin/codex\"\nexec node \"$base/node_modules/{BRIDGE}\" \"$@\"\n",
        target.package, target.vendor,
    ))
}

fn verified_command(directory: &Path) -> Result<PathBuf, String> {
    verify(directory)?;
    let directory = directory.canonicalize().map_err(|_| "Invalid Codex runtime path")?;
    let command = directory.join(LAUNCHER);
    verify_file(&command, &hex::encode(Sha256::digest(launcher()?)), true)?;
    Ok(command)
}

fn discover(runtime_root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let directory = runtime_root.join(REVISION);
    if !supports_target() || !installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let command = verified_command(&directory)?;
    Ok(Some((command.to_str().ok_or("Invalid Codex launcher path")?.into(), Vec::new())))
}

fn verify_launch(runtime_root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let directory = runtime_root.join(REVISION);
    let canonical_directory = runtime_root.canonicalize().ok().map(|root| root.join(REVISION));
    let in_runtime = |path: &Path| {
        path.starts_with(&directory)
            || canonical_directory.as_ref().is_some_and(|directory| path.starts_with(directory))
    };
    if !in_runtime(command) && !command.canonicalize().ok().as_deref().is_some_and(in_runtime) {
        return Ok(());
    }
    if !supports_target() {
        return Err("No reviewed Codex runtime for this Linux target".into());
    }
    if !args.is_empty() {
        return Err("Unexpected fixed Codex Linux ACP arguments".into());
    }
    let (expected, _) = discover(runtime_root)?.ok_or("Fixed Codex Linux executable is missing")?;
    if command != Path::new(&expected) && command != directory.join(LAUNCHER) {
        return Err("Codex Linux launch requires the fixed entry".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    log.step("检查 Codex 托管运行时");
    let runtime_root = root("codex")?;
    if discover(&runtime_root)?.is_some() {
        return Ok(());
    }
    let stage = Stage::new("codex", &runtime_root)?;
    let directory = stage.0.canonicalize().map_err(|_| "Cannot resolve Codex staging path")?;
    let runtime = directory.join(REVISION);
    for (name, content) in [
        ("install_linux.py", INSTALLER),
        ("contracts.json", CONTRACTS),
        ("linux-engine.json", MANIFEST),
        ("codex-acp-2.5.0-model-source.patch", MODEL_PATCH),
        ("codex-acp-2.5.0-linux-engine.patch", ENGINE_PATCH),
    ] {
        fs::write(directory.join(name), content)
            .map_err(|_| "Cannot stage Codex Linux installer")?;
    }
    let script = directory.join("install_linux.py");
    let contracts = directory.join("contracts.json");
    crate::install::run_installer(
        log,
        "安装固定版本 Codex",
        "python3",
        &[
            "-I",
            script.to_str().ok_or("Invalid Codex installer path")?,
            runtime.to_str().ok_or("Invalid Codex staging runtime path")?,
            directory.to_str().ok_or("Invalid Codex staging assets path")?,
            contracts.to_str().ok_or("Invalid Codex contracts path")?,
        ],
    )
    .await?;
    let command = runtime.join(LAUNCHER);
    fs::write(&command, launcher()?).map_err(|_| "Cannot stage Codex launcher")?;
    fs::set_permissions(&command, fs::Permissions::from_mode(0o700))
        .map_err(|_| "Cannot make Codex launcher executable")?;
    log.step("校验并发布 Codex 托管运行时");
    verified_command(&runtime)?;
    publish_linux_runtime(&runtime, &runtime_root.join(REVISION))
}

/// Match the installer and Node wrapper on native architecture. Only Linux GNU
/// x64 and ARM64 satisfy the reviewed artifact contract.
pub(super) fn verify(directory: &Path) -> Result<PathBuf, String> {
    let (target, machine) = match std::env::consts::ARCH {
        "x86_64" => ("x86_64-unknown-linux-gnu", 62),
        "aarch64" => ("aarch64-unknown-linux-gnu", 183),
        _ => return Err("Unsupported managed Codex Linux architecture".into()),
    };
    let manifest = manifest()?;
    let target = manifest.targets.get(target).ok_or("Missing reviewed Codex Linux target")?;
    let parent = directory.parent().ok_or("Missing managed Codex runtime parent")?;
    let name = directory.file_name().ok_or("Missing managed Codex runtime directory")?;
    let canonical_parent =
        parent.canonicalize().map_err(|_| "Missing managed Codex runtime parent")?;
    let modules = canonical_parent.join(name).join("node_modules");

    let bridge = modules.join(BRIDGE);
    verify_file(&bridge, &manifest.bridge_sha256, false)?;
    verify_file(&modules.join(WRAPPER), &manifest.wrapper_sha256, false)?;
    let engine = modules.join(&target.package);
    for (file, hash) in &target.files {
        verify_file(&engine.join(file), hash, file != "package.json")?;
    }
    let executable = format!("{}/bin/codex", target.vendor);
    if !target.files.contains_key(&executable) {
        return Err("Missing reviewed Codex Linux engine digest".into());
    }
    let mut header = [0; 64];
    File::open(engine.join(executable))
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|_| "Cannot read reviewed Codex Linux engine header")?;
    if !matches_engine(&header, machine) {
        return Err("Reviewed Codex engine does not match the Linux architecture".into());
    }
    Ok(bridge)
}

fn matches_engine(header: &[u8; 64], machine: u16) -> bool {
    header.starts_with(b"\x7fELF\x02\x01\x01")
        && matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
        && u16::from_le_bytes([header[18], header[19]]) == machine
        && header[20..24] == [1, 0, 0, 0]
        && header[52..54] == [64, 0]
}

fn verify_file(path: &Path, expected: &str, executable: bool) -> Result<(), String> {
    if path.canonicalize().ok().as_deref() != Some(path) {
        return Err("A reviewed Codex Linux artifact is missing or redirected".into());
    }
    let metadata = path.metadata().map_err(|_| "Cannot stat reviewed Codex Linux artifact")?;
    if !metadata.is_file() || (executable && metadata.permissions().mode() & 0o111 == 0) {
        return Err("Invalid reviewed Codex Linux artifact permissions".into());
    }
    let mut file = File::open(path).map_err(|_| "Cannot open reviewed Codex Linux artifact")?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count =
            file.read(&mut buffer).map_err(|_| "Cannot hash reviewed Codex Linux artifact")?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    if hex::encode(digest.finalize()) != expected {
        return Err("Reviewed Codex Linux artifact checksum mismatch".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "codex_tests.rs"]
mod tests;
