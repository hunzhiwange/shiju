//! Source-pinned, read-only Linux model runtime. Writeback and mounts are separate gates.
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

const MANIFEST: &str = include_str!("../../../../../../patches/acp-model-source/aionrs/linux.json");
const INSTALLER: &str =
    include_str!("../../../../../../patches/acp-model-source/aionrs/install_linux.py");
const PATCHES: &[(&str, &str)] = &[
    (
        "linux-readonly-entry.patch",
        include_str!(
            "../../../../../../patches/acp-model-source/aionrs/linux-readonly-entry.patch"
        ),
    ),
    (
        "read-only-skills.patch",
        include_str!("../../../../../../patches/acp-model-source/aionrs/read-only-skills.patch"),
    ),
    (
        "linux-mcp-call-id.patch",
        include_str!("../../../../../../patches/acp-model-source/aionrs/linux-mcp-call-id.patch"),
    ),
    (
        "linux-unix-relay.patch",
        include_str!("../../../../../../patches/acp-model-source/aionrs/linux-unix-relay.patch"),
    ),
];

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    discover_host: Some(discover),
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    version: String,
    revision: String,
    source_sha256: String,
    patches: BTreeMap<String, String>,
    prepared_tree_sha256: String,
    targets: BTreeMap<String, u16>,
    // Compiled review data, never populated from the installed build receipt.
    reviewed_engine_sha256: BTreeMap<String, String>,
}

fn manifest() -> Result<Manifest, String> {
    let manifest: Manifest =
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid AionRS Linux manifest")?;
    for (name, content) in PATCHES {
        if manifest.patches.get(*name) != Some(&hex::encode(Sha256::digest(content.as_bytes()))) {
            return Err("AionRS Linux patch identity mismatch".into());
        }
    }
    Ok(manifest)
}

fn native_target() -> String {
    format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
}

fn engine_pin<'a>(manifest: &'a Manifest, target: &str) -> Result<&'a str, String> {
    manifest
        .reviewed_engine_sha256
        .get(target)
        .filter(|digest| {
            digest.len() == 64
                && digest.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
                && digest.bytes().any(|byte| byte != b'0')
        })
        .map(String::as_str)
        .ok_or_else(|| "No independently reviewed AionRS Linux engine for this target".into())
}

fn supports_target() -> bool {
    managed_runtime::LINUX_GNU
        && manifest().is_ok_and(|m| {
            m.targets.contains_key(&native_target()) && engine_pin(&m, &native_target()).is_ok()
        })
}

fn hash_file(path: &Path, executable: bool) -> Result<String, String> {
    let metadata = path.symlink_metadata().map_err(|_| "Missing AionRS Linux artifact")?;
    if !metadata.is_file()
        || (executable && metadata.permissions().mode() & 0o111 == 0)
        || path.canonicalize().ok().as_deref() != Some(path)
    {
        return Err("Invalid AionRS Linux artifact path or permissions".into());
    }
    let mut input = fs::File::open(path).map_err(|_| "Cannot read AionRS Linux artifact")?;
    let mut result = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let count = input.read(&mut buffer).map_err(|_| "Cannot hash AionRS Linux artifact")?;
        if count == 0 {
            break;
        }
        result.update(&buffer[..count]);
    }
    Ok(hex::encode(result.finalize()))
}

fn packaged_bridge() -> Result<PathBuf, String> {
    let bridge = std::env::current_exe()
        .map_err(|_| "Missing ShiJu executable")?
        .with_file_name("aionrs-acp");
    bridge
        .canonicalize()
        .map_err(|_| "Packaged aionrs-acp is missing beside the ShiJu executable".into())
}

fn verify_elf(path: &Path, machine: u16) -> Result<(), String> {
    let mut input = fs::File::open(path).map_err(|_| "Missing AionRS Linux executable")?;
    let mut header = [0; 20];
    input.read_exact(&mut header).map_err(|_| "Invalid AionRS Linux ELF header")?;
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || u16::from_le_bytes([header[18], header[19]]) != machine
    {
        return Err("AionRS Linux ELF target mismatch".into());
    }
    Ok(())
}

