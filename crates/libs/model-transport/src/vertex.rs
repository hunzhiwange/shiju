//! Fixed Google Vertex destinations used by the gateway's bound ADC connections.

use axum::http::StatusCode;
use model_protocols::{
    ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolModelScope,
};
use reqwest::{Url, header};

pub fn valid_project(project: &str) -> bool {
    let bytes = project.as_bytes();
    (6..=30).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

pub fn valid_location(location: &str) -> bool {
    if location == "global" {
        return true;
    }
    let Some((continent, region)) = location.split_once('-') else {
        return false;
    };
    (2..=16).contains(&continent.len())
        && continent.bytes().all(|b| b.is_ascii_lowercase())
        && (2..=24).contains(&region.len())
        && region.as_bytes()[0].is_ascii_lowercase()
        && region.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && region.as_bytes().last().is_some_and(u8::is_ascii_digit)
}

pub struct Target {
    base: String,
    model: String,
    protocol: ModelProtocol,
}

impl Target {
    pub fn new(
        project: &str,
        location: &str,
        model: &str,
        protocol: ModelProtocol,
    ) -> Result<Self, StatusCode> {
        let model_segment = |s: &str| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_@.".contains(&b))
                && s != "."
                && s != ".."
        };
        let valid_model = match protocol {
            ModelProtocol::Gemini => model.starts_with("gemini-") && model_segment(model),
            ModelProtocol::Messages => model.starts_with("claude-") && model_segment(model),
            ModelProtocol::Chat => model
                .split_once('/')
                .is_some_and(|(publisher, id)| model_segment(publisher) && model_segment(id)),
            ModelProtocol::Responses => false,
        };
        if !valid_project(project) || !valid_location(location) || !valid_model {
            return Err(StatusCode::FORBIDDEN);
        }
        let hostname = if location == "global" {
            "aiplatform.googleapis.com".to_owned()
        } else {
            format!("{location}-aiplatform.googleapis.com")
        };
        Ok(Self {
            base: format!("https://{hostname}/v1/projects/{project}/locations/{location}"),
            model: model.into(),
            protocol,
        })
    }

    pub fn url(&self, streaming: bool) -> Url {
        let path = match (self.protocol, streaming) {
            (ModelProtocol::Gemini, false) => {
                format!("/publishers/google/models/{}:generateContent", self.model)
            }
            (ModelProtocol::Gemini, true) => {
                format!("/publishers/google/models/{}:streamGenerateContent?alt=sse", self.model)
            }
            (ModelProtocol::Messages, false) => {
                format!("/publishers/anthropic/models/{}:rawPredict", self.model)
            }
            (ModelProtocol::Messages, true) => {
                format!("/publishers/anthropic/models/{}:streamRawPredict", self.model)
            }
            (ModelProtocol::Chat, _) => "/endpoints/openapi/chat/completions".into(),
            (ModelProtocol::Responses, _) => unreachable!(),
        };
        Url::parse(&format!("{}{path}", self.base)).expect("validated Vertex target")
    }

    pub(super) fn model(&self) -> &str {
        &self.model
    }

    pub(super) fn authorize(
        &self,
        endpoint: &ProtocolEndpoint,
        url: &Url,
        bearer: &header::HeaderValue,
    ) -> Result<header::HeaderMap, StatusCode> {
        let unary = self.url(false);
        if endpoint.protocol != self.protocol
            || endpoint.authentication != (ProtocolAuthentication::OAuthBearer {})
            || endpoint.url != unary.as_str()
            || endpoint.deployment != endpoint.url
            || !matches!(&endpoint.models, ProtocolModelScope::Models { ids } if ids.as_slice() == [self.model()])
            || (*url != unary && *url != self.url(true))
        {
            return Err(StatusCode::FORBIDDEN);
        }

        let mut headers = header::HeaderMap::new();
        headers.insert(header::AUTHORIZATION, bearer.clone());
        Ok(headers)
    }
}

pub fn bearer(token: &str) -> Result<header::HeaderValue, StatusCode> {
    if token.is_empty() || token.len() > 16384 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let mut value = header::HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    value.set_sensitive(true);
    Ok(value)
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static FIXTURE: std::net::SocketAddr;
}

#[cfg(feature = "test-support")]
pub async fn with_loopback<T>(
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    FIXTURE.scope(address, test).await
}

#[cfg(feature = "test-support")]
pub fn fixture_url(url: Url) -> Url {
    match FIXTURE.try_with(|address| *address) {
        Ok(address) => {
            let mut fixture =
                Url::parse(&format!("http://{address}")).expect("loopback Vertex fixture");
            fixture.set_path(url.path());
            fixture.set_query(url.query());
            fixture
        }
        Err(_) => url,
    }
}

#[cfg(test)]
#[path = "vertex_tests.rs"]
mod tests;
