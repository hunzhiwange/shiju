use gateway_http::apply_request_context;
use serde::{Serialize, de::DeserializeOwned};
use vw_api_types::cli_workbench::*;

use super::GatewayClient;

impl GatewayClient {
    pub fn with_workbench_employee(mut self, credential: Option<super::ShijuCredential>) -> Self {
        self.workbench_employee = credential;
        self
    }

    pub async fn cli_workbench_ssh_connections(&self) -> Result<SshConnections, CliWorkbenchError> {
        self.cli_workbench_request(reqwest::Method::GET, "/v1/cli-workbench/ssh", None::<&()>).await
    }

    pub async fn cli_workbench_change_ssh_connection(
        &self,
        change: &SshConnectionChange,
    ) -> Result<SshConnections, CliWorkbenchError> {
        self.cli_workbench_request(reqwest::Method::POST, "/v1/cli-workbench/ssh", Some(change)).await
    }

    pub async fn cli_workbench_projects(
        &self,
        preferred_directory: Option<&str>,
    ) -> Result<CliWorkbenchProjects, CliWorkbenchError> {
        let mut path = "/v1/cli-workbench/projects".to_owned();
        if let Some(directory) = preferred_directory {
            path.push_str("?directory=");
            path.push_str(&gateway_project::encode_path_segment(directory));
        }
        self.cli_workbench_request(reqwest::Method::GET, &path, None::<&()>).await
    }

    pub async fn cli_workbench_project_catalog(&self) -> Result<Vec<CliWorkbenchProject>, String> {
        let response: Result<CliWorkbenchProjects, _> = self
            .cli_workbench_request(
                reqwest::Method::GET,
                "/v1/cli-workbench/projects?catalog_only=true",
                None::<&()>,
            )
            .await;
        match response {
            Ok(mut snapshot) => {
                for project in &mut snapshot.projects {
                    project.sessions.clear();
                }
                Ok(snapshot.projects)
            }
            Err(error) if error.code == CliWorkbenchErrorCode::NotFound => {
                let client = gateway_project::GatewayProjectClient::new(self.transport().clone());
                let projects = client.project_list_all(self.endpoint().tenant_scope()).await?;
                Ok(projects.into_iter().map(|project| CliWorkbenchProject {
                        id: project.id.0,
                        name: project.name,
                        directory: project.directory,
                        sessions: Vec::new(),
                    }).collect())
            }
            Err(error) => Err(error.message),
        }
    }

    pub async fn cli_workbench_resolve_project(
        &self,
        directory: &str,
    ) -> Result<String, CliWorkbenchError> {
        self.cli_workbench_request(
            reqwest::Method::POST,
            "/v1/cli-workbench/projects/resolve",
            Some(&serde_json::json!({ "directory": directory })),
        )
        .await
    }

    pub async fn cli_workbench_registered_project(
        &self,
        directory: &str,
    ) -> Result<Option<String>, CliWorkbenchError> {
        let directory = gateway_project::encode_path_segment(directory);
        let path = format!("/v1/cli-workbench/projects?catalog_only=true&directory={directory}");
        let snapshot: CliWorkbenchProjects =
            self.cli_workbench_request(reqwest::Method::GET, &path, None::<&()>).await?;
        Ok(snapshot.preferred_project)
    }

    pub async fn cli_workbench_recovery(
        &self,
        project_id: &str,
    ) -> Result<CliWorkbenchRecovery, CliWorkbenchError> {
        let path = recovery_path(project_id);
        self.cli_workbench_request(reqwest::Method::GET, &path, None::<&()>).await
    }

    pub async fn cli_workbench_apply_recovery(
        &self,
        project_id: &str,
        action: &CliWorkbenchRecoveryAction,
    ) -> Result<CliWorkbenchRecovery, CliWorkbenchError> {
        let path = recovery_path(project_id);
        self.cli_workbench_request(reqwest::Method::POST, &path, Some(action)).await
    }

    pub async fn cli_workbench_list(
        &self,
        project_id: &str,
    ) -> Result<Vec<CliWorkbenchSession>, CliWorkbenchError> {
        self.cli_workbench_request(reqwest::Method::GET, &workbench_path(project_id), None::<&()>)
            .await
    }

