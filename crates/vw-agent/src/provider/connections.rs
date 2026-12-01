//! Gateway model connection registry. Provider adapters enter through this dispatcher.

pub(super) mod digitalocean_oauth;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod digitalocean_oauth_tests;
pub(super) mod azure_entra;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod azure_entra_tests;

#[cfg(unix)]
pub(super) mod copilot_device;

pub(super) mod bedrock_key;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod bedrock_key_tests;

#[cfg(unix)]
mod codex_device;

pub(super) mod alibaba_token;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod alibaba_token_tests;

pub(crate) mod chatgpt;
pub(crate) mod bedrock_profile;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod bedrock_profile_tests;
pub(super) mod alibaba_coding;
pub(crate) mod gitlab_oauth;
pub(crate) mod gitlab_pat;
pub(crate) mod relay;
pub(crate) mod kimi_code;
#[cfg(unix)]
pub(crate) mod kimi_native;
pub(super) mod poe_oauth;
pub(super) mod codex_browser;
pub(super) mod azure_key;
pub(super) mod manual_key;
pub(super) mod openrouter_key;
pub(super) mod minimax_token;
pub(super) mod opencode_console_key;
pub(super) mod opencode_go;
pub(super) mod kuae_coding;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod kuae_coding_tests;
pub(super) mod environment_key;
pub(super) mod scnet_token;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod scnet_token_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod alibaba_coding_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod opencode_go_tests;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod opencode_console_key_tests;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod opencode_console_oauth_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod minimax_token_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod kimi_code_tests;

#[cfg(all(test, unix))]
mod kimi_native_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod environment_key_tests;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod chatgpt_tests;
#[cfg(test)]
mod glm_coding_tests;
#[cfg(test)]
mod umans_coding_tests;
#[cfg(test)]
mod google_ai_plan_tests;
#[cfg(test)]
mod supergrok_device_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod volcengine_coding_tests;

pub(super) mod volcengine_coding;

pub(super) mod xiaomi_token;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod xiaomi_token_tests;

pub(super) mod tencent_coding;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod tencent_coding_tests;

pub(super) mod tencent_token;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod tencent_token_tests;

pub(super) mod vertex_adc;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod vertex_adc_tests;

pub(super) mod snowflake_oauth;
pub(super) mod snowflake_pat;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod snowflake_pat_tests;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod snowflake_oauth_tests;

pub(super) mod stepfun_plan;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod stepfun_plan_tests;

use axum::http::StatusCode;
use gateway_agent_apps::access::{self, Authorization};
use gateway_provider::{
    API_KEY_METHOD_ID, ConnectionAction, ConnectionContext, ConnectionCredential, ConnectionOwner,
    ConnectionReply, ConnectionStore, HostFuture,
};
use gateway_types::ApiError;
use model_types::{
    ProviderConnectRequest, ProviderConnectResult, ProviderConnectionFlow, ProviderConnectionKind,
    ProviderConnectionMethod, ProviderConnectionSummary,
};
use serde::Deserialize;
use vw_api_app_auth::{AuthCredentialState, AuthErrorCode, AuthService};
use vw_api_transport::{DEFAULT_USER_ID, LOCAL_HOST_ID};

use agent_app_services::auth_accounts::{AuthAccountScope, AuthAccountStore};
use agent_database::GlobalDatabase;

pub(super) const MANAGED_ACCOUNT_METHOD_ID: &str = "managed-account";

pub(super) const GLM_CODING_PLAN_PROVIDERS: [&str; 2] = ["zai-coding-plan", "zhipuai-coding-plan"];
pub(super) const RETIRED_UMANS_CODING_PLAN: &str = "umans-ai-coding-plan";

fn unavailable_coding_plan(provider: &str) -> Option<&'static str> {
    Some(match provider {
        RETIRED_UMANS_CODING_PLAN => "Umans AI Coding Plan subscriptions ended on August 1, 2026",
        provider if GLM_CODING_PLAN_PROVIDERS.contains(&provider) => {
            "GLM Coding Plan requires vendor approval for ShiJu"
        }
        _ => return None,
    })
}

