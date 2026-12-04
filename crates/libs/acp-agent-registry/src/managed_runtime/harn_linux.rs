//! Fixed Linux Harn installer. Review gates stay empty until native acceptance.
use super::super::{
    self as runtime,
    linux_profiles::{Profile, Reviewed},
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Read, os::unix::fs::OpenOptionsExt, path::Path};

const MANIFEST: &str = include_str!("../../../../../patches/acp-model-source/harn/linux.json");
const REVIEWED_METADATA: [&str; 3] = ["LICENSE-APACHE", "LICENSE-MIT", "build-receipt.json"];

#[derive(serde::Deserialize)]
struct Manifest {
    directory: String,
    files: BTreeMap<String, String>,
    reviewed_engine_sha256: BTreeMap<String, String>,
    reviewed_prebuilt_files: BTreeMap<String, BTreeMap<String, String>>,
    reviewed_install_targets: Vec<String>,
    reviewed_model_targets: Vec<String>,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Harn Linux contract".into())
}

fn target() -> String {
    format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest.bytes().any(|byte| byte != b'0')
        && digest.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

fn engine_pin<'a>(manifest: &'a Manifest, target: &str) -> Result<&'a str, String> {
    if !manifest.reviewed_install_targets.iter().any(|reviewed| reviewed == target) {
        return Err("Harn Linux install awaits native isolation review".into());
    }
    manifest
        .reviewed_engine_sha256
        .get(target)
        .map(String::as_str)
        .filter(|digest| valid_digest(digest))
        .ok_or_else(|| "Harn Linux engine lacks an independent reviewed digest".into())
}

fn prebuilt_files<'a>(
    manifest: &'a Manifest,
    target: &str,
) -> Result<&'a BTreeMap<String, String>, String> {
    manifest
        .reviewed_prebuilt_files
        .get(target)
        .filter(|files| {
            files.len() == REVIEWED_METADATA.len()
                && REVIEWED_METADATA
                    .iter()
                    .all(|name| files.get(*name).is_some_and(|digest| valid_digest(digest)))
        })
        .ok_or_else(|| "Harn Linux awaits an independently reviewed prebuilt bundle".into())
}

fn supports_target() -> bool {
    runtime::LINUX_GNU
        && manifest().is_ok_and(|m| {
            engine_pin(&m, &target()).is_ok()
                && prebuilt_files(&m, &target()).is_ok()
                && model_reviewed(&m)
        })
}

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    // Host discovery requires its own native model-isolation receipt.
    discover_host: Some(discover_model),
    install: |log| Box::pin(install(log)),
    verify_launch,
});

fn model_reviewed(manifest: &Manifest) -> bool {
    let target = target();
    runtime::LINUX_GNU && manifest.reviewed_model_targets.iter().any(|reviewed| reviewed == &target)
}

fn discover_model(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let review = manifest()?;
    if !model_reviewed(&review) {
        return Ok(None);
    }
    // Reuse all independent engine/installation checks, not a mutable receipt.
    discover(root)
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = manifest()?;
    engine_pin(&manifest, &target())?;
    prebuilt_files(&manifest, &target())?;
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve Harn Linux installation root".into()),
    };
    let directory = root.join(&manifest.directory);
    if !runtime::installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    verify_bundle(&directory, &manifest)?;
    Ok(Some((directory.join("harn").to_str().ok_or("Invalid Harn Linux entry")?.into(), vec![])))
}

