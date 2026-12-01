//! Gateway-owned AWS credentials and the Bedrock Runtime Chat Completions contract.

use std::{collections::BTreeSet, path::PathBuf, process::Stdio, sync::LazyLock, time::Duration};

use axum::response::{IntoResponse, Response};
use gateway_provider::SelectedConnection;
use model_protocols::{
    ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolEvidence,
    ProtocolEvidenceKind, ProtocolModelScope,
};
use model_transport::{ConnectionRelayIdentity, execution::chat_response, upstream};
use model_types::{ApiInfo, Model};
use reqwest::{Method as HttpMethod, Url, header};
use ring::hmac;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;
use vw_api_transport::TenantScope;

use super::{
    ApiError, ConnectionCredential, ConnectionOwner, HostFuture, Method, ProviderConnectRequest,
    ProviderConnectResult, ProviderConnectionKind, ProviderConnectionSummary, Registry, StatusCode,
    invalid_input, on_storage_thread, unsupported,
};
use crate::{model_relay::RelayRequest, provider::model_catalog::AuthorizedModels};

pub(crate) const PROVIDER: &str = "amazon-bedrock";
pub(in crate::provider) const METHOD_ID: &str = "bedrock-aws-profile";
const CHAT_PATH: &str = "/openai/v1/chat/completions";
const RELOGIN: &str = "AWS credentials are unavailable or expired. Renew the gateway role credentials or run aws sso login on the gateway, then retry.";
const CHAT_CONTRACT: &str =
    "https://docs.aws.amazon.com/bedrock/latest/userguide/inference-chat-completions.html";

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "AWS Bedrock Profile / SSO",
    kind: ProviderConnectionKind::Local,
    trusted_login_hosts: &[],
    fields: &[],
    capabilities: &["inference"],
    available,
    connect,
    flow: None,
};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    profile: Option<String>,
    region: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Credentials {
    access_key_id: String,
    secret_access_key: String,
    session_token: Option<String>,
    expiration: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Caller {
    arn: String,
    user_id: String,
}

pub(super) struct Account {
    profile: Option<String>,
    region: String,
    principal: String,
}

fn authorized(owner: &ConnectionOwner<'_>) -> bool {
    owner.host == super::LOCAL_HOST_ID && *owner.tenant == TenantScope::default()
}

fn denied() -> ApiError {
    ApiError {
        status: StatusCode::FORBIDDEN,
        message: "AWS host identity is not delegated to this gateway user".into(),
    }
}

fn reauth() -> ApiError {
    ApiError { status: StatusCode::UNAUTHORIZED, message: RELOGIN.into() }
}

fn upstream_error() -> ApiError {
    ApiError { status: StatusCode::BAD_GATEWAY, message: "AWS Bedrock request failed".into() }
}

fn host_setting(primary: &str, fallback: &str) -> Option<String> {
    [primary, fallback]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
}

fn host_profile() -> Option<String> {
    host_setting("AWS_PROFILE", "AWS_DEFAULT_PROFILE")
}

fn aws_cli() -> Option<PathBuf> {
    let paths = std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|path| path.is_absolute())
        .collect::<Vec<_>>();
    if paths.is_empty() {
        return None;
    }
    which::which_in_global("aws", Some(std::env::join_paths(paths).ok()?)).ok()?.next()
}

fn valid_profile(profile: &str) -> bool {
    !profile.trim().is_empty()
        && !profile.starts_with('-')
        && !profile.chars().any(char::is_control)
}

fn valid_region(region: &str) -> bool {
    let Some((name, number)) = region.rsplit_once('-') else { return false };
    region.len() <= 32
        && name.contains('-')
        && name
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_lowercase()))
        && !number.is_empty()
        && number.bytes().all(|byte| byte.is_ascii_digit())
}