    pub async fn cli_workbench_start(
        &self,
        project_id: &str,
        request: &StartCliWorkbenchSession,
    ) -> Result<CliWorkbenchSession, CliWorkbenchError> {
        self.cli_workbench_request(
            reqwest::Method::POST,
            &workbench_path(project_id),
            Some(request),
        )
        .await
    }

    pub async fn cli_workbench_native_options(
        &self,
        project_id: &str,
        session_id: &str,
        update: Option<&vw_api_acp_model::native_options::AcpNativeSessionUpdate>,
    ) -> Result<vw_api_acp_model::native_options::AcpNativeResponse, CliWorkbenchError> {
        let path = format!("{}/acp-native-options", session_path(project_id, session_id));
        let method = if update.is_some() { reqwest::Method::PUT } else { reqwest::Method::GET };
        self.cli_workbench_request(method, &path, update).await
    }

    pub async fn cli_workbench_stop(
        &self,
        project_id: &str,
        session_id: &str,
    ) -> Result<CliWorkbenchSession, CliWorkbenchError> {
        let path = format!("{}/stop", session_path(project_id, session_id));
        self.cli_workbench_request(reqwest::Method::POST, &path, None::<&()>).await
    }

    pub async fn cli_workbench_send(
        &self,
        project_id: &str,
        session_id: &str,
        request: &SendCliWorkbenchMessage,
    ) -> Result<CliWorkbenchMessage, CliWorkbenchError> {
        let path = format!("{}/messages", session_path(project_id, session_id));
        self.cli_workbench_request(reqwest::Method::POST, &path, Some(request)).await
    }

    pub async fn cli_workbench_receive(
        &self,
        project_id: &str,
        session_id: &str,
        request_id: &str,
    ) -> Result<CliWorkbenchMessage, CliWorkbenchError> {
        let path = message_path(project_id, session_id, request_id);
        self.cli_workbench_request(reqwest::Method::GET, &path, None::<&()>).await
    }

    pub async fn cli_workbench_subscribe(
        &self,
        project_id: &str,
        session_id: &str,
        request_id: &str,
        after_revision: u64,
    ) -> Result<CliWorkbenchMessage, CliWorkbenchError> {
        let path = format!(
            "{}/events?after_revision={after_revision}",
            message_path(project_id, session_id, request_id)
        );
        self.cli_workbench_request(reqwest::Method::GET, &path, None::<&()>).await
    }

    pub async fn cli_workbench_terminal_capability(
        &self,
    ) -> Result<CliWorkbenchTerminalCapability, CliWorkbenchError> {
        self.cli_workbench_request(
            reqwest::Method::GET,
            "/v1/cli-workbench/terminal-capability",
            None::<&()>,
        )
        .await
    }

    pub async fn cli_workbench_terminal_catalog(
        &self,
    ) -> Result<CliWorkbenchTerminalCapability, CliWorkbenchError> {
        self.cli_workbench_request(
            reqwest::Method::GET,
            "/v1/cli-workbench/terminal-capability?include_apps=true",
            None::<&()>,
        )
        .await
    }

    pub async fn cli_workbench_terminal_read(
        &self,
        project_id: &str,
        session_id: &str,
        cursor: u64,
    ) -> Result<CliWorkbenchTerminalOutput, CliWorkbenchError> {
        self.cli_workbench_terminal_poll(project_id, session_id, cursor, 0).await
    }

    pub async fn cli_workbench_terminal_poll(
        &self,
        project_id: &str,
        session_id: &str,
        cursor: u64,
        wait_ms: u64,
    ) -> Result<CliWorkbenchTerminalOutput, CliWorkbenchError> {
        let path = if wait_ms == 0 {
            format!("{}/terminal?cursor={cursor}", session_path(project_id, session_id))
        } else {
            format!(
                "{}/terminal?cursor={cursor}&wait_ms={wait_ms}",
                session_path(project_id, session_id)
            )
        };
        self.cli_workbench_request(reqwest::Method::GET, &path, None::<&()>).await
    }