fn verify_bundle(directory: &Path, manifest: &Manifest) -> Result<(), String> {
    let target = target();
    let pin = engine_pin(manifest, &target)?;
    let metadata = prebuilt_files(manifest, &target)?;
    let identity = runtime::linux_session_runtime::directory_id(directory, true)?;
    let mut entries = 0;
    for entry in directory.read_dir().map_err(|_| "Cannot list Harn Linux bundle")? {
        let entry = entry.map_err(|_| "Cannot read Harn Linux bundle entry")?;
        let name = entry.file_name();
        let name = name.to_str().ok_or("Invalid Harn Linux bundle entry")?;
        let expected = if name == "harn-native" {
            Some(pin)
        } else {
            manifest.files.get(name).or_else(|| metadata.get(name)).map(String::as_str)
        }
        .ok_or("Unexpected Harn Linux bundle entry")?;
        if runtime::linux_session_runtime::measure_file(
            &entry.path(),
            matches!(name, "harn" | "harn-native"),
        )? != expected
        {
            return Err("Harn Linux runtime checksum mismatch".into());
        }
        entries += 1;
    }
    if entries != manifest.files.len() + metadata.len() + 1 {
        return Err("Incomplete Harn Linux prebuilt bundle".into());
    }
    let mut bytes = Vec::new();
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(directory.join("build-receipt.json"))
        .and_then(|file| file.take(16385).read_to_end(&mut bytes))
        .map_err(|_| "Cannot read Harn Linux build receipt")?;
    if bytes.len() > 16384 {
        return Err("Oversized Harn Linux build receipt".into());
    }
    if metadata.get("build-receipt.json") != Some(&hex::encode(Sha256::digest(&bytes))) {
        return Err("Harn Linux build receipt checksum mismatch".into());
    }
    let receipt: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid Harn Linux build receipt")?;
    let expected: serde_json::Value =
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid Harn Linux contract")?;
    for field in [
        "version",
        "source_revision",
        "source_sha256",
        "patch_sha256",
        "launcher_patch_sha256",
        "unix_relay_patch_sha256",
        "cargo_lock_sha256",
        "rust_toolchain",
        "build_recipe",
    ] {
        if receipt[field] != expected[field] {
            return Err("Harn Linux build recipe mismatch".into());
        }
    }
    if receipt["target"] != target || receipt["engine_sha256"] != pin {
        return Err("Harn Linux build target or reviewed engine mismatch".into());
    }
    super::verify_linux_engine(&directory.join("harn-native"), &receipt)?;
    if runtime::linux_session_runtime::directory_id(directory, true)? != identity {
        return Err("Harn Linux bundle changed during verification".into());
    }
    Ok(())
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let manifest = manifest()?;
    let owned = |path: &Path| {
        path.ancestors().any(|ancestor| {
            ancestor.file_name().is_some_and(|name| name == manifest.directory.as_str())
        })
    };
    if !owned(command) && !command.canonicalize().ok().as_deref().is_some_and(owned) {
        return Ok(());
    }
    if !model_reviewed(&manifest) {
        return Err("Harn Linux launch awaits native model isolation review".into());
    }
    if !args.is_empty() {
        return Err("Harn Linux custom launch arguments are not reviewed".into());
    }
    let (expected, _) = discover(root)?.ok_or("Harn Linux reviewed installation missing")?;
    if command != Path::new(&expected) {
        return Err("Unexpected Harn Linux launch entry".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let manifest = manifest()?;
    if !model_reviewed(&manifest) {
        return Err("Harn Linux prebuilt install awaits native model isolation review".into());
    }
    install_prebuilt(&runtime::root("harn")?, &manifest)?;
    log.steps.push("Installed reviewed Harn Linux prebuilt runtime".into());
    Ok(())
}

fn install_prebuilt(root: &Path, manifest: &Manifest) -> Result<(), String> {
    engine_pin(manifest, &target())?;
    prebuilt_files(manifest, &target())?;
    let root = root.canonicalize().map_err(|_| "Missing Harn Linux prebuilt cache")?;
    let destination = root.join(&manifest.directory);
    if runtime::installed_runtime_exists(&destination)? {
        return verify_bundle(&destination, manifest);
    }
    let cache = root.join("candidates");
    let candidate = cache.join(&manifest.directory);
    // As with siGit, the cache is only a transport for the compiled-in pins.
    if !runtime::installed_runtime_exists(&candidate)? {
        return if runtime::installed_runtime_exists(&destination)? {
            verify_bundle(&destination, manifest)
        } else {
            Err("Missing reviewed Harn Linux prebuilt candidate".into())
        };
    }
    runtime::linux_session_runtime::directory_id(&cache, true)?;
    match verify_bundle(&candidate, manifest) {
        Ok(()) => {
            if let Err(error) = runtime::publish_linux_runtime(&candidate, &destination) {
                if !runtime::installed_runtime_exists(&destination)? {
                    return Err(error);
                }
            }
        }
        Err(error) if !runtime::installed_runtime_exists(&destination)? => return Err(error),
        Err(_) => {} // A concurrent installer may have consumed this candidate.
    }
    verify_bundle(&destination, manifest)
}

#[cfg(test)]
#[path = "harn_linux_registry_tests.rs"]
mod tests;
