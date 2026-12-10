//! Reviewed patched CLIs installed beside, rather than over, native user installations.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
#[path = "managed_runtime/versions.rs"]
pub(crate) mod versions;

#[cfg(any(windows, all(test, not(target_arch = "wasm32"))))]
#[path = "managed_runtime/windows.rs"]
pub(crate) mod windows;

#[cfg(target_os = "macos")]
#[path = "managed_runtime/kimi_macos.rs"]
mod kimi_macos;

#[cfg(windows)]
pub fn windows_acp_model_sources(agent: &str) -> (bool, bool) {
    windows::sources(agent).unwrap_or_default()
}

#[cfg(windows)]
pub fn verify_windows_acp_launch(
    agent: &str,
    command: &str,
    args: &[String],
    session_model: bool,
) -> Result<PathBuf, String> {
    windows::verify_launch(agent, command, Some(args), Some(session_model))
}

#[cfg(windows)]
pub fn verify_windows_acp_installation(agent: &str, command: &str, args: &[String]) -> Result<(), String> {
    windows::verify_launch(agent, command, Some(args), None).map(|_| ())
}

#[cfg(windows)]
pub fn reviewed_windows_glm_node() -> Result<PathBuf, String> {
    windows::glm_node()
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "managed_runtime/linux_cli.rs"]
mod linux_cli;
#[cfg(target_os = "linux")]
#[path = "managed_runtime/linux_profiles.rs"]
mod linux_profiles;

/// Whether the current target has a compiled siGit Unix MCP release review.
/// Use the launch verifier before granting MCP to a concrete ACP process.
pub fn sigit_linux_unix_mcp_reviewed() -> bool {
    #[cfg(target_os = "linux")]
    return linux_profiles::sigit::unix_mcp_reviewed();
    #[cfg(not(target_os = "linux"))]
    false
}

/// Verify the exact command of a live siGit Unix MCP lease, including both
/// artifact trees. A lease for any other siGit revision cannot authorize MCP.
pub fn verify_sigit_linux_unix_mcp_launch(
    command: &Path,
    args: &[String],
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    return linux_session_runtime::verify_sigit_unix_mcp(command, args);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (command, args);
        Err("siGit Unix MCP requires a reviewed GNU/Linux runtime".into())
    }
}

/// Whether the current target has a compiled siGit Skill snapshot review.
#[cfg(target_os = "linux")]
pub fn sigit_linux_skill_snapshot_reviewed() -> bool {
    linux_profiles::sigit::skill_snapshot_reviewed()
}

/// Verify the exact active Skill snapshot lease and both of its artifact trees.
#[cfg(target_os = "linux")]
pub fn verify_sigit_linux_skill_snapshot_launch(
    command: &Path,
    args: &[String],
) -> Result<(), String> {
    linux_session_runtime::verify_sigit_skill_snapshot(command, args)
}

#[cfg(target_os = "linux")]
#[path = "managed_runtime/codex.rs"]
mod codex;
#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "managed_runtime/omp.rs"]
mod omp;
#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "managed_runtime/stakpak.rs"]
mod stakpak;
#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "managed_runtime/vtcode.rs"]
mod vtcode;

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "managed_runtime/droid.rs"]
mod droid;
#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "managed_runtime/iflow.rs"]
mod iflow;
#[cfg(target_os = "linux")]
#[path = "managed_runtime/junie.rs"]
mod junie;
#[cfg(target_os = "linux")]
#[path = "managed_runtime/copilot.rs"]
mod copilot;

#[cfg(target_os = "linux")]
#[allow(dead_code, reason = "reserved verifier until its Linux profile is approved")]
#[path = "managed_runtime/goose.rs"]
mod goose;
#[cfg(target_os = "linux")]
#[allow(dead_code, reason = "reserved verifier until its Linux profile is approved")]
#[path = "managed_runtime/harn.rs"]
mod harn;
#[cfg(target_os = "linux")]
#[allow(dead_code, reason = "reserved verifier until its Linux profile is approved")]
#[path = "managed_runtime/qoder.rs"]
mod qoder;
#[cfg(target_os = "linux")]
#[allow(dead_code, reason = "reserved verifier until its Linux profile is approved")]
#[path = "managed_runtime/qwen.rs"]
mod qwen;
#[cfg(target_os = "linux")]
#[allow(dead_code, reason = "reserved verifier until its Linux profile is approved")]
#[path = "managed_runtime/vibe.rs"]
mod vibe;

#[cfg(target_os = "linux")]
#[path = "managed_runtime/codebuddy.rs"]
mod codebuddy;

#[cfg(target_os = "linux")]
#[path = "managed_runtime/linux_session_runtime.rs"]
mod linux_session_runtime;

#[cfg(target_os = "linux")]
pub use linux_session_runtime::{
    LinuxRuntimeContract, LinuxRuntimeEntry, LinuxRuntimeFile, LinuxRuntimeLease,
    is_linux_session_runtime_entry, stage_reviewed_linux_runtime, verify_active_linux_session_runtime,
    stage_reviewed_linux_runtime_for_entry, verify_auggie_linux_persistent_host_entry,
    verify_reviewed_linux_host_entry,
};

#[cfg(target_os = "linux")]
#[path = "managed_runtime/linux_source_runtime.rs"]
mod linux_source_runtime;

#[cfg(target_os = "linux")]
pub use linux_source_runtime::LinuxSourceRecipe;

pub fn linux_native_only(agent: &str) -> bool {
    // The managed read-only Worker never grants generic native-tool authority.
    if cfg!(target_os = "linux") && agent == "harn" { return true; }
    #[cfg(target_os = "linux")]
    if let linux_profiles::Profile::Reviewed(profile) = linux_profiles::profile(agent) {
        return profile.discover_host.is_none();
    }
    cfg!(target_os = "linux")
        && matches!(agent, "corust-agent" | "mimo-code" | "omp" | "poolside" | "stakpak" | "trae" | "vtcode")
}

