//! Independent releases for read-only, Unix MCP and Skill snapshot launches.
use super::{Profile, Reviewed};
use crate::managed_runtime::{self, linux_session_runtime as runtime};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/sigit/linux-readonly.json");
const UNIX_MCP_SOURCE: &str =
    include_str!("../../../../../../patches/acp-model-source/sigit/linux.json");
const UNIX_MCP_MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/sigit/linux-unix-mcp-reviewed.json");
const SKILL_SNAPSHOT_SOURCE: &str =
    include_str!("../../../../../../patches/acp-model-source/sigit/linux-skill-snapshot.json");
const SKILL_SNAPSHOT_MANIFEST: &str = include_str!(
    "../../../../../../patches/acp-model-source/sigit/linux-skill-snapshot-reviewed.json"
);
const SKILL_SNAPSHOT_PATCH: &[u8] =
    include_bytes!("../../../../../../patches/acp-model-source/sigit/linux-skill-snapshot.patch");
pub(in crate::managed_runtime) const READ_ONLY_REVISION: &str = "sigit-1.7.10-linux-readonly-v7";
pub(in crate::managed_runtime) const UNIX_MCP_REVISION: &str =
    "sigit-1.7.10-model-source-v6-unix-mcp";
pub(in crate::managed_runtime) const SKILL_SNAPSHOT_REVISION: &str =
    "sigit-1.7.10-model-source-v6-skill-snapshot";
const REVIEWED: Reviewed = Reviewed {
    supports_target,
    discover,
    discover_host: Some(discover),
    verify_launch,
    install: |log| Box::pin(install(log)),
};
pub(in crate::managed_runtime) const READ_ONLY_PROFILE: Profile =
    Profile::Derived { reviewed: &REVIEWED, runtime: contract };
const UNIX_MCP_REVIEWED: Reviewed = Reviewed {
    supports_target: unix_mcp_reviewed,
    discover: discover_unix_mcp,
    discover_host: Some(discover_unix_mcp),
    verify_launch,
    install: |log| Box::pin(install_unix_mcp(log)),
};
pub(in crate::managed_runtime) const UNIX_MCP_PROFILE: Profile =
    Profile::Derived { reviewed: &UNIX_MCP_REVIEWED, runtime: unix_mcp_contract };
const SKILL_SNAPSHOT_REVIEWED: Reviewed = Reviewed {
    supports_target: skill_snapshot_reviewed,
    discover: discover_skill_snapshot,
    discover_host: Some(discover_skill_snapshot),
    verify_launch,
    install: |log| Box::pin(install_skill_snapshot(log)),
};
pub(in crate::managed_runtime) const SKILL_SNAPSHOT_PROFILE: Profile =
    Profile::Derived { reviewed: &SKILL_SNAPSHOT_REVIEWED, runtime: skill_snapshot_contract };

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
}

#[derive(Deserialize)]
struct CandidateSource {
    version: String,
    unix_mcp_candidate: CandidateIdentity,
}

