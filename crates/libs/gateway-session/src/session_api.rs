//! 会话协议 API 与路径查询构造。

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
    /// 列出目录上下文下的会话集合。
    ///
    /// 该方法保持返回值泛型化，以兼容不同调用方对列表结构的反序列化需求。
    pub async fn session_list<T: DeserializeOwned>(
        &self,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.transport.get_json("/v1/session", &directory_query(directory)).await
    }

    /// 列出同一项目下各工作树中的会话。
    pub async fn session_list_for_project<T: DeserializeOwned>(
        &self,
        project_id: &vw_api_transport::ProjectId,
    ) -> Result<T, String> {
        self.transport.get_json("/v1/session", &[("projectID".into(), project_id.0.clone())]).await
    }

    /// 读取目录上下文下的会话运行状态表。
    pub async fn session_status<T: DeserializeOwned>(
        &self,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.transport.get_json("/v1/session/status", &directory_query(directory)).await
    }

    /// 读取单个会话详情。
    pub async fn session_get<T: DeserializeOwned>(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<T, String> {
        self.transport.get_json(&session_path(session_id)?, &directory_query(directory)).await
    }

    /// 读取指定会话的直接子会话。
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

    /// Read the native subagent roster for a parent session.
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

    /// Read the persisted transcript of a descendant in a native subagent tree.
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

    /// Read the summary and live controls of a native subagent descendant.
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

    /// 读取指定会话的消息列表，使用默认分页参数。
    ///
    /// 当前默认只透传目录，不显式设置 `limit`，由后端决定默认页大小。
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

    /// 读取不包含历史正文的会话摘要。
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

    /// 读取固定大小的会话消息页。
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

    /// 原子提交会话消息增量。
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

    /// 按查询条件读取指定会话的消息列表。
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

    /// 读取单条会话消息及其片段。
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

    /// 更新单个消息片段。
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

    /// 删除单个消息片段。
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

    /// 创建新会话。
    ///
    /// `directory` 会作为查询参数传入，用于确定会话所属工作区上下文。
    pub async fn session_create<T: DeserializeOwned>(
        &self,
        directory: &str,
        body: &Option<GatewaySessionCreateBody>,
    ) -> Result<T, String> {
        self.transport.post_json("/v1/session", &directory_query(Some(directory)), body).await
    }

    /// 更新会话元数据或状态。
    pub async fn session_update<T: DeserializeOwned>(
        &self,
        session_id: &str,
        directory: Option<&str>,
        body: &GatewaySessionPatchBody,
    ) -> Result<T, String> {
        self.transport.patch_json(&session_path(session_id)?, &directory_query(directory), body).await
    }

    /// 删除会话。
    pub async fn session_delete(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<(), String> {
        self.transport.delete_empty(&session_path(session_id)?, &directory_query(directory)).await
    }

    /// Delete an archived root and its descendants, with server-side scope validation.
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

    /// 从现有会话派生一个新会话。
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
        // A worktree fork must complete initialization before publishing the session.
        #[cfg(not(target_arch = "wasm32"))]
        let builder = builder.timeout(std::time::Duration::from_secs(270));
        let response = gateway_http::apply_request_context(builder, self.transport.endpoint())
            .send()
            .await
            .map_err(|error| gateway_http::transport_error("POST", self.transport.endpoint(), &path, error))?;
        gateway_http::parse_json_response("POST", self.transport.endpoint(), &path, response).await
    }

    /// 截断指定消息之后的会话历史。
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

    /// 为会话触发摘要生成。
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
        // Use the existing long-running model request transport budget. The server
        // enforces the shared model idle timeout, cancellation and retry policy.
        #[cfg(not(target_arch = "wasm32"))]
        let request = request
            .timeout(std::time::Duration::from_secs(gateway_chat_stream::STREAM_REQUEST_TIMEOUT_SECS));
        let response = apply_request_context(request, self.transport.endpoint())
            .send()
            .await
            .map_err(|err| transport_error("POST", self.transport.endpoint(), &path, err))?;
        parse_json_response("POST", self.transport.endpoint(), &path, response).await
    }

    /// 覆盖写入会话待办列表。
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

    /// 获取会话待办列表。
    pub async fn session_todo_get(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<Vec<Todo>, String> {
        self.transport.get_json(&format!("{}/todo", session_path(session_id)?), &directory_query(directory))
            .await
    }

    #[cfg(not(target_arch = "wasm32"))]
    /// 以阻塞方式获取会话待办列表。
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

    /// 获取会话在指定消息节点上的差异数据。
    pub async fn session_diff<T: DeserializeOwned>(
        &self,
        session_id: &str,
        query: &GatewaySessionDiffQuery,
    ) -> Result<T, String> {
        self.transport.get_json(&format!("{}/diff", session_path(session_id)?), &session_diff_query(query))
            .await
    }

    /// 读取会话 UI 持久化数据，不存在时返回 None。
    ///
    /// 对 404 响应做了特殊处理，因此调用方无需把“未保存过 UI”视为错误。
    pub async fn session_ui_get(
        &self,
        session_id: &str,
        directory: Option<&str>,
    ) -> Result<Option<ChatSession>, String> {
        let with_raw = self.session_ui_get_with_raw(session_id, directory).await?;
        Ok(with_raw.map(|loaded| loaded.session))
    }

    /// 无目录限制地读取会话 UI 持久化数据。
    pub async fn session_ui_get_any(
        &self,
        session_id: &str,
    ) -> Result<Option<ChatSession>, String> {
        let with_raw = self.session_ui_get_any_with_raw(session_id).await?;
        Ok(with_raw.map(|loaded| loaded.session))
    }

    /// 保存会话 UI 持久化数据。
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

    /// 列出目录下会话 UI 预览元数据。
    pub async fn session_ui_previews(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<ChatSessionMeta>, String> {
        self.transport.get_json("/v1/session/ui-previews", &directory_query(directory)).await
    }

    /// 获取单个会话的预览元数据。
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

    /// 获取会话对应的持久化路径。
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

    /// 读取指定会话步骤的原始 LLM 请求/响应载荷。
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

    /// 获取当前目录下被归档的会话 ID 列表。
    pub async fn session_archived_get(
        &self,
        directory: Option<&str>,
    ) -> Result<Vec<String>, String> {
        self.transport.get_json("/v1/session/archived", &directory_query(directory)).await
    }

    /// 覆盖写入归档会话 ID 列表。
    pub async fn session_archived_put(
        &self,
        directory: Option<&str>,
        ids: &[String],
    ) -> Result<bool, String> {
        let body: Vec<String> = ids.to_vec();
        self.transport.put_json("/v1/session/archived", &directory_query(directory), &body).await
    }

    /// 读取当前全局会话作用域。
    ///
    /// 当前实现忽略目录与项目参数，始终读取网关维护的全局 scope 状态。
    pub async fn session_scope_get(
        &self,
        _directory: Option<&str>,
        _project_id: Option<&str>,
    ) -> Result<Option<String>, String> {
        self.transport.get_json_with_404("/v1/session/scope", &[]).await
    }

    /// 更新当前全局会话作用域。
    pub async fn session_scope_put(&self, scope: Option<&str>) -> Result<bool, String> {
        let body = GatewaySessionScopeBody { scope: scope.map(|s| s.to_string()) };
        self.transport.put_json("/v1/session/scope", &[], &body).await
    }

    /// 基于会话内容生成候选标题。
    pub async fn session_title_generate(
        &self,
        session_id: &str,
        body: &GatewaySessionTitleGenerateBody,
    ) -> Result<GatewaySessionTitleGenerateResponse, String> {
        self.session_title_generate_in_directory(session_id, None, body).await
    }

    /// Generate a title using the session's project directory.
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

/// 将消息列表查询结构转换为网关接口使用的查询参数。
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

/// 将 diff 查询结构转换为网关接口使用的查询参数。
fn session_diff_query(query: &GatewaySessionDiffQuery) -> Vec<(String, String)> {
    let mut pairs = directory_query(query.directory.as_deref());
    if let Some(message_id) = query.message_id.as_deref().filter(|value| !value.trim().is_empty()) {
        pairs.push(("messageID".to_string(), message_id.to_string()));
    }
    pairs
}

#[cfg(test)]
#[path = "session_api_tests.rs"]
mod session_api_tests;
