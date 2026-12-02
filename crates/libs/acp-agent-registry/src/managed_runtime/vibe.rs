//! Identity checks for the GNU Vibe runtime staged from the architecture's wheel.
use super::{
    CONTRACTS, LINUX_GNU, Stage, installed_runtime_exists,
    linux_profiles::{Profile, Reviewed},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub(super) const MANIFEST: &str =
    include_str!("../../../../../patches/acp-model-source/vibe/linux.json");
pub(super) const LAUNCHER: &str =
    include_str!("../../../../../patches/acp-model-source/vibe/launcher.sh");
pub(super) const INSTALLER: &str =
    include_str!("../../../../../patches/acp-model-source/vibe/install_linux.py");
pub(super) const APPROVAL_PATCH: &str =
    include_str!("../../../../../patches/acp-model-source/vibe/linux-host-approval.patch");

#[derive(Deserialize)]
struct LinuxManifest {
    version: String,
    revision: String,
    entry: String,
    launcher_sha256: String,
    approval_files: BTreeMap<String, ApprovalFile>,
    targets: BTreeMap<String, LinuxArtifact>,
}

#[derive(Deserialize)]
struct ApprovalFile {
    after: String,
}

#[derive(Deserialize)]
struct LinuxArtifact {
    files: BTreeMap<String, String>,
}

/// The directory comes from the host's versioned install or installer staging.
fn verify_linux(
    directory: &Path,
    manifest: &LinuxManifest,
    patched_sources: &BTreeMap<String, String>,
) -> Result<PathBuf, String> {
    let artifact = manifest
        .target(std::env::consts::ARCH)
        .filter(|_| LINUX_GNU)
        .ok_or("Unsupported Vibe Linux architecture")?;
    if !installed_runtime_exists(directory)? {
        return Err("Missing Vibe Linux installation".into());
    }
    // SAFETY: geteuid has no preconditions and identifies the gateway user.
    let uid = unsafe { libc::geteuid() };
    if !directory.symlink_metadata().is_ok_and(|metadata| {
        metadata.is_dir() && metadata.uid() == uid && metadata.permissions().mode() & 0o077 == 0
    }) {
        return Err("Vibe Linux runtime directory must be private".into());
    }
    let runtime = directory.canonicalize().map_err(|_| "Missing Vibe Linux installation")?;
    let entry = runtime.join(&manifest.entry);
    verify_file(&entry, &manifest.launcher_sha256)?;
    let site = runtime.join("lib/python3.12/site-packages");
    for (name, digest) in patched_sources.iter().chain(&artifact.files) {
        let digest = manifest.approval_files.get(name).map_or(digest, |file| &file.after);
        verify_file(&site.join(name), digest)?;
    }
    for (name, file) in &manifest.approval_files {
        if !patched_sources.contains_key(name) {
            verify_file(&site.join(name), &file.after)?;
        }
    }
    for program in [&entry, &runtime.join("bin/python")] {
        if !fs::metadata(program).is_ok_and(|meta| {
            let mode = meta.permissions().mode();
            meta.is_file() && mode & 0o111 != 0 && mode & 0o022 == 0
        }) {
            return Err("Vibe Linux entry or interpreter is not executable".into());
        }
    }
    Ok(entry)
}

fn verify_file(path: &Path, expected: &str) -> Result<(), String> {
    if path.canonicalize().ok().as_deref() != Some(path)
        || !path
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o022 == 0)
    {
        return Err("Vibe Linux artifact is missing or redirected".into());
    }
    let mut file = File::open(path).map_err(|_| "Missing Vibe Linux artifact")?;
    let mut hash = Sha256::new();
    let mut block = [0; 64 * 1024];
    loop {
        let size = file.read(&mut block).map_err(|_| "Could not hash Vibe Linux artifact")?;
        if size == 0 {
            break;
        }
        hash.update(&block[..size]);
    }
    if hex::encode(hash.finalize()) != expected {
        return Err("Vibe Linux artifact checksum mismatch".into());
    }
    Ok(())
}

