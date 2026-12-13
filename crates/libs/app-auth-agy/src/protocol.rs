use super::{
    flow::AuthAccountScope,
    response::{read_json_limited, valid_token},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Request, StatusCode};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;
use vw_api_app_auth::AuthErrorCode;
use vw_api_transport::TimestampMs;

const CLIENT_ID: &str = "1071006060591-tmhssin2h21lcre235vtolojh4g403ep.apps.googleusercontent.com";
const CLIENT_SECRET_PARTS: [&str; 2] = ["GOCSPX-", "K58FWR486LdLJ1mLB8sXC4z6qDAf"];
const TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
const MAX_TOKEN_RESPONSE_BYTES: usize = 64 * 1024;
pub(super) const KEYCHAIN_ITEM_NOT_FOUND: i32 = -25300;

pub(super) const MANAGED_SERVICE: &str = "shiju.agy.oauth";

pub(super) fn token_client() -> Result<Client, AuthErrorCode> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| AuthErrorCode::ExecutionHostUnavailable)
}

pub(super) async fn post_token(
    client: &Client,
    grant: &[(&str, &str)],
    route: impl FnOnce(&mut Request),
) -> Result<TokenResponse, AuthErrorCode> {
    let client_secret = CLIENT_SECRET_PARTS.concat();
    let mut form = grant.to_vec();
    form.extend([("client_id", CLIENT_ID), ("client_secret", client_secret.as_str())]);
    let mut request = client
        .post(TOKEN_ENDPOINT)
        .form(&form)
        .build()
        .map_err(|_| AuthErrorCode::UpstreamFailure)?;
    route(&mut request);
    let response = client.execute(request).await.map_err(|_| AuthErrorCode::UpstreamFailure)?;
    if !response.status().is_success() {
        if response.status() == StatusCode::BAD_REQUEST {
            let error: TokenError = read_json_limited(response, MAX_TOKEN_RESPONSE_BYTES).await?;
            if error.error == "invalid_grant" {
                return Err(AuthErrorCode::ReauthRequired);
            }
        }
        return Err(AuthErrorCode::UpstreamFailure);
    }
    read_json_limited(response, MAX_TOKEN_RESPONSE_BYTES).await
}

#[derive(Deserialize)]
struct TokenError {
    error: String,
}

#[derive(Deserialize)]
pub(super) struct TokenResponse {
    pub(super) access_token: String,
    pub(super) token_type: Option<String>,
    pub(super) expires_in: Option<i64>,
    pub(super) refresh_token: Option<String>,
    pub(super) id_token: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Identity {
    pub(super) sub: String,
}

pub(super) fn token_expiry(
    now: TimestampMs,
    expires_in: Option<i64>,
) -> Result<(i64, String), AuthErrorCode> {
    let expires_in = expires_in.unwrap_or(3599);
    let expiry = expires_in
        .checked_mul(1000)
        .filter(|duration| *duration > 0)
        .and_then(|duration| now.0.checked_add(duration))
        .and_then(chrono::DateTime::from_timestamp_millis)
        .ok_or(AuthErrorCode::UpstreamFailure)?;
    Ok((expires_in, expiry.to_rfc3339_opts(chrono::SecondsFormat::Micros, false)))
}

pub(super) fn token_identity(id_token: &str) -> Option<Identity> {
    let mut jwt = id_token.split('.');
    jwt.next().filter(|part| !part.is_empty())?;
    let claims = jwt.next()?;
    jwt.next().filter(|part| !part.is_empty())?;
    if jwt.next().is_some() {
        return None;
    }
    let decoded = URL_SAFE_NO_PAD.decode(claims.trim_end_matches('=')).ok()?;
    let identity: Identity = serde_json::from_slice(&decoded).ok()?;
    (valid_token(&identity.sub) && identity.sub.len() <= 255).then_some(identity)
}

pub(super) fn account_id_for(
    scope: AuthAccountScope<'_>,
    subject: &str,
) -> Result<String, AuthErrorCode> {
    let identity =
        serde_json::to_vec(&(scope.tenant, scope.principal, scope.host, scope.service, subject))
            .map_err(|_| AuthErrorCode::ExecutionHostUnavailable)?;
    Ok(URL_SAFE_NO_PAD.encode(Sha256::digest(identity)))
}
