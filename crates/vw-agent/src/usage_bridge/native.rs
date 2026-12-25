#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use agent_usage::native::with_session;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use agent_usage::native::{ui_tokens, with_session};

pub(crate) struct NativeRequest;

impl NativeRequest {
    pub(crate) fn begin(
        provider: &str,
        model: &str,
        session: Option<&str>,
    ) -> Option<agent_usage::native::NativeRequest> {
        match Self::try_begin(provider, model, session) {
            Ok(request) => Some(request),
            Err(_) => {
                tracing::debug!("native usage observation denied: trusted local scope unavailable");
                None
            }
        }
    }

    fn try_begin(
        provider: &str,
        model: &str,
        session: Option<&str>,
    ) -> anyhow::Result<agent_usage::native::NativeRequest> {
        let tenant = crate::session::ui_store::explicit_tenant_scope()
            .ok_or_else(|| anyhow::anyhow!("usage requires explicit tenant"))?;
        let scope = agent_usage::context::local_scope(tenant);
        Ok(agent_usage::native::NativeRequest::begin(
            scope,
            super::context::local_host()?,
            super::context::database,
            provider,
            model,
            session,
        ))
    }
}
