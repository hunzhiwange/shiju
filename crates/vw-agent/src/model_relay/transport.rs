use super::{RelayBackend, RelayIdentity, RelayRequest};
use axum::{http::StatusCode, response::Response};
#[cfg(not(target_arch = "wasm32"))]
use model_transport::relay_diagnostics::{self, Phase, Rejection};
use tokio_util::sync::CancellationToken;

pub struct ProviderRelayBackend(model_transport::provider_transport::ProviderTransport);
impl ProviderRelayBackend {
    pub fn new() -> Result<Self, reqwest::Error> {
        model_transport::provider_transport::ProviderTransport::new().map(Self)
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use model_protocol::endpoint_urls::chat_url;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use model_protocol::endpoint_urls::official_deepseek_messages_url;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use model_protocol::endpoint_urls::official_alibaba_messages_url;

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use model_protocol::endpoint_urls::messages_url;

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use model_protocol::endpoint_urls::responses_url;

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use model_protocol::endpoint_urls::gemini_url;

#[async_trait::async_trait]
impl RelayBackend for ProviderRelayBackend {
    async fn execute(
        &self,
        identity: &RelayIdentity,
        request: RelayRequest,
        cancel: CancellationToken,
    ) -> Result<Response, StatusCode> {
        if crate::session::ui_store::current_tenant_scope() != identity.tenant
            || crate::project::instance::project().is_none_or(|p| p.id != identity.project)
        {
            return Err(StatusCode::FORBIDDEN);
        }
        self.0.execute(identity, request.path, &request.body, cancel).await
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) enum ModelRelayBackend {
    Legacy(std::sync::Arc<dyn RelayBackend>),
    Bound(std::sync::Arc<ConnectionBackend>),
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn managed_model_backend(
    model: &model_types::Model,
    identity: &RelayIdentity,
    protocol: Option<model_protocols::ModelProtocol>,
) -> Result<ModelRelayBackend, StatusCode> {
    if model.connection().is_some() {
        let backend = ConnectionBackend::new(model, identity, protocol)?;
        backend.validate_model(identity).await?;
        return Ok(ModelRelayBackend::Bound(std::sync::Arc::new(backend)));
    }
    if protocol.is_some() {
        return Err(StatusCode::FORBIDDEN);
    }
    let backend = ProviderRelayBackend::new().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(ModelRelayBackend::Legacy(std::sync::Arc::new(backend)))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn start_connection_relay(
    model: &model_types::Model,
    session: &str,
) -> Result<llm_runtime::aisdk::host::SessionRelay, llm_runtime::Error> {
    use model_protocols::ModelProtocol;
    use model_transport::routing_selection::client_protocol;
    use std::{sync::Arc, time::Duration};

    let error = |status| connection_error(&model.provider_id, status);
    let project =
        crate::project::instance::project().ok_or_else(|| error(StatusCode::FORBIDDEN))?;
    let context = crate::project::instance::Context {
        directory: crate::project::instance::directory(),
        worktree: crate::project::instance::worktree(),
        project,
    };
    let identity = RelayIdentity {
        tenant: crate::session::ui_store::current_tenant_scope(),
        project: context.project.id.clone(),
        session: format!("{session}:ordinary"),
        provider: model.provider_id.clone(),
        model: model.id.clone(),
        generation: 0,
    };
    let backend = ConnectionBackend::new(model, &identity, None).map_err(error)?;
    let binding = super::RelayBinding::new(identity, Duration::from_secs(900))
        .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE))?;
    let model = backend.current_model(Phase::Launch).await.map_err(error)?;
    let protocol = client_protocol(&model.api).map_err(error)?;
    let kimi_messages = protocol == ModelProtocol::Messages
        && crate::provider::connections::kimi_code::is_region(&model.provider_id)
        && crate::provider::connections::relay::credential(
            &backend.binding,
            context.directory.clone(),
        )
        .await
        .map_err(error)?
        .is_kimi_code();
    let azure_messages = model.provider_id == "azure"
        && model.api.protocols.as_ref().is_some_and(|endpoints| {
            endpoints.iter().any(|endpoint| {
                endpoint.protocol == ModelProtocol::Messages
                    && matches!(
                        endpoint.authentication,
                        model_protocols::ProtocolAuthentication::OAuthBearer {}
                    )
            })
        });
    let (adapter, path) = match protocol {
        ModelProtocol::Responses => ("openai-responses", "/v1/responses"),
        ModelProtocol::Messages
            if model.provider_id == "github-copilot" || kimi_messages || azure_messages =>
        {
            ("anthropic", "/v1/messages")
        }
        _ => ("openai-compatible", "/v1/chat/completions"),
    };
    let listener = super::RelayServer::start_ordinary(binding.clone(), Arc::new(backend), context)
        .await
        .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE))?;
    let endpoint = format!("http://{}{}", listener.address(), path);
    let uri = endpoint.parse().map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE))?;
    if hyper_util::client::proxy::matcher::Matcher::from_system().intercept(&uri).is_some() {
        return Err(llm_runtime::Error::Api(message_types::AssistantError::ProviderAuthError {
            provider_id: model.provider_id.clone(),
            message: "The model connection relay requires direct access to 127.0.0.1".into(),
        }));
    }
    let mut sdk_model = model;
    sdk_model.api = model_types::ApiInfo {
        id: sdk_model.id.clone(),
        url: endpoint,
        adapter: adapter.into(),
        protocols: None,
    };
    sdk_model.headers.clear();
    let relay = llm_runtime::aisdk::host::SessionRelay::new(
        binding.bearer_token().to_owned(),
        sdk_model,
        listener,
    );
    Ok(if kimi_messages || protocol == ModelProtocol::Gemini {
        relay.with_forwarded_reasoning_effort()
    } else {
        relay
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn connection_error(provider: &str, status: StatusCode) -> llm_runtime::Error {
    use message_types::AssistantError;
    llm_runtime::Error::Api(AssistantError::APIError {
        message: format!(
            "Model connection failed: {}",
            status.canonical_reason().unwrap_or("unknown error")
        ),
        status_code: Some(status.as_u16().into()),
        is_retryable: false,
        response_headers: None,
        response_body: None,
        metadata: Some(Box::new(std::collections::HashMap::from([(
            "provider".into(),
            provider.into(),
        )]))),
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct ConnectionBackend {
    transport: model_transport::provider_transport::ProviderTransport,
    binding: model_transport::ConnectionRelayIdentity,
    expected_api: model_types::ApiInfo,
    expected_tool_calls: bool,
    protocol: Option<model_protocols::ModelProtocol>,
    chatgpt_local: crate::provider::connections::chatgpt::Local,
    #[cfg(any(test, feature = "model-connection-test-support"))]
    upstream_fixture: Option<std::net::SocketAddr>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ConnectionBackend {
    pub(super) fn supports_messages_key(&self) -> bool {
        self.protocol == Some(model_protocols::ModelProtocol::Messages)
    }

    pub(super) async fn validate_model(&self, identity: &RelayIdentity) -> Result<(), StatusCode> {
        if identity != &self.binding.relay {
            return Err(StatusCode::FORBIDDEN);
        }
        crate::provider::connections::chatgpt::with_local(
            self.chatgpt_local.clone(),
            self.current_model(Phase::Launch),
        )
        .await
        .map(|_| ())
    }

    fn new(
        model: &model_types::Model,
        identity: &RelayIdentity,
        protocol: Option<model_protocols::ModelProtocol>,
    ) -> Result<Self, StatusCode> {
        let connection = model.connection().ok_or(StatusCode::FORBIDDEN)?;
        if model.provider_id != identity.provider || model.id != identity.model {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(Self {
            transport: model_transport::provider_transport::ProviderTransport::new()
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?,
            binding: model_transport::ConnectionRelayIdentity {
                relay: identity.clone(),
                connection_id: connection.id.clone(),
                revision: connection.revision.clone(),
            },
            expected_api: model.api.clone(),
            expected_tool_calls: protocol.is_some() && model.capabilities.toolcall,
            protocol,
            chatgpt_local: crate::provider::connections::chatgpt::local(),
            #[cfg(any(test, feature = "model-connection-test-support"))]
            upstream_fixture: crate::provider::connections::end_to_end_tests::UPSTREAM
                .try_with(|address| *address)
                .ok()
                .or_else(crate::provider::connections::chatgpt::fixture_inference),
        })
    }

    async fn current_model(&self, phase: Phase) -> Result<model_types::Model, StatusCode> {
        let identity = &self.binding.relay;
        if crate::session::ui_store::current_tenant_scope() != identity.tenant {
            relay_diagnostics::reject(
                identity,
                phase,
                Rejection::TenantMismatch,
                StatusCode::FORBIDDEN,
            );
            return Err(StatusCode::FORBIDDEN);
        }
        if crate::project::instance::project().is_none_or(|project| project.id != identity.project)
        {
            relay_diagnostics::reject(
                identity,
                phase,
                Rejection::ProjectMismatch,
                StatusCode::FORBIDDEN,
            );
            return Err(StatusCode::FORBIDDEN);
        }
        let connection = model_types::ModelConnectionRef {
            id: self.binding.connection_id.clone(),
            revision: self.binding.revision.clone(),
        };
        let provider = crate::provider::provider::get_provider_for_bound_model(
            &identity.provider,
            &identity.model,
            &connection,
            &self.expected_api,
        )
        .await
        .map_err(|error| match error {
            crate::provider::provider::CatalogError::ConnectionRequired(_) => StatusCode::CONFLICT,
            _ => StatusCode::SERVICE_UNAVAILABLE,
        })
        .inspect_err(|status| {
            relay_diagnostics::reject(identity, phase, Rejection::CatalogRead, *status)
        })?
        .ok_or_else(|| {
            relay_diagnostics::reject(
                identity,
                phase,
                Rejection::ProviderMissing,
                StatusCode::FORBIDDEN,
            );
            StatusCode::FORBIDDEN
        })?;
        let model = provider
            .models
            .get(&identity.model)
            .filter(|model| {
                provider.id == identity.provider
                    && model.provider_id == identity.provider
                    && model.id == identity.model
                    && model.status == "active"
            })
            .ok_or_else(|| {
                relay_diagnostics::reject(
                    identity,
                    phase,
                    Rejection::ModelUnavailable,
                    StatusCode::FORBIDDEN,
                );
                StatusCode::FORBIDDEN
            })?;
        if model.api != self.expected_api
            || (self.expected_tool_calls && !model.capabilities.toolcall)
            || !model.connection().is_some_and(|connection| {
                connection.id == self.binding.connection_id
                    && connection.revision == self.binding.revision
            })
        {
            relay_diagnostics::reject(
                identity,
                phase,
                Rejection::ModelSnapshot,
                StatusCode::CONFLICT,
            );
            return Err(StatusCode::CONFLICT);
        }
        Ok(model.clone())
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[async_trait::async_trait]
impl RelayBackend for ConnectionBackend {
    async fn execute(
        &self,
        identity: &RelayIdentity,
        request: RelayRequest,
        cancel: CancellationToken,
    ) -> Result<Response, StatusCode> {
        if identity != &self.binding.relay {
            relay_diagnostics::reject(
                &self.binding.relay,
                Phase::Request,
                Rejection::RelayIdentity,
                StatusCode::FORBIDDEN,
            );
            return Err(StatusCode::FORBIDDEN);
        }
        if let Some(protocol) = self.protocol {
            use model_protocols::ModelProtocol::{Chat, Gemini, Messages, Responses};
            if !matches!(
                (protocol, request.path),
                (Chat, "/v1/chat/completions")
                    | (Messages, "/v1/messages")
                    | (Responses, "/v1/responses")
                    | (
                        Gemini,
                        "/v1beta/generateContent"
                            | "/v1beta/streamGenerateContent"
                            | "/v1beta/models"
                            | "/v1beta/model"
                    )
            ) {
                relay_diagnostics::reject(
                    identity,
                    Phase::Request,
                    Rejection::IngressProtocol,
                    StatusCode::FORBIDDEN,
                );
                return Err(StatusCode::FORBIDDEN);
            }
        }
        crate::provider::connections::chatgpt::with_local(self.chatgpt_local.clone(), async {
            if self.binding.relay.provider == crate::provider::connections::gitlab_oauth::PROVIDER {
                let current = self.current_model(Phase::BeforeCredential).await?;
                if let Some(response) = crate::provider::connections::gitlab_oauth::relay(
                    &self.binding,
                    &current,
                    request.path,
                    &request.body,
                    cancel.clone(),
                )
                .await?
                {
                    return Ok(response);
                }
            }
            if self.binding.relay.provider
                == crate::provider::connections::bedrock_profile::PROVIDER
                && crate::provider::connections::bedrock_profile::uses_sigv4(&self.expected_api)
            {
                let current = self.current_model(Phase::BeforeCredential).await?;
                return crate::provider::connections::bedrock_profile::relay(
                    &self.binding,
                    crate::project::instance::directory(),
                    &current,
                    request,
                    cancel,
                )
                .await;
            }
            if self.protocol.is_some() {
                self.current_model(Phase::BeforeCredential).await?;
            }
            let credential = tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT),
                credential = crate::provider::connections::relay::credential(
                    &self.binding, crate::project::instance::directory(),
                ) => credential,
            };
            let credential = credential.inspect_err(|status| {
                relay_diagnostics::reject(
                    identity,
                    Phase::BeforeCredential,
                    Rejection::Credential,
                    *status,
                );
                if identity.provider == "openai" {
                    tracing::warn!(
                        status = status.as_u16(),
                        "OpenAI relay credential resolution failed"
                    );
                }
            })?;
            let model = self.current_model(Phase::AfterCredential).await.inspect_err(|status| {
                if identity.provider == "openai" {
                    tracing::warn!(
                        status = status.as_u16(),
                        "OpenAI relay bound model validation failed"
                    );
                }
            })?;
            let execute = self.transport.execute_bound_request(
                &self.binding,
                &model,
                &credential,
                model_transport::provider_transport::BoundRequest {
                    path: request.path,
                    body: &request.body,
                    claude_responses_effort: request.claude_responses_effort.as_deref(),
                },
                cancel,
            );
            #[cfg(any(test, feature = "model-connection-test-support"))]
            if let Some(address) = self.upstream_fixture {
                use crate::provider::connections::end_to_end_tests::{PLAN, PLAN_BASE};
                use model_transport::provider_transport::{
                    with_loopback_chatgpt, with_loopback_stepfun,
                };
                if model.provider_id == PLAN {
                    return with_loopback_stepfun(PLAN_BASE, address, execute).await;
                }
                if model.provider_id == "openai" {
                    return with_loopback_chatgpt(address, execute).await;
                }
            }
            execute.await
        })
        .await
    }
}
