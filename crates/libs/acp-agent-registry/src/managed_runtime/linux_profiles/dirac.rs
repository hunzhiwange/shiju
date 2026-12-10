//! Fixed Linux Dirac installation. Native tools still require full access.
use super::{Profile, Reviewed};
use crate::managed_runtime::{self, Stage};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const PATCHES: [(&str, &str); 4] = [
    ("apply.py", include_str!("../../../../../../patches/acp-model-source/dirac/apply.py")),
    (
        "session-mcp.mjs",
        include_str!("../../../../../../patches/acp-model-source/dirac/session-mcp.mjs"),
    ),
    (
        "apply-linux.py",
        include_str!("../../../../../../patches/acp-model-source/dirac/apply-linux.py"),
    ),
    (
        "linux-session.mjs",
        include_str!("../../../../../../patches/acp-model-source/dirac/linux-session.mjs"),
    ),
];
const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/dirac/linux-artifacts.json");
const ARGS: &[&str] = &["--acp"];
const LINK: &str = "node_modules/.bin/dirac";

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target,
    discover,
    // Private model, skill and MCP support remain gated pending Linux evidence.
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    package: String,
    version: String,
    revision: String,
    bin: String,
    rg: String,
    files: BTreeMap<String, String>,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    sha256: String,
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Dirac Linux manifest".into())
}

fn supports_target() -> bool {
    managed_runtime::LINUX_GNU
        && manifest().is_ok_and(|manifest| manifest.targets.contains_key(std::env::consts::ARCH))
}

fn check_paths(directory: &Path, manifest: &Manifest) -> Result<PathBuf, String> {
    let parent = directory.parent().ok_or("Missing Dirac Linux runtime root")?;
    let name = directory.file_name().ok_or("Missing Dirac Linux runtime directory")?;
    let expected_root =
        parent.canonicalize().map_err(|_| "Missing Dirac Linux runtime root")?.join(name);
    let package = Path::new("node_modules").join(&manifest.package);
    let engine = Path::new("node_modules/@modelcontextprotocol/sdk/package.json");
    for relative in manifest.files.keys().map(|name| package.join(name)).chain([
        package.join(&manifest.rg),
        package.join("package.json"),
        engine.to_owned(),
    ]) {
        let path = directory.join(&relative);
        if !path.symlink_metadata().is_ok_and(|metadata| metadata.is_file())
            || path.canonicalize().ok().as_ref() != Some(&expected_root.join(&relative))
        {
            return Err("Dirac Linux artifact is missing or redirected".into());
        }
    }
    let entry = directory.join(package.join(&manifest.bin));
    let link = directory.join(LINK);
    let expected_link = Path::new("..").join(&manifest.package).join(&manifest.bin);
    if fs::read_link(&link).ok().as_ref() != Some(&expected_link)
        || link.canonicalize().ok().as_ref()
            != Some(&expected_root.join(package.join(&manifest.bin)))
    {
        return Err("Unexpected Dirac Linux launcher link".into());
    }
    for executable in [&entry, &directory.join(package.join(&manifest.rg))] {
        if !executable.metadata().is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0) {
            return Err("Dirac Linux launcher or search helper is not executable".into());
        }
    }
    Ok(entry)
}