pub(super) fn linux_profile_install_support(agent: &str) -> Option<bool> {
    #[cfg(target_os = "linux")]
    return linux_profiles::profile(agent).install_supported();
    #[cfg(not(target_os = "linux"))]
    {
        let _ = agent;
        None
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
fn linux_cli_command(agent: &str) -> Result<Option<(String, Vec<String>)>, String> {
    linux_cli::discover(agent, &root(agent)?)
}

/// Recheck a fixed Linux CLI entry before spawning it from an existing configuration.
pub fn verify_fixed_linux_cli_launch(agent: &str, command: &str, args: &[String]) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if linux_session_runtime::verify_active(agent, Path::new(command), Some(args))? {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    if Path::new(command).is_absolute()
        && matches!(
            linux_profiles::profile(agent),
            linux_profiles::Profile::Derived { .. } | linux_profiles::Profile::SourceBuiltDerived { .. }
        )
    {
        return linux_session_runtime::verify_persistent(
            agent, Path::new(command), args, linux_session_runtime::PersistentCheck::DirectLaunch,
        );
    }
    #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
    if agent == "stakpak" && Path::new(command).is_absolute() {
        stakpak::reject_managed_overlay(&root(agent)?, Path::new(command))?;
    }
    #[cfg(target_os = "linux")]
    if Path::new(command).is_absolute()
        && let (linux_profiles::Profile::Reviewed(profile) | linux_profiles::Profile::ReviewedLocal(profile)) =
            linux_profiles::profile(agent)
    {
        return (profile.verify_launch)(&root(agent)?, Path::new(command), args);
    }
    #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
    if linux_native_only(agent) && Path::new(command).is_absolute() {
        return linux_cli::verify_launch(agent, &root(agent)?, Path::new(command), args);
    }
    let _ = (agent, command, args);
    Ok(())
}

/// Verify persisted installed entries before the gateway reports them as available.
pub fn verify_linux_acp_installation(agent: &str, command: &str, args: &[String]) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let path = Path::new(command);
        if is_linux_session_runtime_entry(agent, path) {
            return Err("A private Linux launch is not a persistent installation".into());
        }
        if path.is_absolute() && matches!(
            linux_profiles::profile(agent),
            linux_profiles::Profile::Derived { .. } | linux_profiles::Profile::SourceBuiltDerived { .. }
        ) {
            linux_session_runtime::verify_persistent(
                agent, path, args, linux_session_runtime::PersistentCheck::Installation,
            )?;
        } else {
            verify_fixed_linux_cli_launch(agent, command, args)?;
        }
    }
    #[cfg(not(target_os = "linux"))]
    verify_fixed_linux_cli_launch(agent, command, args)?;
    #[cfg(target_os = "linux")]
    if agent == "sigit" {
        return verify_reviewed_agent_executable(agent, command);
    }
    #[cfg(target_os = "linux")]
    if matches!(
        linux_profiles::profile(agent),
        linux_profiles::Profile::Reviewed(_) | linux_profiles::Profile::ReviewedLocal(_)
            | linux_profiles::Profile::Derived { .. } | linux_profiles::Profile::SourceBuiltDerived { .. }
    ) {
        return Ok(());
    }
    if !cfg!(target_os = "linux") || linux_native_only(agent) || !Path::new(command).is_absolute() {
        return Ok(());
    }
    let (Some(contract), Ok(runtime)) = (contract(agent), root(agent)) else { return Ok(()) };
    let command = Path::new(command);
    let version_prefix = format!("{agent}-{}-", contract.version);
    let in_reviewed_directory = |path: &Path, root: &Path| {
        path.strip_prefix(root).ok().and_then(|relative| relative.iter().next())
            .and_then(|directory| directory.to_str())
            .is_some_and(|directory| directory.starts_with(&version_prefix))
    };
    if !in_reviewed_directory(command, &runtime)
        && !runtime.canonicalize().is_ok_and(|runtime| {
            in_reviewed_directory(command, &runtime)
                || command.canonicalize().is_ok_and(|path| in_reviewed_directory(&path, &runtime))
        })
    {
        return Ok(());
    }
    verify_reviewed_agent_executable(agent, command.to_str().ok_or("Invalid ACP command path")?)
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
pub(super) fn fixed_linux_install_supported(agent: &str) -> bool {
    linux_cli::contract(agent, std::env::consts::ARCH).is_ok_and(|artifact| artifact.is_some())
}

#[derive(Deserialize)]
struct Contract {
    #[serde(default)]
    layout: String,
    package: String,
    version: String,
    bin: String,
    files: std::collections::BTreeMap<String, String>,
    engine: Option<String>,
    engine_version: Option<String>,
    source_sha256: Option<String>,
    patch_sha256: Option<String>,
}
const CONTRACTS: &str = include_str!("managed_runtime/contracts.json");
const GLM_LINUX_CONTRACT: &str = include_str!(
    "../../../../patches/acp-model-source/glm-acp-agent/linux-host-mcp.json"
);

#[derive(Deserialize)]
struct GlmLinuxOverlay {
    files: std::collections::BTreeMap<String, String>,
}

const AMP_LINUX_CONTRACT: &str = include_str!(
    "../../../../patches/acp-model-source/amp-acp/linux-runtime.json"
);
const LINUX_GNU: bool = cfg!(all(
    target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")
));

#[cfg(not(target_arch = "wasm32"))]
fn uses_shared_installer(agent: &str) -> bool {
    let mac_arm = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    match agent {
        "amp-acp" | "iflow" => LINUX_GNU || mac_arm,
        "glm-acp-agent" => cfg!(any(target_os = "linux", target_os = "macos", target_os = "windows")),
        "deepagents" => true,
        _ => mac_arm,
    }
}

#[derive(Deserialize)]
struct AmpLinuxContract {
    revision: String,
    files: std::collections::BTreeMap<String, String>,
}

fn contract(agent: &str) -> Option<Contract> {
    let mut contract = serde_json::from_str::<std::collections::HashMap<String, Contract>>(CONTRACTS)
        .ok()?
        .remove(agent)?;
    if agent == "glm-acp-agent" && LINUX_GNU {
        let overlay: GlmLinuxOverlay = serde_json::from_str(GLM_LINUX_CONTRACT).ok()?;
        contract.files.extend(overlay.files);
    }
    if agent == "amp-acp" && LINUX_GNU {
        let linux: AmpLinuxContract = serde_json::from_str(AMP_LINUX_CONTRACT).ok()?;
        contract.files = linux.files;
    }
    Some(contract)
}
fn root(_agent: &str) -> Result<PathBuf, String> {
    if let Some(directory) = std::env::var_os("VIBEWINDOW_CONFIG_DIR") {
        let directory = PathBuf::from(directory);
        if cfg!(windows) && !directory.is_absolute() {
            return Err("ACP runtime requires an absolute Windows configuration directory".into());
        }
        return Ok(directory.join("acp-runtime"));
    }
    #[cfg(windows)]
    {
        return std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .map(|path| path.join("shiju/acp-runtime"))
            .ok_or_else(|| "ACP runtime installation requires LOCALAPPDATA".into());
    }
    #[cfg(not(windows))]
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".local/share/shiju/acp-runtime"))
        .ok_or_else(|| "ACP runtime installation requires a home directory".into())
}
fn installed_directory(agent: &str, contract: &Contract) -> Result<PathBuf, String> {
    Ok(root(agent)?.join(runtime_revision(agent, contract)?))
}
fn runtime_revision(agent: &str, contract: &Contract) -> Result<String, String> {
    #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
    if agent == "iflow" {
        return Ok(iflow::Manifest::load()?.revision);
    }
    if agent == "amp-acp" && LINUX_GNU {
        let linux: AmpLinuxContract = serde_json::from_str(AMP_LINUX_CONTRACT)
            .map_err(|_| "Invalid Amp Linux runtime contract")?;
        return Ok(linux.revision);
    }
    // Install revised contracts beside their prior reviewed runtimes.
    let revision = match agent {
        "glm-acp-agent" if LINUX_GNU => 5,
        "amp-acp" | "cortex-code" | "cursor" => 6,
        "harn" | "deepagents" => 5,
        "pi" => 5,
        "vibe" | "corust-agent" | "sigit" | "snow" | "stakpak" => 4,
        "gemini" | "nova" | "glm-acp-agent" | "aionrs" | "dimcode" | "junie" | "hermes"
        | "poolside" | "openclaw" | "qoder" => 3,
        "vtcode"
            if contract
                .files
                .get(&contract.bin)
                .is_some_and(|digest| digest != VTCODE_V2_SHA256) =>
        {
            3
        }
        "auggie" | "copilot" | "goose" | "kilocode" | "opencode" | "droid" | "kiro" | "vtcode"
        | "codebuddy" | "codex" | "dirac" | "iflow" | "qwen" => 2,
        _ => 1,
    };
    Ok(format!("{agent}-{}-model-source-v{revision}", contract.version))
}

fn original_vtcode_directory(contract: &mut Contract) -> Result<PathBuf, String> {
    let digest = contract.source_sha256.as_ref().ok_or("Missing original VT Code checksum")?;
    contract.files.insert(contract.bin.clone(), digest.clone());
    Ok(root("vtcode")?.join(format!("vtcode-{}-model-source-v1", contract.version)))
}

pub fn verify_vtcode_mcp_executable(command: &str) -> Result<(), String> {
    if linux_native_only("vtcode") {
        return Err("No reviewed VT Code managed executable for Linux".into());
    }
    let executable = Path::new(command).canonicalize().map_err(|_| "VT Code executable is unavailable")?;
    let contract = contract("vtcode").ok_or("Missing VT Code runtime contract")?;
    if verify_vtcode_patched_path(&executable, &contract) || verify_vtcode_legacy_path(&executable, &contract) {
        Ok(())
    } else {
        Err("VT Code MCP requires the reviewed patched runtime".into())
    }
}

pub fn verify_vtcode_skill_executable(command: &str) -> Result<(), String> {
    if linux_native_only("vtcode") {
        return Err("No reviewed VT Code managed executable for Linux".into());
    }
    let executable = Path::new(command).canonicalize().map_err(|_| "VT Code executable is unavailable")?;
    let contract = contract("vtcode").ok_or("Missing VT Code runtime contract")?;
    if cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && contract.files.get(&contract.bin).is_some_and(|digest| digest != VTCODE_V2_SHA256)
        && verify_vtcode_patched_path(&executable, &contract)
    {
        Ok(())
    } else {
        Err("VT Code skills require the reviewed read-only ACP runtime".into())
    }
}

