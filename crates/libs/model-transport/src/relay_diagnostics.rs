//! Closed-set diagnostics for the Auggie model relay.
use crate::RelayIdentity;
use axum::http::StatusCode;

#[derive(Clone, Copy)]
pub enum Phase {
    Launch,
    Request,
    BeforeCredential,
    AfterCredential,
}

#[derive(Clone, Copy)]
pub enum Rejection {
    RequestModel,
    RelayIdentity,
    IngressProtocol,
    TenantMismatch,
    ProjectMismatch,
    CatalogRead,
    ProviderMissing,
    ModelUnavailable,
    ModelSnapshot,
    Credential,
    BoundTransport,
    UpstreamTarget,
    Send,
    UpstreamHttp,
}

pub fn reject(identity: &RelayIdentity, phase: Phase, reason: Rejection, status: StatusCode) {
    if !identity.session.ends_with(":auggie") || !(status.is_client_error() || status.is_server_error()) {
        return;
    }
    let phase = match phase {
        Phase::Launch => "launch",
        Phase::Request => "request",
        Phase::BeforeCredential => "before_credential",
        Phase::AfterCredential => "after_credential",
    };
    let reason = match reason {
        Rejection::RequestModel => "request_model",
        Rejection::RelayIdentity => "relay_identity",
        Rejection::IngressProtocol => "ingress_protocol",
        Rejection::TenantMismatch => "tenant_mismatch",
        Rejection::ProjectMismatch => "project_mismatch",
        Rejection::CatalogRead => "catalog_read",
        Rejection::ProviderMissing => "provider_missing",
        Rejection::ModelUnavailable => "model_unavailable",
        Rejection::ModelSnapshot => "model_snapshot",
        Rejection::Credential => "credential",
        Rejection::BoundTransport => "bound_transport",
        Rejection::UpstreamTarget => "upstream_target",
        Rejection::Send => "send_rejected",
        Rejection::UpstreamHttp => "upstream_http",
    };
    tracing::debug!(
        target: "acp_model_relay_diagnostic",
        phase, reason, status = status.as_u16(),
        "ACP model relay rejection"
    );
}