#[derive(Deserialize)]
struct CandidateIdentity {
    revision: String,
    prepared_tree_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnixMcpManifest {
    reviewed_runtimes: BTreeMap<String, UnixMcpApproval>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnixMcpApproval {
    prepared_tree_sha256: String,
    isolation_receipt_sha256: String,
    unix_mcp_isolation_receipt_sha256: String,
    runtime: managed_runtime::LinuxRuntimeContract,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillSnapshotSource {
    revision: String,
    base_revision: String,
    base_prepared_tree_sha256: String,
    patch_sha256: String,
    prepared_tree_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillSnapshotManifest {
    reviewed_runtimes: BTreeMap<String, SkillSnapshotApproval>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillSnapshotApproval {
    prepared_tree_sha256: String,
    isolation_receipt_sha256: String,
    skill_snapshot_isolation_receipt_sha256: String,
    runtime: managed_runtime::LinuxRuntimeContract,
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
    if manifest.revision != READ_ONLY_REVISION {
        return Err("Invalid siGit Linux read-only revision".into());
    }
    current_contract(reviewed_for(&manifest, &current_target())?)
}

fn current_target() -> String {
    format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
}

fn current_contract(
    value: Option<managed_runtime::LinuxRuntimeContract>,
) -> Result<Option<managed_runtime::LinuxRuntimeContract>, String> {
    if let Some(value) = &value {
        runtime::validate(value)?;
    }
    Ok(value)
}

fn supports_target() -> bool {
    contract().is_ok_and(|value| value.is_some())
}

pub(in crate::managed_runtime) fn unix_mcp_reviewed() -> bool {
    unix_mcp_contract().is_ok_and(|value| value.is_some())
}

pub(in crate::managed_runtime) fn skill_snapshot_reviewed() -> bool {
    skill_snapshot_contract().is_ok_and(|value| value.is_some())
}

pub(super) fn default_profile() -> Profile {
    if unix_mcp_reviewed() {
        UNIX_MCP_PROFILE
    } else if skill_snapshot_reviewed() {
        SKILL_SNAPSHOT_PROFILE
    } else {
        READ_ONLY_PROFILE
    }
}

pub(in crate::managed_runtime) fn profile_for_revision(
    revision: &std::ffi::OsStr,
) -> Option<Profile> {
    if revision == UNIX_MCP_REVISION {
        Some(UNIX_MCP_PROFILE)
    } else if revision == SKILL_SNAPSHOT_REVISION {
        Some(SKILL_SNAPSHOT_PROFILE)
    } else if revision == READ_ONLY_REVISION {
        Some(READ_ONLY_PROFILE)
    } else {
        None
    }
}

fn unix_mcp_contract() -> Result<Option<managed_runtime::LinuxRuntimeContract>, String> {
    if !managed_runtime::LINUX_GNU {
        return Ok(None);
    }
    let source = serde_json::from_str(UNIX_MCP_SOURCE)
        .map_err(|_| "Invalid siGit Linux Unix MCP source pin")?;
    let manifest = serde_json::from_str(UNIX_MCP_MANIFEST)
        .map_err(|_| "Invalid siGit Linux Unix MCP review manifest")?;
    current_contract(unix_mcp_for(&source, &manifest, &current_target())?)
}

fn unix_mcp_for(
    source: &CandidateSource,
    manifest: &UnixMcpManifest,
    target: &str,
) -> Result<Option<managed_runtime::LinuxRuntimeContract>, String> {
    let Some(loader) = loader_for_target(target) else { return Ok(None) };
    let Some(approval) = manifest.reviewed_runtimes.get(target) else { return Ok(None) };
    let candidate = &source.unix_mcp_candidate;
    if candidate.revision != UNIX_MCP_REVISION
        || !digest(&candidate.prepared_tree_sha256)
        || approval.prepared_tree_sha256 != candidate.prepared_tree_sha256
        || !reviewed_candidate_runtime(
            &approval.runtime,
            &candidate.revision,
            &source.version,
            target,
            loader,
            [&approval.isolation_receipt_sha256, &approval.unix_mcp_isolation_receipt_sha256],
        )
    {
        return Err("Invalid siGit Linux Unix MCP release approval".into());
    }
    Ok(Some(approval.runtime.clone()))
}

fn skill_snapshot_contract() -> Result<Option<managed_runtime::LinuxRuntimeContract>, String> {
    if !managed_runtime::LINUX_GNU {
        return Ok(None);
    }
    let source = serde_json::from_str(SKILL_SNAPSHOT_SOURCE)
        .map_err(|_| "Invalid siGit Linux Skill snapshot source pin")?;
    let base = serde_json::from_str(UNIX_MCP_SOURCE)
        .map_err(|_| "Invalid siGit Linux Skill snapshot base pin")?;
    let manifest: SkillSnapshotManifest = serde_json::from_str(SKILL_SNAPSHOT_MANIFEST)
        .map_err(|_| "Invalid siGit Linux Skill snapshot review manifest")?;
    let target = current_target();
    let Some(approval) = manifest.reviewed_runtimes.get(&target) else { return Ok(None) };
    let contract = skill_snapshot_for(&source, &base, approval, &target)?;
    let read_only = serde_json::from_str(MANIFEST).map_err(|_| "Invalid siGit Linux manifest")?;
    let unix_mcp = serde_json::from_str(UNIX_MCP_MANIFEST)
        .map_err(|_| "Invalid siGit Linux Unix MCP review manifest")?;
    reject_reused_skill_evidence(approval, &read_only, &unix_mcp)?;
    current_contract(contract)
}

fn skill_snapshot_for(
    source: &SkillSnapshotSource,
    base: &CandidateSource,
    approval: &SkillSnapshotApproval,
    target: &str,
) -> Result<Option<managed_runtime::LinuxRuntimeContract>, String> {
    use sha2::{Digest, Sha256};

    let Some(loader) = loader_for_target(target) else { return Ok(None) };
    let receipts = [
        approval.isolation_receipt_sha256.as_str(),
        approval.skill_snapshot_isolation_receipt_sha256.as_str(),
    ];
    if source.revision != SKILL_SNAPSHOT_REVISION
        || source.base_revision != UNIX_MCP_REVISION
        || source.base_revision != base.unix_mcp_candidate.revision
        || !digest(&source.base_prepared_tree_sha256)
        || source.base_prepared_tree_sha256 != base.unix_mcp_candidate.prepared_tree_sha256
        || !digest(&source.prepared_tree_sha256)
        || source.prepared_tree_sha256 == source.base_prepared_tree_sha256
        || source.patch_sha256 != hex::encode(Sha256::digest(SKILL_SNAPSHOT_PATCH))
        || approval.prepared_tree_sha256 != source.prepared_tree_sha256
        || !reviewed_candidate_runtime(
            &approval.runtime,
            &source.revision,
            &base.version,
            target,
            loader,
            receipts,
        )
        || approval.runtime.files.values().any(|file| receipts.contains(&file.sha256.as_str()))
    {
        return Err("Invalid siGit Linux Skill snapshot release approval".into());
    }
    Ok(Some(approval.runtime.clone()))
}

fn reject_reused_skill_evidence(
    approval: &SkillSnapshotApproval,
    read_only: &Manifest,
    unix_mcp: &UnixMcpManifest,
) -> Result<(), String> {
    let receipts = [
        approval.isolation_receipt_sha256.as_str(),
        approval.skill_snapshot_isolation_receipt_sha256.as_str(),
    ];
    let mut prior_receipts = read_only
        .reviewed_runtimes
        .values()
        .map(|row| row.isolation_receipt_sha256.as_str())
        .chain(unix_mcp.reviewed_runtimes.values().flat_map(|row| {
            [row.isolation_receipt_sha256.as_str(), row.unix_mcp_isolation_receipt_sha256.as_str()]
        }));
    if prior_receipts.any(|digest| receipts.contains(&digest)) {
        return Err("siGit Linux Skill snapshot requires its own isolation evidence".into());
    }
    Ok(())
}

fn loader_for_target(target: &str) -> Option<&'static str> {
    match target {
        "x86_64-unknown-linux-gnu" => Some("libraries/ld-linux-x86-64.so.2"),
        "aarch64-unknown-linux-gnu" => Some("libraries/ld-linux-aarch64.so.1"),
        _ => None,
    }
}

fn reviewed_candidate_runtime(
    value: &managed_runtime::LinuxRuntimeContract,
    revision: &str,
    version: &str,
    target: &str,
    loader: &str,
    receipts: [&str; 2],
) -> bool {
    receipts.into_iter().all(digest)
        && receipts[0] != receipts[1]
        && value.revision == revision
        && value.version == version
        && value.target == target
        && value.entry == Path::new("package/sigit")
        && value.args == ["--acp"]
        && value.native.is_none()
        && value.files.values().all(|file| digest(&file.sha256))
        && ["package/sigit", loader]
            .iter()
            .all(|name| value.files.get(Path::new(name)).is_some_and(|file| file.executable))
        && ["LICENSE", "NOTICE", "build-receipt.json"].iter().all(|name| {
            value
                .files
                .get(Path::new(name))
                .is_some_and(|file| !file.executable && !receipts.contains(&file.sha256.as_str()))
        })
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    discover_contract(root, contract()?)
}

fn discover_unix_mcp(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    discover_contract(root, unix_mcp_contract()?)
}

fn discover_skill_snapshot(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    discover_contract(root, skill_snapshot_contract()?)
}

fn discover_contract(
    root: &Path,
    contract: Option<managed_runtime::LinuxRuntimeContract>,
) -> Result<Option<(String, Vec<String>)>, String> {
    let Some(contract) = contract else { return Ok(None) };
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve siGit installation root".into()),
    };
    let directory = root.join(&contract.revision);
    if !directory.try_exists().map_err(|_| "Cannot inspect siGit installation")? {
        return Ok(None);
    }
    verify_release_tree(&directory, &contract, false)?;
    let entry = directory.join(&contract.entry);
    Ok(Some((entry.to_str().ok_or("Invalid siGit Linux entry")?.into(), contract.args)))
}

fn verify_release_tree(
    directory: &Path,
    contract: &managed_runtime::LinuxRuntimeContract,
    private: bool,
) -> Result<(), String> {
    runtime::directory_id(directory, private)?;
    runtime::verify_tree(directory, contract, private)?;
    managed_runtime::linux_source_runtime::verify_layout(directory, contract)?;
    if contract.revision == SKILL_SNAPSHOT_REVISION {
        use std::io::Read;

        let receipt = Path::new("build-receipt.json");
        let pin =
            contract.files.get(receipt).ok_or("Missing siGit Skill snapshot build receipt")?;
        let file = runtime::verified_file(&directory.join(receipt), pin)?;
        let mut bytes = Vec::new();
        file.take(16385)
            .read_to_end(&mut bytes)
            .map_err(|_| "Cannot read siGit Skill snapshot build receipt")?;
        if bytes.len() > 16384 {
            return Err("Oversized siGit Skill snapshot build receipt".into());
        }
        let receipt = serde_json::from_slice(&bytes)
            .map_err(|_| "Invalid siGit Skill snapshot build receipt")?;
        let source = serde_json::from_str(SKILL_SNAPSHOT_SOURCE)
            .map_err(|_| "Invalid siGit Linux Skill snapshot source pin")?;
        verify_skill_snapshot_receipt(&source, contract, &receipt)?;
    }
    Ok(())
}

fn verify_skill_snapshot_receipt(
    source: &SkillSnapshotSource,
    contract: &managed_runtime::LinuxRuntimeContract,
    receipt: &serde_json::Value,
) -> Result<(), String> {
    let expected_loader =
        loader_for_target(&contract.target).and_then(|loader| loader.strip_prefix("libraries/"));
    let files: BTreeMap<_, _> = contract
        .files
        .iter()
        .filter(|(path, _)| path.as_path() != Path::new("build-receipt.json"))
        .collect();
    if receipt["revision"] != contract.revision
        || receipt["version"] != contract.version
        || receipt["target"] != contract.target
        || receipt["prepared_tree_sha256"] != source.prepared_tree_sha256
        || expected_loader.is_none()
        || receipt["loader"].as_str() != expected_loader
        || receipt["files"]
            != serde_json::to_value(files).map_err(|_| "Invalid siGit Skill file pins")?
    {
        return Err("siGit Skill snapshot build receipt differs from the reviewed release".into());
    }
    Ok(())
}

fn verify_launch(_root: &Path, _command: &Path, _args: &[String]) -> Result<(), String> {
    // Persistent and hand-written launch paths cannot bypass request staging.
    Err("siGit Linux requires a reviewed request-owned supervisor".into())
}

async fn install(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let contract =
        contract()?.ok_or("siGit Linux awaits reviewed output hashes and native isolation")?;
    install_contract(log, contract)
}

async fn install_unix_mcp(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let contract =
        unix_mcp_contract()?.ok_or("siGit Linux Unix MCP awaits reviewed output and isolation")?;
    install_contract(log, contract)
}

async fn install_skill_snapshot(log: &mut crate::install::InstallLog) -> Result<(), String> {
    let contract = skill_snapshot_contract()?
        .ok_or("siGit Linux Skill snapshot awaits reviewed output and isolation")?;
    install_contract(log, contract)
}

fn install_contract(
    log: &mut crate::install::InstallLog,
    contract: managed_runtime::LinuxRuntimeContract,
) -> Result<(), String> {
    let root = managed_runtime::root("sigit")?;
    if discover_contract(&root, Some(contract.clone()))?.is_some() {
        return Ok(());
    }
    // prepare_linux.py build writes here only when the operator selects this
    // candidate cache as its explicit output. Only compiled review can admit it.
    let candidate: PathBuf = root.join("candidates").join(&contract.revision);
    verify_release_tree(&candidate, &contract, true)?;
    managed_runtime::publish_linux_runtime(&candidate, &root.join(&contract.revision))?;
    let step = format!("Installed reviewed siGit Linux runtime {}", contract.revision);
    discover_contract(&root, Some(contract))?
        .ok_or("Missing siGit installation after publication")?;
    log.steps.push(step);
    Ok(())
}

#[cfg(test)]
#[path = "sigit_tests.rs"]
mod tests;
