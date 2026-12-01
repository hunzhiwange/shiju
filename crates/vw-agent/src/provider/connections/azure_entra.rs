//! A local Azure CLI connection binds one Entra user and one Azure resource.
use std::{path::PathBuf, time::Duration};

use gateway_provider::AzureCliBinding;
use model_protocols::{
    ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolEvidence,
    ProtocolEvidenceKind, ProtocolModelScope,
};
use model_transport::credential::BoundCredential;
use model_types::ApiInfo;
use reqwest::Url;
use sha2::{Digest, Sha256};

use super::*;
use crate::provider::model_catalog::{AuthorizedModels, ConnectionModel};

pub(in crate::provider) const METHOD_ID: &str = "azure-cli";
const PROVIDER: &str = "azure";
const COGNITIVE_SCOPE: &str = "https://cognitiveservices.azure.com/.default";
const FOUNDRY_SCOPE: &str = "https://ai.azure.com/.default";

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "Microsoft Entra ID (Azure CLI)",
    kind: ProviderConnectionKind::Local,
    trusted_login_hosts: &[],
    fields: &[
        ("tenant_id", "Microsoft Entra tenant ID", false),
        ("subscription_id", "Azure subscription ID", false),
        ("resource_id", "Azure OpenAI or Foundry resource ID", false),
    ],
    capabilities: &["inference"],
    available,
    connect,
    flow: None,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    tenant_id: String,
    subscription_id: String,
    resource_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    id: String,
    tenant_id: String,
    cloud_name: String,
    state: String,
    user: User,
}