const CODEX_DEVICE_METHOD_ID: &str = "codex-device-code";

pub(super) fn is_codex_device_method(method_id: &str) -> bool {
    cfg!(unix) && method_id == CODEX_DEVICE_METHOD_ID
}

const MANAGED_SERVICES: &[(&str, AuthService)] = &[
    #[cfg(target_os = "macos")]
    ("anthropic", AuthService::ClaudeOfficial),
    ("github-copilot", AuthService::GithubCopilot),
    ("kimi-for-coding", AuthService::KimiOauth),
    ("openai", AuthService::CodexOauth),
    ("xai", AuthService::XaiOauth),
];

type Connect = fn(
    Registry,
    ProviderConnectRequest,
    bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>>;
type Flow =
    fn(Registry, String, FlowOperation) -> HostFuture<Result<ProviderConnectionFlow, ApiError>>;

enum FlowOperation {
    Status,
    Cancel,
}

struct Method {
    id: &'static str,
    label: &'static str,
    kind: ProviderConnectionKind,
    trusted_login_hosts: &'static [&'static str],
    fields: &'static [(&'static str, &'static str, bool)],
    capabilities: &'static [&'static str],
    available: fn(&Registry) -> Vec<String>,
    connect: Connect,
    flow: Option<Flow>,
}

const METHODS: &[Method] = &[
    snowflake_oauth::METHOD,
    snowflake_pat::METHOD,
    Method {
        id: codex_browser::METHOD_ID,
        label: "Codex browser (legacy)",
        kind: ProviderConnectionKind::Browser,
        trusted_login_hosts: &["auth.openai.com"],
        fields: &[],
        capabilities: &[],
        available: codex_browser::available,
        connect: codex_browser::connect,
        flow: Some(codex_browser::flow),
    },
    #[cfg(unix)]
    Method {
        id: CODEX_DEVICE_METHOD_ID,
        label: "Codex device code (legacy)",
        kind: ProviderConnectionKind::DeviceCode,
        trusted_login_hosts: &["auth.openai.com"],
        fields: &[],
        capabilities: &[],
        available: codex_device::available,
        connect: codex_device::connect,
        flow: Some(codex_device::flow),
    },
    Method {
        id: API_KEY_METHOD_ID,
        label: "API key",
        kind: ProviderConnectionKind::ApiKey,
        trusted_login_hosts: &[],
        fields: &[("key", "API key", true)],
        capabilities: &[],
        available: |registry| registry.providers.clone(),
        connect: manual_key::connect,
        flow: None,
    },
    Method {
        id: environment_key::METHOD_ID,
        label: "Gateway environment API key",
        kind: ProviderConnectionKind::Local,
        trusted_login_hosts: &[],
        fields: &[],
        capabilities: &[],
        available: environment_key::available,
        connect: environment_key::connect,
        flow: None,
    },
    #[cfg(unix)]
    Method {
        id: copilot_device::METHOD_ID,
        label: "GitHub Copilot device login",
        kind: ProviderConnectionKind::DeviceCode,
        trusted_login_hosts: &["github.com"],
        fields: &[],
        capabilities: &[],
        available: copilot_device::available,
        connect: copilot_device::connect,
        flow: Some(copilot_device::public_flow),
    },
    #[cfg(unix)]
    Method {
        id: copilot_device::ENTERPRISE_METHOD_ID,
        label: "GitHub Copilot Enterprise device login",
        kind: ProviderConnectionKind::DeviceCode,
        trusted_login_hosts: &[],
        fields: &[("github_domain", "GitHub Enterprise hostname", false)],
        capabilities: &[],
        available: copilot_device::enterprise_available,
        connect: copilot_device::connect,
        flow: Some(copilot_device::enterprise_flow),
    },
    azure_entra::METHOD,
    vertex_adc::METHOD,
    gitlab_oauth::METHOD,
    gitlab_pat::METHOD,
    bedrock_profile::METHOD,
    poe_oauth::METHOD,
    digitalocean_oauth::METHOD,
    chatgpt::METHOD,
    kimi_code::METHOD,
    opencode_console_key::METHOD,
    #[cfg(unix)]
    kimi_native::METHOD,
    Method {
        id: MANAGED_ACCOUNT_METHOD_ID,
        label: "Existing managed account",
        kind: ProviderConnectionKind::Account,
        trusted_login_hosts: &[],
        fields: &[],
        capabilities: &[],
        available: |registry| {
            MANAGED_SERVICES
                .iter()
                .filter_map(|(provider, service)| {
                    registry.authorize_managed(*service).ok().map(|_| (*provider).to_owned())
                })
                .collect()
        },
        connect: connect_managed_account,
        flow: None,
    },
];

