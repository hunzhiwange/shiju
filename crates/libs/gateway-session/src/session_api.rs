use serde::de::DeserializeOwned;

use super::GatewaySessionClient;
use super::ui_load::{encode_session_path_segment};
use gateway_http::directory_query;
use vw_api_session::session::{
    GatewaySessionCreateBody, GatewaySessionDiffQuery, GatewaySessionForkBody,
    GatewaySessionMessageDeltaResponse, GatewaySessionMessageListQuery, GatewaySessionMessagePage,
    GatewaySessionMessagePageQuery, GatewaySessionPatchBody, GatewaySessionResetBody,
    GatewaySessionScopeBody, GatewaySessionSummarizeBody, GatewaySessionTitleGenerateBody,
    GatewaySessionTitleGenerateResponse, GatewaySessionTodoPutBody, GatewaySessionUiSummary,
    GatewaySubagentFollowupBody, GatewaySubagentInterruptBody, GatewaySubagentSummary,
};
use session_ui_types::{
    ChatSession, ChatSessionMeta, SessionMessageDelta, SessionMessageRecord,
};
use todo_types::Todo;

impl GatewaySessionClient {
    pub async fn session_list<T: DeserializeOwned>(
        &self,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.transport.get_json("/v1/session", &directory_query(directory)).await
    }

    pub async fn session_list_for_project<T: DeserializeOwned>(
        &self,
        project_id: &vw_api_transport::ProjectId,
    ) -> Result<T, String> {
        self.transport.get_json("/v1/session", &[("projectID".into(), project_id.0.clone())]).await
    }

    pub async fn session_status<T: DeserializeOwned>(
        &self,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.transport.get_json("/v1/session/status", &directory_query(directory)).await
    }

    pub async fn session_get<T: DeserializeOwned>(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.transport.get_json(&session_path(session_id)?, &directory_query(directory)).await
    }

    pub async fn session_children<T: DeserializeOwned>(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.transport.get_json(
            &format!("{}/children", session_path(session_id)?),
            &directory_query(directory),
        )
        .await
    }

    pub async fn session_subagents(
        &self,
        parent_id: &str,
        directory: Option<&str>,
    ) -> Result<Vec<GatewaySubagentSummary>, String> {
        self.transport
            .get_json(
                &format!("{}/subagents", session_path(parent_id)?),
                &directory_query(directory),
            )
            .await
    }

    pub async fn session_subagent_messages<T: DeserializeOwned>(
        &self,
        parent_id: &str,
        child_id: &str,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.transport
            .get_json(
                &format!("{}/messages", subagent_path(parent_id, child_id)?),
                &directory_query(directory),
            )
            .await
    }

    pub async fn session_subagent_history(
        &self, parent: &str, child: &str, directory: Option<&str>,
    ) -> Result<Vec<SessionMessageRecord>, String> {
        self.transport.get_json(&format!("{}/history", subagent_path(parent, child)?), &directory_query(directory)).await
    }

    pub async fn stream_subagent_chat(
        &self, parent: &str, child: &str, directory: Option<&str>, turn: u64,
        resume: Option<(&str, u64)>,
        mut on_event: impl FnMut(u64, gateway_chat_stream::GatewayChatStreamEvent) -> bool,
    ) -> Result<gateway_chat_stream::GatewayStreamAttemptResult, String> {
        let mut query = directory_query(directory);
        query.push(("turn".into(), turn.to_string()));
        if let Some((stream, after)) = resume {
            query.push(("stream".into(), stream.to_owned()));
            query.push(("after".into(), after.to_string()));
        }
        gateway_chat_stream::stream_json_sse(
            self.transport.endpoint(), &format!("{}/stream", subagent_path(parent, child)?), &query,
            move |frame| frame.id.is_none_or(|id| on_event(id, gateway_chat_stream::parse_stream_event(frame.data))),
        ).await
    }

