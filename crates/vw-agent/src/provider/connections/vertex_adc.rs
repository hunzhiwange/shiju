//! Gateway-only Vertex ADC. The operator configures SHIJU_VERTEX_ADC_GRANTS as
//! a JSON array of allowed platform_id, company_id, user_id, project, location,
//! service_account and models. The ADC identity must be allowed to mint short-lived
//! tokens for each listed service account. Anthropic and Model Garden availability
//! is also enforced by Vertex for the selected project, region and model.

use std::{path::PathBuf, process::Stdio, time::Duration};

use gateway_provider::{SelectedConnection, VertexAdcBinding};
use model_protocols::{
    ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolEvidence,
    ProtocolEvidenceKind, ProtocolModelScope,
};
use model_transport::{credential::BoundCredential, upstream::upstream_http_client, vertex};
use model_types::ApiInfo;
use reqwest::{Url, header::HeaderValue};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::process::Command;

use super::{
    ApiError, ConnectionCredential, ConnectionOwner, DEFAULT_USER_ID, HostFuture, LOCAL_HOST_ID,
    Method, ProviderConnectRequest, ProviderConnectResult, ProviderConnectionKind,
    ProviderConnectionSummary, Registry, StatusCode, invalid_input, on_storage_thread, unsupported,
};
use crate::provider::model_catalog::{AuthorizedModels, ConnectionModel};

pub(in crate::provider) const METHOD_ID: &str = "vertex-adc";
pub(in crate::provider) const PROVIDERS: &[&str] = &["google-vertex", "google-vertex-anthropic"];
const CLOUD_SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";
const PREDICT: &str = "aiplatform.endpoints.predict";

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "Google Vertex AI (gateway ADC)",
    kind: ProviderConnectionKind::Local,
    trusted_login_hosts: &[],
    fields: &[("project", "Google Cloud project", false), ("location", "Vertex location", false)],
    capabilities: &["model-list", "relay"],
    available,
    connect,
    flow: None,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    project: String,
    location: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    platform_id: String,
    company_id: String,
    user_id: String,
    project: String,
    location: String,
    service_account: String,
    models: Vec<String>,
}

impl Grant {
    fn matches(&self, owner: &ConnectionOwner<'_>) -> bool {
        owner.host == LOCAL_HOST_ID
            && self.user_id != DEFAULT_USER_ID
            && self.platform_id == owner.tenant.platform_id().as_ref()
            && self.company_id == owner.tenant.company_id().as_ref()
            && self.user_id == owner.tenant.user_id().as_ref()
            && vertex::valid_project(&self.project)
            && vertex::valid_location(&self.location)
            && valid_service_account(&self.service_account)
            && !self.models.is_empty()
    }
}

fn valid_service_account(account: &str) -> bool {
    let Some((name, domain)) = account.split_once('@') else {
        return false;
    };
    let safe = |segment: &str| {
        !segment.is_empty()
            && segment.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    account.len() <= 128
        && safe(name)
        && domain
            .strip_suffix(".gserviceaccount.com")
            .is_some_and(|tenant| tenant.split('.').all(safe))
}

fn grants(owner: &ConnectionOwner<'_>) -> Vec<Grant> {
    let contents = std::env::var("SHIJU_VERTEX_ADC_GRANTS").ok();
    contents
        .and_then(|contents| serde_json::from_str::<Vec<Grant>>(&contents).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|grant| grant.matches(owner))
        .collect()
}

fn grant(owner: &ConnectionOwner<'_>, project: &str, location: &str) -> Result<Grant, ApiError> {
    let mut matches = grants(owner)
        .into_iter()
        .filter(|grant| grant.project == project && grant.location == location);
    let selected = matches.next().ok_or_else(denied)?;
    if matches.next().is_some() {
        return Err(denied());
    }
    Ok(selected)
}

fn executable() -> Result<PathBuf, ApiError> {
    which::which("gcloud").map_err(|_| {
        error(StatusCode::SERVICE_UNAVAILABLE, "Google Cloud CLI is unavailable on the gateway")
    })
}

fn available(registry: &Registry) -> Vec<String> {
    if grants(&registry.owner()).is_empty() || executable().is_err() {
        return Vec::new();
    }
    PROVIDERS.iter().map(|provider| (*provider).into()).collect()
}

fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        if !PROVIDERS.contains(&request.provider_id.as_str()) {
            return Err(unsupported());
        }
        let input: Input = serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        if !vertex::valid_project(&input.project) || !vertex::valid_location(&input.location) {
            return Err(invalid_input());
        }
        let grant = grant(&registry.owner(), &input.project, &input.location)?;
        let account = Account { provider: request.provider_id, grant };
        account.verify().await?;
        let binding = VertexAdcBinding {
            project: account.grant.project,
            location: account.grant.location,
            service_account: account.grant.service_account,
        };
        let connection = on_storage_thread(move || {
            registry.store.save_vertex_adc(
                &registry.owner(),
                &account.provider,
                METHOD_ID,
                binding,
                select,
            )
        })
        .await?;
        Ok(ProviderConnectResult::Connected { connection })
    })
}

