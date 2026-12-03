//! Native login uses the same management authentication and tenant context as account flows.
use super::agent_apps_auth_flow::send_auth_request;
use super::{AgentAppsAuthCredentials, AgentAppsAuthError, GatewayAppAuthClient};
use reqwest::{Method, StatusCode};
use vw_api_app_auth::{
    AuthErrorCode, AuthService, KimiWindowsLoginRequest, KimiWindowsLoginTerminal,
};

impl GatewayAppAuthClient {
    /// Explicit user action; no supplier-advertised command is accepted by this API.
    pub async fn kimi_windows_login_start(
        &self,
        host_id: &str,
        credentials: &AgentAppsAuthCredentials<'_>,
        input: &KimiWindowsLoginRequest,
    ) -> Result<KimiWindowsLoginTerminal, AgentAppsAuthError> {
        let request = self.auth_management_request(
            Method::POST,
            &["kimi", "windows-terminal"],
            host_id,
            AuthService::KimiOauth,
            credentials,
        )?;
        send_auth_request(request.json(input), StatusCode::CREATED)
            .await?
            .json()
            .await
            .map_err(|_| AgentAppsAuthError::Decode)
    }

    /// Display challenge output only in the user's current authorization interaction.
    pub async fn kimi_windows_login_read(
        &self,
        host_id: &str,
        credentials: &AgentAppsAuthCredentials<'_>,
        id: &str,
    ) -> Result<KimiWindowsLoginTerminal, AgentAppsAuthError> {
        let request = self.auth_management_request(
            Method::GET,
            &["kimi", "windows-terminal", terminal_id(id)?],
            host_id,
            AuthService::KimiOauth,
            credentials,
        )?;
        send_auth_request(request, StatusCode::OK)
            .await?
            .json()
            .await
            .map_err(|_| AgentAppsAuthError::Decode)
    }

    /// Request contained process-tree cleanup; poll until a terminal phase is returned.
    pub async fn kimi_windows_login_cancel(
        &self,
        host_id: &str,
        credentials: &AgentAppsAuthCredentials<'_>,
        id: &str,
    ) -> Result<(), AgentAppsAuthError> {
        let request = self.auth_management_request(
            Method::DELETE,
            &["kimi", "windows-terminal", terminal_id(id)?],
            host_id,
            AuthService::KimiOauth,
            credentials,
        )?;
        send_auth_request(request, StatusCode::ACCEPTED).await?;
        Ok(())
    }
}

fn terminal_id(id: &str) -> Result<&str, AgentAppsAuthError> {
    if id.is_empty()
        || id.len() > 64
        || !id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(AgentAppsAuthError::Request(AuthErrorCode::InvalidInput));
    }
    Ok(id)
}

#[cfg(test)]
#[path = "kimi_windows_login_tests.rs"]
mod tests;
