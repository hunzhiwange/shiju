use super::*;
use app_auth_core::browser_callback::{CallbackChallenge, CallbackCode};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Response, Url};
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use serde::de::DeserializeOwned;

const ISSUER: &str = "https://auth.openai.com";
const AUTHORIZE: &str = "/api/accounts/authorize";
const TOKEN: &str = "/api/accounts/oauth/token";
const REVOKE: &str = "/api/accounts/oauth/revoke";
const JWKS: &str = "/.well-known/jwks.json";
const DYNAMIC_CLIENT: &str = "dynamic_agent_client";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";

pub(super) struct OAuth {
    client: Client,
    issuer: String,
    api: String,
}

impl OAuth {
    pub(super) fn new() -> Result<Self, ApiError> {
        #[cfg(any(test, feature = "model-connection-test-support"))]
        if let Some(fixture) = local().fixture {
            return Self::with_endpoints(&fixture.issuer, &fixture.api);
        }
        Self::with_endpoints(ISSUER, API_BASE)
    }

    pub(super) fn with_endpoints(issuer: &str, api: &str) -> Result<Self, ApiError> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| unavailable())?;
        Ok(Self { client, issuer: issuer.into(), api: api.into() })
    }

    pub(super) fn authorize(
        &self,
        host: &str,
        redirect: &str,
        nonce: &str,
        challenge: &CallbackChallenge,
        returning: Option<&Returning>,
    ) -> String {
        let mut url =
            Url::parse(&format!("{}{AUTHORIZE}", self.issuer)).expect("pinned ChatGPT issuer");
        let mut query = url.query_pairs_mut();
        query.extend_pairs([
            ("client_id", returning.map_or(DYNAMIC_CLIENT, |grant| grant.client_id.as_str())),
            ("ext_agent_host_id", host),
            ("response_type", "code"),
            ("redirect_uri", redirect),
            ("scope", SCOPES),
            ("resource", API_BASE),
            ("state", &challenge.state),
            ("nonce", nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge.challenge),
        ]);
        if let Some(grant) = returning {
            if let Some(token) = grant.id_token.as_deref() {
                query.append_pair("id_token_hint", token);
            }
            if grant.request_consent {
                query.append_pair("prompt", "consent");
            }
        } else {
            query.append_pair("agent_name_hint", "ShiJu");
        }
        drop(query);
        url.into()
    }

    pub(super) async fn exchange(
        &self,
        attempt: &Attempt,
        callback: CallbackCode,
    ) -> Result<ChatGptCredential, AuthErrorCode> {
        let client_id = match (&attempt.returning, callback.client_id) {
            (Some(grant), None) => grant.client_id.clone(),
            (Some(grant), Some(id)) if id == grant.client_id => id,
            (None, Some(id)) if valid_client_id(&id) => id,
            _ => return Err(AuthErrorCode::IdentityMismatch),
        };
        let tokens = self
            .tokens([
                ("grant_type", "authorization_code"),
                ("client_id", &client_id),
                ("code", &callback.code),
                ("code_verifier", &callback.verifier),
                ("redirect_uri", &attempt.redirect),
                ("resource", API_BASE),
            ])
            .await?;
        let id_token = tokens.id_token.ok_or(AuthErrorCode::IdentityMismatch)?;
        let signing_keys = self
            .client
            .get(format!("{}{JWKS}", self.issuer))
            .send()
            .await
            .map_err(|_| AuthErrorCode::UpstreamFailure)?;
        if !signing_keys.status().is_success() {
            return Err(AuthErrorCode::UpstreamFailure);
        }
        let keys: Keys = decode(signing_keys).await?;
        let subject = identity(&id_token, &keys, &self.issuer, &client_id, &attempt.nonce)?;
        if attempt.returning.as_ref().is_some_and(|current| current.subject != subject) {
            return Err(AuthErrorCode::IdentityMismatch);
        }
        Ok(ChatGptCredential {
            client_id,
            subject,
            generation: Uuid::new_v4().to_string(),
            id_token: Some(id_token),
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            scopes: tokens.scope.unwrap_or_default(),
            expires_at: tokens.expires_at,
        })
    }

    pub(super) async fn refresh(&self, id: &str, token: &str) -> Result<Tokens, AuthErrorCode> {
        self.tokens([
            ("grant_type", "refresh_token"),
            ("client_id", id),
            ("refresh_token", token),
            ("resource", API_BASE),
        ])
        .await
    }

    async fn tokens<const N: usize>(
        &self,
        parameters: [(&str, &str); N],
    ) -> Result<Tokens, AuthErrorCode> {
        let response = self.post_form(TOKEN, &parameters).await?;
        if response.status().is_client_error() {
            let error: serde_json::Value = decode(response).await?;
            if error["error"] == "invalid_grant" {
                return Err(AuthErrorCode::ReauthRequired);
            }
            return Err(AuthErrorCode::AuthorizationDenied);
        }
        if !response.status().is_success() {
            return Err(AuthErrorCode::UpstreamFailure);
        }
        let reply: TokenReply = decode(response).await?;
        let expires_at = TimestampMs(now_ms().saturating_add(
            reply.expires_in.unwrap_or_default().clamp(0, 3600).saturating_mul(1000),
        ));
        if reply.access_token.is_some()
            && (reply
                .token_type
                .as_deref()
                .is_none_or(|value| !value.eq_ignore_ascii_case("bearer"))
                || reply.expires_in.is_none_or(|seconds| seconds <= 0))
            || [&reply.access_token, &reply.refresh_token, &reply.id_token]
                .into_iter()
                .flatten()
                .any(|token| !opaque(token, 16_384))
        {
            return Err(AuthErrorCode::UpstreamFailure);
        }
        Ok(Tokens {
            access_token: reply.access_token,
            refresh_token: reply.refresh_token,
            id_token: reply.id_token,
            scope: reply.scope,
            expires_at,
        })
    }

    pub(super) async fn revoke(&self, id: &str, token: &str) -> Result<(), ApiError> {
        let parameters =
            [("client_id", id), ("token", token), ("token_type_hint", "refresh_token")];
        let revoke = || self.post_form(REVOKE, &parameters);
        if revoke().await.is_ok_and(|response| response.status().is_success()) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        if revoke().await.is_ok_and(|response| response.status().is_success()) {
            return Ok(());
        }
        Err(ApiError {
            status: StatusCode::BAD_GATEWAY,
            message: "Signed out locally. ChatGPT could not confirm remote revocation.".into(),
        })
    }

    async fn post_form(
        &self,
        path: &str,
        parameters: &[(&str, &str)],
    ) -> Result<Response, AuthErrorCode> {
        let mut form = Url::parse("https://auth.openai.com/").expect("valid form encoder URL");
        form.query_pairs_mut().extend_pairs(parameters.iter().copied());
        let body = form.query().unwrap_or_default().to_owned();
        self.client
            .post(format!("{}{path}", self.issuer))
            .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|_| AuthErrorCode::UpstreamFailure)
    }

    pub(super) async fn models(&self, bearer: &str) -> Result<BTreeSet<String>, ApiError> {
        let response = super::super::fetch_openai_account_models(|| {
            self.client
                .get(format!("{}/models", self.api))
                .bearer_auth(bearer)
        })
        .await
        .map_err(|_| auth_error(AuthErrorCode::UpstreamFailure))?;
        if !response.status().is_success() {
            return Err(ApiError {
                status: if response.status().is_client_error() {
                    response.status()
                } else {
                    StatusCode::BAD_GATEWAY
                },
                message: "ChatGPT model catalog unavailable".into(),
            });
        }
        let models: Models = decode(response).await.map_err(auth_error)?;
        Ok(models
            .models
            .into_iter()
            .filter(|model| {
                model.visibility == "list"
                    && model.supported_in_api != Some(false)
                    && valid_id(&model.slug)
            })
            .map(|model| model.slug)
            .collect())
    }
}