fn verify_vtcode_patched_path(executable: &Path, contract: &Contract) -> bool {
    executable.parent().is_some_and(|directory| {
        verify(directory, contract).is_ok_and(|reviewed| reviewed.as_path() == executable)
    })
}

const VTCODE_V2_SHA256: &str = "8b8f6c5204e1125b20d63c7c9637b027821b22d206517ebd00db5f513890cdfb";

fn verify_vtcode_legacy_path(executable: &Path, contract: &Contract) -> bool {
    executable.file_name().is_some_and(|name| name == contract.bin.as_str())
        && std::fs::read(executable).is_ok_and(|bytes| hex::encode(Sha256::digest(bytes)) == VTCODE_V2_SHA256)
}

fn verify(directory: &Path, contract: &Contract) -> Result<PathBuf, String> {
    if contract.layout == "standalone" {
        if contract.package == "harn-cli" {
            for name in contract.files.keys().map(String::as_str).chain(["harn-native", "build-receipt.json"]) {
                if !std::fs::symlink_metadata(directory.join(name))
                    .is_ok_and(|metadata| metadata.file_type().is_file())
                {
                    return Err("Harn artifact is missing or redirected".into());
                }
            }
        }
        for (name, digest) in &contract.files {
            if hex::encode(Sha256::digest(
                std::fs::read(directory.join(name))
                    .map_err(|_| "Missing reviewed standalone artifact")?,
            )) != *digest
            {
                return Err("Standalone ACP artifact checksum mismatch".into());
            }
        }
        if contract.package == "harn-cli" {
            let receipt: serde_json::Value = serde_json::from_slice(
                &std::fs::read(directory.join("build-receipt.json"))
                    .map_err(|_| "Missing Harn build receipt")?,
            ).map_err(|_| "Invalid Harn build receipt")?;
            use std::io::Read;
            let mut engine = std::fs::File::open(directory.join("harn-native"))
                .map_err(|_| "Missing Harn engine")?;
            let mut digest = Sha256::new();
            let mut block = [0; 64 * 1024];
            loop {
                let size = engine.read(&mut block).map_err(|_| "Cannot read Harn engine")?;
                if size == 0 {
                    break;
                }
                digest.update(&block[..size]);
            }
            let digest = hex::encode(digest.finalize());
            if receipt["version"] != contract.version
                || receipt["source_sha256"].as_str() != contract.source_sha256.as_deref()
                || receipt["patch_sha256"].as_str() != contract.patch_sha256.as_deref()
                || receipt["engine_sha256"].as_str() != Some(digest.as_str())
            {
                return Err("Harn engine build receipt checksum mismatch".into());
            }
        }
        if contract.package == "stakpak" {
            let receipt: serde_json::Value = serde_json::from_slice(
                &std::fs::read(directory.join("build-receipt.json"))
                    .map_err(|_| "Missing Stakpak build receipt")?,
            ).map_err(|_| "Invalid Stakpak build receipt")?;
            let digest = hex::encode(Sha256::digest(
                std::fs::read(directory.join("stakpak-native"))
                    .map_err(|_| "Missing Stakpak native program")?,
            ));
            if receipt["version"] != contract.version
                || receipt["source_sha256"].as_str() != contract.source_sha256.as_deref()
                || receipt["patch_sha256"].as_str() != contract.patch_sha256.as_deref()
                || receipt["sha256"].as_str() != Some(digest.as_str())
            {
                return Err("Stakpak native build receipt checksum mismatch".into());
            }
        }
        return Ok(directory.join(&contract.bin));
    }
    if contract.layout == "native" {
        let receipt: serde_json::Value = serde_json::from_slice(
            &std::fs::read(directory.join("build-receipt.json"))
                .map_err(|_| "Missing native build receipt")?,
        )
        .map_err(|_| "Invalid native build receipt")?;
        let executable = directory.join(&contract.bin);
        if receipt["version"] != contract.version
            || receipt["source_sha256"].as_str() != contract.source_sha256.as_deref()
            || receipt["patch_sha256"].as_str() != contract.patch_sha256.as_deref()
            || receipt["sha256"]
                != hex::encode(Sha256::digest(
                    std::fs::read(&executable).map_err(|_| "Missing native artifact")?,
                ))
        {
            return Err("Native ACP build receipt checksum mismatch".into());
        }
        if contract.package == "aion-cli"
            && receipt["engine_sha256"]
                != hex::encode(Sha256::digest(
                    std::fs::read(directory.join("aionrs")).map_err(|_| "Missing aionrs engine")?,
                ))
        {
            return Err("Native aionrs engine checksum mismatch".into());
        }
        return Ok(executable);
    }
    if contract.layout == "python" {
        let site = directory.join("lib/python3.12/site-packages");
        for (name, digest) in &contract.files {
            if hex::encode(Sha256::digest(
                std::fs::read(site.join(name)).map_err(|_| "Missing reviewed Python artifact")?,
            )) != *digest
            {
                return Err("Python ACP artifact checksum mismatch".into());
            }
        }
        let executable = directory.join("bin").join(&contract.bin);
        return executable
            .is_file()
            .then_some(executable)
            .ok_or_else(|| "Missing reviewed Python ACP entry".into());
    }
    let package = directory.join("node_modules").join(&contract.package);
    if contract.package == "glm-acp-agent" {
        // Resolve the host's runtime root (e.g. macOS /var), then reject redirects
        // within the versioned installation, including package junctions on Windows.
        let parent = directory.parent().ok_or("Missing GLM runtime root")?;
        let base = parent.canonicalize().map_err(|_| "Missing GLM runtime root")?;
        let version = directory.file_name().ok_or("Missing GLM runtime directory")?;
        let expected = base.join(version).join("node_modules").join(&contract.package);
        if !contract.files.contains_key(&contract.bin) {
            return Err("GLM entry is missing from the reviewed file contract".into());
        }
        for name in contract.files.keys().map(String::as_str).chain(["package.json"]) {
            let file = package.join(name);
            if file.canonicalize().ok().as_ref() != Some(&expected.join(name)) {
                return Err("GLM artifact is missing or redirected".into());
            }
        }
    }
    let metadata: serde_json::Value = serde_json::from_slice(
        &std::fs::read(package.join("package.json"))
            .map_err(|_| "ACP patched runtime is not installed")?,
    )
    .map_err(|_| "Invalid ACP package metadata")?;
    if metadata["name"] != contract.package || metadata["version"] != contract.version {
        return Err("ACP patched package version differs from reviewed artifact".into());
    }
    #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
    if contract.package == "@iflow-ai/iflow-cli" {
        iflow::verify(directory, contract)?;
        return Ok(package.join(&contract.bin));
    }
    if contract.package == "amp-acp" && LINUX_GNU {
        let base = directory.parent().ok_or("Missing Amp runtime root")?
            .canonicalize().map_err(|_| "Missing Amp runtime root")?;
        let modules = base.join(directory.file_name().ok_or("Missing Amp runtime directory")?)
            .join("node_modules");
        for file in contract.files.keys().map(String::as_str).chain(["package.json", "../@sourcegraph/amp/package.json"]) {
            let expected = match file.strip_prefix("../") {
                Some(worker) => modules.join(worker),
                None => modules.join("amp-acp").join(file),
            };
            if expected.canonicalize().ok().as_ref() != Some(&expected) {
                return Err("Amp Linux artifact is missing or redirected".into());
            }
        }
    }
    for (name, digest) in &contract.files {
        let bytes = std::fs::read(package.join(name)).map_err(|_| {
            if contract.package == "amp-acp" && name.starts_with("../@sourcegraph/amp/") {
                "Amp main CLI is missing; reinstall the reviewed runtime"
            } else {
                "Missing reviewed ACP artifact"
            }
        })?;
        if hex::encode(Sha256::digest(bytes)) != *digest {
            return Err("ACP patched artifact checksum mismatch".into());
        }
    }
    if let (Some(engine), Some(version)) = (&contract.engine, &contract.engine_version) {
        let engine_root = directory.join("node_modules").join(engine);
        let metadata: serde_json::Value = serde_json::from_slice(
            &std::fs::read(engine_root.join("package.json"))
                .map_err(|_| "Missing pinned ACP engine")?,
        )
        .map_err(|_| "Invalid ACP engine metadata")?;
        if metadata["name"] != *engine || metadata["version"] != *version {
            return Err("ACP engine version mismatch".into());
        }
        if engine == "@mariozechner/pi-coding-agent"
            && hex::encode(Sha256::digest(
                std::fs::read(engine_root.join("dist/cli.js")).map_err(|_| "Missing Pi engine")?,
            )) != "e959f463b06ddd15ed882783ac02f39ecaeef950ef967da86380f39dda6595fa"
        {
            return Err("Pi engine checksum mismatch".into());
        }
    }
    Ok(package.join(&contract.bin))
}

