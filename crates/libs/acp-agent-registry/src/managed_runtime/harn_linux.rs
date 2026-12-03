//! Fixed Linux Harn installer. Review gates stay empty until native acceptance.
use super::super::{
    self as runtime,
    linux_profiles::{Profile, Reviewed},
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Read, os::unix::fs::MetadataExt, path::Path};

const ASSETS: &[(&str, &str)] = &[
    ("linux.json", include_str!("../../../../../patches/acp-model-source/harn/linux.json")),
    ("build_linux.py", include_str!("../../../../../patches/acp-model-source/harn/build_linux.py")),
    ("skills.patch", include_str!("../../../../../patches/acp-model-source/harn/skills.patch")),
    (
        "linux-launcher.patch",
        include_str!("../../../../../patches/acp-model-source/harn/linux-launcher.patch"),
    ),
    (
        "linux-unix-relay.patch",
        include_str!("../../../../../patches/acp-model-source/harn/linux-unix-relay.patch"),
    ),
    ("launcher.py", include_str!("../../../../../patches/acp-model-source/harn/launcher.py")),
    ("agent.harn", include_str!("../../../../../patches/acp-model-source/harn/agent.harn")),
    (
        "shiju_stdio.py",
        include_str!("../../../../../patches/acp-model-source/cortex-code/mcp_bridge.py"),
    ),
];

#[derive(serde::Deserialize)]
struct Manifest {
    directory: String,
    files: BTreeMap<String, String>,
    reviewed_engine_sha256: BTreeMap<String, String>,
    reviewed_install_targets: Vec<String>,
    reviewed_model_targets: Vec<String>,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(ASSETS[0].1).map_err(|_| "Invalid Harn Linux contract".into())
}

fn target() -> String {
    format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
}

fn engine_pin(manifest: &Manifest, target: &str) -> Result<String, String> {
    if !manifest.reviewed_install_targets.iter().any(|reviewed| reviewed == target) {
        return Err("Harn Linux install awaits native isolation review".into());
    }
    manifest
        .reviewed_engine_sha256
        .get(target)
        .filter(|digest| {
            digest.len() == 64
                && digest.bytes().any(|b| b != b'0')
                && digest.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        })
        .cloned()
        .ok_or_else(|| "Harn Linux engine lacks an independent reviewed digest".into())
}

fn supports_target() -> bool {
    runtime::LINUX_GNU
        && manifest().is_ok_and(|m| engine_pin(&m, &target()).is_ok() && model_reviewed(&m))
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
    manifest.reviewed_model_targets.iter().any(|reviewed| *reviewed == target())
}

fn discover_model(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let review = manifest()?;
    if !model_reviewed(&review) {
        return Ok(None);
    }
    // Reuse all independent engine/installation checks, not a mutable receipt.
    discover(root)
}

fn checked_file(path: &Path, executable: bool) -> Result<String, String> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "Missing Harn Linux runtime file")?;
    let m = file.metadata().map_err(|_| "Cannot inspect Harn Linux runtime file")?;
    if !m.is_file()
        || m.nlink() != 1
        || m.mode() & 0o7022 != 0
        || (m.mode() & 0o111 != 0) != executable
        || (m.uid() != unsafe { libc::geteuid() } && m.uid() != 0)
        || path.canonicalize().ok().as_deref() != Some(path)
    {
        return Err("Invalid Harn Linux runtime file".into());
    }
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let count = file.read(&mut buffer).map_err(|_| "Cannot hash Harn Linux runtime")?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(hex::encode(hash.finalize()))
}
use std::os::unix::fs::OpenOptionsExt;

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = manifest()?;
    // A mutable build receipt alone is never authority for discovery.
    let pin = engine_pin(&manifest, &target())?;
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve Harn Linux installation root".into()),
    };
    let directory = root.join(&manifest.directory);
    if !directory.try_exists().map_err(|_| "Cannot inspect Harn Linux installation")? {
        return Ok(None);
    }
    runtime::linux_session_runtime::directory_id(&directory, true)?;
    let receipt_path = directory.join("build-receipt.json");
    checked_file(&receipt_path, false)?;
    let bytes = fs::read(&receipt_path).map_err(|_| "Cannot read Harn Linux build receipt")?;
    if bytes.len() > 16384 {
        return Err("Oversized Harn Linux build receipt".into());
    }
    let receipt: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid Harn Linux build receipt")?;
    let expected: serde_json::Value =
        serde_json::from_str(ASSETS[0].1).map_err(|_| "Invalid Harn Linux contract")?;
    for field in [
        "version",
        "source_revision",
        "source_sha256",
        "patch_sha256",
        "launcher_patch_sha256",
        "unix_relay_patch_sha256",
        "cargo_lock_sha256",
        "rust_toolchain",
    ] {
        if receipt[field] != expected[field] {
            return Err("Harn Linux build recipe mismatch".into());
        }
    }
    if receipt["target"] != target() || receipt["engine_sha256"] != pin {
        return Err("Harn Linux build target or reviewed engine mismatch".into());
    }
    let engine = String::from("harn-native");
    for (name, digest) in manifest.files.iter().chain(std::iter::once((&engine, &pin))) {
        if checked_file(&directory.join(name), matches!(name.as_str(), "harn" | "harn-native"))?
            != *digest
        {
            return Err("Harn Linux runtime checksum mismatch".into());
        }
    }
    super::verify_linux_engine(&directory.join("harn-native"), &receipt)?;
    Ok(Some((directory.join("harn").to_str().ok_or("Invalid Harn Linux entry")?.into(), vec![])))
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
    engine_pin(&manifest()?, &target())?;
    let root = runtime::root("harn")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let stage = runtime::Stage::new("harn", &root)?;
    let assets = stage.0.join("assets");
    fs::create_dir(&assets).map_err(|_| "Cannot stage Harn Linux installer")?;
    for (name, contents) in ASSETS {
        fs::write(assets.join(name), contents)
            .map_err(|_| "Cannot stage Harn Linux build inputs")?;
    }
    let output = stage.0.join(manifest()?.directory);
    let script = assets.join("build_linux.py");
    crate::install::run_installer(
        log,
        "Build pinned Harn Linux runtime",
        "python3",
        &[
            "-I",
            script.to_str().ok_or("Invalid Harn installer path")?,
            output.to_str().ok_or("Invalid Harn build path")?,
        ],
    )
    .await?;
    discover(&stage.0)?.ok_or("Missing verified Harn Linux build output")?;
    runtime::publish_linux_runtime(&output, &root.join(manifest()?.directory))?;
    discover(&root)?.ok_or("Missing verified Harn Linux installation")?;
    Ok(())
}

#[cfg(test)]
#[path = "harn_linux_registry_tests.rs"]
mod tests;
