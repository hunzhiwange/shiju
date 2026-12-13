#[derive(Debug, PartialEq, Eq)]
pub enum UnknownReason {
    Network,
    InvalidMetadata,
    LocalAhead,
    IncomparableLocal,
    Unsupported,
    NoSuitableRelease,
}
#[derive(Debug, PartialEq, Eq)]
pub struct LatestVersion {
    pub local_version: Option<String>,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub unknown_reason: Option<UnknownReason>,
}
pub fn select_latest(local: Option<&str>, remote: Result<String, UnknownReason>) -> LatestVersion {
    let mut result = LatestVersion {
        local_version: local.map(str::to_owned),
        latest_version: None,
        update_available: false,
        unknown_reason: None,
    };
    let candidate =
        remote.and_then(|v| valid_version(&v).map(|_| v).ok_or(UnknownReason::InvalidMetadata));
    match candidate {
        Err(reason) => result.unknown_reason = Some(reason),
        Ok(candidate) => {
            let remote = valid_version(&candidate).expect("validated remote");
            match local.map(valid_version) {
                Some(None) => result.unknown_reason = Some(UnknownReason::IncomparableLocal),
                Some(Some(local)) if local > remote => {
                    result.unknown_reason = Some(UnknownReason::LocalAhead)
                }
                parsed => {
                    result.update_available = parsed.flatten().is_some_and(|local| local < remote);
                    result.latest_version = Some(candidate);
                }
            }
        }
    }
    result
}

fn valid_version(raw: &str) -> Option<semver::Version> {
    let mut version = semver::Version::parse(raw.trim().trim_start_matches('v')).ok()?;
    let build = version.build.as_str().to_ascii_lowercase();
    let parts: Vec<_> = build.split('.').collect();
    let git = parts.len() > 1
        && parts[0].parse::<u64>().is_ok()
        && parts[1]
            .strip_prefix('g')
            .is_some_and(|s| s.len() >= 4 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    if version.major >= 1000
        || git
        || parts.iter().any(|p| matches!(*p, "canary" | "nightly" | "dev" | "dirty" | "snapshot"))
    {
        return None;
    }
    version.build = semver::BuildMetadata::EMPTY;
    Some(version)
}

const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

pub const NPM_REGISTRY: &str = "https://registry.npmjs.org";
pub const OPENCODE_CLI_PACKAGE: &str = "@opencode/cli";
pub const OPENCODE_CLI_REGISTRY: &str = NPM_REGISTRY;
pub const NATIVE_CLI_RELEASE_LIMIT: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NpmReleaseSource {
    pub package: &'static str,
    pub minimum_major: u64,
}

impl NpmReleaseSource {
    pub fn version(self, raw: &str) -> Option<semver::Version> {
        if raw.len() > 32 {
            return None;
        }
        let version = semver::Version::parse(raw).ok()?;
        (version.major >= self.minimum_major
            && (self.package != OPENCODE_CLI_PACKAGE || version.major < 1000)
            && version.pre.is_empty()
            && version.build.is_empty())
        .then_some(version)
    }
}

const OPENCODE_CLI_SOURCE: NpmReleaseSource =
    NpmReleaseSource { package: OPENCODE_CLI_PACKAGE, minimum_major: 2 };

pub fn native_cli_npm_source(app: vw_api_app_identity::AppId) -> Option<NpmReleaseSource> {
    use vw_api_app_identity::AppId::*;
    match app {
        OpenCode => Some(OPENCODE_CLI_SOURCE),
        Claude | Codex | Gemini | GrokBuild | OpenClaw | Pi | Kimi => {
            Some(NpmReleaseSource { package: catalog_npm_package(app)?, minimum_major: 0 })
        }
        _ => None,
    }
}

pub(crate) fn catalog_npm_package(app: vw_api_app_identity::AppId) -> Option<&'static str> {
    use vw_api_app_identity::AppId::*;
    Some(match app {
        Claude => "@anthropic-ai/claude-code",
        Codex => "@openai/codex",
        Gemini => "@google/gemini-cli",
        GrokBuild => "@xai-official/grok",
        OpenCode => "opencode-ai",
        OpenClaw => "openclaw",
        Pi => "@earendil-works/pi-coding-agent",
        Mcode => "@minimax-ai/code",
        Kimi => "@moonshot-ai/kimi-code",
        Dsh => "@deepseek-ai/dsh",
        Omp => "@oh-my-pi/pi-coding-agent",
        _ => return None,
    })
}

pub fn open_code_cli_version(raw: &str) -> Option<semver::Version> {
    OPENCODE_CLI_SOURCE.version(raw)
}

pub async fn open_code_cli_releases(
    client: &reqwest::Client,
) -> Result<Vec<String>, UnknownReason> {
    native_cli_releases(client, vw_api_app_identity::AppId::OpenCode).await
}

pub async fn native_cli_releases(
    client: &reqwest::Client,
    app: vw_api_app_identity::AppId,
) -> Result<Vec<String>, UnknownReason> {
    let source = native_cli_npm_source(app).ok_or(UnknownReason::Unsupported)?;
    npm_source_releases(client, source).await
}

pub async fn npm_source_releases(
    client: &reqwest::Client,
    source: NpmReleaseSource,
) -> Result<Vec<String>, UnknownReason> {
    npm_releases(client, NPM_REGISTRY, source).await
}

async fn npm_releases(
    client: &reqwest::Client,
    registry: &str,
    source: NpmReleaseSource,
) -> Result<Vec<String>, UnknownReason> {
    let url = format!("{registry}/{}", source.package.replace('/', "%2f"));
    let response = client
        .get(&url)
        .header("Accept", "application/vnd.npm.install-v1+json")
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|_| UnknownReason::Network)?;
    if response.url().as_str() != url || !response.status().is_success() {
        return Err(UnknownReason::Network);
    }
    const METADATA_LIMIT: usize = 32 * 1024 * 1024;
    let mut bytes = Vec::new();
    use futures_util::StreamExt;
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| UnknownReason::Network)?;
        if chunk.len() > METADATA_LIMIT - bytes.len() {
            return Err(UnknownReason::InvalidMetadata);
        }
        bytes.extend_from_slice(&chunk);
    }
    let metadata = serde_json::from_slice(&bytes).map_err(|_| UnknownReason::InvalidMetadata)?;
    npm_release_versions(source, &metadata)
}

fn npm_release_versions(
    source: NpmReleaseSource,
    metadata: &serde_json::Value,
) -> Result<Vec<String>, UnknownReason> {
    if metadata["name"].as_str() != Some(source.package) {
        return Err(UnknownReason::InvalidMetadata);
    }
    let releases = metadata["versions"].as_object().ok_or(UnknownReason::InvalidMetadata)?;
    let mut versions: Vec<_> = releases
        .iter()
        .filter_map(|(key, release)| {
            let version = source.version(key)?;
            (release["name"].as_str() == Some(source.package)
                && release["version"].as_str() == Some(key))
            .then_some(version)
        })
        .collect();
    if versions.is_empty() {
        return Err(UnknownReason::NoSuitableRelease);
    }
    versions.sort_unstable_by(|a, b| b.cmp(a));
    versions.truncate(NATIVE_CLI_RELEASE_LIMIT);
    Ok(versions.into_iter().map(|version| version.to_string()).collect())
}

#[cfg(test)]
#[path = "latest_tests.rs"]
mod http_tests;
