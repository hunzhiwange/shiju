use super::transport::{ConnectionBackend, ModelRelayBackend};
use super::{RelayBinding, RelayIdentity, generation::GenerationProtocol};
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
pub use model_relay_http::{RelayBackend, RelayRequest};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

pub struct RelayServer(model_relay_http::RelayServer);
impl RelayServer {
    pub async fn start(
        binding: Arc<RelayBinding>,
        backend: Arc<dyn RelayBackend>,
        context: crate::project::instance::Context,
    ) -> anyhow::Result<Self> {
        Self::start_model(binding, ModelRelayBackend::Legacy(backend), context).await
    }
    pub(crate) async fn start_model(
        binding: Arc<RelayBinding>,
        backend: ModelRelayBackend,
        context: crate::project::instance::Context,
    ) -> anyhow::Result<Self> {
        Self::start_with_routes_and_vtcode_catalog(
            binding,
            backend,
            context,
            axum::Router::new(),
            Vec::new(),
        )
        .await
    }
    pub(crate) async fn start_with_routes_and_vtcode_catalog(
        binding: Arc<RelayBinding>,
        backend: ModelRelayBackend,
        context: crate::project::instance::Context,
        routes: axum::Router,
        catalog: Vec<String>,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            context.project.id == binding.identity().project && !context.directory.is_empty(),
            "relay project mismatch"
        );
        let host = Arc::new(RelayContext { context, backend, ordinary: false });
        model_relay_http::RelayServer::start_with_routes_and_vtcode_catalog(
            binding,
            host.clone(),
            host,
            routes,
            catalog,
        )
        .await
        .map(Self)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) async fn start_ordinary(
        binding: Arc<RelayBinding>,
        backend: Arc<ConnectionBackend>,
        context: crate::project::instance::Context,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            context.project.id == binding.identity().project && !context.directory.is_empty(),
            "relay project mismatch"
        );
        let host = Arc::new(RelayContext {
            context,
            backend: ModelRelayBackend::Bound(backend),
            ordinary: true,
        });
        model_relay_http::RelayServer::start(binding, host.clone(), host).await.map(Self)
    }
    #[cfg(unix)]
    pub(crate) async fn start_vtcode_unix(
        binding: Arc<RelayBinding>,
        backend: ModelRelayBackend,
        context: crate::project::instance::Context,
        routes: axum::Router,
        catalog: Vec<String>,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            context.project.id == binding.identity().project && !context.directory.is_empty(),
            "relay project mismatch"
        );
        let host = Arc::new(RelayContext { context, backend, ordinary: false });
        model_relay_http::RelayServer::start_vtcode_unix(
            binding,
            host.clone(),
            host,
            routes,
            catalog,
        )
        .await
        .map(Self)
    }
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub(crate) fn start_auggie_unix(
        binding: Arc<RelayBinding>,
        backend: ModelRelayBackend,
        context: crate::project::instance::Context,
        routes: axum::Router,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            context.project.id == binding.identity().project && !context.directory.is_empty(),
            "relay project mismatch"
        );
        let host = Arc::new(RelayContext { context, backend, ordinary: false });
        model_relay_http::RelayServer::start_auggie_unix(binding, host.clone(), host, routes)
            .map(Self)
    }
    #[cfg(windows)]
    pub(crate) fn bind_stakpak_windows(
        profile: &mut llm_runtime::acp::model_source::profile::AcpLaunchProfile,
        backend: ModelRelayBackend,
        context: crate::project::instance::Context,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            context.project.id == profile.binding.identity().project
                && !context.directory.is_empty(),
            "relay project mismatch"
        );
        let host = Arc::new(RelayContext { context, backend, ordinary: false });
        llm_runtime::acp::model_source::bind_windows_stakpak_session(profile, host.clone(), host)
    }
    #[cfg(windows)]
    pub(crate) fn bind_mimo_windows(
        profile: &mut llm_runtime::acp::model_source::profile::AcpLaunchProfile,
        backend: ModelRelayBackend,
        context: crate::project::instance::Context,
        tools: Option<acp_host_io::isolated_stdio::MimoToolChannel>,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            context.project.id == profile.binding.identity().project
                && !context.directory.is_empty(),
            "relay project mismatch"
        );
        let host = Arc::new(RelayContext { context, backend, ordinary: false });
        llm_runtime::acp::model_source::bind_windows_mimo_session(
            profile,
            host.clone(),
            host,
            tools,
        )
    }
    #[cfg(windows)]
    pub(crate) fn bind_omp_windows(
        profile: &mut llm_runtime::acp::model_source::profile::AcpLaunchProfile,
        backend: ModelRelayBackend,
        context: crate::project::instance::Context,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            context.project.id == profile.binding.identity().project
                && !context.directory.is_empty(),
            "relay project mismatch"
        );
        let host = Arc::new(RelayContext { context, backend, ordinary: false });
        llm_runtime::acp::model_source::drivers::omp::windows::bind_windows_omp_session(
            profile,
            host.clone(),
            host,
        )
    }
    pub fn address(&self) -> std::net::SocketAddr {
        self.0.address()
    }
    #[cfg(target_os = "linux")]
    pub(crate) fn bind_sigit_mcp_unix(&mut self, routes: axum::Router) -> anyhow::Result<()> {
        self.0.bind_sigit_mcp_unix(routes)
    }
    pub async fn shutdown(self) -> anyhow::Result<()> {
        self.0.shutdown().await
    }
}
struct RelayContext {
    context: crate::project::instance::Context,
    backend: ModelRelayBackend,
    ordinary: bool,
}
#[async_trait::async_trait]
impl model_relay_http::RelayHost for RelayContext {
    fn accepts_messages_key(&self, identity: &RelayIdentity) -> bool {
        self.ordinary && identity.provider == "github-copilot"
            || matches!(&self.backend, ModelRelayBackend::Bound(backend) if backend.supports_messages_key())
    }

