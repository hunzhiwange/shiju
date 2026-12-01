//! GitLab Duo account grants and project-scoped workflow discovery.
//!
//! Set `SHIJU_GITLAB_OAUTH_CLIENTS` on the gateway to a JSON object mapping each
//! instance URL to its own non-confidential OAuth application ID. Register
//! `http://127.0.0.1:8174/oauth/gitlab/callback` exactly and enable the `api` scope.

use super::{
    ApiError, ConnectionCredential, FlowOperation, HostFuture, Method, Registry, StatusCode,
    invalid_input, on_storage_thread, unavailable, unsupported,
};
use crate::provider::model_catalog::{AuthorizedModels, ConnectionModel};
use app_auth_core::browser_callback::LoopbackCallback;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use model_transport::upstream;
use model_types::{
    ApiInfo, ProviderConnectRequest, ProviderConnectResult, ProviderConnectionChallenge,
    ProviderConnectionFlow, ProviderConnectionKind, ProviderConnectionSummary,
};
use reqwest::{Client, Method as HttpMethod, RequestBuilder, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, LazyLock, Mutex, Weak},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use vw_api_app_auth::AuthErrorCode;
use vw_api_transport::TenantScope;

use super::gitlab_pat;

mod workflow;
pub(crate) use workflow::relay;

pub(crate) const METHOD_ID: &str = "gitlab-duo-oauth";

pub(crate) const PROVIDER: &str = "gitlab";
const CALLBACK_PATH: &str = "/oauth/gitlab/callback";
const CALLBACK_PORT: u16 = 8174;
const LIFETIME: Duration = Duration::from_secs(600);
const RETENTION: Duration = Duration::from_secs(300);
const WORKFLOW_PATH: &str = "api/v4/ai/duo_workflows/ws";
const MODEL_PREFIX: &str = "duo-workflow-";

pub(crate) fn is_duo_method(method: &str) -> bool {
    matches!(method, METHOD_ID | gitlab_pat::METHOD_ID)
}

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "GitLab Duo browser login",
    kind: ProviderConnectionKind::Browser,
    trusted_login_hosts: &[],
    fields: &[("instance_url", "GitLab instance URL", false)],
    capabilities: &[],
    available: |registry| {
        if registry.context.browser_on_gateway_host && !registrations().is_empty() {
            vec![PROVIDER.into()]
        } else {
            Vec::new()
        }
    },
    connect,
    flow: Some(flow),
};

#[derive(Clone)]
struct Registration {
    instance: Url,
    client_id: String,
}

impl Registration {
    fn url(&self, path: &str) -> Url {
        instance_endpoint(&self.instance, path)
    }

    fn callback_port(&self) -> u16 {
        #[cfg(any(test, feature = "model-connection-test-support"))]
        if self.instance.scheme() == "http" {
            return 0;
        }
        CALLBACK_PORT
    }
}

pub(super) fn instance_endpoint(instance: &Url, path: &str) -> Url {
    let mut url = instance.clone();
    url.path_segments_mut().expect("validated GitLab URL").pop_if_empty().extend(path.split('/'));
    url
}

pub(super) fn instance(value: &str) -> Option<Url> {
    let mut url = Url::parse(value).ok()?;
    #[cfg(any(test, feature = "model-connection-test-support"))]
    let fixture = url.scheme() == "http" && url.host_str() == Some("127.0.0.1");
    #[cfg(not(any(test, feature = "model-connection-test-support")))]
    let fixture = false;
    if !(url.scheme() == "https" || fixture)
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let path = url.path().trim_end_matches('/').to_owned() + "/";
    url.set_path(&path);
    Some(url)
}

