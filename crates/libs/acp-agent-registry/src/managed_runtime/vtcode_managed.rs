//! Reviewed GNU payloads share the stock installer but never trust candidate receipts alone.
use super::super::{
    Stage, linux_cli,
    linux_profiles::{Profile, Reviewed},
    publish_linux_runtime, root,
};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub(super) const PROFILE: Profile = Profile::ReviewedLocal(&Reviewed {
    supports_target: || true,
    discover: discover_native,
    discover_host: Some(discover),
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    version: String,
    managed_source_candidate: Value,
    managed_runtime: Runtime,
}
#[derive(Deserialize)]
struct Runtime {
    directory: String,
    packaged_directory: String,
    targets: BTreeMap<String, Review>,
}
#[derive(Deserialize)]
struct Review {
    executable_sha256: Option<String>,
    build_receipt_sha256: Option<String>,
    isolation_receipt_sha256: Option<String>,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(super::LINUX_CLI_CONTRACT)
        .map_err(|_| "Invalid VT Code Linux contract".into())
}
fn target() -> String {
    format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
}
fn reviewed(review: &Review) -> bool {
    [&review.executable_sha256, &review.build_receipt_sha256, &review.isolation_receipt_sha256]
        .into_iter()
        .all(|digest| {
            digest.as_ref().is_some_and(|value| {
                value.len() == 64
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
            })
        })
}
fn private_directory(path: &Path) -> Result<(), String> {
    let metadata = path.symlink_metadata().map_err(|_| "Missing VT Code managed directory")?;
    if !metadata.is_dir()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o7777 != 0o700
    {
        return Err("VT Code managed directory must be private and owned".into());
    }
    Ok(())
}
fn verified_file(path: &Path, expected: &str, executable: bool) -> Result<Vec<u8>, String> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "Cannot open VT Code managed member")?;
    let metadata = file.metadata().map_err(|_| "Cannot inspect VT Code managed member")?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o7022 != 0
        || (metadata.mode() & 0o111 != 0) != executable
    {
        return Err("Invalid VT Code managed member metadata".into());
    }
    let mut hash = Sha256::new();
    let mut content = Vec::new();
    let mut buffer = [0u8; 65536];
    loop {
        let size = file.read(&mut buffer).map_err(|_| "Cannot read VT Code managed member")?;
        if size == 0 {
            break;
        }
        hash.update(&buffer[..size]);
        // Only the small receipts need to be parsed; don't retain the ELF in memory.
        if !executable {
            if content.len() + size > 1024 * 1024 {
                return Err("VT Code receipt exceeds limit".into());
            }
            content.extend_from_slice(&buffer[..size]);
        }
    }
    if hex::encode(hash.finalize()) != expected {
        return Err("VT Code managed checksum mismatch".into());
    }
    Ok(content)
}
fn verify_payload(
    directory: &Path,
    manifest: &Manifest,
    review: &Review,
    target: &str,
) -> Result<(), String> {
    if !reviewed(review) {
        return Err("VT Code Linux payload has no complete release review".into());
    }
    private_directory(directory)?;
    let names = ["vtcode", "build-receipt.json", "isolation-receipt.json"];
    for entry in directory.read_dir().map_err(|_| "Cannot list VT Code payload")? {
        if !names.iter().any(|name| entry.as_ref().is_ok_and(|entry| entry.file_name() == *name)) {
            return Err("Unexpected VT Code payload member".into());
        }
    }
    verified_file(&directory.join("vtcode"), review.executable_sha256.as_deref().unwrap(), true)?;
    let build: Value = serde_json::from_slice(&verified_file(
        &directory.join("build-receipt.json"),
        review.build_receipt_sha256.as_deref().unwrap(),
        false,
    )?)
    .map_err(|_| "Invalid VT Code build receipt")?;
    let isolation: Value = serde_json::from_slice(&verified_file(
        &directory.join("isolation-receipt.json"),
        review.isolation_receipt_sha256.as_deref().unwrap(),
        false,
    )?)
    .map_err(|_| "Invalid VT Code isolation receipt")?;
    if build["version"] != manifest.version
        || build["source"] != manifest.managed_source_candidate
        || build["patched_tree_sha256"] != manifest.managed_source_candidate["patched_tree_sha256"]
        || build["target"] != target
        || build["executable_sha256"].as_str() != review.executable_sha256.as_deref()
        || isolation["target"] != target
        || isolation["executable_sha256"].as_str() != review.executable_sha256.as_deref()
        || isolation["build_receipt_sha256"].as_str() != review.build_receipt_sha256.as_deref()
        || isolation["non_root"] != true
        || [
            "bubblewrap",
            "user_namespace",
            "seccomp",
            "readonly_config",
            "unix_relay",
            "revocation",
            "cleanup",
        ]
        .iter()
        .any(|name| isolation["checks"][*name] != true)
    {
        return Err("VT Code Linux receipt identity or isolation mismatch".into());
    }
    let mut header = [0u8; 20];
    fs::File::open(directory.join("vtcode"))
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|_| "Cannot read VT Code ELF header")?;
    let machine = if target == "x86_64-unknown-linux-gnu" {
        62
    } else if target == "aarch64-unknown-linux-gnu" {
        183
    } else {
        return Err("Unsupported VT Code GNU target".into());
    };
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || !matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
        || u16::from_le_bytes([header[18], header[19]]) != machine
    {
        return Err("VT Code ELF target mismatch".into());
    }
    Ok(())
}
fn payload(root: &Path) -> Result<Option<PathBuf>, String> {
    let manifest = manifest()?;
    let target = target();
    let Some(review) =
        manifest.managed_runtime.targets.get(&target).filter(|review| reviewed(review))
    else {
        return Ok(None);
    };
    let directory = root.join(&manifest.managed_runtime.directory);
    match directory.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot inspect VT Code managed installation".into()),
        Ok(_) => {}
    }
    verify_payload(&directory, &manifest, review, &target)?;
    directory.canonicalize().map(Some).map_err(|_| "Cannot resolve VT Code payload".into())
}
fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let Some(directory) = payload(root)? else { return Ok(None) };
    Ok(Some((
        directory.join("vtcode").to_str().ok_or("Invalid VT Code path")?.into(),
        vec!["acp".into()],
    )))
}
fn discover_native(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    // Before release review the stock installation retains its existing entry.
    // After review the same patched CLI supports native full-access sessions;
    // session_model still requires the separate request-owned sandbox path.
    if let Some(command) = discover(root)? {
        return Ok(Some(command));
    }
    super::cli_local_command(root)
}
fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let manifest = manifest()?;
    if command.starts_with(root.join(&manifest.managed_runtime.directory)) {
        let (expected, fixed_args) =
            discover(root)?.ok_or("Missing reviewed VT Code managed entry")?;
        if command != Path::new(&expected) || args != fixed_args {
            return Err("Unexpected VT Code managed entry or arguments".into());
        }
        return Ok(());
    }
    linux_cli::verify_launch("vtcode", root, command, args)
}
async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root("vtcode")?;
    if payload(&root)?.is_some() {
        return Ok(());
    }
    let manifest = manifest()?;
    let target = target();
    let Some(review) =
        manifest.managed_runtime.targets.get(&target).filter(|review| reviewed(review))
    else {
        return linux_cli::install("vtcode", log).await;
    };
    let packaged = std::env::current_exe()
        .map_err(|_| "Cannot resolve ShiJu executable")?
        .parent()
        .ok_or("Missing ShiJu directory")?
        .join(&manifest.managed_runtime.packaged_directory)
        .join(&target);
    install_packaged(&root, &packaged, &manifest, review, &target)?;
    payload(&root)?.ok_or("VT Code managed install did not verify")?;
    Ok(())
}