    fn usage(
        &self,
        identity: &RelayIdentity,
        protocol: GenerationProtocol,
    ) -> anyhow::Result<agent_usage::relay::RequestUsage> {
        let scope = agent_usage::context::local_scope(identity.tenant.clone());
        let session = if self.ordinary {
            identity.session.strip_suffix(":ordinary").unwrap_or(&identity.session)
        } else {
            &identity.session
        };
        agent_usage::relay::RequestUsage::new(
            crate::usage_bridge::context::database()?,
            scope,
            crate::usage_bridge::context::local_host()?,
            "shiju-relay".into(),
            Some(identity.provider.clone()),
            Some(identity.model.clone()),
            Some(session.to_owned()),
            protocol,
            Box::new(RelayUsageObserver(super::stream_observer::StreamObserver::new(protocol))),
        )
    }
    fn error(&self, protocol: GenerationProtocol, status: StatusCode) -> Response {
        match protocol {
            GenerationProtocol::Gemini => super::gemini::error(status),
            GenerationProtocol::Responses => super::responses::error(status),
            GenerationProtocol::Messages => super::messages::error(status),
            _ => status.into_response(),
        }
    }
    async fn control(
        &self,
        identity: &RelayIdentity,
        kiro_target: &str,
        json: &serde_json::Value,
    ) -> Result<Response, StatusCode> {
        if self.ordinary {
            return Err(StatusCode::NOT_IMPLEMENTED);
        }
        crate::session::ui_store::with_tenant_scope(
            identity.tenant.clone(),
            crate::project::instance::provide_context(self.context.clone(), async {
                match &self.backend {
                    ModelRelayBackend::Bound(backend) => backend.validate_model(identity).await?,
                    ModelRelayBackend::Legacy(_) => {
                        let model = crate::provider::provider::get_model(
                            &identity.provider,
                            &identity.model,
                        )
                        .await
                        .map_err(|_| StatusCode::FORBIDDEN)?;
                        if model.status != "active" {
                            return Err(StatusCode::FORBIDDEN);
                        }
                    }
                }
                super::kiro::control(kiro_target, json, &identity.model)
                    .map(|value| axum::Json(value).into_response())
            }),
        )
        .await
    }
}
#[async_trait::async_trait]
impl RelayBackend for RelayContext {
    async fn execute(
        &self,
        identity: &RelayIdentity,
        request: RelayRequest,
        cancel: CancellationToken,
    ) -> Result<Response, StatusCode> {
        crate::session::ui_store::with_tenant_scope(
            identity.tenant.clone(),
            crate::project::instance::provide_context(self.context.clone(), async {
                match &self.backend {
                    ModelRelayBackend::Bound(backend) => {
                        backend.execute(identity, request, cancel).await
                    }
                    ModelRelayBackend::Legacy(backend) => {
                        crate::provider::provider::get_model(&identity.provider, &identity.model)
                            .await
                            .map_err(|_| StatusCode::FORBIDDEN)?;
                        backend.execute(identity, request, cancel).await
                    }
                }
            }),
        )
        .await
    }
}
struct RelayUsageObserver(super::stream_observer::StreamObserver);
impl agent_usage::relay::UsageStreamObserver for RelayUsageObserver {
    fn push(&mut self, bytes: &[u8]) -> anyhow::Result<u32> {
        self.0
            .push(bytes)
            .map(|update| update.text_events)
            .map_err(|_| anyhow::anyhow!("invalid usage stream"))
    }
    fn finish(&mut self) -> anyhow::Result<()> {
        self.0.finish().map(|_| ()).map_err(|_| anyhow::anyhow!("incomplete usage stream"))
    }
}

impl From<RelayServer> for model_relay_http::RelayServer {
    fn from(server: RelayServer) -> Self {
        server.0
    }
}