fn registrations() -> BTreeMap<String, Registration> {
    // The gateway operator registers a public client independently with each issuer.
    // No consumer-supplied issuer or foreign application's client ID is trusted.
    let registrations = std::env::var("SHIJU_GITLAB_OAUTH_CLIENTS")
        .ok()
        .and_then(|value| serde_json::from_str::<BTreeMap<String, String>>(&value).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(url, client_id)| {
            let instance = instance(&url)?;
            let client_id = client_id.trim();
            if client_id.is_empty()
                || client_id.len() > 512
                || !client_id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
            {
                return None;
            }
            Some((instance.to_string(), Registration { instance, client_id: client_id.into() }))
        })
        .collect::<BTreeMap<_, _>>();
    #[cfg(any(test, feature = "model-connection-test-support"))]
    let registrations = {
        let mut registrations = registrations;
        if let Ok(fixtures) = FIXTURES.lock() {
            registrations.extend(fixtures.clone());
        }
        registrations
    };
    registrations
}

#[cfg(any(test, feature = "model-connection-test-support"))]
pub(super) fn register_fixture(url: &str, client_id: &str) {
    let instance = instance(url).unwrap();
    FIXTURES
        .lock()
        .unwrap()
        .insert(instance.to_string(), Registration { instance, client_id: client_id.into() });
}

#[cfg(any(test, feature = "model-connection-test-support"))]
static FIXTURES: LazyLock<Mutex<BTreeMap<String, Registration>>> = LazyLock::new(Mutex::default);