    pub async fn session_subagent(
        &self,
        parent_id: &str,
        child_id: &str,
        directory: Option<&str>,
    ) -> Result<GatewaySubagentSummary, String> {
        self.transport.get_json(&subagent_path(parent_id, child_id)?, &directory_query(directory)).await
    }

    pub async fn session_subagent_followup(
        &self,
        parent_id: &str,
        child_id: &str,
        directory: Option<&str>,
        prompt: &str,
    ) -> Result<(), String> {
        self.transport.post_json(
            &format!("{}/followup", subagent_path(parent_id, child_id)?),
            &directory_query(directory),
            &GatewaySubagentFollowupBody { prompt: prompt.to_owned() },
        ).await
    }

    pub async fn session_subagent_interrupt(
        &self,
        parent_id: &str,
        child_id: &str,
        directory: Option<&str>,
        turn: u64,
    ) -> Result<(), String> {
        self.transport.post_json(
            &format!("{}/interrupt", subagent_path(parent_id, child_id)?),
            &directory_query(directory),
            &GatewaySubagentInterruptBody { turn },
        ).await
    }

    pub async fn session_messages<T: DeserializeOwned>(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.session_messages_query(
            session_id,
            &GatewaySessionMessageListQuery {
                directory: directory.map(ToOwned::to_owned),
                limit: None,
                cursor: None,
            },
        )
        .await
    }

    pub async fn session_ui_summary(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<GatewaySessionUiSummary, String> {
        self.transport.get_json(
            &format!("{}/ui/summary", session_path(session_id)?),
            &directory_query(directory),
        )
        .await
    }

    pub async fn session_message_page(
        &self,
        session_id: &str,
        query: &GatewaySessionMessagePageQuery,
    ) -> Result<GatewaySessionMessagePage<SessionMessageRecord>, String> {
        self.transport.get_json(
            &format!("{}/ui/messages", session_path(session_id)?),
            &session_message_page_query(query),
        )
        .await
    }

    pub async fn session_message_delta(
        &self,
        session_id: &str,
        directory: Option<&str>,
        delta: &SessionMessageDelta,
    ) -> Result<GatewaySessionMessageDeltaResponse, String> {
        self.transport.patch_json(
            &format!("{}/ui/messages", session_path(session_id)?),
            &directory_query(directory),
            delta,
        )
        .await
    }

    pub async fn session_messages_query<T: DeserializeOwned>(
        &self,
        session_id: &str,
        query: &GatewaySessionMessageListQuery,
    ) -> Result<T, String> {
        self.transport.get_json(
            &format!("{}/message", session_path(session_id)?),
            &session_message_list_query(query),
        )
        .await
    }

    pub async fn session_message_get<T: DeserializeOwned>(
        &self,
        session_id: &str,
        message_id: &str,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.transport.get_json(
            &format!(
                "{}/message/{}",
                session_path(session_id)?,
                required_encoded_id(message_id, "message")?
            ),
            &directory_query(directory),
        )
        .await
    }

    pub async fn session_message_part_update<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        session_id: &str,
        message_id: &str,
        part_id: &str,
        directory: Option<&str>,
        body: &B,
    ) -> Result<T, String> {
        self.transport.patch_json(
            &session_part_path(session_id, message_id, part_id)?,
            &directory_query(directory),
            body,
        )
        .await
    }

    pub async fn session_message_part_delete(
        &self,
        session_id: &str,
        message_id: &str,
        part_id: &str,
        directory: Option<&str>,
    ) -> Result<bool, String> {
        self.transport.delete_json(
            &session_part_path(session_id, message_id, part_id)?,
            &directory_query(directory),
            &serde_json::json!({}),
        )
        .await
    }

    pub async fn session_create<T: DeserializeOwned>(
        &self,
        directory: &str,
        body: &Option<GatewaySessionCreateBody>,
    ) -> Result<T, String> {
        self.transport.post_json("/v1/session", &directory_query(Some(directory)), body).await
    }

    pub async fn session_update<T: DeserializeOwned>(
        &self,
        session_id: &str,
        directory: Option<&str>,
        body: &GatewaySessionPatchBody,
    ) -> Result<T, String> {
        self.transport.patch_json(&session_path(session_id)?, &directory_query(directory), body).await
    }

