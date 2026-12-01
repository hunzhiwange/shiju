//! Azure API-key routing for a single trusted resource and API version.

use model_protocols::{ModelProtocol, ProtocolAuthentication};
use reqwest::Url;

#[derive(Clone)]
pub struct AzureKeyTarget(Url);

impl AzureKeyTarget {
    pub fn new(mut origin: Url, version: &str) -> Option<Self> {
        let host = origin.host_str()?;
        let resource = host
            .strip_suffix(".openai.azure.com")
            .or_else(|| host.strip_suffix(".services.ai.azure.com"))?;
        if !valid_resource(resource)
            || origin.scheme() != "https"
            || origin.path() != "/"
            || origin.port().is_some()
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.query().is_some()
            || origin.fragment().is_some()
            || !valid_version(version)
        {
            return None;
        }
        origin.query_pairs_mut().append_pair("api-version", version);
        Some(Self(origin))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn origin(&self) -> &Url {
        &self.0
    }

    pub fn inventory(&self) -> Url {
        let mut url = self.0.clone();
        url.set_path("/openai/deployments");
        url.set_query(Some("api-version=2022-12-01"));
        url
    }

    pub fn operation(&self, protocol: ModelProtocol, deployment: &str) -> Option<Url> {
        if !valid_deployment(deployment) {
            return None;
        }
        let mut url = self.0.clone();
        let v1 = url.query() == Some("api-version=v1");
        let path = match protocol {
            ModelProtocol::Chat if v1 => "/openai/v1/chat/completions".into(),
            ModelProtocol::Chat => format!("/openai/deployments/{deployment}/chat/completions"),
            ModelProtocol::Responses if v1 => "/openai/v1/responses".into(),
            ModelProtocol::Responses => "/openai/responses".into(),
            ModelProtocol::Messages
                if v1 && url.host_str()?.ends_with(".services.ai.azure.com") =>
            {
                url.set_query(None);
                "/anthropic/v1/messages".into()
            }
            _ => return None,
        };
        url.set_path(&path);
        Some(url)
    }

    pub fn authentication(protocol: ModelProtocol) -> ProtocolAuthentication {
        let header = if protocol == ModelProtocol::Messages { "x-api-key" } else { "api-key" };
        ProtocolAuthentication::ApiKeyHeader { name: header.into() }
    }
}

pub fn valid_resource(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

pub fn valid_deployment(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !matches!(name, "." | "..")
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

fn valid_version(version: &str) -> bool {
    version == "v1" || {
        let date = version.strip_suffix("-preview").unwrap_or(version);
        date.len() == 10 && chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
    }
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static FIXTURE_ORIGIN: Url;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    let origin = Url::parse(&format!("http://{address}")).unwrap();
    FIXTURE_ORIGIN.scope(origin, test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback(url: &mut Url) {
    if let Ok(mut fixture) = FIXTURE_ORIGIN.try_with(Clone::clone) {
        fixture.set_path(url.path());
        fixture.set_query(url.query());
        *url = fixture;
    }
}