fn use_auggie_v1_contract(contract: &mut Contract) {
    contract.files.insert("augment.mjs".into(),
        "1e39bfa85bb3ebe44afb6d627bdd3202550508d5224c837dc4370576f555cb18".into());
    contract.files.insert("session-model.mjs".into(),
        "d50926db8682babc44174201b0591e7b309e00e5f7f5989c924f610e7b1a7081".into());
}

/// Absence is explicit: callers must not advertise patched support based on a CLI name.
pub fn reviewed_agent_command(agent: &str) -> Result<Option<(String, Vec<String>)>, String> {
    #[cfg(windows)]
    {
        return windows::reviewed_command(agent);
    }
    #[cfg(not(windows))]
    reviewed_non_windows_command(agent)
}

#[cfg(not(windows))]
fn reviewed_non_windows_command(agent: &str) -> Result<Option<(String, Vec<String>)>, String> {
    #[cfg(target_os = "linux")]
    match linux_profiles::profile(agent) {
        linux_profiles::Profile::Derived { .. } | linux_profiles::Profile::SourceBuiltDerived { .. } => {
            return linux_session_runtime::discover_host(agent);
        }
        linux_profiles::Profile::Existing => {}
        linux_profiles::Profile::Local | linux_profiles::Profile::Unavailable => return Ok(None),
        linux_profiles::Profile::Reviewed(profile) | linux_profiles::Profile::ReviewedLocal(profile) => {
            if !profile.supports_current_target() {
                return Ok(None);
            }
            if let Some(discover) = profile.discover_host {
                return discover(&root(agent)?);
            }
            (profile.discover)(&root(agent)?)?;
            return Ok(None);
        }
    }
    if linux_native_only(agent) {
        // The fixed artifact is reviewed for native CLI use only.
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        linux_cli_command(agent)?;
        return Ok(None);
    }
    discover_reviewed_command(agent, false)
}

/// A source-built backend needs its complete managed tree for default discovery.
#[cfg(not(windows))]
pub(super) fn requires_reviewed_linux_default(agent: &str) -> bool {
    #[cfg(target_os = "linux")]
    return matches!(linux_profiles::profile(agent), linux_profiles::Profile::SourceBuiltDerived { .. });
    #[cfg(not(target_os = "linux"))]
    {
        let _ = agent;
        false
    }
}

/// Look for the reviewed built-in entry. A broken installation remains an error.
pub(super) fn discover_linux_builtin_command(agent: &str) -> Result<Option<(String, Vec<String>)>, String> {
    #[cfg(target_os = "linux")]
    match linux_profiles::profile(agent) {
        linux_profiles::Profile::Existing => {}
        linux_profiles::Profile::Local | linux_profiles::Profile::Unavailable => return Ok(None),
        linux_profiles::Profile::SourceBuiltDerived { .. } => {
            // A fresh configuration has no installed payload to verify against the companion.
            if !root(agent)?.try_exists().map_err(|_| "Cannot inspect managed ACP runtime root")? {
                return Ok(None);
            }
            return linux_session_runtime::discover_builtin(agent);
        }
        linux_profiles::Profile::Derived { .. } => {
            return linux_session_runtime::discover_builtin(agent);
        }
        linux_profiles::Profile::Reviewed(profile) | linux_profiles::Profile::ReviewedLocal(profile) => {
            return if profile.supports_current_target() {
                (profile.discover)(&root(agent)?)
            } else {
                Ok(None)
            };
        }
    }
    if linux_native_only(agent) {
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        return linux_cli_command(agent);
        #[cfg(not(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64"))))]
        return Ok(None);
    }
    discover_reviewed_command(agent, true)
}

fn discover_reviewed_command(
    agent: &str,
    allow_missing: bool,
) -> Result<Option<(String, Vec<String>)>, String> {
    let Some(mut contract) = contract(agent) else { return Ok(None) };
    let mut directory = installed_directory(agent, &contract)?;
    if agent == "auggie"
        && !installed_runtime_exists(&directory)?
    {
        use_auggie_v1_contract(&mut contract);
        directory = root(agent)?.join(format!("auggie-{}-model-source-v1", contract.version));
    }
    if agent == "openclaw" && !installed_runtime_exists(&directory)? {
        contract.files.insert(OPENCLAW_SCANNER.into(), OPENCLAW_LEGACY_SCANNER.into());
        directory = root(agent)?.join(format!("openclaw-{}-model-source-v2", contract.version));
        if !installed_runtime_exists(&directory)? {
            contract.files.remove(OPENCLAW_MCP_TRANSPORT);
            directory = root(agent)?.join(format!("openclaw-{}-model-source-v1", contract.version));
        }
    }
    if agent == "vtcode" && !installed_runtime_exists(&directory)? {
        let legacy = root(agent)?.join(format!("vtcode-{}-model-source-v2", contract.version));
        if installed_runtime_exists(&legacy)? {
            contract.files.insert(contract.bin.clone(), VTCODE_V2_SHA256.into());
            directory = legacy;
        } else {
            directory = original_vtcode_directory(&mut contract)?;
        }
    }
    // Keep the reviewed original available until the separate patched install succeeds.
    if agent == "droid"
        && !installed_runtime_exists(&directory)?
        && let Some(source_sha256) = &contract.source_sha256
    {
        contract.files.insert(contract.bin.clone(), source_sha256.clone());
        directory = root(agent)?.join(format!("droid-{}-model-source-v1", contract.version));
    }
    if cfg!(target_os = "linux") && !installed_runtime_exists(&directory)? && allow_missing {
        return Ok(None);
    }
    reviewed_command_at(agent, &directory, &contract).map(Some)
}

fn installed_runtime_exists(directory: &Path) -> Result<bool, String> {
    if cfg!(target_os = "linux") {
        return match directory.symlink_metadata() {
            Ok(metadata) if metadata.is_dir() => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            _ => Err("Invalid reviewed ACP installation directory".into()),
        };
    }
    directory.try_exists().map_err(|_| "Cannot inspect reviewed ACP installation directory".into())
}

fn reviewed_command_at(
    agent: &str,
    directory: &Path,
    contract: &Contract,
) -> Result<(String, Vec<String>), String> {
    let path = verify(directory, contract)?;
    if cfg!(target_os = "linux") {
        let expected = directory.canonicalize().map_err(|_| "Missing reviewed ACP directory")?
            .join(path.strip_prefix(directory).map_err(|_| "Unexpected reviewed ACP entry path")?);
        if path.canonicalize().ok().as_ref() != Some(&expected) || !path.is_file() {
            return Err("Reviewed ACP executable is missing or redirected".into());
        }
    }
    if agent == "glm-acp-agent" {
        // The client passes the reviewed entry directly to Node on every platform.
        return Ok((path.to_string_lossy().into_owned(), vec![]));
    }
    if !contract.layout.is_empty() {
        return Ok((
            path.to_string_lossy().into_owned(),
            match agent {
                "vibe" | "aionrs" => vec![],
                "harn" | "corust-agent" => vec![],
                "junie" => vec!["--acp=true".into()],
                "sigit" => vec!["--acp".into()],
                "cortex-code" | "trae" => vec!["acp".into(), "serve".into()],
                "droid" => vec!["exec".into(), "--output-format".into(), "acp".into()],
                _ => vec!["acp".into()],
            },
        ));
    }
    let args = match agent {
        "gemini" => vec!["--experimental-acp".into()],
        "iflow" => vec!["--experimental-acp".into()],
        "autohand" => vec!["--acp".into()],
        "auggie" | "codebuddy" | "dirac" | "qoder" | "qwen" | "snow" => vec!["--acp".into()],
        "copilot" => vec!["--acp".into(), "--stdio".into()],
        "kilocode" => vec!["acp".into(), "--pure".into()],
        "nova" | "opencode" | "openclaw" => vec!["acp".into()],
        _ => vec![],
    };
    // Drivers validate the supplier's executable basename, while npm owns the symlink.
    let bin_name = match agent {
        "codex" => "codex-acp",
        "pi" => "pi-acp",
        "deepagents" => "deepagents-acp",
        "qoder" => "qodercli",
        other => other,
    };
    let executable =
        directory.join("node_modules/.bin").join(bin_name);
    if executable.canonicalize().ok() != path.canonicalize().ok() || !executable.is_file() {
        return Err("ACP executable does not resolve to its reviewed artifact".into());
    }
    Ok((executable.to_string_lossy().into_owned(), args))
}

