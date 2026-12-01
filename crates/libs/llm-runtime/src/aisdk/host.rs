//! Trusted application actions supplied at the native request boundary.
use std::{future::Future, pin::Pin};
pub trait Host: Sync {
    fn begin_usage(
        &self,
        provider: &str,
        model: &str,
    ) -> Option<agent_usage::native::NativeRequest>;
    fn relay_token(&self) -> Option<&str> {
        None
    }
    fn authorize_model_request<'a>(
        &'a self,
        model: &'a str,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<bool>> + Send + 'a>>;
}

/// The SDK receives a short-lived loopback capability. The gateway owns the
/// upstream credential, the endpoint, and the lifetime of the listener.
pub struct SessionRelay {
    pub(crate) token: String,
    pub(crate) model: model_types::Model,
    _listener: Box<dyn Send + Sync>,
}

impl SessionRelay {
    pub fn new(
        token: String,
        model: model_types::Model,
        listener: impl Send + Sync + 'static,
    ) -> Self {
        Self { token, model, _listener: Box::new(listener) }
    }
}

pub(crate) struct RelayHost<'a> {
    pub host: &'a dyn Host,
    pub upstream_model: &'a str,
    pub token: &'a str,
}

impl Host for RelayHost<'_> {
    fn relay_token(&self) -> Option<&str> {
        Some(self.token)
    }

    fn begin_usage(
        &self,
        _provider: &str,
        _model: &str,
    ) -> Option<agent_usage::native::NativeRequest> {
        None // The relay records the upstream request.
    }

    fn authorize_model_request<'a>(
        &'a self,
        _model: &'a str,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<bool>> + Send + 'a>> {
        self.host.authorize_model_request(self.upstream_model)
    }
}