fn verified_entry(directory: &Path, manifest: &Manifest, arch: &str) -> Result<PathBuf, String> {
    let target = manifest.targets.get(arch).ok_or("Unsupported Dirac Linux architecture")?;
    let mut contract =
        managed_runtime::contract("dirac").ok_or("Missing Dirac release contract")?;
    if contract.package != manifest.package
        || contract.version != manifest.version
        || contract.bin != manifest.bin
    {
        return Err("Dirac Linux manifest differs from the fixed release".into());
    }
    let entry = check_paths(directory, manifest)?;
    contract.files.clone_from(&manifest.files);
    contract.files.insert(manifest.rg.clone(), target.sha256.clone());
    managed_runtime::verify(directory, &contract)?;
    Ok(entry)
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = manifest()?;
    let directory = root.join(&manifest.revision);
    if !managed_runtime::installed_runtime_exists(&directory)? {
        return Ok(None);
    }
    let entry = verified_entry(&directory, &manifest, std::env::consts::ARCH)?;
    let command = entry.to_str().ok_or("Dirac executable path is not Unicode")?;
    Ok(Some((command.into(), vec!["--acp".into()])))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let manifest = manifest()?;
    let directory = root.join(&manifest.revision);
    let canonical_directory = root.canonicalize().ok().map(|root| root.join(&manifest.revision));
    let resolved = command.canonicalize().ok();
    let belongs_to = |path: &Path| {
        command.starts_with(path) || resolved.as_ref().is_some_and(|entry| entry.starts_with(path))
    };
    if !belongs_to(&directory) && !canonical_directory.as_deref().is_some_and(belongs_to) {
        return Ok(());
    }
    if !supports_target() || args != ARGS {
        return Err("Unsupported fixed Dirac Linux launch".into());
    }
    let (expected, _) = discover(root)?.ok_or("Fixed Dirac Linux executable is missing")?;
    let entry = Path::new(&expected);
    let relative = entry.strip_prefix(&directory).map_err(|_| "Unexpected Dirac entry path")?;
    if [Some(directory.as_path()), canonical_directory.as_deref()]
        .into_iter()
        .flatten()
        .any(|base| command == base.join(relative) || command == base.join(LINK))
    {
        Ok(())
    } else {
        Err("Unexpected fixed Dirac Linux executable path".into())
    }
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let root = managed_runtime::root("dirac")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    let manifest = manifest()?;
    let stage = Stage::new("dirac", &root)?;
    let assets = &stage.0;
    let runtime = assets.join(&manifest.revision);
    fs::create_dir(assets.join("dirac")).map_err(|_| "Cannot stage Dirac Linux patches")?;
    for (name, contents) in PATCHES {
        fs::write(assets.join("dirac").join(name), contents)
            .map_err(|_| "Cannot stage Dirac Linux patches")?;
    }
    fs::write(assets.join("dirac/linux-artifacts.json"), MANIFEST)
        .map_err(|_| "Cannot stage Dirac Linux manifest")?;
    fs::write(assets.join("contracts.json"), include_str!("../contracts.json"))
        .map_err(|_| "Cannot stage Dirac release contract")?;
    let installer = assets.join("install.py");
    fs::write(&installer, include_str!("../install.py"))
        .map_err(|_| "Cannot stage Dirac installer")?;

    let assets = assets.to_str().ok_or("Dirac staging path must be Unicode")?;
    let staged = runtime.to_str().ok_or("Dirac runtime path must be Unicode")?;
    let installer = installer.to_str().ok_or("Dirac installer path must be Unicode")?;
    let python = crate::python::require_python().await?;
    crate::install::run_installer(
        log,
        "安装 Dirac 固定版本",
        "env",
        &[
            "NODE_OPTIONS=",
            "NODE_PATH=",
            "npm_config_global=false",
            "npm_config_package_lock=true",
            &format!("npm_config_userconfig={assets}/npm-user.conf"),
            &format!("npm_config_globalconfig={assets}/npm-global.conf"),
            &python,
            "-I",
            installer,
            assets,
            staged,
            "dirac",
        ],
    )
    .await?;
    let package = runtime.join("node_modules").join(&manifest.package);
    crate::install::run_installer(
        log,
        "应用 Dirac Linux 补丁",
        &python,
        &[
            "-I",
            &format!("{assets}/dirac/apply-linux.py"),
            package.to_str().ok_or("Dirac package path must be Unicode")?,
        ],
    )
    .await?;
    verified_entry(&runtime, &manifest, std::env::consts::ARCH)?;
    managed_runtime::publish_linux_runtime(&runtime, &root.join(&manifest.revision))?;
    discover(&root)?.ok_or("Published Dirac Linux runtime is unavailable")?;
    Ok(())
}

#[cfg(test)]
#[path = "dirac_tests.rs"]
mod tests;