pub(super) fn authorize(
    owner: &ConnectionOwner<'_>,
    summary: &ProviderConnectionSummary,
    credential: &ConnectionCredential,
) -> Result<Account, ApiError> {
    if summary.method_id != METHOD_ID || !PROVIDERS.contains(&summary.provider_id.as_str()) {
        return Err(unsupported());
    }
    let ConnectionCredential::VertexAdc { binding } = credential else {
        return Err(unsupported());
    };
    let grant = grant(owner, &binding.project, &binding.location)?;
    if binding.service_account != grant.service_account {
        return Err(denied());
    }
    Ok(Account { provider: summary.provider_id.clone(), grant })
}

pub(in crate::provider) struct Account {
    provider: String,
    grant: Grant,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccessToken {
    access_token: String,
    expire_time: chrono::DateTime<chrono::Utc>,
}

#[derive(Deserialize)]
struct Permissions {
    #[serde(default)]
    permissions: Vec<String>,
}

impl Account {
    pub(in crate::provider) fn selected(
        owner: &ConnectionOwner<'_>,
        selection: &SelectedConnection,
    ) -> Result<Self, ApiError> {
        authorize(owner, &selection.summary, &selection.credential)
    }

    pub(super) async fn verify(&self) -> Result<(), ApiError> {
        self.token().await.map(drop)
    }

    async fn token(&self) -> Result<HeaderValue, ApiError> {
        let process = Command::new(executable()?)
            .args([
                "auth",
                "application-default",
                "print-access-token",
                "--quiet",
                "--verbosity=none",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(Duration::from_secs(20), process)
            .await
            .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE, "Google Cloud ADC timed out"))?
            .map_err(|_| {
                error(StatusCode::SERVICE_UNAVAILABLE, "Google Cloud CLI failed to start")
            })?;
        if !output.status.success() {
            return Err(reauth());
        }
        let adc = std::str::from_utf8(&output.stdout).map_err(|_| reauth())?.trim();
        let adc = vertex::bearer(adc).map_err(|_| reauth())?;
        let client = upstream_http_client().map_err(|_| {
            error(StatusCode::SERVICE_UNAVAILABLE, "Google Cloud authentication unavailable")
        })?;
        let token: AccessToken = post(
            &client,
            &format!(
                "https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/{}:generateAccessToken",
                self.grant.service_account
            ),
            adc,
            json!({"scope":[CLOUD_SCOPE], "lifetime":"600s"}),
        )
        .await?;
        if token.expire_time <= chrono::Utc::now() + chrono::TimeDelta::seconds(30) {
            return Err(reauth());
        }
        let token = vertex::bearer(&token.access_token).map_err(|_| reauth())?;
        let permissions: Permissions = post(
            &client,
            &format!(
                "https://cloudresourcemanager.googleapis.com/v3/projects/{}:testIamPermissions",
                self.grant.project
            ),
            token.clone(),
            json!({"permissions":[PREDICT]}),
        )
        .await?;
        if !permissions.permissions.iter().any(|permission| permission == PREDICT) {
            return Err(denied());
        }
        Ok(token)
    }