const OPENCLAW_SCANNER: &str = "dist/workspace-skill-sources-DqAcMM_z.mjs";
const OPENCLAW_LEGACY_SCANNER: &str = "db073f36c9ac2d94a9a51b5076bbe6e3ae780c67ec820e81ef000bef1bb83459";

const OPENCLAW_MCP_TRANSPORT: &str = "dist/mcp-stdio-transport-Dlawzoy1.mjs";

/// Restricted launches require the exact scanner and transport from the current contract.
pub fn verify_openclaw_restricted_executable(command: &str) -> Result<(), String> {
    let contract = contract("openclaw").ok_or("OpenClaw contract is unavailable")?;
    let executable = Path::new(command).canonicalize()
        .map_err(|_| "Missing restricted OpenClaw runtime")?;
    if executable.ancestors().any(|directory| {
        verify(directory, &contract)
            .is_ok_and(|path| path.canonicalize().ok().as_ref() == Some(&executable))
    }) {
        Ok(())
    } else {
        Err("Restricted OpenClaw requires the v3 managed runtime".into())
    }
}

/// Native stdio mounts require the transport with verified host-exit cleanup.
pub fn verify_openclaw_mcp_executable(command: &str) -> Result<(), String> {
    let contract = contract("openclaw").ok_or("OpenClaw contract is unavailable")?;
    let executable = Path::new(command)
        .canonicalize()
        .map_err(|_| "OpenClaw MCP requires the reviewed runtime")?;
    let package = executable.parent().ok_or("Invalid OpenClaw entry")?;
    let bytes = std::fs::read(package.join(OPENCLAW_MCP_TRANSPORT))
        .map_err(|_| "OpenClaw MCP requires the reviewed stdio lifecycle patch")?;
    if contract.files.get(OPENCLAW_MCP_TRANSPORT)
        != Some(&hex::encode(Sha256::digest(bytes)))
    {
        return Err("OpenClaw MCP requires the reviewed stdio lifecycle patch".into());
    }
    Ok(())
}

/// Restricted Auggie requires the current contract, with no v1 fallback.
pub fn verify_auggie_restricted_executable(command: &str) -> Result<(), String> {
    if cfg!(target_os = "linux") {
        return verify_reviewed_agent_executable("auggie", command);
    }
    let contract = contract("auggie").ok_or("Missing Auggie runtime contract")?;
    let executable = Path::new(command).canonicalize().map_err(|_| "Missing Auggie executable")?;
    if executable.ancestors().any(|root| {
        verify(root, &contract).is_ok_and(|path| path.canonicalize().ok().as_ref() == Some(&executable))
    }) {
        Ok(())
    } else {
        Err("Restricted Auggie requires the reviewed skill runtime".into())
    }
}

pub fn verify_droid_restricted_executable(command: &str) -> Result<(), String> {
    let contract = contract("droid").ok_or("Missing Droid artifact contract")?;
    let executable = Path::new(command).canonicalize().map_err(|_| "Missing Droid executable")?;
    let digest = hex::encode(Sha256::digest(std::fs::read(&executable).map_err(|_| "Missing Droid executable")?));
    if cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && executable.file_name().is_some_and(|name| name == contract.bin.as_str())
        && contract.files.get(&contract.bin) == Some(&digest)
    {
        Ok(())
    } else {
        Err("Restricted Droid requires the reviewed patched executable".into())
    }
}

/// Validate explicit overrides too; a familiar executable name is never proof of a patch.
pub fn verify_reviewed_agent_executable(agent: &str, command: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        return windows::verify_launch(agent, command, None, None).map(|_| ());
    }
    #[cfg(not(windows))]
    verify_reviewed_non_windows_executable(agent, command, false)
}

#[cfg(target_os = "macos")]
pub fn verify_bound_model_executable(agent: &str, command: &str) -> Result<(), String> {
    if agent == "kimi" {
        return kimi_macos::verify(command);
    }
    if agent == "grok" {
        return verify_macos_grok_executable(command);
    }
    verify_reviewed_non_windows_executable(agent, command, true)
}

#[cfg(target_os = "macos")]
const MACOS_GROK_REVIEWED_VERSION: &str = "1.0.77";

