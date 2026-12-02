//! Pinned Linux Qwen installation for the native ACP route.
use super::{
    CONTRACTS, LINUX_GNU, Stage, installed_runtime_exists,
    linux_profiles::{Profile, Reviewed},
    publish_linux_runtime, root,
};
use acp_access_policy::access_policy::qwen;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const MANIFEST: &str = include_str!("../../../../../patches/acp-model-source/qwen/linux.json");
const LAUNCHER: &str =
    include_str!("../../../../../patches/acp-model-source/qwen/launch-linux.mjs");
const LAUNCHER_NAME: &str = "qwen-acp.mjs";

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target: || manifest().is_ok_and(|review| review.target().is_ok()),
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(serde::Deserialize)]
struct Manifest {
    managed_revision: String,
    package: String,
    entry: String,
    args: Vec<String>,
    targets: BTreeMap<String, Artifacts>,
}

#[derive(serde::Deserialize)]
struct Artifacts {
    files: BTreeMap<String, String>,
}

impl Manifest {
    fn target(&self) -> Result<(&Artifacts, u16), String> {
        let (target, machine) = match (LINUX_GNU, std::env::consts::ARCH) {
            (true, "x86_64") => ("x86_64-unknown-linux-gnu", 62),
            (true, "aarch64") => ("aarch64-unknown-linux-gnu", 183),
            _ => return Err("Unsupported Qwen Linux target".into()),
        };
        self.targets
            .get(target)
            .map(|files| (files, machine))
            .ok_or_else(|| "Missing Qwen Linux files".into())
    }
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Qwen manifest".into())
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let review = manifest()?;
    let directory = root.join(&review.managed_revision);
    if !installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let entry = verify(&directory, &review)?;
    Ok(Some((entry.to_str().ok_or("Invalid Qwen launcher path")?.into(), review.args)))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let owned = |command: &Path, base: &Path| {
        command
            .strip_prefix(base)
            .ok()
            .and_then(|path| path.iter().next())
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("qwen-") && name.contains("-model-source-"))
    };
    if !owned(command, root)
        && !root.canonicalize().is_ok_and(|base| {
            owned(command, &base) || command.canonicalize().is_ok_and(|path| owned(&path, &base))
        })
    {
        return Ok(());
    }
    let review = manifest()?;
    let directory = root.join(&review.managed_revision);
    let canonical = root
        .canonicalize()
        .ok()
        .map(|base| base.join(&review.managed_revision).join(LAUNCHER_NAME));
    if args != review.args.as_slice()
        || (Some(command) != canonical.as_deref() && command != directory.join(LAUNCHER_NAME))
    {
        return Err("Unexpected fixed Qwen Linux launch".into());
    }
    verify(&directory, &review).map(|_| ())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root("qwen")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let review = manifest()?;
    review.target()?;
    let stage = Stage::new("qwen", &root)?;
    let assets = stage.0.canonicalize().map_err(|_| "Cannot resolve Qwen staging path")?;
    fs::create_dir(assets.join("qwen")).map_err(|_| "Cannot stage Qwen patches")?;
    for (name, contents) in [
        ("contracts.json", CONTRACTS),
        ("install.py", include_str!("install.py")),
        ("qwen/apply.py", include_str!("../../../../../patches/acp-model-source/qwen/apply.py")),
        (
            "qwen/apply-linux.py",
            include_str!("../../../../../patches/acp-model-source/qwen/apply-linux.py"),
        ),
        (
            "qwen/patch.json",
            include_str!("../../../../../patches/acp-model-source/qwen/patch.json"),
        ),
    ] {
        fs::write(assets.join(name), contents).map_err(|_| "Cannot stage Qwen installer")?;
    }
    let runtime = assets.join(&review.managed_revision);
    crate::install::run_installer(
        log,
        "安装 Qwen Linux 固定 npm 制品",
        "python3",
        &[
            "-I",
            assets.join("install.py").to_str().ok_or("Invalid Qwen installer path")?,
            assets.to_str().ok_or("Invalid Qwen staging path")?,
            runtime.to_str().ok_or("Invalid Qwen runtime path")?,
            "qwen",
        ],
    )
    .await?;
    let package = runtime.join("node_modules").join(&review.package);
    crate::install::run_installer(
        log,
        "应用 Qwen Linux 宿主守卫补丁",
        "python3",
        &[
            "-I",
            assets.join("qwen/apply-linux.py").to_str().ok_or("Invalid Qwen patch path")?,
            package.to_str().ok_or("Invalid Qwen package path")?,
        ],
    )
    .await?;
    let launcher = runtime.join(LAUNCHER_NAME);
    fs::write(&launcher, LAUNCHER).map_err(|_| "Cannot stage Qwen launcher")?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))
        .map_err(|_| "Cannot set Qwen launcher permissions")?;
    let launcher = verify(&runtime, &review)?;
    crate::install::run_installer(
        log,
        "检查 Qwen Linux 启动器与 Node.js",
        "node",
        &[launcher.to_str().ok_or("Invalid Qwen launcher path")?, "--version"],
    )
    .await?;
    publish_linux_runtime(&runtime, &root.join(&review.managed_revision))?;
    discover(&root)?.ok_or("Published Qwen Linux runtime is unavailable")?;
    Ok(())
}

