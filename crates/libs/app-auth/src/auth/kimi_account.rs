mod binding;
mod native;
mod usage;

use super::{
    copilot::{read_json_limited, utc_now},
    credential_file::{AccountCredential, CredentialFileStore, KimiCredential},
    credential_lease::CredentialLease,
    flow::AuthAccountScope,
    kimi::KimiDeviceAuth,
};
use crate::providers::{
    kimi,
    live::{
        commit::{ExecutionHostId, ProviderTransactions},
        write_guard::WriteError,
    },
};
use app_auth_core::response::send;
pub(crate) use app_auth_kimi::binding::binding_region;
use app_auth_kimi::binding::oauth_slot;
use app_auth_kimi::protocol::{
    CLIENT_ID, MAX_RESPONSE_BYTES, MAX_TOKEN_LIFETIME, endpoints, identify, identity_field,
    seconds, token,
};
use native::NativeSlot;
use reqwest::{Request, StatusCode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{path::Path, sync::Arc};
use {
    vw_api_app_auth::AuthErrorCode, vw_api_app_auth::AuthRegion, vw_api_app_auth::AuthService,
    vw_api_app_identity::AppId, vw_api_transport::TimestampMs,
};

pub struct KimiAccountTarget<'a> {
    pub scope: AuthAccountScope<'a>,
    pub account_id: &'a str,
    pub region: AuthRegion,
    pub identity_sha256: [u8; 32],
}

pub struct KimiNativeTarget<'a> {
    pub home: &'a Path,
    pub transactions: &'a Arc<ProviderTransactions>,
    pub provider_id: &'a str,
}

impl KimiDeviceAuth {
    async fn resolve_native(
        &self,
        slot: &NativeSlot,
        original: &Value,
        saved: &KimiCredential,
        identity: [u8; 32],
        route: &mut impl FnMut(&mut Request),
    ) -> Result<Value, AuthErrorCode> {
        let now = utc_now()?.0 / 1_000;
        let expires = expiry(original)?;
        let refresh =
            token(original, "refresh_token").map_err(|_| AuthErrorCode::ReauthRequired)?;
        let access = token(original, "access_token").map_err(|_| AuthErrorCode::ReauthRequired)?;
        let same_grant = shares_grant(original, saved);
        let device = if same_grant {
            saved.device_id.clone()
        } else {
            if expires <= now {
                return Err(AuthErrorCode::ReauthRequired);
            }
            slot.device_id()?
        };
        let buffer = (original["expires_in"].as_i64().unwrap_or_default() / 2).max(300);
        if expires.saturating_sub(now) >= buffer {
            self.verify_identity(saved.region, &device, identity, access, route).await?;
            return Ok(original.clone());
        }
        if !same_grant {
            self.verify_identity(saved.region, &device, identity, access, route).await?;
        }
        if slot.read()? != *original {
            return Err(AuthErrorCode::Conflict);
        }

        let refreshed = self.refresh_native(saved.region, &device, original, refresh, route).await;
        let current = slot.read()?;
        if current != *original {
            let current_access =
                token(&current, "access_token").map_err(|_| AuthErrorCode::ReauthRequired)?;
            let current_refresh =
                token(&current, "refresh_token").map_err(|_| AuthErrorCode::ReauthRequired)?;
            if current_refresh == refresh || expiry(&current)? <= expires.max(utc_now()?.0 / 1_000)
            {
                return Err(AuthErrorCode::Conflict);
            }
            self.verify_identity(saved.region, &device, identity, current_access, route).await?;
            return Ok(current);
        }
        let refreshed = match refreshed {
            Ok(refreshed) => refreshed,
            Err(AuthErrorCode::ReauthRequired) => {
                let mut revoked = original.clone();
                revoked["access_token"] = json!("");
                revoked["refresh_token"] = json!("");
                revoked["expires_at"] = json!(0);
                revoked["expires_in"] = json!(0);
                slot.replace(original, &revoked)?;
                return Err(AuthErrorCode::ReauthRequired);
            }
            Err(error) => return Err(error),
        };
        self.verify_identity(
            saved.region,
            &device,
            identity,
            token(&refreshed, "access_token")?,
            route,
        )
        .await?;
        slot.replace(original, &refreshed)?;
        Ok(refreshed)
    }

