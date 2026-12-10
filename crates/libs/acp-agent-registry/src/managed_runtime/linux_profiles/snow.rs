//! Pinned Snow Linux installation. Host-owned model and mount routes stay gated.
use super::{Profile, Reviewed};
use crate::managed_runtime::{self, LINUX_GNU, Stage};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const AGENT: &str = "snow";
pub(in crate::managed_runtime) const REVISION: &str = "snow-0.9.14-model-source-v5";
const ENTRY: &str = "node_modules/snow-ai/bundle/cli.mjs";
const PROJECTION: &str = "node_modules/snow-ai/bundle/shiju-mcp.mjs";
const LINK: &str = "node_modules/.bin/snow";
const MANIFEST: &str = include_str!("../../../../../../patches/acp-model-source/snow/linux.json");

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    patched: String,
    projection_sha256: String,
    ripgrep: RipgrepRelease,
}

#[derive(Deserialize)]
struct RipgrepRelease {
    version: String,
    integrity: String,
    entry_sha256: String,
    x86_64: Ripgrep,
    aarch64: Ripgrep,
}

#[derive(Deserialize)]
struct Ripgrep {
    package: String,
    integrity: String,
    sha256: String,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Snow Linux manifest".into())
}

fn target<'a>(manifest: &'a Manifest, arch: &str) -> Option<(u16, &'a Ripgrep)> {
    match arch {
        "x86_64" => Some((62, &manifest.ripgrep.x86_64)),
        "aarch64" => Some((183, &manifest.ripgrep.aarch64)),
        _ => None,
    }
}

fn supports_target() -> bool {
    LINUX_GNU && manifest().is_ok()
}

fn read_file(runtime: &Path, relative: &str, executable: bool) -> Result<Vec<u8>, String> {
    let path = runtime.join(relative);
    let metadata = path.symlink_metadata().map_err(|_| "Missing fixed Snow Linux artifact")?;
    if !metadata.is_file()
        || path.canonicalize().ok().as_ref() != Some(&path)
        || (executable && metadata.permissions().mode() & 0o111 == 0)
    {
        return Err("Unsafe fixed Snow Linux artifact path".into());
    }
    fs::read(path).map_err(|_| "Cannot read fixed Snow Linux artifact".into())
}

fn verify_digest(bytes: &[u8], expected: &str) -> Result<(), String> {
    if hex::encode(Sha256::digest(bytes)) != expected {
        return Err("Snow Linux artifact checksum mismatch".into());
    }
    Ok(())
}

fn verify_helper(bytes: &[u8], machine: u16, expected: &str) -> Result<(), String> {
    if bytes.len() < 64
        || &bytes[..7] != b"\x7fELF\x02\x01\x01"
        || u16::from_le_bytes([bytes[18], bytes[19]]) != machine
    {
        return Err("Snow Linux ripgrep architecture mismatch".into());
    }
    verify_digest(bytes, expected)
}

