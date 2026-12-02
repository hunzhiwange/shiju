use super::{
    CONTRACTS, LINUX_GNU, Stage, installed_runtime_exists,
    linux_profiles::{Profile, Reviewed},
    publish_linux_runtime, root,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const LINUX_CONTRACT: &str =
    include_str!("../../../../../patches/acp-model-source/qoder/linux.json");
const ARGS: &[&str] = &["--acp"];

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct LinuxContract {
    #[serde(flatten)]
    runtime: super::Contract,
    revision: String,
    integrity: String,
    ripgrep: BTreeMap<String, Ripgrep>,
}

#[derive(Deserialize)]
struct Ripgrep {
    package: String,
    integrity: String,
    sha256: String,
}

fn manifest() -> Result<LinuxContract, String> {
    serde_json::from_str(LINUX_CONTRACT).map_err(|_| "Invalid Qoder Linux runtime contract".into())
}

fn npm_target(architecture: &str) -> Option<(&'static str, u16)> {
    match architecture {
        "x86_64" => Some(("x64", 62)),
        "aarch64" => Some(("arm64", 183)),
        _ => None,
    }
}

fn supports_target() -> bool {
    LINUX_GNU
        && npm_target(std::env::consts::ARCH).is_some_and(|(arch, _)| {
            manifest().is_ok_and(|review| review.ripgrep.contains_key(arch))
        })
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    if !supports_target() {
        return Ok(None);
    }
    let review = manifest()?;
    let directory = root.join(&review.revision);
    if !installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let entry = verify(&directory, &review)?;
    let entry = entry.to_str().ok_or("Invalid Qoder entry path")?;
    Ok(Some((entry.into(), ARGS.iter().map(|arg| (*arg).into()).collect())))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let owned = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|path| path.iter().next())
            .and_then(|component| component.to_str())
            .is_some_and(|name| name.starts_with("qoder-") && name.contains("-model-source-"))
    };
    if !owned(command, root)
        && !root.canonicalize().is_ok_and(|root| {
            owned(command, &root) || command.canonicalize().is_ok_and(|path| owned(&path, &root))
        })
    {
        return Ok(());
    }
    if !supports_target() || args != ARGS {
        return Err("Unsupported fixed Qoder Linux launch".into());
    }
    let (entry, _) = discover(root)?.ok_or("Fixed Qoder Linux entry is missing")?;
    let review = manifest()?;
    let configured = root
        .join(review.revision)
        .join("node_modules")
        .join(review.runtime.package)
        .join(review.runtime.bin);
    if command != Path::new(&entry) && command != configured {
        return Err("Unexpected fixed Qoder Linux entry path".into());
    }
    Ok(())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root("qoder")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let review = manifest()?;
    let stage = Stage::new("qoder", &root)?;
    let assets = stage.0.canonicalize().map_err(|_| "Cannot resolve Qoder installation stage")?;
    fs::create_dir(assets.join("qoder")).map_err(|_| "Cannot stage Qoder patches")?;
    for (name, contents) in [
        ("contracts.json", CONTRACTS),
        ("install.py", include_str!("install.py")),
        ("qoder/linux.json", LINUX_CONTRACT),
        ("qoder/apply.py", include_str!("../../../../../patches/acp-model-source/qoder/apply.py")),
        (
            "qoder/apply-linux.py",
            include_str!("../../../../../patches/acp-model-source/qoder/apply-linux.py"),
        ),
        (
            "qoder/patch.json",
            include_str!("../../../../../patches/acp-model-source/qoder/patch.json"),
        ),
        (
            "qoder/session-model.mjs",
            include_str!("../../../../../patches/acp-model-source/qoder/session-model.mjs"),
        ),
    ] {
        fs::write(assets.join(name), contents).map_err(|_| "Cannot stage Qoder installer")?;
    }
    let runtime = assets.join(&review.revision);
    let installer = assets.join("install.py");
    crate::install::run_installer(
        log,
        "安装 Qoder Linux 固定 npm 制品",
        "python3",
        &[
            "-I",
            installer.to_str().ok_or("Invalid Qoder installer path")?,
            assets.to_str().ok_or("Invalid Qoder staging path")?,
            runtime.to_str().ok_or("Invalid Qoder runtime path")?,
            "qoder",
        ],
    )
    .await?;
    let overlay = assets.join("qoder/apply-linux.py");
    let package = runtime.join("node_modules").join(&review.runtime.package);
    crate::install::run_installer(
        log,
        "校验并应用 Qoder Linux 补丁",
        "python3",
        &[
            "-I",
            overlay.to_str().ok_or("Invalid Qoder patch path")?,
            package.to_str().ok_or("Invalid Qoder package path")?,
        ],
    )
    .await?;
    verify(&runtime, &review)?;
    publish_linux_runtime(&runtime, &root.join(&review.revision))?;
    discover(&root)?.ok_or("Published Qoder Linux entry is unavailable")?;
    Ok(())
}