pub(super) fn trusted_hosts() -> Vec<String> {
    registrations()
        .into_values()
        .filter_map(|registration| {
            let url = registration.instance;
            let host = url.host_str()?;
            Some(match url.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_owned(),
            })
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn registration(url: &str) -> Result<Registration, ApiError> {
    let url = instance(url).ok_or_else(invalid_input)?;
    registrations().remove(url.as_str()).ok_or_else(|| ApiError {
        status: StatusCode::FORBIDDEN,
        message: "GitLab instance has no gateway OAuth registration".into(),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    instance_url: String,
}

struct Attempt {
    tenant: TenantScope,
    directory: String,
    status: tokio::sync::Mutex<Result<ProviderConnectionFlow, ApiError>>,
    cancel: CancellationToken,
}

static ATTEMPTS: LazyLock<Mutex<HashMap<String, Arc<Attempt>>>> = LazyLock::new(Mutex::default);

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
        let registration = registration(&input.instance_url)?;
        if !registry.context.browser_on_gateway_host {
            return Err(ApiError::conflict(
                "GitLab browser login requires direct access to the local gateway",
            ));
        }
        let deadline = Instant::now() + LIFETIME;
        let port = registration.callback_port();
        let (callback, challenge) = on_storage_thread(move || {
            LoopbackCallback::bind(port, CALLBACK_PATH, "gitlab-oauth-callback", deadline).map_err(
                |error| match error {
                    AuthErrorCode::Conflict => {
                        ApiError::conflict("GitLab OAuth callback port is already in use")
                    }
                    _ => unavailable(),
                },
            )
        })
        .await?;
        let redirect = format!("http://127.0.0.1:{}{CALLBACK_PATH}", challenge.port);
        let mut verification = registration.url("oauth/authorize");
        verification.query_pairs_mut().extend_pairs([
            ("client_id", registration.client_id.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", "api"),
            ("state", &challenge.state),
            ("code_challenge", &challenge.challenge),
            ("code_challenge_method", "S256"),
        ]);
        let flow_id = Uuid::new_v4().to_string();
        let pending = ProviderConnectionFlow::Pending {
            flow_id: flow_id.clone(),
            expires_at_ms: now_ms().saturating_add(LIFETIME.as_millis() as u64),
            retry_after_seconds: 1,
        };
        let attempt = Arc::new(Attempt {
            tenant: registry.context.tenant.clone(),
            directory: registry.context.directory.clone(),
            status: tokio::sync::Mutex::new(Ok(pending.clone())),
            cancel: CancellationToken::new(),
        });
        ATTEMPTS.lock().map_err(|_| unavailable())?.insert(flow_id.clone(), attempt.clone());
        tokio::spawn(async move {
            let grant = tokio::select! {
                biased;
                () = attempt.cancel.cancelled() => None,
                () = tokio::time::sleep_until(deadline.into()) => None,
                grant = authorize(callback, &registration, &redirect) => Some(grant),
            };
            let mut status = attempt.status.lock().await;
            if matches!(*status, Ok(ProviderConnectionFlow::Pending { .. })) {
                *status = match grant {
                    Some(Ok(Some((subject, grant)))) => {
                        on_storage_thread(move || {
                            registry
                                .store
                                .save_gitlab_oauth(
                                    &registry.owner(),
                                    registration.instance.to_string(),
                                    subject,
                                    &serde_json::to_string(&grant).map_err(|_| unavailable())?,
                                    select,
                                )
                                .map(|connection| ProviderConnectionFlow::Connected { connection })
                        })
                        .await
                    }
                    Some(Ok(None)) => Ok(ProviderConnectionFlow::Denied),
                    Some(Err(error)) => Err(error),
                    None => Ok(ProviderConnectionFlow::Expired),
                };
            }
            drop(status);
            tokio::time::sleep(RETENTION).await;
            if let Ok(mut attempts) = ATTEMPTS.lock() {
                attempts.remove(&flow_id);
            }
        });
        Ok(ProviderConnectResult::Pending {
            flow: pending,
            challenge: Some(ProviderConnectionChallenge {
                verification_url: verification.to_string(),
                user_code: None,
            }),
        })
    })
}

fn flow(
    registry: Registry,
    id: String,
    operation: FlowOperation,
) -> HostFuture<Result<ProviderConnectionFlow, ApiError>> {
    Box::pin(async move {
        let attempt = ATTEMPTS
            .lock()
            .map_err(|_| unavailable())?
            .get(&id)
            .filter(|attempt| {
                attempt.tenant == registry.context.tenant
                    && attempt.directory == registry.context.directory
            })
            .cloned()
            .ok_or_else(|| ApiError::not_found("model connection flow not found"))?;
        let mut status = attempt.status.lock().await;
        if matches!(operation, FlowOperation::Cancel)
            && matches!(*status, Ok(ProviderConnectionFlow::Pending { .. }))
        {
            *status = Ok(ProviderConnectionFlow::Cancelled);
            attempt.cancel.cancel();
        }
        status
            .as_ref()
            .cloned()
            .map_err(|error| ApiError { status: error.status, message: error.message.clone() })
    })
}

async fn authorize(
    callback: LoopbackCallback,
    issuer: &Registration,
    redirect: &str,
) -> Result<Option<(u64, Grant)>, ApiError> {
    let code = loop {
        match callback.take().map_err(|_| unavailable())? {
            Some(Ok(code)) => break code,
            Some(Err(AuthErrorCode::AuthorizationDenied)) => return Ok(None),
            Some(Err(_)) => return Err(upstream_failure()),
            None => tokio::time::sleep(Duration::from_millis(150)).await,
        }
    };
    let client = client()?;
    let grant = exchange(
        &client,
        issuer,
        redirect,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code.code),
            ("code_verifier", &code.verifier),
        ],
    )
    .await?;
    #[derive(Deserialize)]
    struct User {
        id: u64,
    }
    let user: User = send(client.get(issuer.url("api/v4/user")).bearer_auth(&grant.access)).await?;
    if user.id == 0 {
        return Err(upstream_failure());
    }
    Ok(Some((user.id, grant)))
}

#[derive(Deserialize)]
struct IssuedGrant {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
}

#[derive(Deserialize, Serialize)]
struct Grant {
    access: String,
    refresh: String,
    expires_at: u64,
    client_id: String,
    redirect: String,
}

