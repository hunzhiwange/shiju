use agent_security::SecurityPolicy;
use std::sync::Arc;

mod config;
mod execution;
mod response;
mod validation;

pub use config::ComputerUseConfig;

#[derive(Clone)]
pub(crate) struct ComputerUseClient {
    security: Arc<SecurityPolicy>,

    allowed_domains: Vec<String>,

    session_name: Option<String>,

    config: ComputerUseConfig,
}

impl ComputerUseClient {
    pub(crate) fn new(
        security: Arc<SecurityPolicy>,
        allowed_domains: Vec<String>,
        session_name: Option<String>,
        config: ComputerUseConfig,
    ) -> Self {
        Self { security, allowed_domains, session_name, config }
    }
}
#[cfg(test)]
mod tests;