fn install_packaged(
    root: &Path,
    packaged: &Path,
    manifest: &Manifest,
    review: &Review,
    target: &str,
) -> Result<(), String> {
    if !packaged.symlink_metadata().is_ok_and(|metadata| metadata.is_dir()) {
        return Err("Missing regular VT Code packaged directory".into());
    }
    let stage = Stage::new("vtcode", root)?;
    let destination = stage.0.join(&manifest.managed_runtime.directory);
    fs::create_dir(&destination).map_err(|_| "Cannot stage VT Code payload")?;
    fs::set_permissions(&destination, fs::Permissions::from_mode(0o700))
        .map_err(|_| "Cannot protect VT Code stage")?;
    for name in ["vtcode", "build-receipt.json", "isolation-receipt.json"] {
        // System packages can be root-owned. Copy opened regular files into
        // the user's private stage, then apply the full pinned payload verifier.
        let mut source = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(packaged.join(name))
            .map_err(|_| "Cannot open VT Code packaged member")?;
        if !source.metadata().is_ok_and(|metadata| metadata.is_file()) {
            return Err("VT Code packaged member must be regular".into());
        }
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(destination.join(name))
            .map_err(|_| "Cannot stage VT Code member")?;
        io::copy(&mut source, &mut output).map_err(|_| "Cannot copy VT Code packaged member")?;
        fs::set_permissions(
            destination.join(name),
            fs::Permissions::from_mode(if name == "vtcode" { 0o700 } else { 0o600 }),
        )
        .map_err(|_| "Cannot protect VT Code managed member")?;
    }
    verify_payload(&destination, manifest, review, target)?;
    publish_linux_runtime(&destination, &root.join(&manifest.managed_runtime.directory))?;
    verify_payload(&root.join(&manifest.managed_runtime.directory), manifest, review, target)?;
    Ok(())
}

#[cfg(test)]
#[path = "vtcode_managed_tests.rs"]
mod tests;