async fn exchange(
    client: &Client,
    issuer: &Registration,
    redirect: &str,
    fields: &[(&str, &str)],
) -> Result<Grant, ApiError> {
    let form = {
        let mut form = url::form_urlencoded::Serializer::new(String::new());
        form.append_pair("client_id", &issuer.client_id)
            .append_pair("redirect_uri", redirect)
            .extend_pairs(fields.iter().copied());
        form.finish()
    };
    let result: IssuedGrant = send(
        client
            .post(issuer.url("oauth/token"))
            .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form),
    )
    .await?;
    if result.expires_in == 0
        || [result.access_token.as_str(), result.refresh_token.as_str()].into_iter().any(|token| {
            token.is_empty() || token.len() > 8192 || token.bytes().any(|b| !b.is_ascii_graphic())
        })
    {
        return Err(upstream_failure());
    }
    Ok(Grant {
        access: result.access_token,
        refresh: result.refresh_token,
        expires_at: now_ms().saturating_add(result.expires_in.saturating_mul(1000)),
        client_id: issuer.client_id.clone(),
        redirect: redirect.to_owned(),
    })
}

fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis().max(0) as u64
}

pub(super) fn client() -> Result<Client, ApiError> {
    upstream::upstream_http_client_builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| unavailable())
}

pub(super) async fn send<T: DeserializeOwned>(builder: RequestBuilder) -> Result<T, ApiError> {
    let (client, request) = builder.build_split();
    let request = request.map_err(|_| upstream_failure())?;
    let target = request.url().clone();
    let response = upstream::execute(&client, &target, request, &CancellationToken::new())
        .await
        .map_err(|_| upstream_failure())?;
    let status = response.status();
    if !status.is_success() {
        return Err(ApiError {
            status: match status {
                StatusCode::UNAUTHORIZED
                | StatusCode::FORBIDDEN
                | StatusCode::NOT_FOUND
                | StatusCode::TOO_MANY_REQUESTS => status,
                _ => StatusCode::BAD_GATEWAY,
            },
            message: "GitLab rejected the request".into(),
        });
    }
    let mut response = response;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| upstream_failure())? {
        if body.len() + chunk.len() > 2 * 1024 * 1024 {
            return Err(upstream_failure());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| upstream_failure())
}

fn upstream_failure() -> ApiError {
    ApiError { status: StatusCode::BAD_GATEWAY, message: "GitLab Duo request failed".into() }
}

pub(super) fn check(
    registry: &Registry,
    summary: &ProviderConnectionSummary,
    credential: &ConnectionCredential,
) -> Result<(), ApiError> {
    load_grant(registry, summary, credential).map(drop)
}

fn load_grant(
    registry: &Registry,
    summary: &ProviderConnectionSummary,
    credential: &ConnectionCredential,
) -> Result<(Registration, Grant, String), ApiError> {
    let ConnectionCredential::GitLabOAuth { instance, encrypted, .. } = credential else {
        return Err(unsupported());
    };
    if summary.provider_id != PROVIDER || summary.method_id != METHOD_ID {
        return Err(unsupported());
    }
    let issuer = registration(instance)?;
    let grant: Grant = serde_json::from_str(&registry.store.open_api_key(encrypted)?)
        .map_err(|_| unavailable())?;
    if grant.client_id != issuer.client_id {
        return Err(ApiError::conflict(
            "GitLab OAuth registration changed. Connect the account again.",
        ));
    }
    Ok((issuer, grant, encrypted.clone()))
}

fn open_registry(tenant: &TenantScope, directory: &str) -> Result<Registry, ApiError> {
    let home = &agent_paths::paths().home;
    let database = super::GlobalDatabase::for_home(home).map_err(|_| unavailable())?;
    let root = config_runtime_paths::home_config_dir(home);
    let store = super::ConnectionStore::new(database.clone(), &root)?;
    let context = super::ConnectionContext {
        tenant: tenant.clone(),
        directory: directory.into(),
        ..Default::default()
    };
    Ok(Registry { context, database, store, providers: Vec::new() })
}

fn current_selection(
    registry: &Registry,
    id: &str,
) -> Result<gateway_provider::SelectedConnection, ApiError> {
    registry
        .store
        .catalog_connections(&registry.owner())?
        .remove(PROVIDER)
        .flatten()
        .filter(|selected| selected.summary.connection_id == id)
        .ok_or_else(|| ApiError::conflict("GitLab model connection changed"))
}

pub(crate) struct Account {
    registry: Arc<Registry>,
    connection: String,
    selection_revision: String,
    instance: Url,
    is_pat: bool,
    project_path: String,
    pub(crate) revision: String,
}