    pub(in crate::provider) async fn catalog(&self) -> Result<AuthorizedModels, ApiError> {
        self.verify().await?;
        let snapshot = provider_model_cache::snapshot().await;
        let Some(public) = snapshot.providers.get(&self.provider) else {
            return Ok(AuthorizedModels::default());
        };
        let mut models = AuthorizedModels::default();
        for raw in public.models.values() {
            let model = agent_provider::provider::from_models_dev_model(public, raw);
            let id = &model.api.id;
            let Some((protocol, target)) = self.target(&model) else {
                continue;
            };
            let url = target.url(false).to_string();
            let (adapter, reference) = match protocol {
                ModelProtocol::Gemini => (
                    "google",
                    "https://docs.cloud.google.com/vertex-ai/generative-ai/docs/model-reference/inference",
                ),
                ModelProtocol::Messages => (
                    "anthropic",
                    "https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/partner-models/claude/use-claude",
                ),
                ModelProtocol::Chat => (
                    "openai-compatible",
                    "https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/maas/capabilities/function-calling",
                ),
                ModelProtocol::Responses => unreachable!(),
            };
            models.model_ids.insert(id.clone());
            models.overrides.insert(
                id.clone(),
                ConnectionModel {
                    endpoint: Some(ApiInfo {
                        id: id.clone(),
                        url: url.clone(),
                        adapter: adapter.into(),
                        protocols: Some(vec![ProtocolEndpoint {
                            protocol,
                            url: url.clone(),
                            deployment: url,
                            authentication: ProtocolAuthentication::OAuthBearer {},
                            models: ProtocolModelScope::Models { ids: vec![id.clone()] },
                            evidence: vec![ProtocolEvidence {
                                kind: ProtocolEvidenceKind::Official,
                                source: "Google Cloud Vertex AI".into(),
                                reference: reference.into(),
                                checked_at: "2026-12-02".into(),
                            }],
                        }]),
                    }),
                    tools: model.capabilities.toolcall,
                    vision: model.capabilities.input.image,
                    reasoning: model.capabilities.reasoning,
                    reasoning_options: model.capabilities.reasoning_options,
                    context_limit: Some(model.limit.context),
                    input_limit: model.limit.input,
                    output_limit: Some(model.limit.output),
                },
            );
        }
        Ok(models)
    }

    fn target(&self, model: &model_types::Model) -> Option<(ModelProtocol, vertex::Target)> {
        let id = &model.api.id;
        if !model.capabilities.input.text
            || !model.capabilities.output.text
            || model.api.protocols.as_ref().is_some_and(Vec::is_empty)
            || !self.grant.models.contains(id)
        {
            return None;
        }
        let protocol = protocol(&model.api.adapter, id)?;
        let target =
            vertex::Target::new(&self.grant.project, &self.grant.location, id, protocol).ok()?;
        Some((protocol, target))
    }

    pub(super) async fn credential(
        &self,
        model_id: &str,
        connection_id: &str,
    ) -> Result<BoundCredential, StatusCode> {
        let snapshot = provider_model_cache::snapshot().await;
        let public = snapshot.providers.get(&self.provider).ok_or(StatusCode::FORBIDDEN)?;
        let raw =
            public.models.values().find(|raw| raw.id == model_id).ok_or(StatusCode::FORBIDDEN)?;
        let model = agent_provider::provider::from_models_dev_model(public, raw);
        let (_, target) = self.target(&model).ok_or(StatusCode::FORBIDDEN)?;
        let token = self.token().await.map_err(|error| error.status)?;
        tracing::info!(
            connection_id,
            project = %self.grant.project,
            location = %self.grant.location,
            service_account = %self.grant.service_account,
            "using authorized Vertex execution identity"
        );
        Ok(BoundCredential::vertex_adc(target, token))
    }
}

fn protocol(adapter: &str, id: &str) -> Option<ModelProtocol> {
    match adapter {
        "@ai-sdk/google-vertex"
            if id.starts_with("gemini-") && !id.starts_with("gemini-embedding") =>
        {
            Some(ModelProtocol::Gemini)
        }
        "@ai-sdk/google-vertex/anthropic" if id.starts_with("claude-") => {
            Some(ModelProtocol::Messages)
        }
        "openai-compatible" | "@ai-sdk/openai-compatible" if id.contains('/') => {
            Some(ModelProtocol::Chat)
        }
        _ => None,
    }
}

async fn post<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    url: &str,
    bearer: HeaderValue,
    body: Value,
) -> Result<T, ApiError> {
    let url = Url::parse(url).expect("validated Google Cloud resource");
    #[cfg(any(test, feature = "model-connection-test-support"))]
    let url = vertex::fixture_url(url);
    let response = client
        .post(url)
        .header(reqwest::header::AUTHORIZATION, bearer)
        .json(&body)
        .send()
        .await
        .map_err(|_| upstream_error())?;
    match response.status() {
        StatusCode::UNAUTHORIZED => return Err(reauth()),
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => return Err(denied()),
        status if !status.is_success() => return Err(upstream_error()),
        _ => {}
    }
    response.json().await.map_err(|_| upstream_error())
}

fn error(status: StatusCode, message: &str) -> ApiError {
    ApiError { status, message: message.into() }
}

fn reauth() -> ApiError {
    error(StatusCode::UNAUTHORIZED, "Google Cloud ADC is unavailable or expired on the gateway")
}

fn denied() -> ApiError {
    error(
        StatusCode::FORBIDDEN,
        "The gateway identity is not authorized for this Vertex project and location",
    )
}

fn upstream_error() -> ApiError {
    error(StatusCode::BAD_GATEWAY, "Google Cloud credential or permission verification failed")
}
