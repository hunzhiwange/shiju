//! Request-scoped consent for the pinned Poolside Windows artifact.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallTerms {
    pub agent: String,
    pub version: String,
    pub architecture: String,
    pub archive_sha256: String,
    pub terms_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallConsent {
    pub accepted: bool,
    pub terms: InstallTerms,
}

pub const INSTALL_CONSENT_REQUIRED: &str =
    "Explicit acceptance of the current Poolside artifact EULA is required";

pub fn builtin_agent_install_terms(agent: &str) -> Option<InstallTerms> {
    if !cfg!(windows) || agent != "poolside" {
        return None;
    }
    poolside_terms(std::env::consts::ARCH)
}

fn poolside_terms(architecture: &str) -> Option<InstallTerms> {
    if !matches!(architecture, "x86_64" | "aarch64") {
        return None;
    }
    // Read the same compiled-in artifact as the installer, never caller metadata.
    let manifest: serde_json::Value =
        serde_json::from_slice(include_bytes!("managed_runtime/windows/poolside.json")).ok()?;
    let artifact = &manifest[architecture];
    if artifact["status"] != "reviewed" {
        return None;
    }
    Some(InstallTerms {
        agent: "poolside".into(),
        version: artifact["version"].as_str()?.into(),
        architecture: architecture.into(),
        archive_sha256: artifact["archive_sha256"].as_str()?.into(),
        terms_url: "https://poolside.ai/eula".into(),
    })
}

pub fn validate_install_consent(
    agent: &str,
    consent: Option<&InstallConsent>,
) -> Result<(), String> {
    let expected = builtin_agent_install_terms(agent);
    // Fail closed even if the Poolside manifest becomes invalid or unsupported.
    if cfg!(windows) && agent == "poolside" {
        return require_consent(expected.as_ref(), consent);
    }
    if consent.is_some() {
        return Err("Install consent does not apply to this agent or platform".into());
    }
    Ok(())
}

fn require_consent(
    expected: Option<&InstallTerms>,
    consent: Option<&InstallConsent>,
) -> Result<(), String> {
    match (expected, consent) {
        (Some(expected), Some(consent)) if consent.accepted && &consent.terms == expected => Ok(()),
        _ => Err(INSTALL_CONSENT_REQUIRED.into()),
    }
}

#[cfg(test)]
#[path = "install_consent_tests.rs"]
mod tests;
