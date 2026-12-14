use skill_market_types::{
    SkillMarketCategoryDto,
    SkillMarketCoordinateDto,
    SkillMarketSkillDetailDto,
    SkillMarketSkillDto,
    SkillMarketSkillFileDto,
    SkillMarketSkillLocatorDto,
    SkillMarketSkillPageDto,
    SkillMarketSkillQuery,
    SkillMarketSkillSetDetailDto,
    SkillMarketSkillSetPageDto,
    SkillMarketSourceDto,
};
use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use thiserror::Error;


#[cfg(not(target_arch = "wasm32"))]
pub trait SkillMarketProviderBounds: Send + Sync {}

#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + Sync> SkillMarketProviderBounds for T {}

#[cfg(target_arch = "wasm32")]
pub trait SkillMarketProviderBounds {}

#[cfg(target_arch = "wasm32")]
impl<T> SkillMarketProviderBounds for T {}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SkillMarketProviderError {
    #[error("skill market provider timed out")]
    Timeout,
    #[error("skill market upstream request failed: {0}")]
    Upstream(String),
    #[error("skill market response is invalid: {0}")]
    InvalidResponse(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillMarketArtifact {
    pub archive: Vec<u8>,
    pub proof: SkillMarketArtifactProof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillMarketArtifactProof {
    pub signed: bool,
    pub payload: String,
    pub signature_b64: String,
    pub content_hash: String,
    pub key_id: String,
    pub public_key_b64: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillMarketSkillSetVerificationPolicy {
    TransportAndAudit,
    Unsupported(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillMarketSkillSetMemberArtifact {
    pub coordinate: SkillMarketCoordinateDto,
    pub artifact: SkillMarketArtifact,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillMarketSkillSetArtifact {
    pub source: String,
    pub slug: String,
    pub verification: SkillMarketSkillSetVerificationPolicy,
    pub archive: Vec<u8>,
    pub members: Vec<SkillMarketSkillSetMemberArtifact>,
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait SkillMarketProvider: SkillMarketProviderBounds {
    fn source(&self) -> &SkillMarketSourceDto;

    async fn recommended(&self) -> Result<Vec<SkillMarketSkillDto>, SkillMarketProviderError>;

    async fn skills(
        &self,
        query: &SkillMarketSkillQuery,
    ) -> Result<SkillMarketSkillPageDto, SkillMarketProviderError>;

    async fn categories(&self) -> Result<Vec<SkillMarketCategoryDto>, SkillMarketProviderError>;

    async fn skill_detail(
        &self,
        locator: &SkillMarketSkillLocatorDto,
    ) -> Result<SkillMarketSkillDetailDto, SkillMarketProviderError>;

    async fn skill_file(
        &self,
        locator: &SkillMarketSkillLocatorDto,
    ) -> Result<SkillMarketSkillFileDto, SkillMarketProviderError>;

    async fn skill_artifact(
        &self,
        coordinate: &SkillMarketCoordinateDto,
    ) -> Result<SkillMarketArtifact, SkillMarketProviderError>;

    async fn skill_sets(
        &self,
        query: &SkillMarketSkillQuery,
    ) -> Result<SkillMarketSkillSetPageDto, SkillMarketProviderError>;

    async fn skill_set_detail(
        &self,
        source: &str,
        slug: &str,
    ) -> Result<SkillMarketSkillSetDetailDto, SkillMarketProviderError>;

    async fn skill_set_artifact(
        &self,
        source: &str,
        slug: &str,
    ) -> Result<SkillMarketSkillSetArtifact, SkillMarketProviderError> {
        let _ = (source, slug);
        Err(SkillMarketProviderError::InvalidResponse(
            "skill-set installation is not supported by this source".to_string(),
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SkillMarketRegistryError {
    #[error("invalid skill market source key: {0}")]
    InvalidSourceKey(String),
    #[error("skill market source is already registered: {0}")]
    DuplicateSource(String),
    #[error("unsupported skill market source: {0}")]
    UnknownSource(String),
}

#[derive(Default)]
pub struct SkillMarketProviderRegistry {
    providers: BTreeMap<String, Arc<dyn SkillMarketProvider>>,
}

impl SkillMarketProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_default_sources() -> Result<Self, SkillMarketProviderError> {
        let mut registry = Self::new();
        let provider = Arc::new(super::skillhub::SkillHubProvider::new()?);
        registry.register(provider).map_err(|_| {
            SkillMarketProviderError::InvalidResponse(
                "failed to register the default SkillHub source".to_string(),
            )
        })?;
        Ok(registry)
    }

    pub fn register(
        &mut self,
        provider: Arc<dyn SkillMarketProvider>,
    ) -> Result<(), SkillMarketRegistryError> {
        let source = provider.source().source.as_str();
        if !is_stable_source_key(source) {
            return Err(SkillMarketRegistryError::InvalidSourceKey(source.to_string()));
        }
        if self.providers.contains_key(source) {
            return Err(SkillMarketRegistryError::DuplicateSource(source.to_string()));
        }
        self.providers.insert(source.to_string(), provider);
        Ok(())
    }

    pub fn resolve(
        &self,
        source: &str,
    ) -> Result<Arc<dyn SkillMarketProvider>, SkillMarketRegistryError> {
        self.providers
            .get(source)
            .cloned()
            .ok_or_else(|| SkillMarketRegistryError::UnknownSource(source.to_string()))
    }

    pub fn sources(&self) -> Vec<SkillMarketSourceDto> {
        self.providers.values().map(|provider| provider.source().clone()).collect()
    }
}

fn is_stable_source_key(source: &str) -> bool {
    !source.is_empty()
        && source
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && source.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && source.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod provider_tests;