fn verify_runtime(root: &Path) -> Result<Option<PathBuf>, String> {
    let manifest = manifest()?;
    let (machine, helper) = target(&manifest, std::env::consts::ARCH)
        .filter(|_| LINUX_GNU)
        .ok_or("Unsupported Snow Linux target")?;
    let runtime = root.join(REVISION);
    if !managed_runtime::installed_runtime_exists(&runtime)? {
        return Ok(None);
    }
    let runtime = runtime.canonicalize().map_err(|_| "Cannot resolve Snow Linux runtime")?;
    let contract = managed_runtime::contract(AGENT).ok_or("Missing reviewed Snow contract")?;
    let package: serde_json::Value =
        serde_json::from_slice(&read_file(&runtime, "node_modules/snow-ai/package.json", false)?)
            .map_err(|_| "Invalid Snow Linux package metadata")?;
    if package["name"] != contract.package || package["version"] != contract.version {
        return Err("Snow Linux package identity mismatch".into());
    }
    let lock: serde_json::Value =
        serde_json::from_slice(&read_file(&runtime, "package-lock.json", false)?)
            .map_err(|_| "Invalid Snow Linux installation lock")?;
    let helper_dir = format!("node_modules/{}", helper.package);
    let packages = &lock["packages"];
    for (directory, version, integrity) in [
        ("node_modules/snow-ai", contract.version.as_str(), None),
        (
            "node_modules/@vscode/ripgrep",
            manifest.ripgrep.version.as_str(),
            Some(manifest.ripgrep.integrity.as_str()),
        ),
        (helper_dir.as_str(), manifest.ripgrep.version.as_str(), Some(helper.integrity.as_str())),
    ] {
        let package = &packages[directory];
        if package["version"] != version
            || integrity.is_some_and(|expected| package["integrity"] != expected)
        {
            return Err("Snow Linux archive identity mismatch".into());
        }
    }
    verify_digest(
        &read_file(&runtime, "node_modules/@vscode/ripgrep/lib/index.js", false)?,
        &manifest.ripgrep.entry_sha256,
    )?;
    verify_digest(&read_file(&runtime, ENTRY, true)?, &manifest.patched)?;
    verify_digest(&read_file(&runtime, PROJECTION, false)?, &manifest.projection_sha256)?;
    let binary = read_file(&runtime, &format!("{helper_dir}/bin/rg"), true)?;
    verify_helper(&binary, machine, &helper.sha256)?;
    let entry = runtime.join(ENTRY);
    if runtime.join(LINK).canonicalize().ok().as_ref() != Some(&entry) {
        return Err("Invalid fixed Snow Linux launcher".into());
    }
    Ok(Some(runtime))
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    verify_runtime(root)?
        .map(|runtime| {
            let command = runtime
                .join(LINK)
                .into_os_string()
                .into_string()
                .map_err(|_| "Invalid Snow executable path")?;
            Ok((command, vec!["--acp".into()]))
        })
        .transpose()
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let managed = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|path| path.iter().next()?.to_str())
            .is_some_and(|name| name.starts_with("snow-") && name.contains("-model-source-"))
    };
    if !managed(command, root)
        && !root.canonicalize().is_ok_and(|root| {
            managed(command, &root)
                || command.canonicalize().is_ok_and(|path| managed(&path, &root))
        })
    {
        return Ok(());
    }
    if args != ["--acp"] {
        return Err("Unexpected Snow Linux launch arguments".into());
    }
    let runtime = verify_runtime(root)?.ok_or("Missing fixed Snow Linux installation")?;
    if command.canonicalize().ok() != Some(runtime.join(ENTRY)) {
        return Err("Unexpected Snow Linux launch path".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = managed_runtime::root(AGENT)?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let stage = Stage::new(AGENT, &root)?;
    for (name, contents) in [
        ("linux.json", MANIFEST),
        ("contracts.json", managed_runtime::CONTRACTS),
        ("apply.py", include_str!("../../../../../../patches/acp-model-source/snow/apply.py")),
        ("patch.json", include_str!("../../../../../../patches/acp-model-source/snow/patch.json")),
        (
            "linux-mcp.mjs",
            include_str!("../../../../../../patches/acp-model-source/snow/linux-mcp.mjs"),
        ),
        (
            "install_linux.py",
            include_str!("../../../../../../patches/acp-model-source/snow/install_linux.py"),
        ),
    ] {
        fs::write(stage.0.join(name), contents).map_err(|_| "Cannot stage Snow Linux installer")?;
    }
    let installer = stage.0.join("install_linux.py");
    let runtime = stage.0.join(REVISION);
    crate::install::run_installer(
        log,
        "安装并校验 Snow Linux 固定制品",
        "python3",
        &[
            "-I",
            installer.to_str().ok_or("Invalid Snow staging path")?,
            runtime.to_str().ok_or("Invalid Snow staging path")?,
            std::env::consts::ARCH,
        ],
    )
    .await?;
    discover(&stage.0)?.ok_or("Missing staged Snow Linux installation")?;
    managed_runtime::publish_linux_runtime(&runtime, &root.join(REVISION))?;
    discover(&root)?.ok_or("Missing installed Snow Linux runtime")?;
    Ok(())
}

#[cfg(test)]
#[path = "snow_linux_tests.rs"]
mod tests;