impl Account {
    pub(crate) fn selected(
        tenant: &TenantScope,
        directory: &str,
        id: &str,
    ) -> Result<Self, ApiError> {
        let registry = open_registry(tenant, directory)?;
        Self::from_registry(registry, id)
    }

    fn from_registry(registry: Registry, id: &str) -> Result<Self, ApiError> {
        let selected = current_selection(&registry, id)?;
        let pat = selected.summary.method_id == gitlab_pat::METHOD_ID;
        let instance = if pat {
            gitlab_pat::binding(&selected.summary, &selected.credential)?.0
        } else {
            load_grant(&registry, &selected.summary, &selected.credential)?.0.instance
        };
        let path = project_path(&registry.context.directory, &instance).ok_or_else(|| {
            ApiError::not_found("Project origin does not match the GitLab account instance")
        })?;
        let revision = URL_SAFE_NO_PAD.encode(Sha256::digest(
            serde_json::to_vec(&(&selected.revision, instance.as_str(), &path))
                .map_err(|_| unavailable())?,
        ));
        Ok(Self {
            registry: Arc::new(registry),
            connection: id.into(),
            selection_revision: selected.revision,
            instance,
            is_pat: pat,
            project_path: path,
            revision,
        })
    }

    pub(crate) fn endpoint(&self) -> String {
        self.url(WORKFLOW_PATH).to_string()
    }

    fn url(&self, path: &str) -> Url {
        instance_endpoint(&self.instance, path)
    }

    fn auth_header(
        &self,
        token: &str,
    ) -> Result<(&'static str, reqwest::header::HeaderValue), ApiError> {
        let (name, value) = if self.is_pat {
            (gitlab_pat::AUTH_HEADER, reqwest::header::HeaderValue::from_str(token))
        } else {
            ("authorization", reqwest::header::HeaderValue::from_str(&format!("Bearer {token}")))
        };
        let mut value = value.map_err(|_| unavailable())?;
        value.set_sensitive(true);
        Ok((name, value))
    }

    async fn token(&self, rejected: Option<String>) -> Result<String, ApiError> {
        if self.is_pat {
            if rejected.is_some() {
                return Err(ApiError {
                    status: StatusCode::UNAUTHORIZED,
                    message: "GitLab rejected the personal access token".into(),
                });
            }
            let registry = self.registry.clone();
            let id = self.connection.clone();
            let revision = self.selection_revision.clone();
            let instance = self.instance.clone();
            return on_storage_thread(move || {
                let selected = current_selection(&registry, &id)?;
                let (issuer, encrypted) =
                    gitlab_pat::binding(&selected.summary, &selected.credential)?;
                if selected.revision != revision || issuer != instance {
                    return Err(ApiError::conflict("GitLab model connection changed"));
                }
                registry.store.open_api_key(encrypted)
            })
            .await;
        }
        type RefreshLocks = HashMap<String, Weak<tokio::sync::Mutex<()>>>;
        static REFRESH: LazyLock<Mutex<RefreshLocks>> = LazyLock::new(Mutex::default);
        let lock = {
            let mut locks = REFRESH.lock().map_err(|_| unavailable())?;
            locks.retain(|_, lock| lock.strong_count() > 0);
            if let Some(lock) = locks.get(&self.connection).and_then(Weak::upgrade) {
                lock
            } else {
                let lock = Arc::new(tokio::sync::Mutex::new(()));
                locks.insert(self.connection.clone(), Arc::downgrade(&lock));
                lock
            }
        };
        let registry = self.registry.clone();
        let id = self.connection.clone();
        let instance = self.instance.clone();
        let revision = self.selection_revision.clone();
        // Once a rotation starts, persist its replacement even if the caller disconnects.
        tokio::spawn(async move {
            let _lock = lock.lock().await;
            let (issuer, grant, previous) = on_storage_thread({
                let registry = registry.clone();
                let id = id.clone();
                move || {
                    let selected = current_selection(&registry, &id)?;
                    let result = load_grant(&registry, &selected.summary, &selected.credential)?;
                    if selected.revision != revision || result.0.instance != instance {
                        return Err(ApiError::conflict("GitLab model connection changed"));
                    }
                    Ok(result)
                }
            })
            .await?;
            if grant.expires_at > now_ms().saturating_add(30_000)
                && rejected.as_deref() != Some(grant.access.as_str())
            {
                return Ok(grant.access);
            }
            let replacement = exchange(
                &client()?,
                &issuer,
                &grant.redirect,
                &[("grant_type", "refresh_token"), ("refresh_token", &grant.refresh)],
            )
            .await?;
            on_storage_thread(move || {
                let stored = serde_json::to_string(&replacement).map_err(|_| unavailable())?;
                registry.store.rotate_gitlab_oauth(&registry.owner(), &id, &previous, &stored)?;
                Ok(replacement.access)
            })
            .await
        })
        .await
        .map_err(|_| unavailable())?
    }

