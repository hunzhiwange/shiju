use super::super::{
    LINUX_GNU, Stage, contract, installed_runtime_exists, publish_linux_runtime, root,
};
use super::{Profile, Reviewed};
use crate::install::InstallLog;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    os::unix::fs::PermissionsExt,
    path::Path,
};

const AGENT: &str = "hermes";
const MANIFEST: &str = include_str!("../../../../../../patches/acp-model-source/hermes/linux.json");
const OVERLAY: &str =
    include_str!("../../../../../../patches/acp-model-source/hermes/linux-mcp.json");
const LAUNCHER: &str =
    include_str!("../../../../../../patches/acp-model-source/hermes/linux-entry.sh");
const PATCHER: &str =
    include_str!("../../../../../../docs/shiju/acp-model-source/evidence/hermes/apply_patch.py");

pub(super) const PROFILE: Profile = Profile::ReviewedLocal(&Reviewed {
    supports_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    targets: BTreeMap<String, String>,
    python: String,
    entry: String,
    args: Vec<String>,
    revision: String,
    hermes: Wheel,
    mcp: Wheel,
    acp_sdk: Wheel,
}

#[derive(Deserialize)]
struct Wheel {
    version: String,
}

#[derive(Deserialize)]
struct Overlay {
    files: BTreeMap<String, PatchFile>,
}

#[derive(Deserialize)]
struct PatchFile {
    original_sha256: String,
    patched_sha256: String,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Hermes Linux manifest".into())
}

fn supports_target() -> bool {
    LINUX_GNU
        && manifest().is_ok_and(|manifest| manifest.targets.contains_key(std::env::consts::ARCH))
}

fn reviewed_files(manifest: &Manifest) -> Result<BTreeMap<String, String>, String> {
    let base = contract(AGENT).ok_or("Missing Hermes runtime contract")?;
    if base.version != manifest.hermes.version
        || manifest.python != "3.12"
        || manifest.entry != "bin/hermes"
        || manifest.args != ["acp"]
    {
        return Err("Hermes Linux pin differs from the base contract".into());
    }
    let overlay: Overlay =
        serde_json::from_str(OVERLAY).map_err(|_| "Invalid Hermes Linux overlay")?;
    let mut files = base.files;
    for (name, hashes) in overlay.files {
        if files.get(&name) != Some(&hashes.original_sha256) {
            return Err("Hermes Linux overlay differs from the base contract".into());
        }
        files.insert(name, hashes.patched_sha256);
    }
    Ok(files)
}

fn regular_file(path: &Path) -> Result<(), String> {
    if !path.is_file() || path.canonicalize().ok().as_deref() != Some(path) {
        return Err("Hermes Linux artifact is missing or redirected".into());
    }
    Ok(())
}

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

fn python_machine(python: &Path) -> Result<u16, String> {
    let mut header = [0; 64];
    File::open(python)
        .and_then(|mut stream| stream.read_exact(&mut header))
        .map_err(|_| "Missing Hermes Python interpreter")?;
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || !matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
    {
        return Err("Hermes Linux requires a native ELF interpreter".into());
    }
    Ok(u16::from_le_bytes([header[18], header[19]]))
}

fn verify(directory: &Path, manifest: &Manifest) -> Result<(String, Vec<String>), String> {
    let directory = directory.canonicalize().map_err(|_| "Missing Hermes Linux installation")?;
    let site = directory.join(format!("lib/python{}/site-packages", manifest.python));
    for (name, digest) in reviewed_files(manifest)? {
        let path = site.join(name);
        regular_file(&path)?;
        let bytes = fs::read(&path).map_err(|_| "Cannot read reviewed Hermes artifact")?;
        if hex::encode(Sha256::digest(bytes)) != digest {
            return Err("Hermes Linux artifact checksum mismatch".into());
        }
    }
    for (directory, package, wheel) in [
        ("hermes_agent", "hermes-agent", &manifest.hermes),
        ("mcp", "mcp", &manifest.mcp),
        ("agent_client_protocol", "agent-client-protocol", &manifest.acp_sdk),
    ] {
        let metadata = site.join(format!("{directory}-{}.dist-info/METADATA", wheel.version));
        regular_file(&metadata)?;
        let metadata = fs::read_to_string(metadata).map_err(|_| "Missing Hermes wheel metadata")?;
        let headers = metadata.lines().take_while(|line| !line.is_empty());
        if !headers.clone().any(|line| {
            line.strip_prefix("Name: ").is_some_and(|name| name.eq_ignore_ascii_case(package))
        }) || !headers
            .clone()
            .any(|line| line.strip_prefix("Version: ") == Some(wheel.version.as_str()))
        {
            return Err("Hermes Linux wheel metadata differs from the pinned release".into());
        }
    }
    let python = directory.join("bin/python");
    let machine = match std::env::consts::ARCH {
        "x86_64" => 62,
        "aarch64" => 183,
        _ => return Err("No reviewed Hermes Linux target".into()),
    };
    let venv = directory.join("pyvenv.cfg");
    regular_file(&venv)?;
    let configuration =
        fs::read_to_string(venv).map_err(|_| "Missing Hermes Python configuration")?;
    if !configuration.lines().any(|line| line == "include-system-site-packages = false")
        || !configuration.lines().any(|line| line.starts_with("version_info = 3.12."))
        || !executable(&python)
        || python_machine(&python)? != machine
    {
        return Err("Hermes Linux Python environment does not match the target".into());
    }
    let entry = directory.join(&manifest.entry);
    regular_file(&entry)?;
    if !executable(&entry) || fs::read(&entry).ok().as_deref() != Some(LAUNCHER.as_bytes()) {
        return Err("Hermes Linux launcher differs from the reviewed entry".into());
    }
    Ok((
        entry.into_os_string().into_string().map_err(|_| "Invalid Hermes launcher path")?,
        manifest.args.clone(),
    ))
}

fn discover(runtime: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = manifest()?;
    let directory = runtime.join(&manifest.revision);
    if installed_runtime_exists(&directory)? {
        verify(&directory, &manifest).map(Some)
    } else {
        Ok(None)
    }
}

fn verify_launch(runtime: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let manifest = manifest()?;
    let owns = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|relative| relative.iter().next())
            .and_then(|component| component.to_str())
            .is_some_and(|name| name.starts_with("hermes-") && name.contains("-model-source-"))
    };
    let resolved = command.canonicalize().ok();
    let owned = owns(command, runtime)
        || runtime.canonicalize().is_ok_and(|runtime| {
            owns(command, &runtime) || resolved.as_deref().is_some_and(|path| owns(path, &runtime))
        });
    if !owned {
        return Ok(());
    }
    if !supports_target() || args != manifest.args.as_slice() {
        return Err("Hermes Linux requires a reviewed target and fixed ACP arguments".into());
    }
    let (entry, _) = discover(runtime)?.ok_or("Missing reviewed Hermes Linux installation")?;
    if command != Path::new(&entry) {
        return Err("Hermes Linux launch differs from the reviewed entry".into());
    }
    Ok(())
}