fn available(registry: &Registry) -> Vec<String> {
    if registry.context.browser_on_gateway_host
        && authorized(&registry.owner())
        && aws_cli().is_some()
    {
        vec![PROVIDER.into()]
    } else {
        Vec::new()
    }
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
        if !registry.context.browser_on_gateway_host || !authorized(&registry.owner()) {
            return Err(denied());
        }
        let input = if request.input.is_null() {
            Input::default()
        } else {
            serde_json::from_value::<Input>(request.input).map_err(|_| invalid_input())?
        };
        let profile = host_profile();
        if let Some(requested) = &input.profile {
            if !valid_profile(requested) {
                return Err(invalid_input());
            }
            if requested != profile.as_deref().unwrap_or("default") {
                return Err(denied());
            }
        }
        if profile.as_deref().is_some_and(|name| !valid_profile(name)) {
            return Err(denied());
        }
        let cli = aws_cli()
            .ok_or_else(|| ApiError::not_implemented("AWS CLI v2 is required on the gateway"))?;
        let region = match input.region.or_else(|| host_setting("AWS_REGION", "AWS_DEFAULT_REGION"))
        {
            Some(region) => region,
            None => {
                cli_output(&cli, profile.as_deref(), None, &["configure", "get", "region"], None)
                    .await
                    .map_err(|_| ApiError::bad_request("Configure an AWS region on the gateway"))?
            }
        };
        if !valid_region(&region) {
            return Err(ApiError::bad_request("Invalid AWS region"));
        }
        let (_, principal) = resolve_credentials(&cli, profile.as_deref(), &region).await?;
        on_storage_thread(move || {
            let mut connection = registry.store.save_bedrock_profile(
                &registry.owner(),
                profile,
                region,
                principal,
                select,
            )?;
            connection.inference_available = Some(true);
            Ok(ProviderConnectResult::Connected { connection })
        })
        .await
    })
}

fn account(
    owner: &ConnectionOwner<'_>,
    summary: &ProviderConnectionSummary,
    credential: &ConnectionCredential,
) -> Result<Account, ApiError> {
    if !authorized(owner) || summary.provider_id != PROVIDER || summary.method_id != METHOD_ID {
        return Err(denied());
    }
    let ConnectionCredential::BedrockProfile { profile, region, principal } = credential else {
        return Err(denied());
    };
    if *profile != host_profile()
        || !valid_region(region)
        || profile.as_deref().is_some_and(|profile| !valid_profile(profile))
    {
        return Err(ApiError::conflict("AWS host profile changed. Connect again on the gateway."));
    }
    Ok(Account { profile: profile.clone(), region: region.clone(), principal: principal.clone() })
}

pub(super) fn authorize(
    owner: &ConnectionOwner<'_>,
    summary: &ProviderConnectionSummary,
    credential: &ConnectionCredential,
    require_ready: bool,
) -> Result<(), ApiError> {
    if require_ready {
        account(owner, summary, credential).map(drop)
    } else if authorized(owner) {
        Ok(())
    } else {
        Err(denied())
    }
}

pub(crate) fn uses_sigv4(api: &ApiInfo) -> bool {
    api.protocols.as_ref().is_some_and(|endpoints| {
        endpoints
            .iter()
            .any(|endpoint| matches!(endpoint.authentication, ProtocolAuthentication::AwsSigv4 {}))
    })
}

pub(super) fn selection_account(
    registry: &Registry,
    summary: &ProviderConnectionSummary,
    credential: &ConnectionCredential,
) -> Result<Account, ApiError> {
    if !registry.context.browser_on_gateway_host {
        return Err(denied());
    }
    account(&registry.owner(), summary, credential)
}

impl Account {
    pub(super) async fn verify_identity(&self) -> Result<(), ApiError> {
        self.credentials().await.map(drop)
    }

    async fn credentials(&self) -> Result<Credentials, ApiError> {
        let cli = aws_cli().ok_or_else(reauth)?;
        let (credentials, principal) =
            resolve_credentials(&cli, self.profile.as_deref(), &self.region).await?;
        if principal != self.principal {
            return Err(ApiError::conflict(
                "AWS host identity changed. Connect again on the gateway.",
            ));
        }
        Ok(credentials)
    }

    fn control_url(&self, path: &str) -> Url {
        self.url("bedrock", path)
    }

    fn runtime_url(&self) -> Url {
        self.url("bedrock-runtime", CHAT_PATH)
    }