fn verify(directory: &Path, review: &Manifest) -> Result<PathBuf, String> {
    let (artifacts, machine) = review.target()?;
    if !installed_runtime_exists(directory)? {
        return Err("Fixed Qwen Linux runtime is missing".into());
    }
    let base = directory
        .parent()
        .ok_or("Missing Qwen runtime root")?
        .canonicalize()
        .map_err(|_| "Missing Qwen runtime root")?;
    let directory = base.join(directory.file_name().ok_or("Missing Qwen runtime directory")?);
    let launcher = directory.join(LAUNCHER_NAME);
    let mut launcher_contents = Vec::new();
    verify_file(&launcher, true)?
        .take(LAUNCHER.len() as u64 + 1)
        .read_to_end(&mut launcher_contents)
        .map_err(|_| "Cannot read Qwen launcher")?;
    if launcher_contents != LAUNCHER.as_bytes() {
        return Err("Qwen Linux launcher checksum mismatch".into());
    }
    let package = directory.join("node_modules").join(&review.package);
    let entry = package.join(&review.entry);
    verify_file(&entry, true)?;
    let command = entry.to_str().ok_or("Qwen entry path is not Unicode")?;
    if !qwen::verified_linux_package(command) {
        return Err("Qwen managed package fingerprint mismatch".into());
    }
    for (name, expected) in &artifacts.files {
        let mut file = verify_file(&package.join(name), !name.ends_with(".so"))?;
        let mut header = [0; 20];
        file.read_exact(&mut header).map_err(|_| "Invalid Qwen Linux ELF header")?;
        if !elf_matches(&header, machine) {
            return Err("Qwen Linux artifact architecture mismatch".into());
        }
        let mut digest = Sha256::new();
        digest.update(header);
        let mut buffer = [0; 64 * 1024];
        loop {
            let count = file.read(&mut buffer).map_err(|_| "Cannot read Qwen Linux artifact")?;
            if count == 0 {
                break;
            }
            digest.update(&buffer[..count]);
        }
        if hex::encode(digest.finalize()) != *expected {
            return Err("Qwen Linux artifact checksum mismatch".into());
        }
    }
    Ok(launcher)
}

fn elf_matches(header: &[u8; 20], machine: u16) -> bool {
    header.starts_with(b"\x7fELF\x02\x01\x01")
        && matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
        && u16::from_le_bytes([header[18], header[19]]) == machine
}

fn verify_file(path: &Path, executable: bool) -> Result<File, String> {
    if path.canonicalize().ok().as_deref() != Some(path) {
        return Err("Qwen Linux artifact is missing or redirected".into());
    }
    let metadata = fs::metadata(path).map_err(|_| "Cannot inspect Qwen Linux artifact")?;
    if !metadata.is_file() || (executable && metadata.permissions().mode() & 0o111 == 0) {
        return Err(
            "Qwen Linux artifact is not a regular file with the required permissions".into()
        );
    }
    File::open(path).map_err(|_| "Cannot open Qwen Linux artifact".into())
}

#[cfg(test)]
#[path = "qwen_linux_tests.rs"]
mod tests;
