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
    fn uses_codex_responses(&self) -> bool {
        false
    }
    fn forwards_reasoning_effort(&self) -> bool {
        false
    }
    fn authorize_model_request<'a>(
        &'a self,
        model: &'a str,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<bool>> + Send + 'a>>;
}

pub struct SessionRelay {
    pub(crate) token: String,
    pub(crate) model: model_types::Model,
    pub(crate) forward_reasoning_effort: bool,
    _listener: Box<dyn Send + Sync>,
}

impl SessionRelay {
    pub fn new(
        token: String,
        model: model_types::Model,
        listener: impl Send + Sync + 'static,
    ) -> Self {
        Self { token, model, forward_reasoning_effort: false, _listener: Box::new(listener) }
    }

    pub fn with_forwarded_reasoning_effort(mut self) -> Self {
        self.forward_reasoning_effort = true;
        self
    }
}

pub(crate) struct RelayHost<'a> {
    pub host: &'a dyn Host,
    pub upstream_model: &'a model_types::Model,
    pub token: &'a str,
    pub forward_reasoning_effort: bool,
}

impl Host for RelayHost<'_> {
    fn relay_token(&self) -> Option<&str> {
        Some(self.token)
    }

    fn uses_codex_responses(&self) -> bool {
        self.upstream_model.provider_id == "openai"
            && matches!(
                self.upstream_model.api.url.trim_end_matches('/'),
                "https://chatgpt.com/backend-api/codex" | "https://chatgpt.com/backend-api/codex/responses"
            )
    }

    fn forwards_reasoning_effort(&self) -> bool {
        self.forward_reasoning_effort
    }

    fn begin_usage(
        &self,
        _provider: &str,
        _model: &str,
    ) -> Option<agent_usage::native::NativeRequest> {
        None
    }

    fn authorize_model_request<'a>(
        &'a self,
        _model: &'a str,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<bool>> + Send + 'a>> {
        self.host.authorize_model_request(&self.upstream_model.api.id)
    }
}