    fn url(&self, host: &str, path: &str) -> Url {
        let suffix =
            if self.region.starts_with("cn-") { "amazonaws.com.cn" } else { "amazonaws.com" };
        Url::parse(&format!("https://{host}.{}.{suffix}{path}", self.region))
            .expect("validated AWS region and service URL")
    }
}

async fn cli_output(
    executable: &std::path::Path,
    profile: Option<&str>,
    region: Option<&str>,
    args: &[&str],
    credentials: Option<&Credentials>,
) -> Result<String, ApiError> {
    let mut command = Command::new(executable);
    command
        .args(args)
        .args(["--no-cli-pager", "--no-cli-auto-prompt", "--output", "json"])
        .env("AWS_CLI_AUTO_PROMPT", "off")
        .env("AWS_IGNORE_CONFIGURED_ENDPOINT_URLS", "true")
        .env("AWS_STS_REGIONAL_ENDPOINTS", "regional")
        .env_remove("AWS_PROFILE")
        .env_remove("AWS_DEFAULT_PROFILE")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(profile) = profile {
        command.arg(format!("--profile={profile}"));
    }
    if let Some(region) = region {
        command.args(["--region", region]);
    }
    if let Some(credentials) = credentials {
        command
            .env("AWS_ACCESS_KEY_ID", &credentials.access_key_id)
            .env("AWS_SECRET_ACCESS_KEY", &credentials.secret_access_key)
            .env_remove("AWS_SESSION_TOKEN")
            .env_remove("AWS_SECURITY_TOKEN");
        if let Some(token) = &credentials.session_token {
            command.env("AWS_SESSION_TOKEN", token);
        }
    }
    let output = tokio::time::timeout(Duration::from_secs(30), command.output())
        .await
        .map_err(|_| upstream_error())?
        .map_err(|_| upstream_error())?;
    if !output.status.success() {
        return Err(reauth());
    }
    String::from_utf8(output.stdout)
        .map(|output| output.trim().to_owned())
        .map_err(|_| upstream_error())
}

async fn resolve_credentials(
    cli: &std::path::Path,
    profile: Option<&str>,
    region: &str,
) -> Result<(Credentials, String), ApiError> {
    let output = cli_output(
        cli,
        profile,
        Some(region),
        &["configure", "export-credentials", "--format", "process"],
        None,
    )
    .await?;
    let credentials: Credentials = serde_json::from_str(&output).map_err(|_| reauth())?;
    if credentials.access_key_id.is_empty()
        || credentials.secret_access_key.is_empty()
        || credentials.expiration.is_some_and(|expiry| expiry <= chrono::Utc::now())
    {
        return Err(reauth());
    }
    let output =
        cli_output(cli, None, Some(region), &["sts", "get-caller-identity"], Some(&credentials))
            .await?;
    let caller: Caller = serde_json::from_str(&output).map_err(|_| reauth())?;
    // Role names can be reused, and the session suffix changes on each refresh.
    let (arn, id) = if caller.arn.contains(":assumed-role/") {
        let (role, _) = caller.arn.rsplit_once('/').ok_or_else(reauth)?;
        let (id, _) = caller.user_id.split_once(':').ok_or_else(reauth)?;
        (role, id)
    } else {
        (caller.arn.as_str(), caller.user_id.as_str())
    };
    if !arn.starts_with("arn:") || id.is_empty() {
        return Err(reauth());
    }
    Ok((credentials, format!("{arn}:{id}")))
}