#[derive(Deserialize)]
struct User {
    name: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Resource {
    id: String,
    kind: String,
    properties: ResourceProperties,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResourceProperties {
    custom_sub_domain_name: Option<String>,
}

#[derive(Deserialize)]
struct Deployment {
    id: String,
    name: String,
    properties: DeploymentProperties,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeploymentProperties {
    provisioning_state: String,
    model: DeploymentModel,
}

#[derive(Deserialize)]
struct DeploymentModel {
    name: String,
    format: String,
    version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Token {
    access_token: String,
    subscription: String,
    tenant: String,
    token_type: String,
    #[serde(rename = "expires_on")]
    expires_on: i64,
}

pub(in crate::provider) struct AzureCli {
    executable: PathBuf,
    binding: AzureCliBinding,
}

impl AzureCli {
    fn executable() -> Result<PathBuf, ApiError> {
        which::which("az")
            .map_err(|_| ApiError::not_implemented("Azure CLI is unavailable on the gateway"))
    }

    async fn run<T: serde::de::DeserializeOwned>(
        &self,
        args: &[&str],
        scoped: bool,
    ) -> Result<T, ApiError> {
        let mut command = tokio::process::Command::new(&self.executable);
        command.args(args);
        if scoped {
            command.args(["--subscription", &self.binding.subscription_id]);
        }
        command
            .args(["--output", "json", "--only-show-errors"])
            .env("AZURE_EXTENSION_USE_DYNAMIC_INSTALL", "no")
            .env("AZURE_CORE_COLLECT_TELEMETRY", "no")
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        let output = tokio::time::timeout(Duration::from_secs(20), command.output())
            .await
            .map_err(|_| azure_error(StatusCode::GATEWAY_TIMEOUT, "Azure CLI timed out"))?
            .map_err(|_| ApiError::not_implemented("Azure CLI is unavailable on the gateway"))?;
        if !output.status.success() {
            // Azure CLI stderr can contain account details. Return only a fixed classification.
            let error = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
            if ["az login", "aadsts", "interaction_required", "invalid_grant"]
                .iter()
                .any(|marker| error.contains(marker))
            {
                return Err(login_required());
            }
            if [
                "authorizationfailed",
                "forbidden",
                "accessdenied",
                "does not have authorization",
                "subscriptionnotfound",
                "could not find subscription",
                "doesn't exist",
                "does not exist",
            ]
            .iter()
            .any(|marker| error.contains(marker))
            {
                return Err(scope_denied());
            }
            return Err(azure_error(StatusCode::BAD_GATEWAY, "Azure CLI request failed"));
        }
        serde_json::from_slice(&output.stdout)
            .map_err(|_| azure_error(StatusCode::BAD_GATEWAY, "invalid Azure CLI response"))
    }

    async fn account(&self) -> Result<Account, ApiError> {
        let accounts: Vec<Account> = self.run(&["account", "list", "--all"], false).await?;
        if accounts.is_empty() {
            return Err(login_required());
        }
        let account = accounts
            .into_iter()
            .find(|account| {
                account.id.eq_ignore_ascii_case(&self.binding.subscription_id)
                    && account.tenant_id.eq_ignore_ascii_case(&self.binding.tenant_id)
                    && account.cloud_name == "AzureCloud"
            })
            .ok_or_else(scope_denied)?;
        if account.state != "Enabled"
            || account.user.kind != "user"
            || account.user.name.trim().is_empty()
            || (!self.binding.principal.is_empty()
                && principal(&self.binding.tenant_id, &account.user.name) != self.binding.principal)
        {
            return Err(scope_denied());
        }
        Ok(account)
    }

    pub(in crate::provider) fn selected(
        owner: &ConnectionOwner<'_>,
        selected: &gateway_provider::SelectedConnection,
    ) -> Result<Self, ApiError> {
        let binding = authorize(owner, &selected.summary, &selected.credential)?;
        Ok(Self { executable: Self::executable()?, binding: binding.clone() })
    }

    pub(in crate::provider) async fn verify_user(&self) -> Result<(), ApiError> {
        self.account().await.map(drop)
    }

    async fn deployments(&self) -> Result<(Resource, Vec<Deployment>), ApiError> {
        let resources: Vec<Resource> =
            self.run(&["cognitiveservices", "account", "list"], true).await?;
        let resource = resources
            .into_iter()
            .find(|resource| resource.id.eq_ignore_ascii_case(&self.binding.resource_id))
            .filter(|resource| matches!(resource.kind.as_str(), "OpenAI" | "AIServices"))
            .ok_or_else(scope_denied)?;
        let (group, name) =
            resource_parts(&self.binding.resource_id, &self.binding.subscription_id)
                .ok_or_else(invalid_input)?;
        let subdomain = resource
            .properties
            .custom_sub_domain_name
            .as_deref()
            .filter(|name| dns_label(name))
            .ok_or_else(|| {
                ApiError::conflict("Azure resource requires a valid custom subdomain")
            })?;
        if !self.binding.subdomain.is_empty()
            && !subdomain.eq_ignore_ascii_case(&self.binding.subdomain)
        {
            return Err(scope_denied());
        }

        let deployments: Vec<Deployment> = self
            .run(
                &[
                    "cognitiveservices",
                    "account",
                    "deployment",
                    "list",
                    &format!("--resource-group={group}"),
                    &format!("--name={name}"),
                ],
                true,
            )
            .await?;
        let deployments = deployments
            .into_iter()
            .filter(|deployment| {
                deployment.properties.provisioning_state == "Succeeded"
                    && deployment_name(&deployment.name)
                    && deployment.id.eq_ignore_ascii_case(&format!(
                        "{}/deployments/{}",
                        self.binding.resource_id, deployment.name
                    ))
            })
            .collect();
        Ok((resource, deployments))
    }

    pub(in crate::provider) async fn catalog(&self) -> Result<AuthorizedModels, ApiError> {
        let (resource, deployments) = self.deployments().await?;
        self.verify_user().await?;
        let metadata = public_models().await;
        let mut grants = AuthorizedModels::default();
        for deployment in &deployments {
            let Some((model, target)) = target(&resource, deployment, &metadata) else {
                continue;
            };
            let id = deployment.name.clone();
            grants.model_ids.insert(id.clone());
            grants.overrides.insert(
                id,
                ConnectionModel {
                    endpoint: Some(ApiInfo {
                        id: deployment.name.clone(),
                        url: target.url.to_string(),
                        adapter: target.adapter.into(),
                        protocols: Some(vec![ProtocolEndpoint {
                            protocol: target.protocol,
                            url: target.url.to_string(),
                            deployment: target.url.to_string(),
                            authentication: ProtocolAuthentication::OAuthBearer {},
                            models: ProtocolModelScope::Models {
                                ids: vec![deployment.name.clone()],
                            },
                            evidence: vec![ProtocolEvidence {
                                kind: ProtocolEvidenceKind::Official,
                                source: "Microsoft Foundry REST reference".into(),
                                reference: target.reference().into(),
                                checked_at: "2026-12-02".into(),
                            }],
                        }]),
                    }),
                    tools: model.capabilities.toolcall,
                    vision: model.capabilities.input.image,
                    reasoning: model.capabilities.reasoning,
                    reasoning_options: model.capabilities.reasoning_options.clone(),
                    context_limit: Some(model.limit.context),
                    output_limit: Some(model.limit.output),
                    input_limit: model.limit.input,
                },
            );
        }
        Ok(grants)
    }

    pub(super) async fn credential(&self, model_id: &str) -> Result<BoundCredential, StatusCode> {
        self.verify_user().await.map_err(|error| error.status)?;
        let (resource, deployments) = self.deployments().await.map_err(|error| error.status)?;
        let deployment = deployments
            .iter()
            .find(|deployment| deployment.name == model_id)
            .ok_or(StatusCode::FORBIDDEN)?;
        let metadata = public_models().await;
        let (_, target) = target(&resource, deployment, &metadata).ok_or(StatusCode::FORBIDDEN)?;
        let token: Token = self
            .run(&["account", "get-access-token", "--scope", target.scope], true)
            .await
            .map_err(|error| error.status)?;
        if !token.subscription.eq_ignore_ascii_case(&self.binding.subscription_id)
            || !token.tenant.eq_ignore_ascii_case(&self.binding.tenant_id)
            || !token.token_type.eq_ignore_ascii_case("Bearer")
            || token.expires_on <= chrono::Utc::now().timestamp()
        {
            return Err(StatusCode::UNAUTHORIZED);
        }
        self.verify_user().await.map_err(|error| error.status)?;
        BoundCredential::azure_entra(
            target.url,
            target.protocol,
            &deployment.name,
            &token.access_token,
        )
    }
}

async fn public_models() -> std::collections::HashMap<String, model_types::Model> {
    use crate::provider::provider::from_models_dev_model;

    let snapshot = provider_model_cache::snapshot().await;
    let Some(provider) = snapshot.providers.get(PROVIDER) else {
        return Default::default();
    };
    provider
        .models
        .values()
        .map(|raw| {
            let mut model = from_models_dev_model(provider, raw);
            if model.api.adapter == "@ai-sdk/azure"
                && raw.provider.as_ref().and_then(|value| value.shape.as_deref())
                    == Some("completions")
            {
                model.api.adapter = "openai-compatible".into();
            }
            (model.id.to_ascii_lowercase(), model)
        })
        .collect()
}

struct Target {
    url: Url,
    protocol: ModelProtocol,
    adapter: &'static str,
    scope: &'static str,
}

impl Target {
    fn reference(&self) -> &'static str {
        match self.protocol {
            ModelProtocol::Chat => "https://learn.microsoft.com/azure/foundry/openai/latest",
            ModelProtocol::Responses => {
                "https://learn.microsoft.com/en-us/rest/api/microsoft-foundry/azureopenai/responses"
            }
            ModelProtocol::Messages => {
                "https://learn.microsoft.com/azure/foundry/foundry-models/how-to/use-foundry-models-claude"
            }
            ModelProtocol::Gemini => unreachable!("Azure Entra does not select a Gemini target"),
        }
    }
}

fn target<'a>(
    resource: &Resource,
    deployment: &Deployment,
    metadata: &'a std::collections::HashMap<String, model_types::Model>,
) -> Option<(&'a model_types::Model, Target)> {
    let deployment_model = &deployment.properties.model;
    let model_name = deployment_model.name.to_ascii_lowercase();
    let model_name = if model_name == "gpt-35-turbo" { "gpt-3.5-turbo" } else { &model_name };
    let model = deployment_model
        .version
        .as_deref()
        .and_then(|version| metadata.get(&format!("{model_name}-{version}")))
        .or_else(|| metadata.get(model_name))
        .or_else(|| metadata.get(&deployment.name.to_ascii_lowercase()))?;
    if !(model.capabilities.input.text && model.capabilities.output.text)
        || model.api.protocols.as_ref().is_some_and(Vec::is_empty)
    {
        return None;
    }
    let subdomain =
        resource.properties.custom_sub_domain_name.as_deref().filter(|name| dns_label(name))?;
    let (protocol, adapter, host, path, scope) = match (
        deployment_model.format.as_str(),
        model.api.adapter.as_str(),
        resource.kind.as_str(),
    ) {
        ("Anthropic", _, "AIServices") => (
            ModelProtocol::Messages,
            "anthropic",
            "services.ai.azure.com",
            "anthropic/v1/messages",
            FOUNDRY_SCOPE,
        ),
        (
            "OpenAI",
            "openai-responses" | "@ai-sdk/azure" | "@opencode/ai/providers/azure/responses",
            _,
        ) => (
            ModelProtocol::Responses,
            "openai-responses",
            "openai.azure.com",
            "openai/v1/responses",
            COGNITIVE_SCOPE,
        ),
        ("OpenAI", "openai" | "openai-compatible" | "@opencode/ai/providers/azure/chat", _) => (
            ModelProtocol::Chat,
            "openai-compatible",
            "openai.azure.com",
            "openai/v1/chat/completions",
            COGNITIVE_SCOPE,
        ),
        (_, "openai" | "openai-compatible" | "@opencode/ai/providers/azure/chat", "AIServices") => {
            (
                ModelProtocol::Chat,
                "openai-compatible",
                "services.ai.azure.com",
                "openai/v1/chat/completions",
                FOUNDRY_SCOPE,
            )
        }
        (_, "openai-responses" | "@opencode/ai/providers/azure/responses", "AIServices") => (
            ModelProtocol::Responses,
            "openai-responses",
            "services.ai.azure.com",
            "openai/v1/responses",
            FOUNDRY_SCOPE,
        ),
        _ => return None,
    };
    let url = Url::parse(&format!("https://{subdomain}.{host}/{path}")).ok()?;
    Some((model, Target { url, protocol, adapter, scope }))
}

fn allowed(owner: &ConnectionOwner<'_>) -> bool {
    owner.host == LOCAL_HOST_ID && *owner.tenant == vw_api_transport::TenantScope::default()
}

fn available(registry: &Registry) -> Vec<String> {
    if allowed(&registry.owner())
        && registry.context.browser_on_gateway_host
        && AzureCli::executable().is_ok()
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
        if !allowed(&registry.owner()) || !registry.context.browser_on_gateway_host {
            return Err(managed_access_error(StatusCode::FORBIDDEN));
        }
        let input: Input = serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        let tenant_id =
            uuid::Uuid::parse_str(&input.tenant_id).map_err(|_| invalid_input())?.to_string();
        let subscription_id =
            uuid::Uuid::parse_str(&input.subscription_id).map_err(|_| invalid_input())?.to_string();
        resource_parts(&input.resource_id, &subscription_id).ok_or_else(invalid_input)?;
        let mut cli = AzureCli {
            executable: AzureCli::executable()?,
            binding: AzureCliBinding {
                tenant_id,
                subscription_id,
                resource_id: input.resource_id.to_ascii_lowercase(),
                subdomain: String::new(),
                principal: String::new(),
            },
        };
        let account = cli.account().await?;
        cli.binding.principal = principal(&cli.binding.tenant_id, &account.user.name);
        let (resource, _) = cli.deployments().await?;
        cli.binding.subdomain = resource
            .properties
            .custom_sub_domain_name
            .ok_or_else(scope_denied)?
            .to_ascii_lowercase();
        cli.verify_user().await?;
        let connection = on_storage_thread(move || {
            registry.store.save_azure_cli(
                &registry.owner(),
                PROVIDER,
                METHOD_ID,
                cli.binding,
                select,
            )
        })
        .await?;
        Ok(ProviderConnectResult::Connected { connection })
    })
}

