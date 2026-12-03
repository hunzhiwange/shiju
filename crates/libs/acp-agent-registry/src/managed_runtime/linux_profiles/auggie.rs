//! Fixed Auggie/Node/Ubuntu payload and its request-derived Linux contract.
use super::{Profile, Reviewed};
use crate::managed_runtime::{
    LinuxRuntimeContract, LinuxRuntimeEntry, LinuxRuntimeFile, Stage, publish_linux_runtime, root,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

const AGENT: &str = "auggie";
const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/auggie/linux-runtime.json");
const REVIEWED: Reviewed = Reviewed {
    supports_target,
    discover,
    discover_host: Some(discover_host),
    install: |log| Box::pin(install(log)),
    verify_launch,
};
pub(super) const PROFILE: Profile = Profile::Derived { reviewed: &REVIEWED, runtime };

#[derive(Deserialize)]
struct Manifest {
    targets: BTreeMap<String, Target>,
}
#[derive(Deserialize)]
struct Target {
    #[serde(default)]
    files: BTreeMap<PathBuf, File>,
}
#[derive(Deserialize)]
struct File {
    sha256: String,
    executable: bool,
}

fn arch() -> Option<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Some("x64"),
        "aarch64" => Some("arm64"),
        _ => None,
    }
}
fn supports_target() -> bool {
    cfg!(target_env = "gnu") && runtime().is_ok_and(|contract| contract.is_some())
}
fn runtime() -> Result<Option<LinuxRuntimeContract>, String> {
    let Some(arch) = arch() else { return Ok(None) };
    if !cfg!(target_env = "gnu") {
        return Ok(None);
    }
    let target = serde_json::from_str::<Manifest>(MANIFEST)
        .map_err(|_| "Invalid Auggie Linux manifest")?
        .targets
        .remove(arch)
        .ok_or("Missing Auggie Linux target")?;
    if target.files.is_empty() {
        return Ok(None);
    }
    Ok(Some(LinuxRuntimeContract {
        revision: format!("auggie-0.37.1-linux-{arch}-unix-v1"),
        version: "0.37.1".into(),
        target: format!("{}-unknown-linux-gnu", std::env::consts::ARCH),
        entry: "node".into(),
        args: vec!["--acp".into()],
        native: Some(LinuxRuntimeEntry { entry: "auggie".into(), args: vec!["--acp".into()] }),
        files: target
            .files
            .into_iter()
            .map(|(path, file)| {
                (path, LinuxRuntimeFile { sha256: file.sha256, executable: file.executable })
            })
            .collect(),
    }))
}
fn payload(root: &Path) -> Result<Option<(PathBuf, LinuxRuntimeContract)>, String> {
    let Some(contract) = runtime()? else { return Ok(None) };
    let directory = root.join(&contract.revision);
    if !directory.exists() && !directory.is_symlink() {
        return Ok(None);
    }
    if directory.symlink_metadata().map_err(|_| "Cannot inspect Auggie installation")?.is_symlink()
    {
        return Err("Redirected Auggie installation".into());
    }
    let directory =
        directory.canonicalize().map_err(|_| "Cannot resolve Auggie Linux installation")?;
    let metadata =
        directory.symlink_metadata().map_err(|_| "Cannot inspect Auggie installation")?;
    if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o7777 != 0o700 {
        return Err("Auggie installation is not private".into());
    }
    verify_tree(&directory, &directory, &contract)?;
    for path in contract.files.keys() {
        if !directory.join(path).is_file() {
            return Err("Missing Auggie runtime member".into());
        }
    }
    Ok(Some((directory, contract)))
}
fn verify_tree(root: &Path, path: &Path, contract: &LinuxRuntimeContract) -> Result<(), String> {
    let metadata = path.symlink_metadata().map_err(|_| "Cannot inspect Auggie runtime")?;
    if path.canonicalize().ok().as_deref() != Some(path)
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o7022 != 0
    {
        return Err("Redirected or writable Auggie runtime member".into());
    }
    if metadata.is_dir() {
        if path != root
            && !contract.files.keys().any(|file| file.starts_with(path.strip_prefix(root).unwrap()))
        {
            return Err("Unexpected Auggie runtime directory".into());
        }
        for entry in path.read_dir().map_err(|_| "Cannot list Auggie runtime")? {
            verify_tree(
                root,
                &entry.map_err(|_| "Cannot read Auggie runtime entry")?.path(),
                contract,
            )?;
        }
    } else {
        let expected = contract
            .files
            .get(path.strip_prefix(root).map_err(|_| "Auggie runtime escaped root")?)
            .ok_or("Unexpected Auggie runtime file")?;
        if !metadata.is_file()
            || metadata.nlink() != 1
            || (metadata.mode() & 0o111 != 0) != expected.executable
        {
            return Err("Invalid Auggie runtime member metadata".into());
        }
        use std::os::unix::fs::OpenOptionsExt;
        let mut input = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .map_err(|_| "Cannot open Auggie runtime")?;
        let mut digest = Sha256::new();
        let mut buffer = [0u8; 65536];
        loop {
            let size = input.read(&mut buffer).map_err(|_| "Cannot hash Auggie runtime")?;
            if size == 0 {
                break;
            }
            digest.update(&buffer[..size]);
        }
        if hex::encode(digest.finalize()) != expected.sha256 {
            return Err("Auggie runtime checksum mismatch".into());
        }
    }
    Ok(())
}
fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let Some((directory, _)) = payload(root)? else { return Ok(None) };
    Ok(Some((
        directory.join("auggie").to_str().ok_or("Invalid Auggie entry")?.into(),
        vec!["--acp".into()],
    )))
}
fn discover_host(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let Some((directory, contract)) = payload(root)? else { return Ok(None) };
    Ok(Some((
        directory.join(&contract.entry).to_str().ok_or("Invalid Auggie host entry")?.into(),
        contract.args,
    )))
}
fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let Some(contract) = runtime()? else { return Err("No reviewed Auggie Linux payload".into()) };
    if command.starts_with(root.join(&contract.revision)) {
        let (native, expected) = discover(root)?.ok_or("Missing Auggie Linux installation")?;
        if command != Path::new(&native) || args != expected {
            return Err("Unexpected Auggie native entry or arguments".into());
        }
    }
    Ok(())
}
fn prepare_install_root(root: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(root)
        .map_err(|_| "Cannot create private Auggie runtime root")?;
    // Never repair or adopt a redirected/shared root. The source attestation
    // applies the same owner and ancestry checks before any download occurs.
    crate::managed_runtime::linux_session_runtime::directory_id(root, true).map(|_| ())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = root(AGENT)?;
    prepare_install_root(&root)?;
    if payload(&root)?.is_some() {
        return Ok(());
    }
    let contract = runtime()?.ok_or("No reviewed Auggie Linux payload")?;
    let temporary = Stage::new(AGENT, &root)?;
    let assets = temporary.0.join("assets");
    fs::create_dir(&assets).map_err(|_| "Cannot create Auggie assets")?;
    fs::set_permissions(&assets, fs::Permissions::from_mode(0o700))
        .map_err(|_| "Cannot protect Auggie assets")?;
    let write = |name: &str, bytes: &[u8]| -> Result<(), String> {
        let target = assets.join(name);
        fs::create_dir_all(target.parent().ok_or("Invalid Auggie asset path")?)
            .map_err(|_| "Cannot stage Auggie asset directory")?;
        fs::write(target, bytes).map_err(|_| "Cannot stage Auggie installer asset".into())
    };
    for (name, bytes) in ASSETS {
        write(name, bytes)?;
    }
    let source: serde_json::Value = serde_json::from_str(include_str!("../contracts.json"))
        .map_err(|_| "Invalid supplier contracts")?;
    write(
        "auggie-supplier.json",
        &serde_json::to_vec(&source[AGENT]).map_err(|_| "Cannot serialize Auggie supplier pin")?,
    )?;
    let staged = temporary.0.join(&contract.revision);
    let cache = root.join(".auggie-download-cache");
    crate::install::run_installer(
        log,
        "安装固定版 Auggie Linux 运行时",
        "python3",
        &[
            "-I",
            assets.join("prepare-linux.py").to_str().ok_or("Invalid Auggie installer")?,
            "--arch",
            arch().ok_or("Unsupported Auggie architecture")?,
            "--output",
            staged.to_str().ok_or("Invalid Auggie stage")?,
            "--cache",
            cache.to_str().ok_or("Invalid Auggie cache")?,
        ],
    )
    .await?;
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o700))
        .map_err(|_| "Cannot protect Auggie payload")?;
    verify_tree(&staged, &staged, &contract)?;
    publish_linux_runtime(&staged, &root.join(&contract.revision))?;
    payload(&root)?.ok_or("Auggie installation did not verify")?;
    Ok(())
}

