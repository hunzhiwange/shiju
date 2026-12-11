//! Host-scoped native CLI identity shared by Windows and Unix discovery.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::path::PathBuf;
use vw_api_app_identity::{AppId, AppInstallationId};

pub struct LocalReadEnvironment {
    pub host_id: String,
    pub home: PathBuf,
    pub search_paths: Vec<PathBuf>,
    pub applications: PathBuf,
}

pub fn installation_id(host: &str, app: AppId, entry: &str) -> AppInstallationId {
    // Preserve the original opaque ID for existing Grok Build installations.
    let key =
        if app == AppId::GrokBuild { "grok".into() } else { app_catalog::catalog::app_id_key(app) };
    // Length-delimited components avoid collisions across host/path boundaries.
    let id = format!("{}:{host}:{}:{key}:{}:{entry}", host.len(), key.len(), entry.len());
    AppInstallationId(URL_SAFE_NO_PAD.encode(id))
}

pub fn native_cli_entry(app: AppId) -> Option<vw_api_app_identity::AppCatalogEntry> {
    app_catalog::acp_projection::catalog_with_acp().into_iter().map(|app| app.metadata).find(
        |entry| {
            entry.id == app
                && entry.runtime_kinds.contains(&vw_api_app_identity::AppRuntimeKind::AcpAdapter)
        },
    )
}

pub fn parse_version(output: &str) -> Option<String> {
    output.split_whitespace().find_map(|word| {
        let word = word.trim_matches(|c: char| matches!(c, '(' | ')' | ','));
        let word = word.strip_prefix("omp/").unwrap_or(word);
        // Some CLI banners end the sentence with a period after the version.
        let word = word.strip_suffix('.').unwrap_or(word);
        let version = word.strip_prefix('v').unwrap_or(word);
        let core = version.split(['-', '+']).next()?;
        let parts: Vec<_> = core.split('.').collect();
        (parts.len() >= 2
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            && version.bytes().all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b)))
        .then(|| version.to_owned())
    })
}