/// The regional API uses the Bedrock signing service for both control and runtime.
/// These operations have fixed ASCII paths, and the only query is nextToken.
fn signed_request(
    client: &reqwest::Client,
    method: HttpMethod,
    url: Url,
    region: &str,
    credentials: &Credentials,
    payload: Vec<u8>,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<reqwest::Request, StatusCode> {
    let host = url.host_str().ok_or(StatusCode::BAD_GATEWAY)?;
    let timestamp = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date = &timestamp[..8];
    let payload_hash = hex::encode(Sha256::digest(&payload));
    let mut canonical =
        format!("host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{timestamp}\n");
    let mut names = "host;x-amz-content-sha256;x-amz-date";
    let mut request = client
        .request(method.clone(), url.clone())
        .header("x-amz-date", &timestamp)
        .header("x-amz-content-sha256", &payload_hash);
    if let Some(token) = &credentials.session_token {
        names = "host;x-amz-content-sha256;x-amz-date;x-amz-security-token";
        canonical.push_str(&format!("x-amz-security-token:{token}\n"));
        let mut token =
            header::HeaderValue::from_str(token).map_err(|_| StatusCode::UNAUTHORIZED)?;
        token.set_sensitive(true);
        request = request.header("x-amz-security-token", token);
    }
    let canonical = format!(
        "{method}\n{}\n{}\n{canonical}\n{names}\n{payload_hash}",
        url.path(),
        url.query().unwrap_or_default()
    );
    let scope = format!("{date}/{region}/bedrock/aws4_request");
    let input = format!(
        "AWS4-HMAC-SHA256\n{timestamp}\n{scope}\n{}",
        hex::encode(Sha256::digest(canonical))
    );
    let mut key = hmac::Key::new(
        hmac::HMAC_SHA256,
        format!("AWS4{}", credentials.secret_access_key).as_bytes(),
    );
    for part in [date, region, "bedrock", "aws4_request"] {
        key = hmac::Key::new(hmac::HMAC_SHA256, hmac::sign(&key, part.as_bytes()).as_ref());
    }
    let signature = hex::encode(hmac::sign(&key, input.as_bytes()).as_ref());
    let mut authorization = header::HeaderValue::from_str(&format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={names}, Signature={signature}",
        credentials.access_key_id,
    ))
    .map_err(|_| StatusCode::UNAUTHORIZED)?;
    authorization.set_sensitive(true);
    request = request.header(header::AUTHORIZATION, authorization);
    if method == HttpMethod::POST {
        request = request.header(header::CONTENT_TYPE, "application/json").body(payload);
    }
    request.build().map_err(|_| StatusCode::BAD_GATEWAY)
}

static HTTP: LazyLock<Result<reqwest::Client, reqwest::Error>> =
    LazyLock::new(upstream::upstream_http_client);

