//! Host task-scope adapter for provider transport.
use super::{RelayBackend, RelayIdentity, RelayRequest};
use axum::{http::StatusCode, response::Response};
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
    async fn execute(&self, identity: &RelayIdentity, request: RelayRequest, cancel: CancellationToken) -> Result<Response, StatusCode> {
        if crate::session::ui_store::current_tenant_scope() != identity.tenant
            || crate::project::instance::project().is_none_or(|p| p.id != identity.project)
        {
            return Err(StatusCode::FORBIDDEN);
        }
        self.0.execute(identity, request.path, &request.body, cancel).await
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) async fn managed_codex_backend(
    model: &model_types::Model,
    identity: &RelayIdentity,
) -> Result<std::sync::Arc<dyn RelayBackend>, StatusCode> {
    if let Some(connection) = model.connection() {
        let backend = ConnectionBackend {
            transport: model_transport::provider_transport::ProviderTransport::new()
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?,
            binding: model_transport::ConnectionRelayIdentity {
                relay: identity.clone(),
                connection_id: connection.id.clone(),
                revision: connection.revision.clone(),
            },
            expected_api: model.api.clone(),
            chatgpt_local: crate::provider::connections::chatgpt::local(),
            #[cfg(any(test, feature = "model-connection-test-support"))]
            upstream_fixture: None,
        };
        backend.current_model().await?;
        return Ok(std::sync::Arc::new(backend));
    }
    let backend = ProviderRelayBackend::new().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(std::sync::Arc::new(backend))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn start_connection_relay(
    model: &model_types::Model,
    session: &str,
) -> Result<llm_runtime::aisdk::host::SessionRelay, llm_runtime::Error> {
    use model_protocols::ModelProtocol;
    use model_transport::{ConnectionRelayIdentity, routing_selection::client_protocol};
    use std::{sync::Arc, time::Duration};

    let error = |status| connection_error(&model.provider_id, status);
    let connection = model.connection().ok_or_else(|| error(StatusCode::FORBIDDEN))?;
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
    let connection = ConnectionRelayIdentity {
        relay: identity.clone(),
        connection_id: connection.id.clone(),
        revision: connection.revision.clone(),
    };
    let binding = super::RelayBinding::new(identity, Duration::from_secs(900))
        .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE))?;
    let backend = ConnectionBackend {
        transport: model_transport::provider_transport::ProviderTransport::new()
            .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE))?,
        binding: connection,
        expected_api: model.api.clone(),
        chatgpt_local: crate::provider::connections::chatgpt::local(),
        #[cfg(any(test, feature = "model-connection-test-support"))]
        upstream_fixture: crate::provider::connections::end_to_end_tests::UPSTREAM
            .try_with(|address| *address)
            .ok(),
    };
    let model = backend.current_model().await.map_err(error)?;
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
                    && matches!(endpoint.authentication, model_protocols::ProtocolAuthentication::OAuthBearer {})
            })
        });
    let (adapter, path) = match protocol {
        ModelProtocol::Responses => ("openai-responses", "/v1/responses"),
        ModelProtocol::Messages
            if model.provider_id == "github-copilot" || kimi_messages || azure_messages =>
        {
            ("anthropic", "/v1/messages")
        }
        // Chat is the default SDK input wire format. The relay still checks the
        // upstream protocol's capabilities and selects its authorized URL.
        _ => ("openai-compatible", "/v1/chat/completions"),
    };
    let listener = super::RelayServer::start_ordinary(binding.clone(), Arc::new(backend), context)
        .await
        .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE))?;
    let endpoint = format!("http://{}{}", listener.address(), path);
    let uri = endpoint.parse().map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE))?;
    // The SDK uses system proxy rules. The local capability and prompt must stay on loopback.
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
    // The Anthropic SDK validates effort against Claude model IDs. The Kimi
    // account catalog and gateway transport validate this field for Kimi IDs.
    Ok(if kimi_messages { relay.with_forwarded_reasoning_effort() } else { relay })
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
struct ConnectionBackend {
    transport: model_transport::provider_transport::ProviderTransport,
    binding: model_transport::ConnectionRelayIdentity,
    expected_api: model_types::ApiInfo,
    chatgpt_local: crate::provider::connections::chatgpt::Local,
    #[cfg(any(test, feature = "model-connection-test-support"))]
    upstream_fixture: Option<std::net::SocketAddr>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ConnectionBackend {
    async fn current_model(&self) -> Result<model_types::Model, StatusCode> {
        let identity = &self.binding.relay;
        if crate::session::ui_store::current_tenant_scope() != identity.tenant
            || crate::project::instance::project()
                .is_none_or(|project| project.id != identity.project)
        {
            return Err(StatusCode::FORBIDDEN);
        }
        let provider = crate::provider::provider::get_provider_for_connection(
            &identity.provider,
            &self.binding.connection_id,
        )
        .await
        .map_err(|error| match error {
            crate::provider::provider::CatalogError::ConnectionRequired(_) => StatusCode::CONFLICT,
            _ => StatusCode::SERVICE_UNAVAILABLE,
        })?
        .ok_or(StatusCode::FORBIDDEN)?;
        let model = provider.models.get(&identity.model).ok_or(StatusCode::FORBIDDEN)?;
        if model.api != self.expected_api
            || !model.connection().is_some_and(|connection| {
                connection.id == self.binding.connection_id
                    && connection.revision == self.binding.revision
            })
        {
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
            return Err(StatusCode::FORBIDDEN);
        }
        crate::provider::connections::chatgpt::with_local(self.chatgpt_local.clone(), async {
            if self.binding.relay.provider == crate::provider::connections::gitlab_oauth::PROVIDER {
                let model = self.current_model().await?;
                if let Some(response) = crate::provider::connections::gitlab_oauth::relay(
                    &self.binding, &model, request.path, &request.body, cancel.clone(),
                )
                .await?
                {
                    return Ok(response);
                }
            }
            if self.binding.relay.provider == crate::provider::connections::bedrock_profile::PROVIDER
                && crate::provider::connections::bedrock_profile::uses_sigv4(&self.expected_api)
            {
                let model = self.current_model().await?;
                return crate::provider::connections::bedrock_profile::relay(
                    &self.binding, crate::project::instance::directory(), &model, request, cancel,
                ).await;
            }
            let credential = tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT),
                credential = crate::provider::connections::relay::credential(
                    &self.binding, crate::project::instance::directory(),
                ) => credential?,
            };
            let model = self.current_model().await?;
            let execute = self.transport.execute_bound(
                &self.binding, &model, &credential, request.path, &request.body, cancel,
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
