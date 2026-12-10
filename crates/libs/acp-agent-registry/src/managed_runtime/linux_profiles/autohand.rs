//! Locked Linux installation for AutoHand's native model source.
use super::{Profile, Reviewed};
use crate::managed_runtime::{Stage, publish_linux_runtime, root};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, os::unix::fs::MetadataExt, path::Path};

const AGENT: &str = "autohand";
const REVISION: &str = "autohand-0.9.11-linux";
const SHIM: &str = "node_modules/.bin/autohand";
const PACKAGE: &str = "node_modules/autohand-cli";
const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/autohand/linux-artifact.json");
const LOCK: &str =
    include_str!("../../../../../../patches/acp-model-source/autohand/package-lock.json");

pub(super) const PROFILE: Profile = Profile::ReviewedLocal(&Reviewed {
    supports_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    autohand: Artifact,
}

#[derive(Deserialize)]
struct Artifact {
    bin: String,
    lock_sha256: String,
    files: BTreeMap<String, String>,
}

fn artifact() -> Result<Artifact, String> {
    serde_json::from_str::<Manifest>(MANIFEST)
        .map(|manifest| manifest.autohand)
        .map_err(|_| "Invalid AutoHand Linux artifact manifest".into())
}

fn supports_target() -> bool {
    cfg!(target_env = "gnu") && matches!(std::env::consts::ARCH, "x86_64" | "aarch64")
}

pub(in crate::managed_runtime) fn runtime_name(arch: &str) -> String {
    format!("{REVISION}-{arch}-native-v1")
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    if !supports_target() {
        return Ok(None);
    }
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve AutoHand runtime root".into()),
    };
    let directory = root.join(runtime_name(std::env::consts::ARCH));
    match directory.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(meta)
            if meta.is_dir()
                && meta.mode() & 0o777 == 0o700
                && meta.uid() == unsafe { libc::geteuid() } => {}
        _ => return Err("Invalid AutoHand runtime directory".into()),
    }
    let artifact = artifact()?;
    let package = directory.join(PACKAGE);
    verify_file(&directory.join("package-lock.json"), &artifact.lock_sha256)?;
    for (name, digest) in &artifact.files {
        verify_file(&package.join(name), digest)?;
    }
    let entry = package.join(&artifact.bin);
    let shim = directory.join(SHIM);
    if shim.canonicalize().ok().as_ref() != Some(&entry)
        || !entry.metadata().is_ok_and(|meta| meta.mode() & 0o100 != 0)
    {
        return Err("AutoHand executable does not match the pinned npm entry".into());
    }
    let command = shim.to_str().ok_or("AutoHand entry path is not Unicode")?;
    Ok(Some((command.into(), vec!["--acp".into()])))
}

fn verify_file(path: &Path, digest: &str) -> Result<(), String> {
    if path.canonicalize().ok().as_deref() != Some(path)
        || !path.symlink_metadata().is_ok_and(|meta| meta.is_file() && meta.nlink() == 1)
    {
        return Err("AutoHand artifact is missing or redirected".into());
    }
    let bytes = fs::read(path).map_err(|_| "Cannot read AutoHand artifact")?;
    if hex::encode(Sha256::digest(bytes)) != digest {
        return Err("AutoHand artifact checksum mismatch".into());
    }
    Ok(())
}

fn owns_command(root: &Path, command: &Path) -> bool {
    command
        .strip_prefix(root)
        .ok()
        .and_then(|path| path.iter().next())
        .and_then(|directory| directory.to_str())
        .is_some_and(|directory| directory.starts_with("autohand-"))
}

fn reviewed_args(args: &[String]) -> bool {
    args == ["--acp"]
        || args
            == [
                "--acp",
                "--set",
                "features.codeMode=false",
                "--set",
                "ui.completionReportEnabled=false",
            ]
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let canonical_command = command.canonicalize().ok();
    if !owns_command(root, command)
        && !root.canonicalize().is_ok_and(|base| {
            owns_command(&base, command)
                || canonical_command.as_deref().is_some_and(|path| owns_command(&base, path))
        })
    {
        return Ok(());
    }
    let (entry, _) =
        discover(root)?.ok_or("No pinned AutoHand runtime for the current Linux target")?;
    if command == Path::new(&entry) && reviewed_args(args) {
        Ok(())
    } else {
        Err("Unexpected AutoHand Linux ACP entry or arguments".into())
    }
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root(AGENT)?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let stage = Stage::new(AGENT, &root)?;
    let assets = stage.0.canonicalize().map_err(|_| "Cannot resolve AutoHand install stage")?;
    let revision = runtime_name(std::env::consts::ARCH);
    let runtime = assets.join(&revision);
    let installer = assets.join("install.py");
    let path = |name| assets.join(name);
    fs::create_dir(path("autohand")).map_err(|_| "Cannot stage AutoHand patches")?;
    for (name, contents) in [
        ("install.py", include_str!("../install.py")),
        ("contracts.json", MANIFEST),
        ("autohand-lock.json", LOCK),
        (
            "autohand/apply.py",
            include_str!("../../../../../../patches/acp-model-source/autohand/apply-linux.py"),
        ),
        (
            "autohand/patch.py",
            include_str!("../../../../../../patches/acp-model-source/autohand/apply.py"),
        ),
        (
            "autohand/session-boundary.mjs",
            include_str!(
                "../../../../../../patches/acp-model-source/autohand/session-boundary.mjs"
            ),
        ),
        (
            "autohand/linux-mcp-boundary.mjs",
            include_str!(
                "../../../../../../patches/acp-model-source/autohand/linux-mcp-boundary.mjs"
            ),
        ),
    ] {
        fs::write(path(name), contents).map_err(|_| "Cannot write AutoHand installer assets")?;
    }
    let python = crate::python::require_python().await?;
    crate::install::run_installer(
        log,
        "安装固定版 AutoHand Linux CLI",
        "/usr/bin/env",
        &[
            "npm_config_global=false",
            &python,
            "-I",
            installer.to_str().ok_or("Invalid installer path")?,
            assets.to_str().ok_or("Invalid staging path")?,
            runtime.to_str().ok_or("Invalid runtime path")?,
            AGENT,
        ],
    )
    .await?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))
        .map_err(|_| "Cannot protect AutoHand runtime directory")?;
    discover(&assets)?.ok_or("Pinned AutoHand runtime was not staged")?;
    publish_linux_runtime(&runtime, &root.join(revision))?;
    discover(&root)?.ok_or("Pinned AutoHand runtime was not installed")?;
    Ok(())
}

#[cfg(test)]
#[path = "autohand_tests.rs"]
mod tests;
