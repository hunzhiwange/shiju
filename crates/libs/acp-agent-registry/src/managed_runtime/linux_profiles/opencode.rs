//! Fixed OpenCode Linux runtime for native sessions with a current full-access grant.
use super::{Profile, Reviewed};
use crate::managed_runtime::{self, LINUX_GNU, Stage};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const AGENT: &str = "opencode";
const ENTRY: &str = "node_modules/opencode-ai/reviewed/opencode";
const LEGACY_LINK: &str = "node_modules/.bin/opencode";
const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/opencode/linux.json");
const PATCHER: &str =
    include_str!("../../../../../../patches/acp-model-source/opencode/apply-linux-skills.py");

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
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
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    package: String,
    patched_sha256: String,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid OpenCode Linux manifest".into())
}

fn target<'a>(manifest: &'a Manifest, arch: &str) -> Option<(u16, &'a Target)> {
    let (key, machine) = match arch {
        "x86_64" => ("x64", 62),
        "aarch64" => ("arm64", 183),
        _ => return None,
    };
    manifest.targets.get(key).map(|target| (machine, target))
}

fn supports_target() -> bool {
    LINUX_GNU
        && manifest().is_ok_and(|manifest| target(&manifest, std::env::consts::ARCH).is_some())
}

fn verified_entry(
    root: &Path,
    manifest: &Manifest,
    machine: u16,
    expected_digest: &str,
) -> Result<Option<PathBuf>, String> {
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve OpenCode runtime root".into()),
    };
    let runtime = root.join(&manifest.revision);
    if !managed_runtime::installed_runtime_exists(&runtime)? {
        return Ok(None);
    }
    let entry = runtime.join(ENTRY);
    let owner = unsafe { libc::geteuid() };
    for directory in entry.ancestors().skip(1).take_while(|path| path.starts_with(&runtime)) {
        let metadata =
            directory.symlink_metadata().map_err(|_| "Missing OpenCode runtime directory")?;
        if !metadata.is_dir() || metadata.uid() != owner || metadata.mode() & 0o7022 != 0 {
            return Err("Unsafe OpenCode runtime directory".into());
        }
    }
    let metadata = entry.symlink_metadata().map_err(|_| "Missing OpenCode Linux executable")?;
    if !metadata.is_file()
        || metadata.uid() != owner
        || metadata.nlink() != 1
        || metadata.mode() & 0o7022 != 0
        || metadata.mode() & 0o100 == 0
    {
        return Err("Unsafe OpenCode Linux executable".into());
    }
    let mut binary = File::open(&entry).map_err(|_| "Cannot open OpenCode Linux executable")?;
    let mut header = [0; 64];
    binary.read_exact(&mut header).map_err(|_| "Invalid OpenCode Linux ELF header")?;
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || !matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
        || u16::from_le_bytes([header[18], header[19]]) != machine
        || u32::from_le_bytes([header[20], header[21], header[22], header[23]]) != 1
        || u16::from_le_bytes([header[52], header[53]]) != 64
    {
        return Err("OpenCode Linux executable architecture or ELF header mismatch".into());
    }
    let mut digest = Sha256::new();
    digest.update(header);
    let mut buffer = [0; 64 * 1024];
    loop {
        let count =
            binary.read(&mut buffer).map_err(|_| "Cannot hash OpenCode Linux executable")?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    if hex::encode(digest.finalize()) != expected_digest {
        return Err("OpenCode Linux executable checksum mismatch".into());
    }
    Ok(Some(entry))
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = manifest()?;
    let (machine, target) = target(&manifest, std::env::consts::ARCH)
        .filter(|_| LINUX_GNU)
        .ok_or("Unsupported OpenCode Linux target")?;
    verified_entry(root, &manifest, machine, &target.patched_sha256)?
        .map(|entry| {
            let command =
                entry.into_os_string().into_string().map_err(|_| "Invalid OpenCode path")?;
            Ok((command, vec!["acp".into()]))
        })
        .transpose()
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let managed = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|path| path.iter().next())
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("opencode-") && name.contains("-model-source-"))
    };
    if !managed(command, root)
        && !root.canonicalize().is_ok_and(|root| {
            managed(command, &root)
                || command.canonicalize().is_ok_and(|entry| managed(&entry, &root))
        })
    {
        return Ok(());
    }
    if args != ["acp"] {
        return Err("Unexpected OpenCode Linux launch arguments".into());
    }
    let (entry, _) = discover(root)?.ok_or("Missing fixed OpenCode Linux installation")?;
    let entry = Path::new(&entry);
    let revision = manifest()?.revision;
    let matches_entry =
        [root.to_path_buf(), root.canonicalize().map_err(|_| "Invalid OpenCode runtime root")?]
            .iter()
            .any(|root| {
                let runtime = root.join(&revision);
                command == runtime.join(ENTRY) || command == runtime.join(LEGACY_LINK)
            });
    if !matches_entry || command.canonicalize().ok().as_deref() != Some(entry) {
        return Err("Unexpected OpenCode Linux launch path".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = managed_runtime::root(AGENT)?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let manifest = manifest()?;
    let (_, target) =
        target(&manifest, std::env::consts::ARCH).ok_or("Unsupported OpenCode Linux target")?;
    let stage = Stage::new(AGENT, &root)?;
    for (name, contents) in [("linux.json", MANIFEST), ("apply-linux-skills.py", PATCHER)] {
        fs::write(stage.0.join(name), contents)
            .map_err(|_| "Cannot stage OpenCode Linux installer")?;
    }
    let archive = stage.0.join("release.tgz");
    let patcher = stage.0.join("apply-linux-skills.py");
    let runtime = stage.0.join(&manifest.revision);
    let entry = runtime.join(ENTRY);
    let path_error = "Invalid OpenCode staging path";
    let url =
        format!("https://registry.npmjs.org/{0}/-/{0}-{1}.tgz", target.package, manifest.version);
    crate::install::run_installer(
        log,
        "下载 OpenCode Linux 固定制品",
        "/usr/bin/curl",
        &[
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--retry",
            "2",
            "--max-time",
            "240",
            "--output",
            archive.to_str().ok_or(path_error)?,
            &url,
        ],
    )
    .await?;
    crate::install::run_installer(
        log,
        "校验并修补 OpenCode Linux 制品",
        "python3",
        &[
            "-I",
            patcher.to_str().ok_or(path_error)?,
            "--archive",
            archive.to_str().ok_or(path_error)?,
            entry.to_str().ok_or(path_error)?,
        ],
    )
    .await?;
    discover(&stage.0)?.ok_or("Missing staged OpenCode Linux executable")?;
    managed_runtime::publish_linux_runtime(&runtime, &root.join(manifest.revision))?;
    discover(&root)?.ok_or("Missing installed OpenCode Linux executable")?;
    Ok(())
}

#[cfg(test)]
#[path = "opencode_linux_tests.rs"]
mod tests;
