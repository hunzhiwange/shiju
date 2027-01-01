use vw_api_acp_model::native_options::{AcpNativeDraftRequest, AcpNativeResponse, AcpNativeSessionUpdate};
use std::collections::HashMap;

use serde::{Deserialize};
use serde_json::Value;

use super::GatewaySessionClient;
use gateway_http::directory_query;
use session_ui_types::{
    ChatSession, ChatSessionStep,
};

#[derive(Debug, Clone, Deserialize)]
struct SessionStepWithRaw {
    #[serde(flatten)]
    step: ChatSessionStep,
    #[serde(default)]
    llm_raw: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
struct ChatSessionWithRaw {
    pub id: String,
    #[serde(default)]
    pub agent_binding: Option<vw_api_chat_identity::SessionAgentIdentity>,
    pub title: String,
    #[serde(default)]
    pub messages: Vec<session_ui_types::ChatMessage>,
    #[serde(default)]
    pub message_ids: Vec<Option<String>>,
    #[serde(default)]
    pub calls: Vec<Value>,
    #[serde(default)]
    pub steps: Vec<SessionStepWithRaw>,
    #[serde(default)]
    pub llm_raw_step_indices: Vec<u32>,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub updated_ms: u64,
}

#[derive(Debug, Deserialize)]
struct StreamStopResponse {
    cancelled: bool,
}

#[derive(Debug, Clone)]
pub struct SessionUiLoadResult {
    pub session: ChatSession,
    pub agent_binding: Option<vw_api_chat_identity::SessionAgentIdentity>,
    pub step_llm_raw: HashMap<(String, String, u32), Value>,
    pub llm_raw_step_indices: Vec<(String, String, u32)>,
}

impl From<ChatSessionWithRaw> for SessionUiLoadResult {
    fn from(value: ChatSessionWithRaw) -> Self {
        let mut step_llm_raw = HashMap::new();
        let session_id = value.id.clone();
        let steps = value
            .steps
            .into_iter()
            .map(|mut step| {
                step.step.turn_id =
                    step.step.turn_id.take().filter(|turn_id| !turn_id.trim().is_empty());
                if let Some(raw) = step.llm_raw {
                    let turn_id = step
                        .step
                        .turn_id
                        .clone()
                        .unwrap_or_else(|| format!("legacy-step-{}", step.step.index));
                    step_llm_raw.insert((session_id.clone(), turn_id, step.step.index), raw);
                }
                step.step
            })
            .collect::<Vec<_>>();
        let llm_raw_step_indices = steps
            .iter()
            .filter(|step| value.llm_raw_step_indices.contains(&step.index))
            .map(|step| {
                let turn_id =
                    step.turn_id.clone().unwrap_or_else(|| format!("legacy-step-{}", step.index));
                (session_id.clone(), turn_id, step.index)
            })
            .collect();
        let session = ChatSession {
            id: value.id,
            title: value.title,
            messages: value.messages,
            message_ids: value.message_ids,
            calls: value.calls,
            steps,
            created_ms: value.created_ms,
            updated_ms: value.updated_ms,
        };
        Self { session, agent_binding: value.agent_binding, step_llm_raw, llm_raw_step_indices }
    }
}

impl GatewaySessionClient {
    pub async fn acp_native_draft(
        &self,
        form: &str,
        request: &AcpNativeDraftRequest,
    ) -> Result<AcpNativeResponse, String> {
        self.transport
            .post_json("/v1/acp-native-draft", &[("form".into(), form.into())], request)
            .await
    }

    pub async fn acp_native_options(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<AcpNativeResponse, String> {
        let mut query = directory_query(directory);
        query.push(("native".into(), "true".into()));
        self.transport.get_json(&format!("{}/acp-options", session_path(session_id)?), &query).await
    }

    pub async fn acp_native_update(
        &self,
        session_id: &str,
        directory: Option<&str>,
        update: &AcpNativeSessionUpdate,
    ) -> Result<AcpNativeResponse, String> {
        let mut query = directory_query(directory);
        query.push(("native".into(), "true".into()));
        self.transport
            .put_json(&format!("{}/acp-options", session_path(session_id)?), &query, update)
            .await
    }

    pub async fn acp_model_source_capabilities(
        &self,
        agent: &str,
    ) -> Result<vw_api_acp_model::acp_session::AcpSessionOptions, String> {
        let path = format!("/v1/acp-model-source/{}", encode_session_path_segment(agent));
        self.transport.get_json(&path, &[]).await
    }

    pub async fn acp_session_model_source(
        &self,
        session_id: &str,
        directory: Option<&str>,
        update: &vw_api_acp_model::acp_model_source::AcpModelSourceUpdate,
    ) -> Result<vw_api_acp_model::acp_session::AcpSessionOptions, String> {
        let path = format!("{}/acp-model-source", session_path(session_id)?);
        let query = directory_query(directory);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let endpoint = self.transport.endpoint();
            gateway_http::log_request("PUT", endpoint, &path, &query, Some(update));
            let request = self.transport.client()
                .put(format!("{}{}", endpoint.base_url(), path))
                .query(&query)
                .json(update)
                .timeout(std::time::Duration::from_secs(155));
            let response = gateway_http::apply_request_context(request, endpoint)
                .send()
                .await
                .map_err(|err| gateway_http::transport_error("PUT", endpoint, &path, err))?;
            gateway_http::parse_json_response("PUT", endpoint, &path, response).await
        }
        #[cfg(target_arch = "wasm32")]
        self.transport.put_json(&path, &query, update).await
    }