pub(super) fn authorize<'a>(
    owner: &ConnectionOwner<'_>,
    summary: &ProviderConnectionSummary,
    credential: &'a ConnectionCredential,
) -> Result<&'a AzureCliBinding, ApiError> {
    if summary.provider_id != PROVIDER || summary.method_id != METHOD_ID || !allowed(owner) {
        return Err(scope_denied());
    }
    let ConnectionCredential::AzureCli { binding } = credential else {
        return Err(unsupported());
    };
    Ok(binding)
}

// Match the Azure CLI login without persisting its account name.
fn principal(tenant_id: &str, user: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(tenant_id.as_bytes());
    hash.update([0]);
    hash.update(user.trim().to_ascii_lowercase().as_bytes());
    hex::encode(hash.finalize())
}

fn resource_parts<'a>(id: &'a str, subscription: &str) -> Option<(&'a str, &'a str)> {
    let split: Vec<_> = id.split('/').collect();
    let ["", subs, sub, groups, group, providers, namespace, accounts, name] = split.as_slice()
    else {
        return None;
    };
    (subs.eq_ignore_ascii_case("subscriptions")
        && sub.eq_ignore_ascii_case(subscription)
        && groups.eq_ignore_ascii_case("resourceGroups")
        && !group.is_empty()
        && group.len() <= 90
        && group.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._()-".contains(&byte))
        && providers.eq_ignore_ascii_case("providers")
        && namespace.eq_ignore_ascii_case("Microsoft.CognitiveServices")
        && accounts.eq_ignore_ascii_case("accounts")
        && dns_label(name))
    .then_some((*group, *name))
}

fn dns_label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 63
        && !value.starts_with('-')
        && !value.ends_with('-')
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn deployment_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

fn azure_error(status: StatusCode, message: &str) -> ApiError {
    ApiError { status, message: message.into() }
}

fn login_required() -> ApiError {
    azure_error(StatusCode::UNAUTHORIZED, "Azure CLI sign-in required on the gateway")
}

fn scope_denied() -> ApiError {
    azure_error(
        StatusCode::FORBIDDEN,
        "Azure CLI user lacks access to the selected tenant, subscription, or resource",
    )
}
