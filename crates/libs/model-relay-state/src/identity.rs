use vw_api_transport::id::TenantScope;

#[derive(Clone, PartialEq, Eq)]
pub struct RelayIdentity {
    pub tenant: TenantScope,
    pub project: String,
    pub session: String,
    pub provider: String,
    pub model: String,
    pub generation: u64,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ConnectionRelayIdentity {
    pub relay: RelayIdentity,
    pub connection_id: String,
    pub revision: String,
}