fn verified_entry(
    root: &Path,
    m: &Manifest,
    target: &str,
    bridge_digest: &str,
) -> Result<Option<PathBuf>, String> {
    // Source identity and a locally editable receipt cannot attest the resulting ELF.
    // Fail closed until this build's reviewed per-target digest independently anchors it.
    let expected_engine = engine_pin(m, target)?;
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve AionRS Linux runtime root".into()),
    };
    let runtime = root.join(&m.revision);
    match runtime.symlink_metadata() {
        Ok(metadata) if metadata.is_dir() => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        _ => return Err("Invalid AionRS Linux runtime directory".into()),
    }
    let receipt_path = runtime.join("build-receipt.json");
    hash_file(&receipt_path, false)?;
    let receipt: serde_json::Value = serde_json::from_slice(
        &fs::read(&receipt_path).map_err(|_| "Missing AionRS Linux build receipt")?,
    )
    .map_err(|_| "Invalid AionRS Linux build receipt")?;
    if receipt["version"] != m.version
        || receipt["target"] != target
        || receipt["source_sha256"] != m.source_sha256
        || receipt["prepared_tree_sha256"] != m.prepared_tree_sha256
        || receipt["patches"]
            != serde_json::to_value(&m.patches).map_err(|_| "Invalid AionRS patches")?
        || receipt["sha256"] != bridge_digest
    {
        return Err("AionRS Linux build provenance mismatch".into());
    }
    let machine = *m.targets.get(target).ok_or("Unsupported AionRS Linux target")?;
    for (name, field) in [("aionrs-acp", "sha256"), ("aionrs", "engine_sha256")] {
        let entry = runtime.join(name);
        let actual = hash_file(&entry, true)?;
        if receipt[field] != actual || (name == "aionrs" && actual != expected_engine) {
            return Err("AionRS Linux executable checksum mismatch".into());
        }
        verify_elf(&entry, machine)?;
    }
    Ok(Some(runtime.join("aionrs-acp")))
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let m = manifest()?;
    // Missing installs do not require a packaged sibling merely to list defaults.
    if !root.join(&m.revision).try_exists().map_err(|_| "Cannot inspect AionRS Linux runtime")? {
        return Ok(None);
    }
    let digest = hash_file(&packaged_bridge()?, true)?;
    verified_entry(root, &m, &native_target(), &digest)?
        .map(|entry| Ok((entry.to_str().ok_or("Invalid AionRS Linux entry path")?.into(), vec![])))
        .transpose()
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let m = manifest()?;
    let owned = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|p| p.components().next())
            .is_some_and(|p| p.as_os_str().to_string_lossy().starts_with("aionrs-"))
    };
    let canonical = root.canonicalize().ok();
    if !owned(command, root)
        && !canonical.as_ref().is_some_and(|root| {
            owned(command, root) || command.canonicalize().is_ok_and(|p| owned(&p, root))
        })
    {
        return Ok(());
    }
    if !supports_target() || !args.is_empty() {
        return Err("Unexpected AionRS Linux target or launch arguments".into());
    }
    let (expected, _) = discover(root)?.ok_or("Missing AionRS Linux installation")?;
    if command != Path::new(&expected) && command != root.join(m.revision).join("aionrs-acp") {
        return Err("Unexpected AionRS Linux launch path".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let m = manifest()?;
    let root = managed_runtime::root("aionrs")?;
    if !supports_target() {
        return Err("Unsupported AionRS Linux target".into());
    }
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let bridge = packaged_bridge()?;
    let bridge_digest = hash_file(&bridge, true)?;
    verify_elf(
        &bridge,
        *m.targets.get(&native_target()).ok_or("Unsupported AionRS Linux target")?,
    )?;
    let stage = Stage::new("aionrs", &root)?;
    for (name, contents) in [("linux.json", MANIFEST), ("install_linux.py", INSTALLER)]
        .into_iter()
        .chain(PATCHES.iter().copied())
    {
        fs::write(stage.0.join(name), contents)
            .map_err(|_| "Cannot stage AionRS Linux installer")?;
    }
    let text = |p: &Path| p.to_str().map(str::to_owned).ok_or("Invalid AionRS Linux staging path");
    crate::install::run_installer(
        log,
        "Build pinned AionRS Linux read-only runtime",
        "python3",
        &[
            "-I",
            &text(&stage.0.join("install_linux.py"))?,
            "--output",
            &text(&stage.0)?,
            "--bridge",
            &text(&bridge)?,
        ],
    )
    .await?;
    verified_entry(&stage.0, &m, &native_target(), &bridge_digest)?
        .ok_or("Missing staged AionRS Linux runtime")?;
    managed_runtime::publish_linux_runtime(&stage.0.join(&m.revision), &root.join(&m.revision))?;
    discover(&root)?.ok_or("Missing installed AionRS Linux runtime")?;
    Ok(())
}

#[cfg(test)]
#[path = "aionrs_linux_tests.rs"]
mod tests;
