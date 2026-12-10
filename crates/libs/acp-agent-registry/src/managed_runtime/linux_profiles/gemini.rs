use super::{InstallFuture, Profile, Reviewed};
use crate::install::InstallLog;
use std::{collections::BTreeMap, os::unix::fs::PermissionsExt, path::Path};

use super::super::{
    CONTRACTS, Stage, contract, installed_runtime_exists, publish_linux_runtime,
    reviewed_command_at, root,
};

pub(in crate::managed_runtime) const REVISION: &str = "gemini-0.66.0-model-source-v4";
const ACP_FLAG: &str = "--experimental-acp";
const HASHES: &str =
    include_str!("../../../../../../patches/acp-model-source/gemini/linux-hashes.json");

pub(super) const PROFILE: Profile = Profile::ReviewedLocal(&Reviewed {
    supports_target,
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

fn supports_target() -> bool {
    super::super::LINUX_GNU
}

fn discover(runtime: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let directory = runtime.join(REVISION);
    if installed_runtime_exists(&directory)? { verify(&directory).map(Some) } else { Ok(None) }
}

fn verify(directory: &Path) -> Result<(String, Vec<String>), String> {
    let mut contract = contract("gemini").ok_or("Missing Gemini runtime contract")?;
    let hashes: BTreeMap<String, String> =
        serde_json::from_str(HASHES).map_err(|_| "Invalid Gemini Linux hashes")?;
    contract.files.extend(hashes);

    let directory = directory.canonicalize().map_err(|_| "Missing Gemini Linux runtime")?;
    let package = directory.join("node_modules").join(&contract.package);
    for name in contract.files.keys().map(String::as_str).chain(["package.json"]) {
        let file = package.join(name);
        if file.canonicalize().ok().as_ref() != Some(&file) || !file.is_file() {
            return Err("Gemini Linux artifact is missing or redirected".into());
        }
    }
    let lock: serde_json::Value = serde_json::from_slice(
        &std::fs::read(directory.join("package-lock.json"))
            .map_err(|_| "Missing Gemini npm lockfile")?,
    )
    .map_err(|_| "Invalid Gemini npm lockfile")?;
    let contracts: serde_json::Value =
        serde_json::from_str(CONTRACTS).map_err(|_| "Invalid Gemini runtime contract")?;
    let expected_integrity =
        contracts["gemini"]["integrity"].as_str().ok_or("Missing Gemini npm integrity pin")?;
    let lock_entry = format!("node_modules/{}", contract.package);
    if lock["packages"][lock_entry.as_str()]["integrity"].as_str() != Some(expected_integrity) {
        return Err("Gemini npm archive integrity differs from the reviewed release".into());
    }

    let metadata: serde_json::Value = serde_json::from_slice(
        &std::fs::read(package.join("package.json"))
            .map_err(|_| "Missing Gemini package metadata")?,
    )
    .map_err(|_| "Invalid Gemini package metadata")?;
    if metadata["optionalDependencies"].as_object().is_some_and(|dependencies| {
        dependencies.keys().any(|name| {
            [directory.join("node_modules"), package.join("node_modules")]
                .iter()
                .any(|modules| std::fs::symlink_metadata(modules.join(name)).is_ok())
        })
    }) {
        return Err("Gemini Linux requires the JavaScript-only package layout".into());
    }

    let (entry, args) = reviewed_command_at("gemini", &directory, &contract)?;
    if std::fs::metadata(&entry).map_err(|_| "Missing Gemini Linux entry")?.permissions().mode()
        & 0o111
        == 0
    {
        return Err("Gemini Linux entry is not executable".into());
    }
    if !fixed_args(&args) {
        return Err("Invalid reviewed Gemini ACP arguments".into());
    }
    Ok((entry, args))
}

fn owned_entry(path: &Path, runtime: &Path) -> bool {
    path.strip_prefix(runtime)
        .ok()
        .and_then(|relative| relative.components().next())
        .is_some_and(|directory| directory.as_os_str() == REVISION)
}

fn fixed_args(args: &[String]) -> bool {
    matches!(args, [flag] if flag == ACP_FLAG)
}

fn verify_launch(runtime: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let resolved = command.canonicalize().ok();
    let owned = owned_entry(command, runtime)
        || runtime.canonicalize().is_ok_and(|runtime| {
            owned_entry(command, &runtime)
                || resolved.as_deref().is_some_and(|path| owned_entry(path, &runtime))
        });
    if !owned {
        return Ok(());
    }
    if !supports_target() || !fixed_args(args) {
        return Err("Gemini Linux requires a reviewed target and fixed ACP arguments".into());
    }
    let (entry, _) = discover(runtime)?.ok_or("Missing reviewed Gemini installation")?;
    if resolved.is_none() || Path::new(&entry).canonicalize().ok() != resolved {
        return Err("Gemini Linux launch differs from the reviewed entry".into());
    }
    Ok(())
}

async fn install(log: &mut InstallLog) -> Result<(), String> {
    let runtime = root("gemini")?;
    if discover(&runtime)?.is_some() {
        return Ok(());
    }
    let stage = Stage::new("gemini", &runtime)?;
    let staged = stage.0.join("runtime");
    for (name, contents) in [
        ("contracts.json", CONTRACTS),
        ("linux-hashes.json", HASHES),
        (
            "history.patch",
            include_str!(
                "../../../../../../patches/acp-model-source/gemini/gemini-cli-0.66.0-history.patch"
            ),
        ),
        (
            "linux-mcp.patch",
            include_str!(
                "../../../../../../patches/acp-model-source/gemini/gemini-cli-0.66.0-linux-mcp.patch"
            ),
        ),
        (
            "install.py",
            include_str!("../../../../../../patches/acp-model-source/gemini/install_linux.py"),
        ),
    ] {
        std::fs::write(stage.0.join(name), contents)
            .map_err(|_| "Cannot stage Gemini Linux installer")?;
    }
    crate::install::run_installer(
        log,
        "安装固定 Gemini Linux 制品",
        "python3",
        &[
            stage.0.join("install.py").to_str().ok_or("Invalid Gemini installer path")?,
            staged.to_str().ok_or("Invalid Gemini staging path")?,
        ],
    )
    .await?;
    verify(&staged)?;
    publish_linux_runtime(&staged, &runtime.join(REVISION))?;
    discover(&runtime)?.ok_or("Gemini installation was not published")?;
    Ok(())
}

#[cfg(test)]
#[path = "gemini_linux_tests.rs"]
mod tests;