    async fn request<T: DeserializeOwned>(
        &self,
        method: HttpMethod,
        url: Url,
        body: Option<&Value>,
    ) -> Result<T, ApiError> {
        let client = client()?;
        let request = |token: &str| -> Result<_, ApiError> {
            let (name, value) = self.auth_header(token)?;
            let request = client.request(method.clone(), url.clone()).header(name, value);
            Ok(match body {
                Some(body) => request.json(body),
                None => request,
            })
        };
        let bearer = self.token(None).await?;
        match send(request(&bearer)?).await {
            Err(error) if error.status == StatusCode::UNAUTHORIZED => {
                let replacement = self.token(Some(bearer)).await?;
                send(request(&replacement)?).await
            }
            result => result,
        }
    }

    async fn project(&self) -> Result<Project, ApiError> {
        let mut url = self.url("api/v4/projects");
        url.path_segments_mut().map_err(|_| upstream_failure())?.push(&self.project_path);
        let project: Project = self.request(HttpMethod::GET, url, None).await?;
        if project.id == 0
            || project.namespace.id == 0
            || !project.path_with_namespace.eq_ignore_ascii_case(&self.project_path)
        {
            return Err(upstream_failure());
        }
        Ok(project)
    }

    async fn models_for(&self, project: &Project) -> Result<BTreeMap<String, String>, ApiError> {
        let request = |argument: &str, type_name: &str, id: String| {
            let query = format!(
                r#"query aiChatAvailableModels($id: {type_name}) {{
                    metadata {{ featureFlags(names: ["ai_user_model_switching"]) {{ enabled }} }}
                    aiChatAvailableModels({argument}: $id) {{
                        defaultModel {{ ref }}
                        pinnedModel {{ ref }}
                        selectableModels {{ ref }}
                    }}
                }}"#
            );
            json!({"query":query, "variables":{"id":id}})
        };
        let url = self.url("api/graphql");
        let mut response: Value = self
            .request(
                HttpMethod::POST,
                url.clone(),
                Some(&request(
                    "projectId",
                    "ProjectID",
                    format!("gid://gitlab/Project/{}", project.id),
                )),
            )
            .await?;
        // The legacy OAuth fallback applies only to a server that lacks the project argument.
        // PAT discovery requires a project-scoped response.
        if !self.is_pat
            && response["errors"].as_array().is_some_and(|errors| {
                !errors.is_empty()
                    && errors.iter().all(|error| {
                        error["extensions"]["code"] == "argumentNotAccepted"
                            && error["extensions"]["argumentName"] == "projectId"
                    })
            })
        {
            response = self
                .request(
                    HttpMethod::POST,
                    url,
                    Some(&request(
                        "rootNamespaceId",
                        "GroupID",
                        format!("gid://gitlab/Group/{}", project.namespace.id),
                    )),
                )
                .await?;
        }
        if response["errors"].as_array().is_some_and(|errors| !errors.is_empty()) {
            return Err(upstream_failure());
        }
        let data = &response["data"];
        let available = &data["aiChatAvailableModels"];
        if available.is_null() {
            return Err(upstream_failure());
        }
        let switching = data["metadata"]["featureFlags"]
            .as_array()
            .is_none_or(|flags| flags.iter().all(|flag| flag["enabled"] != false));
        let mut models = BTreeMap::new();
        let mut add = |value: &Value| {
            if let Some(reference) = value["ref"].as_str().filter(|reference| {
                !reference.is_empty()
                    && reference.len() <= 256
                    && reference.bytes().all(|byte| byte.is_ascii_graphic())
            }) {
                models.insert(model_id(reference), reference.to_owned());
            }
        };
        if available["pinnedModel"].is_object() {
            add(&available["pinnedModel"]);
        } else {
            add(&available["defaultModel"]);
            if switching && let Some(selectable) = available["selectableModels"].as_array() {
                for model in selectable {
                    add(model);
                }
            }
        }
        Ok(models)
    }

    pub(crate) async fn models(&self) -> Result<AuthorizedModels, ApiError> {
        let project = self.project().await?;
        let models = self.models_for(&project).await?;
        let registry = self.registry.clone();
        let connection = self.connection.clone();
        let revision = self.selection_revision.clone();
        let issuer = self.instance.clone();
        let scope = self.project_path.clone();
        on_storage_thread(move || {
            let selected = current_selection(&registry, &connection)?;
            if selected.revision != revision
                || project_path(&registry.context.directory, &issuer).as_deref()
                    != Some(scope.as_str())
            {
                return Err(ApiError::conflict("GitLab project or account selection changed"));
            }
            Ok(())
        })
        .await?;
        let endpoint = ApiInfo {
            id: String::new(),
            url: self.endpoint(),
            adapter: "openai-compatible".into(),
            protocols: None,
        };
        let overrides = models
            .keys()
            .map(|id| {
                (
                    id.clone(),
                    ConnectionModel {
                        endpoint: Some(endpoint.clone()),
                        tools: false,
                        vision: false,
                        reasoning: false,
                        reasoning_options: None,
                        context_limit: Some(200_000),
                        input_limit: None,
                        output_limit: Some(64_000),
                    },
                )
            })
            .collect();
        Ok(AuthorizedModels {
            model_ids: models.into_keys().collect(),
            endpoint: Some(endpoint),
            overrides,
        })
    }
}

