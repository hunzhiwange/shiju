//! Fixed read-only source derivative. Local build receipts never authorize discovery.
use super::{Profile, Reviewed};
use crate::managed_runtime::{self, linux_session_runtime as runtime};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/sigit/linux-readonly.json");
const UNIX_MCP_REVISION: &str = "sigit-1.7.10-model-source-v6-unix-mcp";
const REVIEWED: Reviewed = Reviewed {
    supports_target,
    discover,
    discover_host: Some(discover),
    verify_launch,
    install: |log| Box::pin(install(log)),
};
pub(super) const PROFILE: Profile = Profile::Derived { reviewed: &REVIEWED, runtime: contract };

#[derive(Deserialize)]
struct Manifest {
    revision: String,
    version: String,
    reviewed_runtimes: BTreeMap<String, Approval>,
}
#[derive(Deserialize)]
struct Approval {
    isolation_receipt_sha256: String,
    runtime: managed_runtime::LinuxRuntimeContract,
    unix_mcp_isolation_receipt_sha256: Option<String>,
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value.bytes().any(|b| b != b'0')
        && value.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn reviewed_for(
    manifest: &Manifest,
    target: &str,
) -> Result<Option<managed_runtime::LinuxRuntimeContract>, String> {
    let Some(approval) = manifest.reviewed_runtimes.get(target) else { return Ok(None) };
    let value = &approval.runtime;
    let loader = if target.starts_with("x86_64-") {
        "ld-linux-x86-64.so.2"
    } else {
        "ld-linux-aarch64.so.1"
    };
    if !digest(&approval.isolation_receipt_sha256)
        || value.revision != manifest.revision
        || value.version != manifest.version
        || value.target != target
        || value.entry != Path::new("package/sigit")
        || value.args != ["--acp"]
        || value.native.is_some()
        || !value
            .files
            .get(Path::new("package/sigit"))
            .is_some_and(|f| f.executable && digest(&f.sha256))
        || !value.files.get(&Path::new("libraries").join(loader)).is_some_and(|f| f.executable)
        || ["LICENSE", "NOTICE", "build-receipt.json"]
            .iter()
            .any(|p| !value.files.contains_key(Path::new(p)))
    {
        return Err("Invalid siGit Linux read-only release approval".into());
    }
    Ok(Some(value.clone()))
}

fn contract() -> Result<Option<managed_runtime::LinuxRuntimeContract>, String> {
    if !managed_runtime::LINUX_GNU {
        return Ok(None);
    }
    let manifest: Manifest =
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid siGit Linux manifest")?;
    let value = reviewed_for(&manifest, &format!("{}-unknown-linux-gnu", std::env::consts::ARCH))?;
    if let Some(value) = &value {
        runtime::validate(value)?;
    }
    Ok(value)
}

fn supports_target() -> bool {
    contract().is_ok_and(|value| value.is_some())
}

pub(in crate::managed_runtime) fn unix_mcp_reviewed() -> bool {
    if !managed_runtime::LINUX_GNU {
        return false;
    }
    let Ok(manifest) = serde_json::from_str::<Manifest>(MANIFEST) else { return false };
    unix_mcp_approvals(&manifest) && supports_target()
}

fn unix_mcp_approvals(manifest: &Manifest) -> bool {
    manifest.revision == UNIX_MCP_REVISION
        && ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"].into_iter().all(|target| {
            reviewed_for(manifest, target).is_ok_and(|runtime| runtime.is_some())
                && manifest.reviewed_runtimes.get(target).is_some_and(|approval| {
                    approval.unix_mcp_isolation_receipt_sha256.as_deref().is_some_and(|receipt| {
                        digest(receipt) && receipt != approval.isolation_receipt_sha256
                    })
                })
        })
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let Some(contract) = contract()? else { return Ok(None) };
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve siGit installation root".into()),
    };
    let directory = root.join(&contract.revision);
    if !directory.try_exists().map_err(|_| "Cannot inspect siGit installation")? {
        return Ok(None);
    }
    runtime::directory_id(&directory, false)?;
    runtime::verify_tree(&directory, &contract, false)?;
    managed_runtime::linux_source_runtime::verify_layout(&directory, &contract)?;
    let entry = directory.join(&contract.entry);
    Ok(Some((entry.to_str().ok_or("Invalid siGit Linux entry")?.into(), contract.args)))
}

fn verify_launch(_root: &Path, _command: &Path, _args: &[String]) -> Result<(), String> {
    // Persistent and hand-written launch paths cannot bypass request staging.
    Err("siGit Linux requires a reviewed request-owned read-only supervisor".into())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let contract =
        contract()?.ok_or("siGit Linux awaits reviewed output hashes and native isolation")?;
    let root = managed_runtime::root("sigit")?;
    if discover(&root)?.is_some() {
        return Ok(());
    }
    // prepare_linux.py build writes here only when the operator selects this
    // candidate cache as its explicit output. Trust comes from MANIFEST above.
    let candidate: PathBuf = root.join("candidates").join(&contract.revision);
    runtime::directory_id(&candidate, true)?;
    runtime::verify_tree(&candidate, &contract, true)?;
    managed_runtime::linux_source_runtime::verify_layout(&candidate, &contract)?;
    managed_runtime::publish_linux_runtime(&candidate, &root.join(&contract.revision))?;
    discover(&root)?.ok_or("Missing siGit installation after publication")?;
    log.steps.push("Installed reviewed siGit Linux read-only runtime".into());
    Ok(())
}

#[cfg(test)]
#[path = "sigit_tests.rs"]
mod tests;
