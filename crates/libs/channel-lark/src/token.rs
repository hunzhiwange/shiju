use super::LarkChannel;
use super::constants::{
    LARK_DEFAULT_TOKEN_TTL, LARK_INVALID_ACCESS_TOKEN_CODE, LARK_TOKEN_REFRESH_SKEW,
};
use base64::Engine;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub(crate) struct CachedTenantToken {
    pub(crate) value: String,
    pub(crate) refresh_after: Instant,
}

pub(crate) fn extract_lark_response_code(body: &serde_json::Value) -> Option<i64> {
    body.get("code").and_then(|c| c.as_i64())
}

fn is_lark_invalid_access_token(body: &serde_json::Value) -> bool {
    extract_lark_response_code(body) == Some(LARK_INVALID_ACCESS_TOKEN_CODE)
}

pub(crate) fn should_refresh_lark_tenant_token(
    status: reqwest::StatusCode,
    body: &serde_json::Value,
) -> bool {
    status == reqwest::StatusCode::UNAUTHORIZED || is_lark_invalid_access_token(body)
}

pub(crate) fn extract_lark_token_ttl_seconds(body: &serde_json::Value) -> u64 {
    let Some(value) = body.get("expire").or_else(|| body.get("expires_in")) else {
        return LARK_DEFAULT_TOKEN_TTL.as_secs();
    };

    if let Some(ttl) = value.as_i64() {
        return u64::try_from(ttl.max(1)).unwrap_or(1);
    }

    value.as_u64().unwrap_or(LARK_DEFAULT_TOKEN_TTL.as_secs()).max(1)
}

pub(crate) fn next_token_refresh_deadline(now: Instant, ttl_seconds: u64) -> Instant {
    let ttl = Duration::from_secs(ttl_seconds.max(1));
    let refresh_in = ttl.checked_sub(LARK_TOKEN_REFRESH_SKEW).unwrap_or(Duration::from_secs(1));
    now + refresh_in
}

pub(crate) fn sanitize_lark_body(body: &serde_json::Value) -> String {
    agent_providers::sanitize_api_error(&body.to_string())
}

pub(crate) fn ensure_lark_send_success(
    status: reqwest::StatusCode,
    body: &serde_json::Value,
    context: &str,
) -> anyhow::Result<()> {
    if !status.is_success() {
        let sanitized = sanitize_lark_body(body);
        anyhow::bail!("Lark send failed {context}: status={status}, body={sanitized}");
    }

    let code = extract_lark_response_code(body)
        .ok_or_else(|| anyhow::anyhow!("Lark send unconfirmed {context}: missing response code"))?;
    if code != 0 {
        let sanitized = sanitize_lark_body(body);
        anyhow::bail!("Lark send failed {context}: code={code}, body={sanitized}");
    }

    Ok(())
}

impl LarkChannel {
    pub(crate) fn resolved_bot_open_id(&self) -> Option<String> {
        self.resolved_bot_open_id.read().ok().and_then(|guard| guard.clone())
    }

    pub(crate) fn set_resolved_bot_open_id(&self, open_id: Option<String>) {
        if let Ok(mut guard) = self.resolved_bot_open_id.write() {
            *guard = open_id;
        }
    }