impl LinuxManifest {
    fn load() -> Result<Self, String> {
        let manifest: Self =
            serde_json::from_str(MANIFEST).map_err(|_| "Invalid Vibe Linux artifact manifest")?;
        let contract = super::contract("vibe").ok_or("Missing Vibe runtime contract")?;
        if manifest.version != contract.version {
            return Err("Vibe Linux artifact version mismatch".into());
        }
        Ok(manifest)
    }

    fn target(&self, arch: &str) -> Option<&LinuxArtifact> {
        self.targets.get(&format!("{arch}-unknown-linux-gnu"))
    }
}

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

fn supports_target() -> bool {
    LINUX_GNU
        && LinuxManifest::load()
            .is_ok_and(|manifest| manifest.target(std::env::consts::ARCH).is_some())
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = LinuxManifest::load()?;
    let directory = root.join(&manifest.revision);
    if !installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let contract = super::contract("vibe").ok_or("Missing Vibe runtime contract")?;
    let entry = verify_linux(&directory, &manifest, &contract.files)?;
    let entry = entry.into_os_string().into_string().map_err(|_| "Invalid Vibe executable path")?;
    Ok(Some((entry, vec![])))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let owned = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|relative| relative.iter().next()?.to_str())
            .is_some_and(|name| name.starts_with("vibe-") && name.contains("-model-source-"))
    };
    if !owned(command, root)
        && !root.canonicalize().is_ok_and(|root| {
            owned(command, &root) || command.canonicalize().is_ok_and(|path| owned(&path, &root))
        })
    {
        return Ok(());
    }
    if !supports_target() || !args.is_empty() {
        return Err("Unsupported fixed Vibe Linux launch".into());
    }
    let manifest = LinuxManifest::load()?;
    let (entry, _) = discover(root)?.ok_or("Missing fixed Vibe Linux installation")?;
    // The launcher locates Python relative to argv[0], so a symlink from
    // another directory would change which interpreter it starts.
    let configured = root.join(manifest.revision).join(manifest.entry);
    if command != Path::new(&entry) && command != configured.as_path() {
        return Err("Unexpected fixed Vibe Linux executable path".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = super::root("vibe")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let manifest = LinuxManifest::load()?;
    let uv = crate::install::ensure_uv(log).await?;
    let stage = Stage::new("vibe", &root)?;
    let assets = stage.0.join("assets");
    fs::create_dir_all(assets.join("vibe")).map_err(|_| "Cannot stage Vibe installer")?;
    for (name, contents) in [
        ("contracts.json", CONTRACTS),
        ("vibe/linux.json", MANIFEST),
        ("vibe/install_linux.py", INSTALLER),
        ("vibe/launcher.sh", LAUNCHER),
        ("vibe/linux-host-approval.patch", APPROVAL_PATCH),
        (
            "vibe/apply_patch.py",
            include_str!("../../../../../docs/shiju/acp-model-source/evidence/vibe/apply_patch.py"),
        ),
        (
            "vibe/upstream-hashes.json",
            include_str!(
                "../../../../../docs/shiju/acp-model-source/evidence/vibe/upstream-hashes.json"
            ),
        ),
        (
            "vibe/mistral-vibe-3.0.4-session-binding.patch",
            include_str!(
                "../../../../../docs/shiju/acp-model-source/evidence/vibe/mistral-vibe-3.0.4-session-binding.patch"
            ),
        ),
    ] {
        fs::write(assets.join(name), contents).map_err(|_| "Cannot write Vibe installer assets")?;
    }
    let installer = assets.join("vibe/install_linux.py");
    let staged = stage.0.join(&manifest.revision);
    crate::install::run_installer(
        log,
        "安装并校验 Vibe Linux 固定制品",
        "python3",
        &[
            "-I",
            installer.to_str().ok_or("Invalid Vibe installer path")?,
            assets.to_str().ok_or("Invalid Vibe assets path")?,
            staged.to_str().ok_or("Invalid Vibe runtime path")?,
            &uv,
        ],
    )
    .await?;
    discover(&stage.0)?.ok_or("Missing staged Vibe Linux runtime")?;
    super::publish_linux_runtime(&staged, &root.join(manifest.revision))?;
    discover(&root)?.ok_or("Missing published Vibe Linux runtime")?;
    Ok(())
}

#[cfg(test)]
#[path = "vibe_linux_tests.rs"]
mod tests;