#[derive(Deserialize)]
struct Models {
    models: Vec<Model>,
}

#[derive(Deserialize)]
struct Model {
    slug: String,
    visibility: String,
    supported_in_api: Option<bool>,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: Option<String>,
    refresh_token: Option<String>,
    id_token: Option<String>,
    token_type: Option<String>,
    scope: Option<String>,
    expires_in: Option<i64>,
}

pub(super) struct Tokens {
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub scope: Option<String>,
    pub expires_at: TimestampMs,
}

#[derive(Deserialize)]
struct Keys {
    keys: Vec<Key>,
}

#[derive(Deserialize)]
struct Key {
    kid: String,
    kty: String,
    alg: Option<String>,
    #[serde(rename = "use")]
    use_for: Option<String>,
    n: Option<String>,
    e: Option<String>,
}

#[derive(Deserialize)]
struct JwtHeader {
    alg: String,
    kid: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    Single(String),
    Multiple(Vec<String>),
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    iss: String,
    aud: Audience,
    azp: Option<String>,
    nonce: String,
    exp: i64,
    iat: i64,
    nbf: Option<i64>,
}

fn identity(
    token: &str,
    keys: &Keys,
    issuer: &str,
    client_id: &str,
    nonce: &str,
) -> Result<String, AuthErrorCode> {
    let invalid = AuthErrorCode::IdentityMismatch;
    let (signing_input, signature) = token.rsplit_once('.').ok_or(invalid)?;
    let (header, claims) = signing_input.split_once('.').ok_or(invalid)?;
    let header: JwtHeader = decode_part(header).ok_or(invalid)?;
    if header.alg != "RS256" || !opaque(&header.kid, 256) {
        return Err(invalid);
    }
    let mut matching = keys.keys.iter().filter(|key| key.kid == header.kid);
    let key = matching.next().ok_or(invalid)?;
    if matching.next().is_some()
        || key.kty != "RSA"
        || key.alg.as_deref().is_some_and(|alg| alg != "RS256")
        || key.use_for.as_deref().is_some_and(|usage| usage != "sig")
    {
        return Err(invalid);
    }
    let n = URL_SAFE_NO_PAD.decode(key.n.as_deref().ok_or(invalid)?).map_err(|_| invalid)?;
    let e = URL_SAFE_NO_PAD.decode(key.e.as_deref().ok_or(invalid)?).map_err(|_| invalid)?;
    let signature = URL_SAFE_NO_PAD.decode(signature).map_err(|_| invalid)?;
    RsaPublicKeyComponents { n, e }
        .verify(&RSA_PKCS1_2048_8192_SHA256, signing_input.as_bytes(), &signature)
        .map_err(|_| invalid)?;
    let claims: Claims = decode_part(claims).ok_or(invalid)?;
    let audience_valid = match &claims.aud {
        Audience::Single(id) => id == client_id,
        Audience::Multiple(ids) => {
            ids.iter().any(|id| id == client_id)
                && (ids.len() == 1 || claims.azp.as_deref() == Some(client_id))
        }
    };
    let now = now_ms() / 1000;
    if claims.iss != issuer
        || !audience_valid
        || claims.azp.as_deref().is_some_and(|id| id != client_id)
        || claims.nonce != nonce
        || claims.exp <= now
        || claims.iat > now + 5
        || claims.nbf.is_some_and(|time| time > now + 5)
        || !opaque(&claims.sub, 1024)
    {
        return Err(invalid);
    }
    Ok(claims.sub)
}

fn decode_part<T: DeserializeOwned>(part: &str) -> Option<T> {
    let bytes = URL_SAFE_NO_PAD.decode(part).ok()?;
    serde_json::from_slice(&bytes).ok()
}

async fn decode<T: DeserializeOwned>(mut response: Response) -> Result<T, AuthErrorCode> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| AuthErrorCode::UpstreamFailure)? {
        if chunk.len() > 1_048_576 - bytes.len() {
            return Err(AuthErrorCode::UpstreamFailure);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| AuthErrorCode::UpstreamFailure)
}

fn opaque(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && value.bytes().all(|byte| byte.is_ascii_graphic())
}

pub(super) fn valid_client_id(id: &str) -> bool {
    id.strip_prefix("oaiapp_").is_some_and(|suffix| {
        opaque(suffix, 200)
            && suffix
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    })
}
