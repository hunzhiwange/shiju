//! Personal access tokens bound to their GitLab Duo instance.

use super::{
    ApiError, ConnectionCredential, HostFuture, Method, ProviderConnectRequest,
    ProviderConnectResult, ProviderConnectionKind, ProviderConnectionSummary, Registry, StatusCode,
    gitlab_oauth::{PROVIDER, client, instance_endpoint, project_path, send},
    invalid_input, on_storage_thread, unsupported,
};
use reqwest::Url;
use serde::Deserialize;

pub(crate) const METHOD_ID: &str = "gitlab-duo-pat";
pub(super) const AUTH_HEADER: &str = "private-token";
const DEFAULT_INSTANCE: &str = "https://gitlab.com";

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "GitLab Duo personal access token",
    kind: ProviderConnectionKind::ApiKey,
    trusted_login_hosts: &[],
    fields: &[
        ("key", "Personal access token (api scope)", true),
        ("instance_url", "GitLab instance URL (https://gitlab.com for SaaS)", false),
    ],
    capabilities: &["Requires the GitLab api scope"],
    available: |_| vec![PROVIDER.into()],
    connect,
    flow: None,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    key: String,
    instance_url: Option<String>,
}

#[derive(Deserialize)]
struct TokenInfo {
    active: bool,
    revoked: bool,
    user_id: u64,
    scopes: Vec<String>,
}

pub(super) fn instance(value: Option<&str>) -> Result<Url, ApiError> {
    let value = value.map(str::trim).filter(|value| !value.is_empty()).unwrap_or(DEFAULT_INSTANCE);
    vw_agent_apps::providers::validation::endpoint(value).map_err(|_| invalid_input())?;
    super::gitlab_oauth::instance(value).ok_or_else(invalid_input)
}

fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        if request.provider_id != PROVIDER {
            return Err(unsupported());
        }
        let input: Input = serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        let instance = instance(input.instance_url.as_deref())?;
        let key = input.key.trim();
        if key.is_empty() || key.len() > 8192 || !key.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(invalid_input());
        }
        // Bind the PAT to the workspace origin before transmitting it to the instance.
        let directory = registry.context.directory.clone();
        let issuer = instance.clone();
        on_storage_thread(move || {
            project_path(&directory, &issuer).ok_or_else(|| {
                ApiError::bad_request("Project origin does not match the GitLab instance")
            })
        })
        .await?;
        let mut header =
            reqwest::header::HeaderValue::from_str(key).map_err(|_| invalid_input())?;
        header.set_sensitive(true);
        let info: TokenInfo = send(
            client()?
                .get(instance_endpoint(&instance, "api/v4/personal_access_tokens/self"))
                .header(AUTH_HEADER, header),
        )
        .await?;
        if !info.active || info.revoked || info.user_id == 0 {
            return Err(ApiError {
                status: StatusCode::UNAUTHORIZED,
                message: "GitLab personal access token is inactive".into(),
            });
        }
        // GitLab's editor authentication contract requires api for project lookup, GraphQL
        // discovery and the Duo workflow API. read_user and repository scopes are unnecessary.
        if !info.scopes.iter().any(|scope| scope == "api") {
            return Err(ApiError {
                status: StatusCode::FORBIDDEN,
                message: "GitLab Duo requires a personal access token with the api scope".into(),
            });
        }
        let key = key.to_owned();
        on_storage_thread(move || {
            let connection = registry.store.save_gitlab_pat(
                &registry.owner(),
                instance.to_string(),
                info.user_id,
                &key,
                select,
            )?;
            Ok(ProviderConnectResult::Connected { connection })
        })
        .await
    })
}

pub(super) fn binding<'a>(
    summary: &ProviderConnectionSummary,
    credential: &'a ConnectionCredential,
) -> Result<(Url, &'a str), ApiError> {
    let ConnectionCredential::GitLabPat { instance: stored, encrypted, .. } = credential else {
        return Err(unsupported());
    };
    if summary.provider_id != PROVIDER || summary.method_id != METHOD_ID {
        return Err(unsupported());
    }
    let issuer = instance(Some(stored))?;
    if issuer.as_str() != stored {
        return Err(ApiError::conflict("GitLab instance changed"));
    }
    Ok((issuer, encrypted))
}