    pub(crate) async fn fetch_image_marker(&self, image_key: &str) -> anyhow::Result<String> {
        if image_key.trim().is_empty() {
            anyhow::bail!("empty image_key");
        }

        let mut token = self.get_tenant_access_token().await?;
        let mut retried = false;
        let url = self.image_download_url(image_key);

        loop {
            let response = self
                .http_client()
                .get(&url)
                .header("Authorization", format!("Bearer {token}"))
                .send()
                .await?;

            let status = response.status();
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string);
            let body = response.bytes().await?;

            if status.is_success() {
                if body.is_empty() {
                    anyhow::bail!("image payload is empty");
                }
                let media_type = content_type
                    .as_deref()
                    .and_then(|value| value.split(';').next())
                    .map(str::trim)
                    .filter(|value| value.starts_with("image/"))
                    .unwrap_or("image/png");
                let encoded = base64::engine::general_purpose::STANDARD.encode(body);
                return Ok(format!("[IMAGE:data:{media_type};base64,{encoded}]"));
            }

            let parsed = serde_json::from_slice::<serde_json::Value>(&body)
                .unwrap_or(serde_json::Value::Null);
            if !retried && should_refresh_lark_tenant_token(status, &parsed) {
                self.invalidate_token().await;
                token = self.get_tenant_access_token().await?;
                retried = true;
                continue;
            }

            anyhow::bail!(
                "Lark image download failed: status={status}, body={}",
                agent_providers::sanitize_api_error(&String::from_utf8_lossy(&body))
            );
        }
    }

    async fn post_message_reaction_with_token(
        &self,
        message_id: &str,
        token: &str,
        emoji_type: &str,
    ) -> anyhow::Result<reqwest::Response> {
        let url = self.message_reaction_url(message_id);
        let body = serde_json::json!({
            "reaction_type": {
                "emoji_type": emoji_type
            }
        });

        let response = self
            .http_client()
            .post(&url)
            .header("Authorization", format!("Bearer {token}"))
            .header("Content-Type", "application/json; charset=utf-8")
            .json(&body)
            .send()
            .await?;

        Ok(response)
    }

    pub(crate) async fn try_add_ack_reaction(&self, message_id: &str, emoji_type: &str) {
        if message_id.is_empty() {
            return;
        }

        let mut token = match self.get_tenant_access_token().await {
            Ok(token) => token,
            Err(err) => {
                tracing::warn!("Lark: failed to fetch token for reaction: {err}");
                return;
            }
        };

        let mut retried = false;
        loop {
            let response =
                match self.post_message_reaction_with_token(message_id, &token, emoji_type).await {
                    Ok(resp) => resp,
                    Err(err) => {
                        tracing::warn!("Lark: failed to add reaction for {message_id}: {err}");
                        return;
                    }
                };

            if response.status().as_u16() == 401 && !retried {
                self.invalidate_token().await;
                token = match self.get_tenant_access_token().await {
                    Ok(new_token) => new_token,
                    Err(err) => {
                        tracing::warn!(
                            "Lark: failed to refresh token for reaction on {message_id}: {err}"
                        );
                        return;
                    }
                };
                retried = true;
                continue;
            }

            if !response.status().is_success() {
                let status = response.status();
                let err_body = response.text().await.unwrap_or_default();
                let sanitized = agent_providers::sanitize_api_error(&err_body);
                tracing::warn!(
                    "Lark: add reaction failed for {message_id}: status={status}, body={sanitized}"
                );
                return;
            }

            let payload: serde_json::Value = match response.json().await {
                Ok(v) => v,
                Err(err) => {
                    tracing::warn!("Lark: add reaction decode failed for {message_id}: {err}");
                    return;
                }
            };

            let code = payload.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
            if code != 0 {
                let msg = payload.get("msg").and_then(|v| v.as_str()).unwrap_or("unknown error");
                tracing::warn!("Lark: add reaction returned code={code} for {message_id}: {msg}");
            }
            return;
        }
    }

    pub(crate) async fn get_tenant_access_token(&self) -> anyhow::Result<String> {
        {
            let cached = self.tenant_token.read().await;
            if let Some(ref token) = *cached {
                if Instant::now() < token.refresh_after {
                    return Ok(token.value.clone());
                }
            }
        }

        let url = self.tenant_access_token_url();
        let body = serde_json::json!({
            "app_id": self.app_id,
            "app_secret": self.app_secret,
        });

        let resp = self.http_client().post(&url).json(&body).send().await?;
        let status = resp.status();
        let data: serde_json::Value = resp.json().await?;

        if !status.is_success() {
            let sanitized = sanitize_lark_body(&data);
            anyhow::bail!(
                "Lark tenant_access_token request failed: status={status}, body={sanitized}"
            );
        }

        let code = data.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
        if code != 0 {
            let msg = data.get("msg").and_then(|m| m.as_str()).unwrap_or("unknown error");
            anyhow::bail!("Lark tenant_access_token failed: {msg}");
        }

        let token = data
            .get("tenant_access_token")
            .and_then(|t| t.as_str())
            .ok_or_else(|| anyhow::anyhow!("missing tenant_access_token in response"))?
            .to_string();

        let ttl_seconds = extract_lark_token_ttl_seconds(&data);
        let refresh_after = next_token_refresh_deadline(Instant::now(), ttl_seconds);

        {
            let mut cached = self.tenant_token.write().await;
            *cached = Some(CachedTenantToken { value: token.clone(), refresh_after });
        }

        Ok(token)
    }

    pub(crate) async fn invalidate_token(&self) {
        let mut cached = self.tenant_token.write().await;
        *cached = None;
    }

    async fn fetch_bot_open_id_with_token(
        &self,
        token: &str,
    ) -> anyhow::Result<(reqwest::StatusCode, serde_json::Value)> {
        let resp = self
            .http_client()
            .get(self.bot_info_url())
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await?;
        let status = resp.status();
        let body = resp.json::<serde_json::Value>().await.unwrap_or_else(|_| serde_json::json!({}));
        Ok((status, body))
    }

    async fn refresh_bot_open_id(&self) -> anyhow::Result<Option<String>> {
        let token = self.get_tenant_access_token().await?;
        let (status, body) = self.fetch_bot_open_id_with_token(&token).await?;

        let body = if should_refresh_lark_tenant_token(status, &body) {
            self.invalidate_token().await;
            let refreshed = self.get_tenant_access_token().await?;
            let (retry_status, retry_body) = self.fetch_bot_open_id_with_token(&refreshed).await?;
            if !retry_status.is_success() {
                let sanitized = sanitize_lark_body(&retry_body);
                anyhow::bail!(
                    "Lark bot info request failed after token refresh: status={retry_status}, body={sanitized}"
                );
            }
            retry_body
        } else {
            if !status.is_success() {
                let sanitized = sanitize_lark_body(&body);
                anyhow::bail!("Lark bot info request failed: status={status}, body={sanitized}");
            }
            body
        };

        let code = body.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
        if code != 0 {
            let sanitized = sanitize_lark_body(&body);
            anyhow::bail!("Lark bot info failed: code={code}, body={sanitized}");
        }

        let bot_open_id = body
            .pointer("/bot/open_id")
            .or_else(|| body.pointer("/data/bot/open_id"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned);

        self.set_resolved_bot_open_id(bot_open_id.clone());
        Ok(bot_open_id)
    }

    pub(crate) async fn ensure_bot_open_id(&self) {
        if !self.mention_only || self.resolved_bot_open_id().is_some() {
            return;
        }

        match self.refresh_bot_open_id().await {
            Ok(Some(open_id)) => {
                tracing::info!("Lark: resolved bot open_id: {open_id}");
            }
            Ok(None) => {
                tracing::warn!(
                    "Lark: bot open_id missing from /bot/v3/info response; mention_only group messages will be ignored"
                );
            }
            Err(err) => {
                tracing::warn!(
                    "Lark: failed to resolve bot open_id: {err}; mention_only group messages will be ignored"
                );
            }
        }
    }

    pub(crate) async fn send_text_once(
        &self,
        url: &str,
        token: &str,
        body: &serde_json::Value,
    ) -> anyhow::Result<(reqwest::StatusCode, serde_json::Value)> {
        let resp = self
            .http_client()
            .post(url)
            .header("Authorization", format!("Bearer {token}"))
            .header("Content-Type", "application/json; charset=utf-8")
            .json(body)
            .timeout(Duration::from_secs(30))
            .send()
            .await?;
        let status = resp.status();
        let raw = resp.text().await?;
        let parsed = serde_json::from_str::<serde_json::Value>(&raw)
            .unwrap_or_else(|_| serde_json::json!({ "raw": raw }));
        Ok((status, parsed))
    }
}

#[cfg(test)]
#[path = "token_tests.rs"]
mod token_tests;