    pub async fn validate_acp_model_source(
        &self,
        directory: &str,
        update: &vw_api_acp_model::acp_model_source::AcpModelSourceUpdate,
    ) -> Result<vw_api_acp_model::acp_session::AcpSessionOptions, String> {
        let path = format!("/v1/acp-model-source/{}", encode_session_path_segment(&update.agent));
        self.transport.post_json(&path, &directory_query(Some(directory)), &update.selection).await
    }

    pub async fn acp_session_options(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<vw_api_acp_model::acp_session::AcpSessionOptions, String> {
        self.transport.get_json(
            &format!("{}/acp-options", session_path(session_id)?),
            &directory_query(directory),
        )
        .await
    }

    pub async fn session_set_full_access(
        &self,
        session_id: &str,
        directory: Option<&str>,
        full_access: bool,
    ) -> Result<bool, String> {
        self.transport.put_json(
            &format!("{}/full-access", session_path(session_id)?),
            &directory_query(directory),
            &full_access,
        )
        .await
    }
    pub async fn acp_session_select(
        &self,
        session_id: &str,
        directory: Option<&str>,
        selection: &vw_api_acp_model::acp_session::AcpSessionSelection,
    ) -> Result<vw_api_acp_model::acp_session::AcpSessionOptions, String> {
        self.transport.put_json(
            &format!("{}/acp-options", session_path(session_id)?),
            &directory_query(directory),
            selection,
        )
        .await
    }

    pub async fn stop_pending_collaboration(
        &self,
        request_id: &str,
        directory: Option<&str>,
        parent: Option<&str>,
    ) -> Result<bool, String> {
        let path = format!(
            "/v1/chat/collaboration/stream/{}/stop",
            encode_session_path_segment(required_stream_request_id(request_id)?)
        );
        let response: StreamStopResponse = self.transport.post_json(
            &path,
            &directory_query(directory),
            &serde_json::json!({ "parent_session_id": parent }),
        ).await?;
        Ok(response.cancelled)
    }

    pub async fn chat_stream_stop(&self, request_id: &str) -> Result<bool, String> {
        let path = format!(
            "/v1/chat/stream/{}/stop",
            encode_session_path_segment(required_stream_request_id(request_id)?)
        );
        let response: StreamStopResponse =
            self.transport.post_json(&path, &[], &serde_json::json!({})).await?;
        Ok(response.cancelled)
    }

    pub async fn session_ui_get_with_raw(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<Option<SessionUiLoadResult>, String> {
        let loaded = self.transport
            .get_json_with_404::<ChatSessionWithRaw>(
                &format!("{}/ui", session_path(session_id)?),
                &directory_query(directory),
            )
            .await?;
        Ok(loaded.map(SessionUiLoadResult::from))
    }

    pub async fn session_ui_get_without_raw(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<Option<SessionUiLoadResult>, String> {
        let loaded = self.transport
            .get_json_with_404::<ChatSessionWithRaw>(
                &format!("{}/ui/without-raw", session_path(session_id)?),
                &directory_query(directory),
            )
            .await?;
        Ok(loaded.map(SessionUiLoadResult::from))
    }

    pub async fn session_ui_get_any_with_raw(
        &self,
        session_id: &str,
    ) -> Result<Option<SessionUiLoadResult>, String> {
        let loaded = self.transport
            .get_json_with_404::<ChatSessionWithRaw>(
                &format!("{}/any", session_path(session_id)?),
                &[],
            )
            .await?;
        Ok(loaded.map(SessionUiLoadResult::from))
    }
}

fn required_stream_request_id(request_id: &str) -> Result<&str, String> {
    if request_id.trim().is_empty() {
        return Err("stream request id must not be empty".to_string());
    }
    Ok(request_id)
}

pub(super) fn encode_session_path_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}


use super::session_api::session_path;