const ASSETS: &[(&str, &[u8])] = &[
    (
        "prepare-linux.py",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/prepare-linux.py"),
    ),
    ("apply.py", include_bytes!("../../../../../../patches/acp-model-source/auggie/apply.py")),
    (
        "apply-linux.py",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/apply-linux.py"),
    ),
    ("patch.json", include_bytes!("../../../../../../patches/acp-model-source/auggie/patch.json")),
    (
        "session-model.mjs",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/session-model.mjs"),
    ),
    (
        "linux-runtime.json",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/linux-runtime.json"),
    ),
    (
        "linux-http.mjs",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/linux-http.mjs"),
    ),
    (
        "linux-launch.mjs",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/linux-launch.mjs"),
    ),
    (
        "linux-mcp.mjs",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/linux-mcp.mjs"),
    ),
    (
        "guard-artifacts.json",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/guard-artifacts.json"),
    ),
    (
        "ubuntu-closure.py",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/ubuntu-closure.py"),
    ),
    (
        "ubuntu-closure.json",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/ubuntu-closure.json"),
    ),
    (
        "ubuntu-closure-key.asc",
        include_bytes!("../../../../../../patches/acp-model-source/auggie/ubuntu-closure-key.asc"),
    ),
    (
        "ubuntu-closure-jammy.InRelease",
        include_bytes!(
            "../../../../../../patches/acp-model-source/auggie/ubuntu-closure-jammy.InRelease"
        ),
    ),
    (
        "ubuntu-closure-jammy-updates.InRelease",
        include_bytes!(
            "../../../../../../patches/acp-model-source/auggie/ubuntu-closure-jammy-updates.InRelease"
        ),
    ),
    (
        "native/x64/exec-lock.node",
        include_bytes!(
            "../../../../../../patches/acp-model-source/auggie/native/x64/exec-lock.node"
        ),
    ),
    (
        "native/arm64/exec-lock.node",
        include_bytes!(
            "../../../../../../patches/acp-model-source/auggie/native/arm64/exec-lock.node"
        ),
    ),
];

#[cfg(test)]
#[path = "auggie_tests.rs"]
mod tests;