#[cfg(target_os = "macos")]
fn verify_macos_grok_executable(command: &str) -> Result<(), String> {
    use std::{
        io::Read,
        os::unix::fs::{OpenOptionsExt, PermissionsExt},
    };

    if !cfg!(target_arch = "aarch64") {
        return Err(
            "Grok Build bound connections require the reviewed Darwin arm64 executable".into()
        );
    }
    let path = Path::new(command);
    if !path.is_absolute() {
        return Err("Grok Build executable must be absolute".into());
    }
    let mut binary = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "Missing Grok Build executable")?;
    let metadata = binary.metadata().map_err(|_| "Cannot inspect Grok Build executable")?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err("Invalid Grok Build executable".into());
    }
    let mut digest = Sha256::new();
    let mut block = [0; 64 * 1024];
    loop {
        let size = binary.read(&mut block).map_err(|_| "Cannot read Grok Build executable")?;
        if size == 0 {
            break;
        }
        digest.update(&block[..size]);
    }
    // Same native 1.0.77 release reviewed for the Darwin arm64 Grok ACP entry.
    if hex::encode(digest.finalize())
        != "197c66a63e5ac46e07450b0ca21d141ce665050a412180f185dadfae1c7a5b2a"
    {
        return Err(format!("Grok Build bound connections require the reviewed native {MACOS_GROK_REVIEWED_VERSION} executable"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn verify_reviewed_non_windows_executable(
    agent: &str,
    command: &str,
    require_contract: bool,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if matches!(
            linux_profiles::profile(agent),
            linux_profiles::Profile::Derived { .. } | linux_profiles::Profile::SourceBuiltDerived { .. }
        ) {
        return linux_session_runtime::verify_host_entry(agent, Path::new(command), None);
    }
    #[cfg(target_os = "linux")]
    if linux_session_runtime::verify_active(agent, Path::new(command), None)? {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    if !matches!(linux_profiles::profile(agent), linux_profiles::Profile::Existing) {
        return match reviewed_agent_command(agent)? {
            Some((entry, _))
                if Path::new(command).is_absolute()
                    && Path::new(&entry).canonicalize().is_ok_and(|entry| {
                        Path::new(command).canonicalize().ok().as_ref() == Some(&entry)
                    }) => Ok(()),
            _ => Err("No matching reviewed host ACP executable for this Linux target".into()),
        };
    }
    if linux_native_only(agent) {
        return Err("No reviewed managed ACP executable for this Linux agent".into());
    }
    if agent == "claude" {
        let command = command.trim();
        return if Path::new(command).is_absolute()
            && (acp_access_policy::access_policy::claude::verified_entry(command, &[])
                || acp_access_policy::access_policy::claude::verified_effort_entry(command))
        {
            Ok(())
        } else {
            Err("Claude managed launch requires an installed verified ACP adapter".into())
        };
    }
    let Some(mut contract) = contract(agent) else {
        return if require_contract {
            Err("ACP connection requires a reviewed executable contract".into())
        } else {
            Ok(())
        };
    };
    let executable = Path::new(command)
        .canonicalize()
        .map_err(|_| "Reviewed ACP executable is unavailable; install it on the gateway host")?;
    let installed = if cfg!(target_os = "linux") {
        discover_reviewed_command(agent, true)?
    } else {
        reviewed_agent_command(agent).ok().flatten()
    };
    if installed.is_some_and(|(installed, _)| {
        Path::new(&installed).canonicalize().ok().as_ref() == Some(&executable)
    }) {
        return Ok(());
    }
    if agent == "amp-acp" && cfg!(target_os = "linux") {
        return Err("Amp Linux requires the installed reviewed v6 executable".into());
    }
    if agent == "iflow" && cfg!(target_os = "linux") {
        return Err("iFlow Linux requires the installed reviewed v4 executable".into());
    }
    if agent == "glm-acp-agent" {
        return Err("GLM executable must resolve to the installed reviewed entry".into());
    }
    if agent == "stakpak" {
        return Err("Stakpak requires the installed reviewed source build".into());
    }
    if agent == "harn" {
        return Err("Harn executable must resolve to the installed reviewed entry".into());
    }
    if agent == "vtcode" && verify_vtcode_legacy_path(&executable, &contract) {
        return Ok(());
    }
    if agent == "vtcode" && executable.file_name().is_some_and(|name| name == contract.bin.as_str())
        && let Some(source_sha256) = &contract.source_sha256
        && hex::encode(Sha256::digest(std::fs::read(&executable).map_err(|_| "Missing VT Code executable")?))
            == *source_sha256
    {
        return Ok(());
    }
    if contract.layout == "native" {
        if let Some(directory) = executable.parent()
            && verify(directory, &contract).is_ok_and(|path| path == executable)
        {
            return Ok(());
        }
        if agent == "goose"
            && hex::encode(Sha256::digest(
                std::fs::read(&executable).map_err(|_| "Cannot read native ACP artifact")?,
            )) == "758bb14d83ac54928b52ed2740870b5708d141d46bc9e7cbe2c2a08c146deccc"
        {
            return Ok(());
        }
    } else if contract.layout == "python" {
        let directory =
            Path::new(command).parent().and_then(Path::parent).ok_or("Invalid Python ACP entry")?;
        verify(directory, &contract)?;
        return Ok(());
    } else {
        if contract.package == "amp-acp" {
            for directory in executable.ancestors() {
                let entry =
                    directory.join("node_modules").join(&contract.package).join(&contract.bin);
                if entry.canonicalize().ok().as_ref() == Some(&executable) {
                    verify(directory, &contract)?;
                    return Ok(());
                }
            }
        }
        for directory in executable.ancestors() {
            if let Ok(path) = verify(directory, &contract)
                && path.canonicalize().ok().as_ref() == Some(&executable)
            {
                return Ok(());
            }
        }
    }
    if agent == "auggie" {
        use_auggie_v1_contract(&mut contract);
        if executable.ancestors().any(|root| {
            verify(root, &contract).is_ok_and(|path| path.canonicalize().ok().as_ref() == Some(&executable))
        }) {
            return Ok(());
        }
    }
    if agent == "openclaw" {
        contract.files.insert(OPENCLAW_SCANNER.into(), OPENCLAW_LEGACY_SCANNER.into());
        for legacy_without_mcp in [false, true] {
            if legacy_without_mcp {
                contract.files.remove(OPENCLAW_MCP_TRANSPORT);
            }
            if executable.ancestors().any(|directory| {
                verify(directory, &contract)
                    .is_ok_and(|path| path.canonicalize().ok().as_ref() == Some(&executable))
            }) {
                return Ok(());
            }
        }
    }
    Err("ACP executable is not the reviewed patched release; install the model-source runtime"
        .into())
}

#[cfg(target_os = "linux")]
fn publish_linux_runtime(staged: &Path, destination: &Path) -> Result<(), String> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    let staged = CString::new(staged.as_os_str().as_bytes()).map_err(|_| "Invalid ACP staging path")?;
    let destination = CString::new(destination.as_os_str().as_bytes())
        .map_err(|_| "Invalid ACP installation path")?;
    // SAFETY: the paths are NUL-terminated and remain valid for the syscall.
    let status = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            staged.as_ptr(),
            libc::AT_FDCWD,
            destination.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if status == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EEXIST) {
        Ok(())
    } else {
        Err("Cannot atomically publish reviewed ACP runtime".into())
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct Stage(PathBuf);
#[cfg(not(target_arch = "wasm32"))]
impl Stage {
    fn new(agent: &str, root: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(root).map_err(|_| "Cannot create ACP runtime root")?;
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "Invalid installation clock")?
            .as_nanos();
        let path = root.join(format!(".install-{agent}-{}-{timestamp}", std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).map_err(|_| "Cannot create ACP installation stage")?;
        Ok(Self(path))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Stage {
    fn drop(&mut self) {
        // Unpacking can leave a large tree. Do not hold the install request
        // and the gateway's install slot while removing it after cancellation.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let path = std::mem::take(&mut self.0);
            runtime.spawn_blocking(move || {
                #[cfg(windows)]
                {
                    // A cancelled Job Object can still be closing the files it used.
                    for _ in 0..20 {
                        match std::fs::remove_dir_all(&path) {
                            Ok(()) => return,
                            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
                            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
                        }
                    }
                }
                let _ = std::fs::remove_dir_all(path);
            });
        } else {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn install(agent: &str, log: &mut crate::install::InstallLog) -> Result<bool, String> {
    #[cfg(windows)]
    if windows::install_native(agent, log).await? {
        return Ok(true);
    }
    #[cfg(target_os = "linux")]
    match linux_profiles::profile(agent) {
        linux_profiles::Profile::SourceBuiltDerived { reviewed, recipe, build } => {
            let recipe = linux_source_runtime::checked_recipe(reviewed, recipe)?
                .ok_or("No reviewed Linux build recipe for this target")?;
            linux_source_runtime::install(agent, &root(agent)?, reviewed, &recipe, build, log).await?;
            return Ok(true);
        }
        linux_profiles::Profile::Derived { reviewed, runtime } => {
            if !linux_session_runtime::supports(reviewed, runtime) {
                return Err("No reviewed Linux session runtime for this target".into());
            }
            (reviewed.install)(log).await?;
            linux_session_runtime::discover_host(agent)?
                .ok_or("Reviewed Linux ACP installation was not discovered")?;
            return Ok(true);
        }
        linux_profiles::Profile::Existing => {}
        linux_profiles::Profile::Local => return Ok(false),
        linux_profiles::Profile::Reviewed(profile) | linux_profiles::Profile::ReviewedLocal(profile)
            if profile.supports_current_target() =>
        {
            (profile.install)(log).await?;
            let discover = profile.discover_host.unwrap_or(profile.discover);
            discover(&root(agent)?)?.ok_or("Reviewed Linux ACP installation was not discovered")?;
            return Ok(true);
        }
        linux_profiles::Profile::Unavailable | linux_profiles::Profile::Reviewed(_) |
        linux_profiles::Profile::ReviewedLocal(_) => {
            return Err("No reviewed ACP installer for this Linux target".into());
        }
    }
    if linux_native_only(agent) {
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            linux_cli::install(agent, log).await?;
            return Ok(true);
        }
        #[cfg(not(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64"))))]
        return Err("No fixed ACP executable for this Linux target".into());
    }
    let Some(mut contract) = contract(agent) else { return Ok(false) };
    let amp_linux = agent == "amp-acp" && LINUX_GNU;
    if agent == "amp-acp" && !amp_linux && !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("Amp reviewed runtime requires Linux GNU x86_64/aarch64 or macOS arm64".into());
    }
    if !uses_shared_installer(agent) {
        // Preserve the existing native installer for CLI-local use on unverified hosts.
        return Ok(false);
    }
    let iflow_linux = agent == "iflow" && LINUX_GNU;
    log.step("检查托管运行时");
    let mut destination = installed_directory(agent, &contract)?;
    if installed_runtime_exists(&destination)? {
        if cfg!(windows) {
            reviewed_agent_command(agent)?.ok_or("Windows ACP reviewed runtime is not installed")?;
        } else if cfg!(target_os = "linux") || agent == "glm-acp-agent" {
            reviewed_command_at(agent, &destination, &contract)?;
        } else {
            verify(&destination, &contract)?;
        }
        return Ok(true);
    }
    let mut vtcode_binary = None;
    if agent == "vtcode" {
        let binary = std::env::current_exe()
            .map_err(|_| "Cannot locate packaged ShiJu binaries")?
            .with_file_name("vtcode-acp");
        match binary.symlink_metadata() {
            Ok(metadata) if metadata.is_file() => vtcode_binary = Some(binary),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                destination = original_vtcode_directory(&mut contract)?;
                if destination.exists() {
                    verify(&destination, &contract)?;
                    return Ok(true);
                }
            }
            _ => return Err("Packaged vtcode-acp is not a regular file".into()),
        }
    }
    log.step("准备托管安装目录和补丁");
    let stage = Stage::new(agent, &root(agent)?)?;
    let assets = stage.0.join("assets");
    for (name, text) in [
        ("autohand/apply.py", include_str!("../../../../patches/acp-model-source/autohand/apply.py")),
        ("autohand/session-boundary.mjs", include_str!("../../../../patches/acp-model-source/autohand/session-boundary.mjs")),
        ("autohand-lock.json", include_str!("../../../../patches/acp-model-source/autohand/package-lock.json")),
        ("dimcode/apply.py", include_str!("../../../../patches/acp-model-source/dimcode/apply.py")),
        ("nova/apply.py", include_str!("../../../../patches/acp-model-source/nova/apply.py")),
        ("nova/session-model.mjs", include_str!("../../../../patches/acp-model-source/nova/session-model.mjs")),
        ("nova/session-mcp.mjs", include_str!("../../../../patches/acp-model-source/nova/session-mcp.mjs")),
        ("install.py", include_str!("managed_runtime/install.py")),
        (
            "glm-acp-agent.patch",
            include_str!("../../../../patches/acp-model-source/glm-acp-agent/glm-acp-agent-1.17.1-skills.patch"),
        ),
        ("glm-linux-contract.json", GLM_LINUX_CONTRACT),
        (
            "glm-linux-session-model.patch",
            include_str!("../../../../patches/acp-model-source/glm-acp-agent/glm-acp-agent-1.17.1-linux-host-mcp.patch"),
        ),
        ("droid/apply.py", include_str!("../../../../patches/acp-model-source/droid/apply.py")),
        ("cortex-code/apply.py", include_str!("../../../../patches/acp-model-source/cortex-code/apply.py")),
        ("cortex-code/launcher.py", include_str!("../../../../patches/acp-model-source/cortex-code/launcher.py")),
        ("cortex-code/mcp_bridge.py", include_str!("../../../../patches/acp-model-source/cortex-code/mcp_bridge.py")),
        ("mimo-code/stdio-only.patch", include_str!("../../../../patches/acp-model-source/mimo-code/stdio-only.patch")),
        ("junie/launcher.py", include_str!("../../../../patches/acp-model-source/junie/launcher.py")),
        ("junie/mcp_bridge.py", include_str!("../../../../patches/acp-model-source/junie/mcp_bridge.py")),
        ("harn/skills.patch", include_str!("../../../../patches/acp-model-source/harn/skills.patch")),
        ("harn/agent.harn", include_str!("../../../../patches/acp-model-source/harn/agent.harn")),
        ("poolside/launcher.py", include_str!("../../../../patches/acp-model-source/poolside/launcher.py")),
        ("poolside/mcp_bridge.py", include_str!("../../../../patches/acp-model-source/poolside/mcp_bridge.py")),
        ("harn/launcher.py", include_str!("../../../../patches/acp-model-source/harn/launcher.py")),
        ("corust-agent/launcher.py", include_str!("../../../../patches/acp-model-source/corust-agent/launcher.py")),
        ("corust-agent/mcp_bridge.py", include_str!("../../../../patches/acp-model-source/corust-agent/mcp_bridge.py")),
        ("corust-agent/mcp_graph.py", include_str!("../../../../patches/acp-model-source/corust-agent/mcp_graph.py")),
        ("stakpak/launcher.py", include_str!("../../../../patches/acp-model-source/stakpak/launcher.py")),
        ("stakpak/mcp.py", include_str!("../../../../patches/acp-model-source/stakpak/mcp.py")),
        ("stakpak/skills.patch", include_str!("../../../../patches/acp-model-source/stakpak/skills.patch")),
        (
            "aionrs.patch",
            include_str!("../../../../patches/acp-model-source/aionrs/read-only-skills.patch"),
        ),
        (
            "sigit.patch",
            include_str!("../../../../patches/acp-model-source/sigit/host-boundary.patch"),
        ),
        ("amp-acp/apply.py", include_str!("../../../../patches/acp-model-source/amp-acp/apply.py")),
        ("amp-acp/local.mjs", include_str!("../../../../patches/acp-model-source/amp-acp/local.mjs")),
        ("deepagents-lock.json", include_str!("managed_runtime/deepagents-lock.json")),
        ("deepagents/mcp.mjs", include_str!("../../../../patches/acp-model-source/deepagents/mcp.mjs")),
        ("deepagents/mcp.py", include_str!("../../../../patches/acp-model-source/deepagents/mcp.py")),
        (
            "deepagents/apply.py",
            include_str!("../../../../patches/acp-model-source/deepagents/apply.py"),
        ),
        (
            "deepagents/guard.mjs",
            include_str!("../../../../patches/acp-model-source/deepagents/guard.mjs"),
        ),
        (
            "deepagents/skills.mjs",
            include_str!("../../../../patches/acp-model-source/deepagents/skills.mjs"),
        ),
        ("trae/apply.py", include_str!("../../../../patches/acp-model-source/trae/apply.py")),
        ("trae/launcher.py", include_str!("../../../../patches/acp-model-source/trae/launcher.py")),
        ("cursor/apply.py", include_str!("../../../../patches/acp-model-source/cursor/apply.py")),
        ("cursor/patch.json", include_str!("../../../../patches/acp-model-source/cursor/patch.json")),
        (
            "cursor/session-model.cjs",
            include_str!("../../../../patches/acp-model-source/cursor/session-model.cjs"),
        ),
        ("qoder/apply.py", include_str!("../../../../patches/acp-model-source/qoder/apply.py")),
        ("qoder/patch.json", include_str!("../../../../patches/acp-model-source/qoder/patch.json")),
        (
            "qoder/session-model.mjs",
            include_str!("../../../../patches/acp-model-source/qoder/session-model.mjs"),
        ),
        ("auggie/apply.py", include_str!("../../../../patches/acp-model-source/auggie/apply.py")),
        ("auggie/patch.json", include_str!("../../../../patches/acp-model-source/auggie/patch.json")),
        (
            "auggie/session-model.mjs",
            include_str!("../../../../patches/acp-model-source/auggie/session-model.mjs"),
        ),
        ("openclaw/coexistence-candidate.json", include_str!("../../../../patches/acp-model-source/openclaw/coexistence-candidate.json")),
        ("openclaw/apply.py", include_str!("../../../../patches/acp-model-source/openclaw/apply.py")),
        (
            "openclaw/patch.json",
            include_str!("../../../../patches/acp-model-source/openclaw/patch.json"),
        ),
        (
            "opencode/apply-skills.py",
            include_str!("../../../../patches/acp-model-source/opencode/apply-skills.py"),
        ),
        (
            "opencode/skill-patch.json",
            include_str!("../../../../patches/acp-model-source/opencode/skill-patch.json"),
        ),
        ("kilocode/apply.py", include_str!("../../../../patches/acp-model-source/kilocode/apply.py")),
        (
            "kilocode/patch.json",
            include_str!("../../../../patches/acp-model-source/kilocode/patch.json"),
        ),
        ("dirac/apply.py", include_str!("../../../../patches/acp-model-source/dirac/apply.py")),
        (
            "dirac/session-mcp.mjs",
            include_str!("../../../../patches/acp-model-source/dirac/session-mcp.mjs"),
        ),
        ("snow/apply.py", include_str!("../../../../patches/acp-model-source/snow/apply.py")),
        ("snow/patch.json", include_str!("../../../../patches/acp-model-source/snow/patch.json")),
        ("copilot/apply.py", include_str!("../../../../patches/acp-model-source/copilot/apply.py")),
        (
            "copilot/patch.json",
            include_str!("../../../../patches/acp-model-source/copilot/patch.json"),
        ),
        ("kiro/apply.py", include_str!("../../../../patches/acp-model-source/kiro/apply.py")),
        ("kiro/patch.json", include_str!("../../../../patches/acp-model-source/kiro/patch.json")),
        ("kiro/launcher.py", include_str!("../../../../patches/acp-model-source/kiro/launcher.py")),
        ("hermes/coexistence/apply_patch.py", include_str!("../../../../docs/shiju/acp-model-source/evidence/hermes/apply_patch.py")),
        ("hermes/coexistence/patch.json", include_str!("../../../../patches/acp-model-source/hermes/patch.json")),
        ("hermes/coexistence/coexistence.patch", include_str!("../../../../patches/acp-model-source/hermes/coexistence.patch")),
        ("contracts.json", CONTRACTS),
        ("iflow-lock.json", include_str!("managed_runtime/iflow-lock.json")),
        (
            "vibe/apply_patch.py",
            include_str!("../../../../docs/shiju/acp-model-source/evidence/vibe/apply_patch.py"),
        ),
        (
            "vibe/upstream-hashes.json",
            include_str!("../../../../docs/shiju/acp-model-source/evidence/vibe/upstream-hashes.json"),
        ),
        (
            "vibe/mistral-vibe-3.0.4-session-binding.patch",
            include_str!(
                "../../../../docs/shiju/acp-model-source/evidence/vibe/mistral-vibe-3.0.4-session-binding.patch"
            ),
        ),
        (
            "hermes/apply_patch.py",
            include_str!("../../../../docs/shiju/acp-model-source/evidence/hermes/apply_patch.py"),
        ),
        (
            "hermes/patch.json",
            include_str!("../../../../docs/shiju/acp-model-source/evidence/hermes/patch.json"),
        ),
        (
            "hermes/hermes-agent-0.19.0-session-state.patch",
            include_str!(
                "../../../../docs/shiju/acp-model-source/evidence/hermes/hermes-agent-0.19.0-session-state.patch"
            ),
        ),
        (
            "goose.patch",
            include_str!(
                "../../../../docs/shiju/acp-model-source/evidence/goose/v1.57.0-model-lock-skill-coexistence.patch"
            ),
        ),
        (
            "codex.patch",
            include_str!(
                "../../../../patches/acp-model-source/codex/codex-acp-2.13.0-model-source.patch"
            ),
        ),
        (
            "gemini.patch",
            include_str!(
                "../../../../patches/acp-model-source/gemini/gemini-cli-0.66.0-history.patch"
            ),
        ),
        (
            "pi.patch",
            include_str!("../../../../patches/acp-model-source/pi/pi-acp-0.0.22-state-dir.patch"),
        ),
        ("pi/mcp-extension.mjs", include_str!("../../../../patches/acp-model-source/pi/mcp-extension.mjs")),
        ("iflow/apply.py", include_str!("../../../../patches/acp-model-source/iflow/apply.py")),
        (
            "codebuddy/apply.py",
            include_str!("../../../../patches/acp-model-source/codebuddy/apply.py"),
        ),
        (
            "codebuddy/patch.json",
            include_str!("../../../../patches/acp-model-source/codebuddy/patch.json"),
        ),
        ("qwen/apply.py", include_str!("../../../../patches/acp-model-source/qwen/apply.py")),
        ("qwen/patch.json", include_str!("../../../../patches/acp-model-source/qwen/patch.json")),
    ] {
        let path = assets.join(name);
        std::fs::create_dir_all(path.parent().ok_or("Invalid ACP asset path")?)
            .map_err(|_| "Cannot create ACP patch directory")?;
        std::fs::write(path, text).map_err(|_| "Cannot write embedded ACP patch")?;
    }
    if agent == "cortex-code" {
        let archive = root(agent)?
            .join("downloads")
            .join(format!("coco-{}-darwin-arm64.tar.gz", contract.version));
        if archive.symlink_metadata().is_ok_and(|metadata| metadata.is_file()) {
            std::fs::copy(archive, assets.join("cortex-code.tar.gz"))
                .map_err(|_| "Cannot stage cached Cortex Code archive")?;
        }
    }
    if let Some(binary) = vtcode_binary {
        std::fs::copy(binary, assets.join("vtcode-acp"))
            .map_err(|_| "Cannot stage packaged VT Code ACP runtime")?;
    }
    if agent == "aionrs" {
        let bridge = std::env::current_exe()
            .map_err(|_| "Cannot locate packaged ShiJu binaries")?
            .with_file_name("aionrs-acp");
        if !bridge.symlink_metadata().is_ok_and(|metadata| metadata.is_file()) {
            return Err("Packaged aionrs-acp is missing beside the ShiJu executable".into());
        }
        std::fs::copy(bridge, assets.join("aionrs-acp"))
            .map_err(|_| "Cannot stage packaged aionrs bridge")?;
    }
    #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
    if iflow_linux {
        for (name, text) in [
            ("iflow/linux-artifacts.json", iflow::MANIFEST),
            ("iflow/apply-linux.py", include_str!("../../../../patches/acp-model-source/iflow/apply-linux-mcp.py")),
        ] {
            std::fs::write(assets.join(name), text).map_err(|_| "Cannot stage iFlow Linux assets")?;
        }
    }
    if amp_linux {
        for (name, text) in [
            ("amp-acp/linux-runtime.json", AMP_LINUX_CONTRACT),
            ("amp-acp/install_linux.py", include_str!("../../../../patches/acp-model-source/amp-acp/install_linux.py")),
        ] {
            std::fs::write(assets.join(name), text).map_err(|_| "Cannot stage Amp Linux assets")?;
        }
    }
    let runtime = stage.0.join("runtime");
    #[cfg(not(windows))]
    let uv = if matches!(agent, "vibe" | "hermes") {
        crate::install::ensure_uv(log).await?
    } else {
        String::new()
    };
    let script = assets.join("install.py");
    #[cfg(windows)]
    let uv = windows::glm_node()?
        .into_os_string().into_string().map_err(|_| "Invalid GLM Node.js path")?;
    let python = if cfg!(windows) { "python.exe" } else { "python3" };
    crate::install::run_installer(
        log,
        if agent == "harn" { "正在下载 Harn 源码" } else { "运行托管安装脚本" },
        python,
        &[
            script.to_str().ok_or("Invalid installer path")?,
            assets.to_str().ok_or("Invalid asset path")?,
            runtime.to_str().ok_or("Invalid runtime path")?,
            agent,
            &uv,
            if agent == "glm-acp-agent" && LINUX_GNU { "--glm-linux-v4" } else { "" },
        ],
    )
    .await?;
    log.step("校验托管运行时");
    if cfg!(target_os = "linux") {
        reviewed_command_at(agent, &runtime, &contract)?;
    } else {
        verify(&runtime, &contract)?;
    }
    log.step("发布托管运行时");
    #[cfg(target_os = "linux")]
    {
        publish_linux_runtime(&runtime, &destination)?;
        if !installed_runtime_exists(&destination)? {
            return Err("Reviewed ACP runtime was not published".into());
        }
        reviewed_command_at(agent, &destination, &contract)?;
        Ok(true)
    }
    #[cfg(not(target_os = "linux"))]
    {
        if std::fs::rename(&runtime, &destination).is_err()
            && (agent != "glm-acp-agent" || !destination.is_dir())
        {
            return Err("Cannot atomically publish reviewed ACP runtime".into());
        }
        let reviewed = reviewed_agent_command(agent)?;
        if cfg!(windows) && reviewed.is_none() {
            return Err("Reviewed ACP runtime was not published".into());
        }
        Ok(true)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "managed_runtime_tests.rs"]
mod tests;