    async fn refresh_native(
        &self,
        region: AuthRegion,
        device: &str,
        original: &Value,
        refresh: &str,
        route: &mut impl FnMut(&mut Request),
    ) -> Result<Value, AuthErrorCode> {
        let region = endpoints(region);
        let response = send(
            &self.client,
            identify(self.client.post(format!("{}/api/oauth/token", region.oauth)), device).form(
                &[
                    ("client_id", CLIENT_ID),
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh),
                ],
            ),
            route,
        )
        .await?;
        let status = response.status();
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            return Err(AuthErrorCode::ReauthRequired);
        }
        let payload: Value = read_json_limited(response, MAX_RESPONSE_BYTES).await?;
        if status == StatusCode::BAD_REQUEST && payload["error"] == "invalid_grant" {
            return Err(AuthErrorCode::ReauthRequired);
        }
        if status != StatusCode::OK {
            return Err(AuthErrorCode::UpstreamFailure);
        }
        let lifetime = seconds(&payload, "expires_in", None, MAX_TOKEN_LIFETIME)?;
        let mut refreshed = original.clone();
        refreshed["access_token"] = json!(token(&payload, "access_token")?);
        refreshed["refresh_token"] = json!(token(&payload, "refresh_token")?);
        refreshed["expires_at"] = json!(utc_now()?.0 / 1_000 + lifetime as i64);
        refreshed["expires_in"] = json!(lifetime);
        for field in ["scope", "token_type"] {
            if let Some(value) = payload[field].as_str() {
                refreshed[field] = json!(value);
            }
        }
        Ok(refreshed)
    }

    async fn verify_identity(
        &self,
        region: AuthRegion,
        device: &str,
        expected: [u8; 32],
        access: &str,
        route: &mut impl FnMut(&mut Request),
    ) -> Result<(), AuthErrorCode> {
        let region = endpoints(region);
        let response = send(
            &self.client,
            identify(self.client.get(format!("{}/me", region.api)), device).bearer_auth(access),
            route,
        )
        .await?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED => return Err(AuthErrorCode::ReauthRequired),
            _ => return Err(AuthErrorCode::UpstreamFailure),
        }
        let me: Value = read_json_limited(response, MAX_RESPONSE_BYTES).await?;
        let subject = identity_field(&me["user_id"])
            .or_else(|| identity_field(&me["id"]))
            .ok_or(AuthErrorCode::UpstreamFailure)?;
        let actual: [u8; 32] =
            Sha256::digest(format!("{}:{subject}", region.identity_prefix)).into();
        if actual != expected {
            return Err(AuthErrorCode::IdentityMismatch);
        }
        Ok(())
    }
}

fn shares_grant(native: &Value, saved: &KimiCredential) -> bool {
    native["access_token"] == saved.access_token.as_str()
        && native["refresh_token"] == saved.refresh_token.as_str()
}

fn save_rotated_grant(
    lease: &CredentialLease,
    slot: &NativeSlot,
    saved: KimiCredential,
    current: &Value,
) -> Result<(), AuthErrorCode> {
    let expires_at =
        expiry(current)?.checked_mul(1_000).ok_or(AuthErrorCode::StorageUnavailable)?;
    if slot.read()? != *current {
        return Err(AuthErrorCode::Conflict);
    }
    lease
        .save(&AccountCredential::KimiOauth(KimiCredential {
            access_token: token(current, "access_token")?.to_owned(),
            refresh_token: token(current, "refresh_token")?.to_owned(),
            expires_at: TimestampMs(expires_at),
            ..saved
        }))
        .map_err(|_| AuthErrorCode::StorageUnavailable)
}

fn expiry(tokens: &Value) -> Result<i64, AuthErrorCode> {
    tokens["expires_at"].as_i64().filter(|expiry| *expiry > 0).ok_or(AuthErrorCode::ReauthRequired)
}

fn write_error(error: WriteError) -> AuthErrorCode {
    match error {
        WriteError::Conflict | WriteError::Recovered => AuthErrorCode::Conflict,
        WriteError::InvalidResource => AuthErrorCode::InvalidInput,
        WriteError::Io => AuthErrorCode::StorageUnavailable,
    }
}
