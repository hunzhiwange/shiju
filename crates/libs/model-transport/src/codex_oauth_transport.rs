//! Official Codex OAuth wire boundary. Account lifecycle stays with the auth owner.
use axum::http::StatusCode;

/// Never send an official account token to a provider-configured third party.
pub fn validate_url(url: &reqwest::Url) -> Result<(), StatusCode> {
    if url.scheme() != "https"
        || url.host_str() != Some("chatgpt.com")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(),
            "/backend-api/codex/responses" | "/backend-api/codex/responses/compact")
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(())
}