fn verify(directory: &Path, review: &LinuxContract) -> Result<PathBuf, String> {
    let (arch, machine) = npm_target(std::env::consts::ARCH)
        .filter(|_| LINUX_GNU)
        .ok_or("Unsupported Qoder Linux target")?;
    let helper = review.ripgrep.get(arch).ok_or("Missing Qoder ripgrep contract")?;
    let parent = directory.parent().ok_or("Missing Qoder Linux runtime root")?;
    let name = directory.file_name().ok_or("Missing Qoder Linux runtime directory")?;
    let directory =
        parent.canonicalize().map_err(|_| "Missing Qoder Linux runtime root")?.join(name);
    let node_modules = directory.join("node_modules");
    let package = node_modules.join(&review.runtime.package);
    let lock = directory.join("package-lock.json");
    verify_path(&lock)?;
    let lock: serde_json::Value =
        serde_json::from_slice(&fs::read(lock).map_err(|_| "Cannot read Qoder npm lockfile")?)
            .map_err(|_| "Invalid Qoder npm lockfile")?;
    for (name, integrity) in
        [(&review.runtime.package, &review.integrity), (&helper.package, &helper.integrity)]
    {
        let key = format!("node_modules/{name}");
        let package = &lock["packages"][key.as_str()];
        if package["version"].as_str() != Some(review.runtime.version.as_str())
            || package["integrity"].as_str() != Some(integrity.as_str())
        {
            return Err("Qoder npm archive identity mismatch".into());
        }
    }
    for name in review.runtime.files.keys() {
        let path = package.join(name);
        verify_path(&path)?;
    }
    let entry = package.join(&review.runtime.bin);
    verify_executable(&entry)?;
    let rg = node_modules.join(&helper.package).join("bin/rg");
    verify_executable(&rg)?;
    let bytes = fs::read(rg).map_err(|_| "Cannot read Qoder ripgrep")?;
    if bytes.get(..7) != Some(b"\x7fELF\x02\x01\x01")
        || bytes.get(18..20) != Some(machine.to_le_bytes().as_slice())
    {
        return Err("Qoder ripgrep architecture mismatch".into());
    }
    if hex::encode(Sha256::digest(bytes)) != helper.sha256 {
        return Err("Qoder ripgrep checksum mismatch".into());
    }
    super::verify(&directory, &review.runtime)
}

fn verify_path(path: &Path) -> Result<(), String> {
    if path.canonicalize().ok().as_deref() != Some(path) || !path.is_file() {
        return Err("Qoder runtime artifact is missing or redirected".into());
    }
    Ok(())
}

fn verify_executable(path: &Path) -> Result<(), String> {
    verify_path(path)?;
    if fs::metadata(path).map_err(|_| "Cannot inspect Qoder executable")?.permissions().mode()
        & 0o111
        == 0
    {
        return Err("Qoder runtime artifact is not executable".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "qoder_linux_tests.rs"]
mod tests;