async fn install(log: &mut InstallLog) -> Result<(), String> {
    let runtime = root(AGENT)?;
    if discover(&runtime)?.is_some() {
        return Ok(());
    }
    let uv = crate::install::ensure_uv(log).await?;
    let manifest = manifest()?;
    let stage = Stage::new(AGENT, &runtime)?;
    let staged = stage.0.join("runtime");
    for (folder, metadata, patch, contents) in [
        (
            "state",
            include_str!(
                "../../../../../../docs/shiju/acp-model-source/evidence/hermes/patch.json"
            ),
            "hermes-agent-0.19.0-session-state.patch",
            include_str!(
                "../../../../../../docs/shiju/acp-model-source/evidence/hermes/hermes-agent-0.19.0-session-state.patch"
            ),
        ),
        (
            "coexistence",
            include_str!("../../../../../../patches/acp-model-source/hermes/patch.json"),
            "coexistence.patch",
            include_str!("../../../../../../patches/acp-model-source/hermes/coexistence.patch"),
        ),
        (
            "linux",
            OVERLAY,
            "linux-mcp.patch",
            include_str!("../../../../../../patches/acp-model-source/hermes/linux-mcp.patch"),
        ),
    ] {
        let directory = stage.0.join(folder);
        fs::create_dir(&directory).map_err(|_| "Cannot stage Hermes patch directory")?;
        for (name, text) in
            [("apply_patch.py", PATCHER), ("patch.json", metadata), (patch, contents)]
        {
            fs::write(directory.join(name), text).map_err(|_| "Cannot stage Hermes patch")?;
        }
    }
    let installer = stage.0.join("install_linux.py");
    for (name, content) in [
        ("linux.json", MANIFEST),
        ("linux-entry.sh", LAUNCHER),
        (
            "install_linux.py",
            include_str!("../../../../../../patches/acp-model-source/hermes/install_linux.py"),
        ),
    ] {
        fs::write(stage.0.join(name), content)
            .map_err(|_| "Cannot stage Hermes Linux installer")?;
    }
    crate::install::run_installer(
        log,
        "安装固定 Hermes Linux 制品",
        "python3",
        &[
            installer.to_str().ok_or("Invalid Hermes installer path")?,
            staged.to_str().ok_or("Invalid Hermes staging path")?,
            &uv,
        ],
    )
    .await?;
    verify(&staged, &manifest)?;
    publish_linux_runtime(&staged, &runtime.join(&manifest.revision))?;
    discover(&runtime)?.ok_or("Hermes Linux installation was not published")?;
    Ok(())
}

#[cfg(test)]
#[path = "hermes_tests.rs"]
mod tests;