async fn send(
    method: HttpMethod,
    url: Url,
    region: &str,
    credentials: &Credentials,
    payload: Vec<u8>,
    cancel: &CancellationToken,
) -> Result<reqwest::Response, StatusCode> {
    let client = HTTP.as_ref().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let request = signed_request(
        client,
        method,
        url.clone(),
        region,
        credentials,
        payload,
        chrono::Utc::now(),
    )?;
    #[cfg(any(test, feature = "model-connection-test-support"))]
    if let Ok(fixture) = UPSTREAM_FIXTURE.try_with(|fixture| *fixture) {
        return Ok(fixture(request));
    }
    upstream::execute(client, &url, request, cancel).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FoundationModels {
    model_summaries: Vec<FoundationModel>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FoundationModel {
    model_id: String,
    inference_types_supported: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InferenceProfiles {
    inference_profile_summaries: Vec<InferenceProfile>,
    next_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InferenceProfile {
    inference_profile_arn: String,
    inference_profile_id: String,
    status: String,
    r#type: String,
    models: Vec<ProfileModel>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileModel {
    model_arn: String,
}

fn chat_model(id: &str) -> bool {
    matches!(id, "openai.gpt-oss-20b-1:0" | "openai.gpt-oss-120b-1:0")
}

fn foundation_ids(models: FoundationModels) -> BTreeSet<String> {
    models
        .model_summaries
        .into_iter()
        .filter(|model| {
            chat_model(&model.model_id)
                && model.inference_types_supported.iter().any(|mode| mode == "ON_DEMAND")
        })
        .map(|model| model.model_id)
        .collect()
}

fn profile_ids(profiles: Vec<InferenceProfile>) -> impl Iterator<Item = String> {
    profiles
        .into_iter()
        .filter(|profile| {
            profile.status == "ACTIVE"
                && !profile.models.is_empty()
                && profile.models.iter().all(|model| {
                    model
                        .model_arn
                        .rsplit_once(":foundation-model/")
                        .is_some_and(|(_, id)| chat_model(id))
                })
        })
        .filter_map(|profile| match profile.r#type.as_str() {
            "SYSTEM_DEFINED" => Some(profile.inference_profile_id),
            "APPLICATION" => Some(profile.inference_profile_arn),
            _ => None,
        })
}

fn endpoint(account: &Account, model_ids: &BTreeSet<String>) -> ApiInfo {
    let url = account.runtime_url().to_string();
    ApiInfo {
        id: String::new(),
        adapter: "openai-compatible".into(),
        url: url.clone(),
        protocols: Some(vec![ProtocolEndpoint {
            protocol: ModelProtocol::Chat,
            deployment: url.clone(),
            url,
            authentication: ProtocolAuthentication::AwsSigv4 {},
            models: ProtocolModelScope::Models { ids: model_ids.iter().cloned().collect() },
            evidence: vec![ProtocolEvidence {
                kind: ProtocolEvidenceKind::Official,
                source: "AWS Bedrock Chat Completions".into(),
                reference: CHAT_CONTRACT.into(),
                checked_at: "2026-12-02".into(),
            }],
        }]),
    }
}

pub(in crate::provider) async fn discover(
    owner: &ConnectionOwner<'_>,
    selected: &SelectedConnection,
) -> Result<AuthorizedModels, ApiError> {
    let account = account(owner, &selected.summary, &selected.credential)?;
    let credentials = account.credentials().await?;
    let cancel = CancellationToken::new();
    let found = send(
        HttpMethod::GET,
        account.control_url("/foundation-models"),
        &account.region,
        &credentials,
        Vec::new(),
        &cancel,
    )
    .await
    .map_err(|_| upstream_error())?;
    let mut allowed = BTreeSet::new();
    let mut catalog_accessible = false;
    if found.status().is_success() {
        allowed.extend(foundation_ids(found.json().await.map_err(|_| upstream_error())?));
        catalog_accessible = true;
    } else if found.status() != StatusCode::FORBIDDEN {
        return Err(upstream_error());
    }
    let mut url = account.control_url("/inference-profiles");
    let mut page_tokens = BTreeSet::new();
    loop {
        let result =
            send(HttpMethod::GET, url.clone(), &account.region, &credentials, Vec::new(), &cancel)
                .await
                .map_err(|_| upstream_error())?;
        if result.status() == StatusCode::FORBIDDEN && page_tokens.is_empty() {
            break;
        }
        let page: InferenceProfiles = result
            .error_for_status()
            .map_err(|_| upstream_error())?
            .json()
            .await
            .map_err(|_| upstream_error())?;
        catalog_accessible = true;
        allowed.extend(profile_ids(page.inference_profile_summaries));
        let Some(token) = page.next_token.filter(|token| !token.is_empty()) else { break };
        if !page_tokens.insert(token.clone()) {
            return Err(upstream_error());
        }
        // form_urlencoded uses '+' for spaces. SigV4 requires percent encoding.
        let query = url
            .query_pairs_mut()
            .clear()
            .append_pair("nextToken", &token)
            .finish()
            .query()
            .expect("nextToken is present")
            .replace('+', "%20");
        url.set_query(Some(&query.replace('*', "%2A").replace("%7E", "~")));
    }
    if !catalog_accessible {
        return Err(ApiError {
            status: StatusCode::FORBIDDEN,
            message: "AWS role cannot list Bedrock models or inference profiles".into(),
        });
    }
    if allowed.is_empty() {
        return Ok(AuthorizedModels::default());
    }
    let api = endpoint(&account, &allowed);
    Ok(AuthorizedModels::with_endpoint(allowed, api))
}

pub(in crate::provider) fn eligible(
    owner: &ConnectionOwner<'_>,
    selected: &SelectedConnection,
) -> bool {
    account(owner, &selected.summary, &selected.credential).is_ok()
}

fn verify_selection(
    registry: &Registry,
    binding: &ConnectionRelayIdentity,
) -> Result<Account, ApiError> {
    let owner = registry.owner();
    if !authorized(&owner) || registry.context.tenant != binding.relay.tenant {
        return Err(denied());
    }
    let selected = registry
        .store
        .catalog_connections(&owner)?
        .remove(PROVIDER)
        .flatten()
        .filter(|selected| {
            selected.summary.connection_id == binding.connection_id
                && selected.revision == binding.revision
        })
        .ok_or_else(|| ApiError::conflict("AWS Bedrock model connection changed"))?;
    account(&owner, &selected.summary, &selected.credential)
}

pub(crate) async fn relay(
    binding: &ConnectionRelayIdentity,
    directory: String,
    model: &Model,
    request: RelayRequest,
    cancel: CancellationToken,
) -> Result<Response, StatusCode> {
    let owned = binding.clone();
    let account = on_storage_thread(move || {
        let registry = super::chatgpt::open_registry(&owned.relay.tenant, &directory)?;
        verify_selection(&registry, &owned)
    })
    .await
    .map_err(|error| error.status)?;
    relay_account(&account, binding, model, request, cancel).await
}

async fn relay_account(
    account: &Account,
    binding: &ConnectionRelayIdentity,
    model: &Model,
    request: RelayRequest,
    cancel: CancellationToken,
) -> Result<Response, StatusCode> {
    let url = account.runtime_url();
    if binding.relay.provider != PROVIDER
        || model.provider_id != PROVIDER
        || binding.relay.model != model.id
        || model.status != "active"
        || !model.connection().is_some_and(|connection| {
            connection.id == binding.connection_id && connection.revision == binding.revision
        })
        || request.path != "/v1/chat/completions"
        || model.api.url != url.as_str()
        || !model.api.protocols.as_ref().is_some_and(|endpoints| {
            endpoints.iter().any(|endpoint| {
                endpoint.url == url.as_str()
                    && endpoint.protocol == ModelProtocol::Chat
                    && matches!(endpoint.authentication, ProtocolAuthentication::AwsSigv4 {})
                    && endpoint.models.contains(&model.api.id)
            })
        })
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut input: Value =
        serde_json::from_slice(&request.body).map_err(|_| StatusCode::BAD_REQUEST)?;
    if input["model"].as_str() != Some(model.id.as_str()) {
        return Err(StatusCode::FORBIDDEN);
    }
    let streaming = input["stream"].as_bool().unwrap_or(false);
    input["model"] = Value::String(model.api.id.clone());
    let payload = serde_json::to_vec(&input).map_err(|_| StatusCode::BAD_REQUEST)?;
    let credentials = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT),
        result = account.credentials() => match result {
            Ok(credentials) => credentials,
            Err(error) => return Ok(api_error_response(error.status, &error.message)),
        },
    };
    let response =
        send(HttpMethod::POST, url, &account.region, &credentials, payload, &cancel).await?;
    match response.status() {
        status if status.is_success() => chat_response(response, streaming, cancel),
        status if status == StatusCode::UNAUTHORIZED || expired_response(response.headers()) => {
            Ok(api_error_response(StatusCode::UNAUTHORIZED, RELOGIN))
        }
        status if status.is_client_error() => Err(status),
        _ => Err(StatusCode::BAD_GATEWAY),
    }
}

fn expired_response(headers: &header::HeaderMap) -> bool {
    headers.get("x-amzn-errortype").and_then(|value| value.to_str().ok()).is_some_and(|value| {
        matches!(value.split(':').next(), Some("ExpiredToken" | "ExpiredTokenException"))
    })
}

fn api_error_response(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(json!({"error": {"message": message}}))).into_response()
}

#[cfg(any(test, feature = "model-connection-test-support"))]
tokio::task_local! {
    pub(super) static UPSTREAM_FIXTURE: fn(reqwest::Request) -> reqwest::Response;
}

#[cfg(any(test, feature = "model-connection-test-support"))]
pub(super) fn fixture_signed_request(
    payload: Vec<u8>,
    date: chrono::DateTime<chrono::Utc>,
) -> reqwest::Request {
    signed_request(
        &reqwest::Client::new(),
        HttpMethod::POST,
        Url::parse("https://bedrock-runtime.us-west-2.amazonaws.com/openai/v1/chat/completions")
            .unwrap(),
        "us-west-2",
        &Credentials {
            access_key_id: "fixture-key".into(),
            secret_access_key: "fixture-secret".into(),
            session_token: Some("fixture-token".into()),
            expiration: None,
        },
        payload,
        date,
    )
    .unwrap()
}
