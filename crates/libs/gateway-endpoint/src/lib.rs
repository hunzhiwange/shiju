use vw_api_transport::id::{TenantScope, UserId};

#[derive(Debug, Clone)]
pub struct GatewayEndpoint {
    pub host: String,
    pub port: u16,
    pub auth: Option<GatewayAuth>,
    tenant_scope: TenantScope,
    user_id: UserId,
}

#[derive(Debug, Clone, Default)]
pub struct GatewayAuth {
    pub skey: Option<String>,
}

impl GatewayEndpoint {
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            auth: None,
            tenant_scope: TenantScope::default(),
            user_id: UserId::default(),
        }
    }

    pub fn with_auth(mut self, auth: GatewayAuth) -> Self {
        self.auth = Some(auth);
        self
    }

    pub fn with_tenant_scope(mut self, tenant_scope: TenantScope) -> Self {
        self.tenant_scope = tenant_scope;
        self
    }

    pub fn tenant_scope(&self) -> &TenantScope {
        &self.tenant_scope
    }

    pub fn with_user_id(mut self, user_id: UserId) -> Self {
        self.user_id = user_id;
        self
    }

    pub fn user_id(&self) -> &UserId {
        &self.user_id
    }

    pub fn normalized_host(&self) -> &str {
        let trimmed = self.host.trim();
        if trimmed.is_empty() { "127.0.0.1" } else { trimmed }
    }

    pub fn is_loopback(&self) -> bool {
        let host = self.normalized_host();
        host.eq_ignore_ascii_case("localhost")
            || host
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback())
    }

    pub fn base_url(&self) -> String {
        format!("http://{}:{}", self.normalized_host(), self.port)
    }

    pub fn describe(&self) -> String {
        format!("{}:{}", self.normalized_host(), self.port)
    }
}

#[cfg(test)]
#[path = "endpoint_tests.rs"]
mod endpoint_tests;