impl Method {
    fn resolve(id: &str) -> Result<&'static Self, ApiError> {
        if !valid_id(id) {
            return Err(ApiError::bad_request("invalid model connection method ID"));
        }
        let mut matches = METHODS.iter().filter(|method| method.id == id);
        let method = matches.next().ok_or_else(unsupported)?;
        if matches.next().is_some() {
            return Err(ApiError::internal("duplicate model connection method registration"));
        }
        Ok(method)
    }

    fn describe(&self, provider_id: String) -> ProviderConnectionMethod {
        ProviderConnectionMethod {
            provider_id,
            method_id: self.id.to_owned(),
            label: self.label.into(),
            kind: self.kind,
            trusted_login_hosts: self.trusted_login_hosts.iter().map(|host| (*host).to_owned()).collect(),
            required_fields: self
                .fields
                .iter()
                .map(|(id, label, secret)| model_types::ProviderConnectionField {
                    id: (*id).to_owned(),
                    label: (*label).to_owned(),
                    secret: *secret,
                    optional: self.id == snowflake_oauth::METHOD_ID && *id == "role",
                })
                .collect(),
            capabilities: self.capabilities.iter().map(|capability| (*capability).to_owned()).collect(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountInput {
    account_id: String,
}

pub(super) struct Registry {
    context: ConnectionContext,
    database: GlobalDatabase,
    store: ConnectionStore,
    providers: Vec<String>,
}

/// Revalidate an already selected account in the same registry used to select it.
pub(super) fn authorize_catalog_account(
    tenant: vw_api_transport::TenantScope,
    directory: String,
    connection_id: &str,
) -> Result<(), ApiError> {
    let paths = agent_paths::paths();
    let database = GlobalDatabase::for_home(&paths.home).map_err(|_| unavailable())?;
    let store = ConnectionStore::new(
        database.clone(),
        &config_runtime_paths::home_config_dir(&paths.home),
    )?;
    let context =
        ConnectionContext {
            tenant,
            directory,
            headers: Default::default(),
            database: None,
            browser_on_gateway_host: false,
        };
    let registry = Registry { context, database, store, providers: Vec::new() };
    let (summary, credential) = registry.resolve_connection(&registry.owner(), connection_id)?;
    if !summary.selected {
        return Err(ApiError::not_found("selected model connection not found"));
    }
    registry.authorize_connection(&summary, &credential, true)
}

#[cfg(unix)]
pub(super) fn copilot_catalog_account(
    selection: gateway_provider::SelectedConnection,
    tenant: vw_api_transport::TenantScope,
    directory: String,
) -> Result<copilot_device::Account, ApiError> {
    let paths = agent_paths::paths();
    let database = GlobalDatabase::for_home(&paths.home).map_err(|_| unavailable())?;
    let store = ConnectionStore::new(
        database.clone(),
        &config_runtime_paths::home_config_dir(&paths.home),
    )?;
    let context =
        ConnectionContext {
            tenant,
            directory,
            headers: Default::default(),
            database: None,
            browser_on_gateway_host: false,
        };
    let registry = Registry { context, database, store, providers: Vec::new() };
    copilot_device::selected_account(&registry, &selection)
}

fn set_project_directory(context: &mut ConnectionContext) {
    let directory = agent_project::instance::directory();
    if !directory.is_empty() {
        context.directory = directory;
    }
}

#[cfg(unix)]
async fn open_runtime_registry(mut context: ConnectionContext) -> Result<Registry, ApiError> {
    set_project_directory(&mut context);
    open_registry(context, Vec::new()).await
}

async fn open_registry(
    context: ConnectionContext,
    providers: Vec<String>,
) -> Result<Registry, ApiError> {
    on_storage_thread(move || {
        let paths = agent_paths::paths();
        let database = match &context.database {
            Some(database) => database.clone(),
            None => GlobalDatabase::for_home(&paths.home).map_err(|_| unavailable())?,
        };
        let store = ConnectionStore::new(
            database.clone(),
            &config_runtime_paths::home_config_dir(&paths.home),
        )?;
        Ok(Registry { context, database, store, providers })
    })
    .await
}

pub(crate) async fn dispatch(
    mut context: ConnectionContext,
    action: ConnectionAction,
) -> Result<ConnectionReply, ApiError> {
    set_project_directory(&mut context);
    let providers = if matches!(&action, ConnectionAction::Methods) {
        manual_key::providers(&context.tenant, &context.directory).await?
    } else {
        Vec::new()
    };
    let registry = open_registry(context, providers).await?;

    match action {
        ConnectionAction::Connect { request, select } => {
            validate_provider(&request.provider_id)?;
            if let Some(reason) = unavailable_coding_plan(&request.provider_id) {
                return Err(ApiError::not_implemented(reason));
            }
            if request.provider_id == "xai" && request.method_id == "supergrok-device" {
                return Err(ApiError::not_implemented(
                    "SuperGrok device login requires an xAI-authorized ShiJu client",
                ));
            }
            if request.provider_id == "google-ai-plan" && request.method_id == "google-ai-plan" {
                return Err(ApiError::not_implemented(
                    "Google AI plan login requires Google approval for ShiJu's OAuth client and personal quota access",
                ));
            }
            if request.provider_id == "opencode" && request.method_id == "opencode-console-oauth" {
                return Err(ApiError::not_implemented(
                    "OpenCode Console device login is unavailable in ShiJu. Use a workspace API key.",
                ));
            }
            let method = Method::resolve(&request.method_id)?;
            (method.connect)(registry, request, select).await.map(ConnectionReply::Connect)
        }
        ConnectionAction::FlowStatus { method_id, flow_id } => {
            flow(registry, &method_id, flow_id, FlowOperation::Status).await
        }
        ConnectionAction::CancelFlow { method_id, flow_id } => {
            flow(registry, &method_id, flow_id, FlowOperation::Cancel).await
        }
        ConnectionAction::Disconnect(id) => {
            let (registry, id, method) = on_storage_thread(move || {
                let (summary, _) = registry.resolve_connection(&registry.owner(), &id)?;
                Ok((registry, id, summary.method_id))
            }).await?;
            match method.as_str() {
                chatgpt::METHOD_ID => chatgpt::disconnect(registry, id).await,
                digitalocean_oauth::METHOD_ID => digitalocean_oauth::disconnect(registry, id).await,
                #[cfg(unix)]
                kimi_native::METHOD_ID => kimi_native::disconnect(registry, id).await,
                _ => {
                    on_storage_thread(move || registry.apply(ConnectionAction::Disconnect(id))).await
                }
            }
        }
        ConnectionAction::Select(id) => {
            let (registry, id, account, vertex, method) = on_storage_thread(move || {
                let (summary, credential) = registry.resolve_connection(&registry.owner(), &id)?;
                let vertex = if summary.method_id == vertex_adc::METHOD_ID {
                    Some(vertex_adc::authorize(&registry.owner(), &summary, &credential)?)
                } else {
                    None
                };
                let account = if summary.method_id == bedrock_profile::METHOD_ID {
                    Some(bedrock_profile::selection_account(&registry, &summary, &credential)?)
                } else {
                    None
                };
                Ok((registry, id, account, vertex, summary.method_id))
            })
            .await?;
            #[cfg(unix)]
            if method == kimi_native::METHOD_ID {
                return kimi_native::select(registry, id).await;
            }
            #[cfg(not(unix))]
            let _ = method;
            if let Some(vertex) = vertex {
                vertex.verify().await?;
            }
            if let Some(account) = account {
                account.verify_identity().await?;
            }
            on_storage_thread(move || registry.apply(ConnectionAction::Select(id))).await
        }
        action => on_storage_thread(move || registry.apply(action)).await,
    }
}

pub(super) async fn on_storage_thread<T: Send + 'static>(
    action: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let local = chatgpt::local();
    tokio::task::spawn_blocking(move || chatgpt::with_local_sync(local, action))
        .await.map_err(|_| unavailable())?
}

async fn flow(
    registry: Registry,
    method_id: &str,
    flow_id: String,
    operation: FlowOperation,
) -> Result<ConnectionReply, ApiError> {
    let method = Method::resolve(method_id)?;
    validate_reference(&flow_id)?;
    let handler = method.flow.ok_or_else(unsupported)?;
    handler(registry, flow_id, operation).await.map(ConnectionReply::Flow)
}

fn connect_managed_account(
    registry: Registry,
    request: ProviderConnectRequest,
    _select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(on_storage_thread(move || {
        let input: AccountInput =
            serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        let service = managed_service(&request.provider_id)?;
        let authorization = registry.authorize_managed(service)?;
        registry.check_managed_account(&authorization, service, &input.account_id)?;
        let connection = registry.store.save_managed(
            &registry.owner(),
            &request.provider_id,
            &request.method_id,
            authorization.principal,
            input.account_id,
        )?;
        Ok(ProviderConnectResult::Connected { connection })
    }))
}

impl Registry {
    fn owner(&self) -> ConnectionOwner<'_> {
        ConnectionOwner {
            tenant: &self.context.tenant,
            host: LOCAL_HOST_ID,
            directory: &self.context.directory,
        }
    }

    fn apply(&self, action: ConnectionAction) -> Result<ConnectionReply, ApiError> {
        let owner = self.owner();
        match action {
            ConnectionAction::Methods => Ok(ConnectionReply::Methods(self.methods())),
            ConnectionAction::List => Ok(ConnectionReply::List(self.list(&owner)?)),
            ConnectionAction::Select(id) => {
                let (summary, credential) = self.resolve_connection(&owner, &id)?;
                self.authorize_connection(&summary, &credential, true)?;
                let mut selected = self.store.select(&owner, &id)?;
                if selected.method_id == chatgpt::METHOD_ID {
                    selected.inference_available = Some(true);
                }
                Ok(ConnectionReply::Selected(selected))
            }
            ConnectionAction::Disconnect(id) => {
                let (summary, credential) = self.resolve_connection(&owner, &id)?;
                self.authorize_connection(&summary, &credential, false)?;
                self.store.disconnect(&owner, &id).map(ConnectionReply::Removed)
            }
            ConnectionAction::RemoveApiKey(provider_id) => {
                validate_provider(&provider_id)?;
                self.store
                    .remove_api_key(&owner, &provider_id, API_KEY_METHOD_ID)
                    .map(ConnectionReply::Removed)
            }
            _ => Err(ApiError::internal("invalid model connection storage operation")),
        }
    }

    fn methods(&self) -> Vec<ProviderConnectionMethod> {
        METHODS
            .iter()
            .flat_map(|method| {
                (method.available)(self).into_iter().map(|provider| {
                    let description = method.describe(provider);
                    if method.id == snowflake_oauth::METHOD_ID {
                        return ProviderConnectionMethod {
                            trusted_login_hosts: snowflake_oauth::trusted_hosts(),
                            ..description
                        };
                    }
                    if method.id == gitlab_oauth::METHOD_ID {
                        return ProviderConnectionMethod {
                            trusted_login_hosts: gitlab_oauth::trusted_hosts(),
                            ..description
                        };
                    }
                    #[cfg(unix)]
                    if method.id == copilot_device::ENTERPRISE_METHOD_ID {
                        return ProviderConnectionMethod {
                            trusted_login_hosts: copilot_device::enterprise_hosts(self),
                            ..description
                        };
                    }
                    description
                })
            })
            .filter(|method| unavailable_coding_plan(&method.provider_id).is_none())
            .collect()
    }

    fn list(
        &self,
        owner: &ConnectionOwner<'_>,
    ) -> Result<Vec<ProviderConnectionSummary>, ApiError> {
        let mut visible = Vec::new();
        for (mut connection, credential) in self.store.list_with_credentials(owner)? {
            if unavailable_coding_plan(&connection.provider_id).is_some() {
                connection.inference_available = Some(false);
                visible.push(connection);
                continue;
            }
            #[cfg(unix)]
            if connection.method_id == kimi_native::METHOD_ID {
                kimi_native::describe(&mut connection);
            }
            let authorized = if connection.method_id == chatgpt::METHOD_ID {
                chatgpt::describe(self, &mut connection, &credential)
            } else {
                self.authorize_connection(
                    &connection,
                    &credential,
                    connection.method_id != poe_oauth::METHOD_ID,
                )
            };
            match authorized {
                Ok(()) => visible.push(connection),
                Err(error)
                    if matches!(
                        error.status,
                        StatusCode::NOT_FOUND
                            | StatusCode::FORBIDDEN
                            | StatusCode::UNAUTHORIZED
                            | StatusCode::CONFLICT
                    ) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(visible)
    }

    fn resolve_connection(
        &self,
        owner: &ConnectionOwner<'_>,
        id: &str,
    ) -> Result<(ProviderConnectionSummary, ConnectionCredential), ApiError> {
        validate_reference(id)?;
        self.store.connection(owner, id)
    }

    fn authorize_connection(
        &self,
        summary: &ProviderConnectionSummary,
        credential: &ConnectionCredential,
        require_ready: bool,
    ) -> Result<(), ApiError> {
        if require_ready && let Some(reason) = unavailable_coding_plan(&summary.provider_id) {
            return Err(ApiError::not_implemented(reason));
        }
        #[cfg(unix)]
        if summary.method_id == kimi_native::METHOD_ID {
            return kimi_native::check(self, summary, credential, require_ready);
        }
        if summary.method_id == vertex_adc::METHOD_ID {
            if require_ready {
                return vertex_adc::authorize(&self.owner(), summary, credential).map(drop);
            }
            return Ok(());
        }
        if summary.method_id == azure_entra::METHOD_ID {
            return azure_entra::authorize(&self.owner(), summary, credential).map(drop);
        }
        if summary.method_id == chatgpt::METHOD_ID {
            return chatgpt::authorize(self, summary, credential, require_ready);
        }
        if summary.method_id == bedrock_profile::METHOD_ID {
            return bedrock_profile::authorize(&self.owner(), summary, credential, require_ready);
        }
        if summary.method_id == gitlab_oauth::METHOD_ID && require_ready {
            return gitlab_oauth::check(self, summary, credential);
        }
        if summary.method_id == poe_oauth::METHOD_ID && require_ready {
            return poe_oauth::check(credential);
        }
        if matches!(credential, ConnectionCredential::Environment) && require_ready {
            environment_key::authorize(&self.owner(), &summary.provider_id)?;
        }
        if require_ready
            && let Some(endpoint) = stepfun_plan::target(&summary.provider_id)
            && let ConnectionCredential::ApiKey { target, .. } = credential
            && !stepfun_plan::matches_target(&endpoint, target.as_ref())
        {
            return Err(ApiError::conflict("StepFun Step Plan connection must be reconnected"));
        }
        if let ConnectionCredential::Managed { principal, account_id } = credential {
            let service = managed_service(&summary.provider_id)?;
            let authorization = self.authorize_managed(service)?;
            if authorization.principal != *principal {
                return Err(ApiError::not_found("model connection not found"));
            }
            if require_ready {
                #[cfg(unix)]
                if copilot_device::is_method(&summary.method_id) {
                    copilot_device::check_authority(self, &authorization, &summary.method_id, account_id)?;
                }
                self.check_managed_account(&authorization, service, account_id)?;
            }
        }
        Ok(())
    }

    fn authorize_managed(&self, service: AuthService) -> Result<Authorization, ApiError> {
        let policy = std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(std::path::PathBuf::from);
        let mut authorization = access::authorize_auth_account_read(
            policy.as_deref(),
            &self.context.headers,
            &self.context.tenant,
            LOCAL_HOST_ID,
            service,
            false,
        )
        .map_err(managed_access_error)?;
        let writer = access::authorize_auth_binding(
            policy.as_deref(),
            &self.context.headers,
            &self.context.tenant,
            LOCAL_HOST_ID,
            service,
        )
        .map_err(managed_access_error)?;
        if authorization.principal != writer.principal
            || authorization.host.id != LOCAL_HOST_ID
            || authorization.host.id != writer.host.id
        {
            return Err(managed_access_error(StatusCode::FORBIDDEN));
        }
        authorization.principal = self.managed_principal(authorization.principal);
        Ok(authorization)
    }

    fn managed_principal(&self, principal: String) -> String {
        let user = self.context.tenant.user_id().as_ref();
        // Agent Apps' original desktop credential owner had no scoped user ID.
        // Only the default gateway user can adopt those existing records.
        if user == DEFAULT_USER_ID { principal } else { format!("gateway-user:{user}") }
    }

    fn check_managed_account(
        &self,
        authorization: &Authorization,
        service: AuthService,
        account_id: &str,
    ) -> Result<(), ApiError> {
        validate_reference(account_id)?;
        let root = authorization.host.credential_root.as_deref().ok_or_else(unavailable)?;
        let accounts =
            AuthAccountStore::new(self.database.clone(), root).map_err(|_| unavailable())?;
        let scope = AuthAccountScope {
            tenant: &self.context.tenant,
            host: &authorization.host.id,
            principal: &authorization.principal,
            service,
        };
        let account = accounts
            .read_managed_accounts(scope, &authorization.host.home)
            .map_err(managed_account_error)?
            .into_iter()
            .find(|account| account.account_id == account_id)
            .ok_or_else(|| ApiError::not_found("managed account not found"))?;
        if account.credential_state != AuthCredentialState::Ready {
            return Err(ApiError::conflict("managed account requires authorization"));
        }
        Ok(())
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.')
        })
}

fn validate_provider(id: &str) -> Result<(), ApiError> {
    if valid_id(id) { Ok(()) } else { Err(ApiError::bad_request("invalid model provider ID")) }
}

fn validate_reference(id: &str) -> Result<(), ApiError> {
    if id.is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
        return Err(ApiError::bad_request("invalid model connection reference"));
    }
    Ok(())
}

fn managed_service(provider_id: &str) -> Result<AuthService, ApiError> {
    MANAGED_SERVICES
        .iter()
        .find_map(|(id, service)| (*id == provider_id).then_some(*service))
        .ok_or_else(unsupported)
}

fn managed_access_error(status: StatusCode) -> ApiError {
    ApiError { status, message: "managed model account access denied".into() }
}

fn managed_account_error(error: AuthErrorCode) -> ApiError {
    match error {
        AuthErrorCode::NotFound => ApiError::not_found("managed account not found"),
        AuthErrorCode::ReauthRequired => {
            ApiError::conflict("managed account requires authorization")
        }
        AuthErrorCode::Unsupported => unsupported(),
        _ => unavailable(),
    }
}

fn invalid_input() -> ApiError {
    ApiError::bad_request("invalid model connection input")
}

fn unsupported() -> ApiError {
    ApiError::not_implemented("unsupported model connection method")
}

fn unavailable() -> ApiError {
    ApiError::internal("model connection storage unavailable")
}

#[cfg(any(test, feature = "model-connection-test-support"))]
#[path = "connections/manual_key_tests.rs"]
mod manual_key_tests;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod vertex_express_key_tests;
pub(super) mod vertex_express_key;
#[cfg(any(test, feature = "model-connection-test-support"))]
mod azure_key_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod openrouter_key_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod codex_browser_tests;

#[cfg(all(any(test, feature = "model-connection-test-support"), unix))]
#[path = "connections/copilot_device_tests.rs"]
mod copilot_device_tests;

#[cfg(all(any(test, feature = "model-connection-test-support"), unix))]
mod codex_device_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod gitlab_oauth_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod gitlab_pat_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
mod poe_oauth_tests;

#[cfg(any(test, feature = "model-connection-test-support"))]
#[doc(hidden)]
pub mod end_to_end_tests;
