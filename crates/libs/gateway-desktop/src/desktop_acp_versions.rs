//! Look up releases in public metadata only. Installation uses its own fixed contracts.

use acp_agent_registry::BuiltinAcpVersion;
use config_acp_install::{AcpInstallPlatform, acp_install_command_for_platform};
use gateway_desktop_settings::{
    AcpPinnedVersion, AcpUpgradePolicy, AcpUpstreamCheck, AcpVersionInfo,
};
use reqwest::{Client, Url, header};
use semver::Version;
use std::{sync::LazyLock, time::Duration};

#[derive(Clone, Copy)]
enum Upstream {
    Npm(&'static str),
    PyPi(&'static str),
    GitHub(&'static str),
}

impl Upstream {
    fn for_agent(agent: &str) -> Option<Self> {
        Some(match agent {
            "aionrs" => Self::GitHub("iOfficeAI/aionrs"),
            "corust-agent" => Self::GitHub("rustingai/corust-agent-release"),
            "goose" => Self::GitHub("aaif-goose/goose"),
            "harn" => Self::GitHub("burin-labs/harn"),
            "junie" => Self::GitHub("JetBrains/junie"),
            "stakpak" => Self::GitHub("stakpak/agent"),
            "vtcode" => Self::GitHub("vinhnx/VTCode"),
            "hermes" => Self::PyPi("hermes-agent"),
            "vibe" => Self::PyPi("mistral-vibe"),
            "autohand" => Self::Npm("autohand-cli"),
            _ => {
                let ("npm", ["install", "-g", spec]) =
                    acp_install_command_for_platform(agent, AcpInstallPlatform::Unix)?
                else {
                    return None;
                };
                let package = spec
                    .rsplit_once('@')
                    .filter(|(package, _)| !package.is_empty())
                    .map_or(*spec, |(package, _)| package);
                Self::Npm(package)
            }
        })
    }

    fn release_page(self) -> String {
        match self {
            Self::Npm(package) => format!("https://www.npmjs.com/package/{package}"),
            Self::PyPi(package) => format!("https://pypi.org/project/{package}/"),
            Self::GitHub(repo) => format!("https://github.com/{repo}/releases"),
        }
    }

    async fn latest(self) -> Option<String> {
        static CLIENT: LazyLock<Option<Client>> = LazyLock::new(|| {
            Client::builder()
                .user_agent("ShiJu ACP version check")
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(6))
                .build()
                .ok()
        });
        let client = CLIENT.as_ref()?;
        let (url, field) = match self {
            Self::Npm(package) => (
                format!("https://registry.npmjs.org/{}/latest", urlencoding::encode(package)),
                "/version",
            ),
            Self::PyPi(package) => {
                (format!("https://pypi.org/pypi/{package}/json"), "/info/version")
            }
            Self::GitHub(repo) => {
                let response = client
                    .head(format!("https://github.com/{repo}/releases/latest"))
                    .send()
                    .await
                    .ok()?;
                if !response.status().is_redirection() {
                    return None;
                }
                let location = response.headers().get(header::LOCATION)?.to_str().ok()?;
                return github_tag(repo, location);
            }
        };
        let mut response = client.get(url).send().await.ok()?.error_for_status().ok()?;
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if body.len() + chunk.len() > 1024 * 1024 {
                return None;
            }
            body.extend_from_slice(&chunk);
        }
        let payload: serde_json::Value = serde_json::from_slice(&body).ok()?;
        let version = payload.pointer(field)?.as_str()?;
        stable_version(version)?;
        Some(version.to_owned())
    }
}

pub(super) async fn version_info(agent: &str, check_upstream: bool) -> Option<AcpVersionInfo> {
    let (policy, pinned) = match acp_agent_registry::builtin_acp_version(agent)? {
        BuiltinAcpVersion::Managed(build) => (
            AcpUpgradePolicy::Managed,
            build.map(|build| AcpPinnedVersion {
                version: build.version,
                revision: build.revision,
                engine_version: build.engine_version,
            }),
        ),
        BuiltinAcpVersion::ReviewedNative(version) => (
            AcpUpgradePolicy::ReviewedNative,
            Some(AcpPinnedVersion {
                version: version.into(),
                revision: None,
                engine_version: None,
            }),
        ),
        BuiltinAcpVersion::Native => (AcpUpgradePolicy::Native, None),
        BuiltinAcpVersion::Unavailable => (AcpUpgradePolicy::Unavailable, None),
    };
    let source = Upstream::for_agent(agent);
    let upstream = if let Some(source) = source.filter(|_| check_upstream) {
        Some(match source.latest().await {
            Some(version) => {
                let newer_than_pinned = pinned.as_ref().and_then(|pinned| {
                    let latest = stable_version(&version)?;
                    let pinned = parse_version(&pinned.version)?;
                    Some(latest.cmp_precedence(&pinned).is_gt())
                });
                AcpUpstreamCheck::Latest { version, newer_than_pinned }
            }
            None => AcpUpstreamCheck::Failed,
        })
    } else {
        None
    };
    let pinned_installed = if agent == "codex"
        && policy == AcpUpgradePolicy::Managed
        && pinned.is_some()
    {
        tokio::task::spawn_blocking(acp_agent_registry::codex_pinned_installation_present)
            .await
            .ok()
    } else {
        None
    };
    Some(AcpVersionInfo {
        policy,
        pinned,
        pinned_installed,
        upstream_url: source.map(Upstream::release_page),
        upstream,
    })
}

fn github_tag(repo: &str, location: &str) -> Option<String> {
    let url = Url::parse(location).ok()?;
    if url.origin().ascii_serialization() != "https://github.com" {
        return None;
    }
    let tag = url.path().strip_prefix(&format!("/{repo}/releases/tag/"))?;
    stable_version(tag)?;
    Some(tag.to_owned())
}

fn stable_version(version: &str) -> Option<Version> {
    let parsed = parse_version(version)?;
    parsed.pre.is_empty().then_some(parsed)
}

fn parse_version(version: &str) -> Option<Version> {
    let version = version.strip_prefix('v').unwrap_or(version);
    if version.bytes().all(|byte| byte == b'.' || byte.is_ascii_digit())
        && version.bytes().filter(|&byte| byte == b'.').count() == 1
    {
        // Junie release tags use major.minor.
        return Version::parse(&format!("{version}.0")).ok();
    }
    Version::parse(version).ok()
}

#[cfg(test)]
#[path = "desktop_acp_versions_tests.rs"]
mod tests;