    pub async fn cli_workbench_terminal_write(
        &self,
        project_id: &str,
        session_id: &str,
        input: &CliWorkbenchTerminalInput,
    ) -> Result<(), CliWorkbenchError> {
        let path = format!("{}/terminal", session_path(project_id, session_id));
        self.cli_workbench_request(reqwest::Method::POST, &path, Some(input)).await
    }

    pub async fn cli_workbench_drafts(
        &self,
        project_id: &str,
    ) -> Result<Vec<CliWorkbenchDraft>, CliWorkbenchError> {
        let path = format!("{}/drafts", workbench_path(project_id));
        self.cli_workbench_request(reqwest::Method::GET, &path, None::<&()>).await
    }

    pub async fn cli_workbench_resolve_draft(
        &self,
        project_id: &str,
        session_id: &str,
        request_id: &str,
        action: CliWorkbenchDraftAction,
    ) -> Result<CliWorkbenchMessage, CliWorkbenchError> {
        let request = gateway_project::encode_path_segment(request_id);
        let path = format!("{}/drafts/{request}", session_path(project_id, session_id));
        self.cli_workbench_request(reqwest::Method::POST, &path, Some(&action)).await
    }

    async fn cli_workbench_request<B: Serialize, T: DeserializeOwned>(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<T, CliWorkbenchError> {
        let endpoint = self.transport.endpoint();
        #[cfg(not(target_arch = "wasm32"))]
        let client = self.transport.native_transport().map_err(|_| {
            client_error(CliWorkbenchErrorCode::GatewayFailure, "workbench transport unavailable")
        })?;
        #[cfg(target_arch = "wasm32")]
        let client = self.transport.client();
        let mut request = client.request(method, format!("{}{path}", endpoint.base_url()));
        if let Some(credential) = &self.workbench_employee {
            if cfg!(target_arch = "wasm32") || !endpoint.is_loopback() {
                return Err(client_error(CliWorkbenchErrorCode::Unauthorized, "local gateway required"));
            }
            let mut header = reqwest::header::HeaderValue::from_str(credential.expose())
                .map_err(|_| client_error(CliWorkbenchErrorCode::Unauthorized, "invalid credential"))?;
            header.set_sensitive(true);
            request = request.header(super::SHIJU_CREDENTIAL_HEADER, header);
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = apply_request_context(request, endpoint).send().await.map_err(|_| {
            client_error(CliWorkbenchErrorCode::Disconnected, "gateway connection failed")
        })?;
        let status = response.status();
        if status.is_success() {
            return response.json().await.map_err(|_| {
                client_error(CliWorkbenchErrorCode::GatewayFailure, "invalid gateway response")
            });
        }
        Err(response.json().await.unwrap_or_else(|_| CliWorkbenchError {
            code: match status {
                reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
                    CliWorkbenchErrorCode::Unauthorized
                }
                reqwest::StatusCode::NOT_FOUND => CliWorkbenchErrorCode::NotFound,
                reqwest::StatusCode::BAD_REQUEST | reqwest::StatusCode::UNPROCESSABLE_ENTITY => {
                    CliWorkbenchErrorCode::InvalidRequest
                }
                _ => CliWorkbenchErrorCode::GatewayFailure,
            },
            message: format!("gateway returned HTTP {status}"),
        }))
    }
}

fn client_error(code: CliWorkbenchErrorCode, message: &str) -> CliWorkbenchError {
    CliWorkbenchError { code, message: message.into() }
}

fn recovery_path(project_id: &str) -> String {
    let project = gateway_project::encode_path_segment(project_id);
    format!("/v1/cli-workbench/recovery?project={project}")
}

fn workbench_path(project_id: &str) -> String {
    let project = gateway_project::encode_path_segment(project_id);
    format!("/v1/projects/{project}/cli-workbench/sessions")
}

fn session_path(project_id: &str, session_id: &str) -> String {
    let session = gateway_project::encode_path_segment(session_id);
    format!("{}/{session}", workbench_path(project_id))
}

fn message_path(project_id: &str, session_id: &str, request_id: &str) -> String {
    let request = gateway_project::encode_path_segment(request_id);
    format!("{}/messages/{request}", session_path(project_id, session_id))
}