fn model_id(reference: &str) -> String {
    if reference.starts_with("__default__") {
        return "duo-workflow-default".into();
    }
    // Retain readable GitLab slugs without merging distinct references such as a/b and a_b.
    let slug = reference.replace(['/', '_'], "-");
    let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(reference.as_bytes()));
    let slug = slug
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .take(72)
        .collect::<String>();
    format!("{MODEL_PREFIX}{slug}-{}", &digest[..16])
}

#[derive(Deserialize)]
struct Project {
    id: u64,
    path_with_namespace: String,
    namespace: Namespace,
}

#[derive(Deserialize)]
struct Namespace {
    id: u64,
}

pub(super) fn project_path(directory: &str, issuer: &Url) -> Option<String> {
    let repo = git2::Repository::discover(directory).ok()?;
    let origin = repo.find_remote("origin").ok()?;
    let remote = origin.url().ok()?;
    let parsed = if remote.contains("://") {
        Url::parse(remote).ok()?
    } else {
        let (host, path) = remote.split_once(':')?;
        Url::parse(&format!("ssh://{host}/{path}")).ok()?
    };
    if parsed.host_str() != issuer.host_str()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    let path = match parsed.scheme() {
        "https" | "http" if parsed.origin() == issuer.origin() => {
            parsed.path().strip_prefix(issuer.path())?
        }
        "ssh" if parsed.port().is_none() && issuer.port().is_none() && issuer.path() == "/" => {
            parsed.path().strip_prefix('/')?
        }
        _ => return None,
    };
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if path.split('/').count() < 2
        || !path.split('/').all(|part| {
            !part.is_empty()
                && !matches!(part, "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
    {
        return None;
    }
    Some(path.to_owned())
}