    pub async fn session_delete(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<(), String> {
        self.transport.delete_empty(&session_path(session_id)?, &directory_query(directory)).await
    }

    pub async fn session_delete_archived(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<vw_api_session::session::ArchivedChatDeleteResponse, String> {
        self.transport.delete_json(
            &format!("{}/archived", session_path(session_id)?),
            &directory_query(directory),
            &serde_json::json!({}),
        )
        .await
    }

    pub async fn session_fork<T: DeserializeOwned>(
        &self,
        session_id: &str,
        directory: Option<&str>,
        body: &Option<GatewaySessionForkBody>,
    ) -> Result<T, String> {
        let path = format!("{}/fork", session_path(session_id)?);
        let builder = self.transport.client()
            .post(format!("{}{}", self.transport.endpoint().base_url(), path))
            .query(&directory_query(directory))
            .json(body);
        #[cfg(not(target_arch = "wasm32"))]
        let builder = builder.timeout(std::time::Duration::from_secs(270));
        let response = gateway_http::apply_request_context(builder, self.transport.endpoint())
            .send()
            .await
            .map_err(|error| gateway_http::transport_error("POST", self.transport.endpoint(), &path, error))?;
        gateway_http::parse_json_response("POST", self.transport.endpoint(), &path, response).await
    }

    pub async fn session_reset<T: DeserializeOwned>(
        &self,
        session_id: &str,
        directory: Option<&str>,
        body: &GatewaySessionResetBody,
    ) -> Result<T, String> {
        self.transport.post_json(
            &format!("{}/reset", session_path(session_id)?),
            &directory_query(directory),
            body,
        )
        .await
    }

    pub async fn session_summarize(
        &self,
        session_id: &str,
        directory: Option<&str>,
        body: &GatewaySessionSummarizeBody,
    ) -> Result<bool, String> {
        use gateway_http::{
            apply_request_context, log_request, parse_json_response, transport_error,
        };

        let path = format!("{}/summarize", session_path(session_id)?);
        let query = directory_query(directory);
        log_request("POST", self.transport.endpoint(), &path, &query, Some(body));
        let request = self.transport.client()
            .post(format!("{}{}", self.transport.endpoint().base_url(), path))
            .query(&query)
            .json(body);
        #[cfg(not(target_arch = "wasm32"))]
        let request = request
            .timeout(std::time::Duration::from_secs(gateway_chat_stream::STREAM_REQUEST_TIMEOUT_SECS));
        let response = apply_request_context(request, self.transport.endpoint())
            .send()
            .await
            .map_err(|err| transport_error("POST", self.transport.endpoint(), &path, err))?;
        parse_json_response("POST", self.transport.endpoint(), &path, response).await
    }

    pub async fn session_todo_update(
        &self,
        session_id: &str,
        directory: Option<&str>,
        body: &GatewaySessionTodoPutBody,
    ) -> Result<bool, String> {
        self.transport.put_json(
            &format!("{}/todo", session_path(session_id)?),
            &directory_query(directory),
            body,
        )
        .await
    }

    pub async fn session_todo_get(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<Vec<Todo>, String> {
        self.transport.get_json(&format!("{}/todo", session_path(session_id)?), &directory_query(directory))
            .await
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn session_todo_get_blocking(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<Vec<Todo>, String> {
        use gateway_http::get_json_blocking;

        get_json_blocking(
            self.transport.endpoint(),
            &format!("/v1/session/{session_id}/todo"),
            &directory_query(directory),
        )
    }

    pub async fn session_change_summary(
        &self,
        session_id: &str,
        query: &vw_api_session::GatewaySessionDiffQuery,
    ) -> Result<vw_api_session::GatewaySessionChangeSummary, String> {
        let pairs = session_change_query(query)?;
        self.transport.get_json(&format!("{}/changes/summary", session_path(session_id)?), &pairs).await
    }

    pub async fn session_change_details(
        &self,
        session_id: &str,
        query: &vw_api_session::GatewaySessionChangeDetailQuery,
    ) -> Result<vw_api_session::GatewaySessionChangeDetails, String> {
        let mut pairs = session_change_query(&query.query)?;
        if let Some(id) = &query.file_id {
            if id.trim().is_empty() {
                return Err("fileID must not be empty".into());
            }
            pairs.push(("fileID".into(), id.clone()));
        }

        self.transport.get_json(&format!("{}/changes/details", session_path(session_id)?), &pairs).await
    }

    pub async fn session_diff<T: DeserializeOwned>(
        &self,
        session_id: &str,
        query: &GatewaySessionDiffQuery,
    ) -> Result<T, String> {
        self.transport.get_json(&format!("{}/diff", session_path(session_id)?), &session_diff_query(query))
            .await
    }

    pub async fn session_ui_get(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<Option<ChatSession>, String> {
        let with_raw = self.session_ui_get_with_raw(session_id, directory).await?;
        Ok(with_raw.map(|loaded| loaded.session))
    }

    pub async fn session_ui_get_any(
        &self,
        session_id: &str,
    ) -> Result<Option<ChatSession>, String> {
        let with_raw = self.session_ui_get_any_with_raw(session_id).await?;
        Ok(with_raw.map(|loaded| loaded.session))
    }

    pub async fn session_ui_save(
        &self,
        session_id: &str,
        directory: Option<&str>,
        session: &ChatSession,
    ) -> Result<bool, String> {
        self.transport.put_json(
            &format!("{}/ui", session_path(session_id)?),
            &directory_query(directory),
            session,
        )
        .await
    }

    pub async fn session_ui_previews(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<ChatSessionMeta>, String> {
        self.transport.get_json("/v1/session/ui-previews", &directory_query(directory)).await
    }

    pub async fn session_preview_meta_get(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<Option<ChatSessionMeta>, String> {
        self.transport.get_json_with_404(
            &format!("{}/preview", session_path(session_id)?),
            &directory_query(directory),
        )
        .await
    }

    pub async fn session_path_get(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<Option<String>, String> {
        self.transport.get_json_with_404(
            &format!("{}/path", session_path(session_id)?),
            &directory_query(directory),
        )
        .await
    }

    pub async fn session_step_llm_raw_get(
        &self,
        session_id: &str,
        turn_id: &str,
        step_index: u32,
        directory: Option<&str>,
    ) -> Result<Option<serde_json::Value>, String> {
        let legacy_step_turn_id = format!("legacy-step-{step_index}");
        let request_turn_id = if turn_id.trim().is_empty() || turn_id == legacy_step_turn_id {
            "legacy"
        } else {
            turn_id
        };
        self.transport.get_json_with_404(
            &format!(
                "{}/turn/{}/step/{step_index}/llm-raw",
                session_path(session_id)?,
                required_encoded_id(request_turn_id, "turn")?
            ),
            &directory_query(directory),
        )
        .await
    }

    pub async fn session_archived_get(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<String>, String> {
        self.transport.get_json("/v1/session/archived", &directory_query(directory)).await
    }

    pub async fn session_archived_put(
        &self,
        directory: Option<&str>,
        ids: &[String],
    ) -> Result<bool, String> {
        let body: Vec<String> = ids.to_vec();
        self.transport.put_json("/v1/session/archived", &directory_query(directory), &body).await
    }

    pub async fn session_scope_get(
        &self,
        _directory: Option<&str>,
        _project_id: Option<&str>,
    ) -> Result<Option<String>, String> {
        self.transport.get_json_with_404("/v1/session/scope", &[]).await
    }

    pub async fn session_scope_put(&self, scope: Option<&str>) -> Result<bool, String> {
        let body = GatewaySessionScopeBody { scope: scope.map(|s| s.to_string()) };
        self.transport.put_json("/v1/session/scope", &[], &body).await
    }

    pub async fn session_title_generate(
        &self,
        session_id: &str,
        body: &GatewaySessionTitleGenerateBody,
    ) -> Result<GatewaySessionTitleGenerateResponse, String> {
        self.session_title_generate_in_directory(session_id, None, body).await
    }

    pub async fn session_title_generate_in_directory(
        &self,
        session_id: &str,
        directory: Option<&str>,
        body: &GatewaySessionTitleGenerateBody,
    ) -> Result<GatewaySessionTitleGenerateResponse, String> {
        self.transport.post_json(
            &format!("{}/title", session_path(session_id)?),
            &directory_query(directory),
            body,
        )
        .await
    }
}

fn subagent_path(parent_id: &str, child_id: &str) -> Result<String, String> {
    Ok(format!(
        "{}/subagents/{}",
        session_path(parent_id)?,
        required_encoded_id(child_id, "subagent session")?,
    ))
}

pub(super) fn session_path(session_id: &str) -> Result<String, String> {
    if session_id.trim().is_empty() {
        return Err("session id must not be empty".to_string());
    }
    Ok(format!("/v1/session/{}", encode_session_path_segment(session_id)))
}

fn required_encoded_id(value: &str, kind: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err(format!("{kind} id must not be empty"));
    }
    Ok(encode_session_path_segment(value))
}

fn session_part_path(session_id: &str, message_id: &str, part_id: &str) -> Result<String, String> {
    Ok(format!(
        "{}/message/{}/part/{}",
        session_path(session_id)?,
        required_encoded_id(message_id, "message")?,
        required_encoded_id(part_id, "part")?
    ))
}

fn session_message_list_query(query: &GatewaySessionMessageListQuery) -> Vec<(String, String)> {
    let mut pairs = directory_query(query.directory.as_deref());
    if let Some(limit) = query.limit {
        pairs.push(("limit".to_string(), limit.to_string()));
    }
    if let Some(cursor) = query.cursor.as_deref().filter(|value| !value.is_empty()) {
        pairs.push(("cursor".to_string(), cursor.to_string()));
    }
    pairs
}

fn session_message_page_query(query: &GatewaySessionMessagePageQuery) -> Vec<(String, String)> {
    let mut pairs = directory_query(query.directory.as_deref());
    if let Some(cursor) = query.cursor.as_deref().filter(|value| !value.is_empty()) {
        pairs.push(("cursor".to_string(), cursor.to_string()));
    }
    if let Some(limit) = query.limit {
        pairs.push(("limit".to_string(), limit.to_string()));
    }
    pairs.push((
        "direction".to_string(),
        match query.direction {
            vw_api_session::session::SessionMessagePageDirection::Older => "older".to_string(),
        },
    ));
    pairs
}

fn session_change_query(query: &GatewaySessionDiffQuery) -> Result<Vec<(String, String)>, String> {
    if query.message_id.as_deref().is_some_and(|id| id.trim().is_empty()) {
        return Err("messageID must not be empty".into());
    }
    Ok(session_diff_query(query))
}

fn session_diff_query(query: &GatewaySessionDiffQuery) -> Vec<(String, String)> {
    let mut pairs = directory_query(query.directory.as_deref());
    if let Some(message_id) = query.message_id.as_deref().filter(|value| !value.trim().is_empty()) {
        pairs.push(("messageID".to_string(), message_id.to_string()));
    }
    pairs
}

use vw_api_session::{
    CollaborationCatalog, CollaborationError, CollaborationRun, CollaborationSnapshot,
};

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub struct CollaborationRunPage {
    pub runs: Vec<CollaborationRun>,
    pub next_cursor: Option<String>,
}

#[derive(Debug)]
pub enum CollaborationClientError {
    Business(CollaborationError),
    Transport(String),
    Http(u16),
    InvalidResponse,
}

impl std::fmt::Display for CollaborationClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Business(reason) => write!(f, "collaboration rejected: {reason:?}"),
            Self::Transport(message) => f.write_str(message),
            Self::Http(status) => write!(f, "collaboration request failed: HTTP {status}"),
            Self::InvalidResponse => f.write_str("invalid collaboration response"),
        }
    }
}

impl std::error::Error for CollaborationClientError {}

fn collaboration_path(parent: &str, run: Option<&str>) -> Result<String, CollaborationClientError> {
    let segment = |id: &str| {
        if id.trim().is_empty() || matches!(id, "." | "..") {
            return Err(CollaborationClientError::Business(CollaborationError::InvalidInput));
        }
        Ok(encode_session_path_segment(id))
    };
    let mut path = format!("/v1/session/{}/collaborations", segment(parent)?);
    if let Some(run) = run {
        path.push('/');
        path.push_str(&segment(run)?);
    }
    Ok(path)
}

fn collaboration_query(
    directory: Option<&str>,
    cursor: Option<&str>,
    limit: u32,
) -> Vec<(String, String)> {
    let mut query = directory_query(directory);
    query.push(("limit".into(), limit.to_string()));
    if let Some(cursor) = cursor {
        query.push(("cursor".into(), cursor.to_owned()));
    }
    query
}

impl GatewaySessionClient {
    // Preserve typed rejection codes before the generic HTTP helpers flatten errors to strings.
    async fn collaboration_request<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
        stop_seq: Option<u64>,
    ) -> Result<T, CollaborationClientError> {
        use CollaborationClientError as Error;
        let endpoint = self.transport.endpoint();
        let url = format!("{}{path}", endpoint.base_url());
        let client = self.transport.client();
        let (method, request) = match stop_seq {
            Some(expected_seq) => {
                ("POST", client.post(url).json(&serde_json::json!({"expected_seq":expected_seq})))
            }
            None => ("GET", client.get(url)),
        };
        let transport =
            |err| Error::Transport(gateway_http::transport_error(method, endpoint, path, err));
        let response = gateway_http::apply_request_context(request.query(query), endpoint)
            .send()
            .await
            .map_err(transport)?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(transport)?;
        if !status.is_success() {
            #[derive(serde::Deserialize)]
            struct Rejection {
                #[serde(alias = "code")]
                error: CollaborationError,
            }
            return Err(match serde_json::from_slice::<Rejection>(&bytes) {
                Ok(reason) => Error::Business(reason.error),
                Err(_) => Error::Http(status.as_u16()),
            });
        }
        serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)
    }

    pub async fn collaboration_agents(
        &self,
        directory: Option<&str>,
    ) -> Result<CollaborationCatalog, CollaborationClientError> {
        self.collaboration_request(
            "/v1/chat/collaboration/agents",
            &directory_query(directory),
            None,
        )
        .await
    }

    pub async fn collaboration_runs(
        &self,
        directory: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CollaborationRunPage, CollaborationClientError> {
        self.collaboration_request(
            "/v1/chat/collaboration/runs",
            &collaboration_query(directory, cursor, limit),
            None,
        )
        .await
    }

    pub async fn session_collaborations(
        &self,
        parent: &str,
        directory: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CollaborationRunPage, CollaborationClientError> {
        self.collaboration_request(
            &collaboration_path(parent, None)?,
            &collaboration_query(directory, cursor, limit),
            None,
        )
        .await
    }

    pub async fn collaboration_snapshot(
        &self,
        parent: &str,
        run: &str,
        directory: Option<&str>,
    ) -> Result<CollaborationSnapshot, CollaborationClientError> {
        self.collaboration_request(
            &collaboration_path(parent, Some(run))?,
            &directory_query(directory),
            None,
        )
        .await
    }

    pub async fn stop_collaboration(
        &self,
        parent: &str,
        run: &str,
        directory: Option<&str>,
        expected_seq: u64,
    ) -> Result<CollaborationSnapshot, CollaborationClientError> {
        self.collaboration_request(
            &format!("{}/stop", collaboration_path(parent, Some(run))?),
            &directory_query(directory),
            Some(expected_seq),
        )
        .await
    }
}

#[cfg(test)]
#[path = "session_api_tests.rs"]
mod session_api_tests;
