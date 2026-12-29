//! Transport admission and the durable parent turn for explicit collaboration.
use super::run::Request;
use crate::{stream, stream_host::StreamHost};
use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};
use gateway_resumable_stream::{
    CollaborationRequest, CollaborationScope, ResumableProducer, STREAM_REQUEST_ID_HEADER,
    StreamOpenError, global_stream_store, last_event_id, request_signature, sse_response,
    stream_request_id,
};
use gateway_types::ApiError;
use serde_json::json;
use session_engine::message;
use session_store::ui_store::runtime_session_store;
use session_ui_types::{ChatMessage, ChatRole, ChatSession, TokenUsage};
use vw_api_chat::chat::{
    GatewayChatStreamRequest, SCHEDULER_EXECUTION_SESSION_PREFIX, SCHEDULER_HANDOFF_OPTION,
    TASK_REPLY_SESSION_PREFIX,
};
use vw_api_session::CollaborationIntent;
use vw_api_transport::ProjectScope;

fn conflict() -> ApiError {
    ApiError::conflict("conflict")
}
fn unavailable() -> ApiError {
    ApiError::internal("ownership_lost")
}

pub fn intent(body: &GatewayChatStreamRequest) -> Result<CollaborationIntent, ApiError> {
    stream::validate_public_acp_chat_options(body.options.as_ref())?;
    let intent = body
        .collaboration()
        .map_err(ApiError::bad_request)?
        .ok_or_else(|| ApiError::bad_request("invalid_input"))?;
    let options = body.options.as_ref().ok_or_else(conflict)?;
    if body.session_id.as_ref().is_some_and(|id| {
        id.0.is_empty()
            || id.0.trim() != id.0
            || id.0.starts_with(SCHEDULER_EXECUTION_SESSION_PREFIX)
            || id.0.starts_with(TASK_REPLY_SESSION_PREFIX)
    }) || body.acp_model_source
        != vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
        || options.get("allowed_tools").is_some_and(|tools| {
            body.allowed_tools.is_none() || tools != &json!(body.allowed_tools)
        })
        || options.get("agent").is_some_and(|agent| agent.as_str() != body.agent.as_deref())
        || body.acp_allowed_tools.is_some()
        || body.allowed_tools.as_ref().is_some_and(Vec::is_empty)
        || session_engine::helpers::is_acp_request(options)
        || [
            SCHEDULER_HANDOFF_OPTION,
            "employee_target",
            "acp_native_selection",
            "tool_ids",
            vw_api_media::MEDIA_WORKFLOW_OPERATION_OPTION,
            vw_api_media::MEDIA_MODEL_SELECTION_OPTION,
            vw_api_media::IMAGE_EDIT_OPTION,
        ]
        .iter()
        .any(|key| options.get(*key).is_some())
        || [
            "goal_evaluation",
            "goal_mode",
            "desktop_resume_history_only",
            "disable_tools",
            "acp_background",
            "task_plan",
            "workflow",
            "plan_mode",
            vw_api_media::VIDEO_UNDERSTANDING_AUTO_OPTION,
            vw_api_media::IMAGE_GENERATION_AUTO_OPTION,
        ]
        .iter()
        .any(|k| options.get(*k).is_some_and(|v| v != false))
        || options.as_object().is_some_and(|o| {
            o.keys().any(|k| {
                k.starts_with("_vw_")
                    || k.starts_with("delegate_")
                    || k.starts_with("knowledge_") && k != "knowledge_dataset_ids"
            })
        })
        || !body.knowledge_dataset_ids().map_err(ApiError::bad_request)?.is_empty()
    {
        return Err(ApiError::bad_request("invalid_input"));
    }
    Ok(intent)
}

pub struct Open {
    pub response: Response,
    pub session: String,
    pub request: Request,
    pub producer: Option<ResumableProducer>,
}

pub async fn open(
    scope: ProjectScope,
    dir: &str,
    headers: &HeaderMap,
    body: &GatewayChatStreamRequest,
    principal: Option<[u8; 32]>,
) -> Result<Open, ApiError> {
    let request_id = stream_request_id(headers)?;
    let cursor = last_event_id(headers)?;
    let resume = headers.contains_key("last-event-id");
    if resume && !headers.contains_key(STREAM_REQUEST_ID_HEADER) {
        return Err(ApiError::bad_request("invalid_input"));
    }
    let parent = body.session_id.as_ref().map(|id| id.0.clone());
    let stream_scope =
        CollaborationScope::new(scope.clone(), scope.user_id().as_ref()).ok_or_else(conflict)?;
    let request = CollaborationRequest {
        parent_session_id: parent.clone(),
        body: json!([dir, body]),
        permissions: json!([principal, body.allowed_tools]),
        model: json!([body.agent, body.model]),
    };
    let mut signature =
        json!([request.parent_session_id, request.body, request.permissions, request.model]);
    signature.sort_all_objects();
    let fingerprint = request_signature(signature.to_string().as_bytes());
    let lookup = scope.clone();
    let key = request_id.clone();
    let directory = dir.to_owned();
    let digest = fingerprint.clone();
    let existing = agent_database::run_isolated(move || {
        let store = runtime_session_store().map_err(|_| unavailable())?;
        let principal = lookup.user_id().as_ref();
        let row = store
            .collaboration_request(&lookup, principal, &key, parent.as_deref())
            .map_err(|_| unavailable())?;
        if let Some((saved, snapshot)) = row {
            if saved != digest {
                return Err(conflict());
            }
            let run = snapshot.run;
            let info = store
                .load_agent_session(&lookup, &run.parent_session_id)
                .map_err(|_| unavailable())?
                .ok_or_else(conflict)?;
            if !info.is_user_navigable()
                || info.directory != directory
                || info.time.archived.is_some()
            {
                return Err(conflict());
            }
            if store
                .load_collaboration_snapshot(&lookup, principal, &info.id, &run.run_id)
                .map_err(|_| unavailable())?
                .is_none()
                && global_stream_store()
                    .subscribe_collaboration(
                        &CollaborationScope::new(lookup.clone(), principal).ok_or_else(conflict)?,
                        &key,
                        &info.id,
                        0,
                    )
                    .ok()
                    .and_then(|s| s.pending_cancellation())
                    .is_none()
            {
                return Err(conflict());
            }
            Ok(Some(info.id))
        } else {
            Ok(None)
        }
    })
    .await
    .map_err(|_| unavailable())??;
    // A persistent match is replay-only even when the client omitted a cursor.
    let opened = global_stream_store()
        .open_collaboration(
            &stream_scope,
            &request_id,
            &request,
            (resume || existing.is_some()).then_some(cursor),
        )
        .map_err(|e| match e {
            StreamOpenError::RequestConflict => conflict(),
            StreamOpenError::ResumeUnavailable => ApiError {
                status: StatusCode::GONE,
                message: existing.as_ref().map_or_else(
                    || "ownership_lost".into(),
                    |id| format!("read collaboration history for session {id}"),
                ),
            },
        })?;
    let session = opened.chat_session_id.ok_or_else(conflict)?;
    if existing.as_ref().is_some_and(|id| id != &session) {
        return Err(conflict());
    }
    // A deleted parent can leave a terminal transmission in the short-lived cache.
    if existing.is_none()
        && opened.producer.is_none()
        && opened.subscription.pending_cancellation().is_none()
    {
        let lookup = scope.clone();
        let key = request_id.clone();
        let id = session.clone();
        let new = body.session_id.is_none();
        let valid = agent_database::run_isolated(move || {
            let store = runtime_session_store()?;
            let principal = lookup.user_id().as_ref();
            let Some((_, snapshot)) = store.collaboration_request(
                &lookup,
                principal,
                &key,
                (!new).then_some(id.as_str()),
            )?
            else {
                return Ok::<_, anyhow::Error>(false);
            };
            Ok(store
                .load_collaboration_snapshot(&lookup, principal, &id, &snapshot.run.run_id)?
                .is_some())
        })
        .await
        .map_err(|_| unavailable())?
        .map_err(|_| unavailable())?;
        if !valid {
            return Err(conflict());
        }
    }
    let mut response = sse_response(opened.subscription);
    for (name, value) in [(STREAM_REQUEST_ID_HEADER, &request_id), ("x-vw-session-id", &session)] {
        response.headers_mut().insert(name, value.parse().map_err(|_| conflict())?);
    }
    Ok(Open {
        response,
        session,
        producer: opened.producer,
        request: Request {
            scope,
            request_id,
            fingerprint,
            new_parent: body.session_id.is_none(),
            run_id: ordered_id::ascending(ordered_id::Prefix::Tool, None)
                .map_err(|_| unavailable())?,
            owner: ordered_id::ascending(ordered_id::Prefix::Tool, None)
                .map_err(|_| unavailable())?,
        },
    })
}

pub struct Parent {
    pub scope: ProjectScope,
    pub history: ChatSession,
    pub ids: stream::StreamTurnMessageIds,
    pub query: String,
    pub agent: String,
    pub model: String,
    started: u64,
    _guard: tokio::sync::OwnedMutexGuard<()>,
}

impl Parent {
    pub async fn prepare<H: StreamHost>(
        req: &Request,
        dir: &str,
        body: &mut GatewayChatStreamRequest,
    ) -> Result<(Self, stream::DelegateRequestOverrides), ApiError> {
        let session = body.session_id.as_ref().ok_or_else(conflict)?.0.clone();
        let scope = req.scope.clone();
        let guard = message::try_lock_stream_prompt(
            scope.tenant_scope(),
            scope.project_id().as_ref(),
            &session,
        )
        .ok_or_else(conflict)?;
        if H::scheduler_owns_session(&session) {
            return Err(conflict());
        }
        let policy = stream::prepare_gateway_agent_request::<H>(body, None).await?;
        if policy.acp_backend.is_some()
            || body
                .options
                .as_ref()
                .is_some_and(|o| o.get(vw_api_media::MEDIA_MODEL_SELECTION_OPTION).is_some())
        {
            return Err(conflict());
        }
        let agent = policy
            .agent
            .clone()
            .filter(|a| config_agent::can_delegate_from_agent(a))
            .ok_or_else(conflict)?;
        let model = match policy.model.clone() {
            Some(m) => m,
            None => {
                let m = agent_provider::provider::default_model()
                    .await
                    .map_err(|_| ApiError::bad_request("missing_model"))?;
                format!("{}/{}", m.provider_id, m.model_id)
            }
        };
        let started = H::now_ms();
        let directory = dir.to_owned();
        let new = req.new_parent;
        let project = scope.clone();
        let history = agent_database::run_isolated(move || {
            let store = runtime_session_store().map_err(|_| unavailable())?;
            let info = match (
                new,
                store.load_agent_session(&project, &session).map_err(|_| unavailable())?,
            ) {
                (true, None) => {
                    // Acceptance is visible immediately so the history stop route can
                    // reach approvals before there is a first assistant response.
                    let info = stream::stream_session_info(
                        project.project_id().as_ref(),
                        &session,
                        &directory,
                        started,
                    );
                    store.save_agent_session(&project, &info).map_err(|_| unavailable())?;
                    info
                }
                (false, Some(info))
                    if info.directory == directory
                        && info.is_user_navigable()
                        && info.time.archived.is_none()
                        && !info.is_visible_task() =>
                {
                    info
                }
                _ => return Err(conflict()),
            };
            store.ensure_native_session_index(&project, &info).map_err(|_| unavailable())?;
            store.load_session(&project, &session).map_err(|_| unavailable())?.ok_or_else(conflict)
        })
        .await
        .map_err(|_| unavailable())??;
        let mut ids = stream::preallocate_stream_turn_message_ids()?;
        ids.append_user = false;
        let query = body.collaboration().map_err(ApiError::bad_request)?.ok_or_else(conflict)?.body;
        Ok((Self { scope, history, ids, query, agent, model, started, _guard: guard }, policy))
    }

    pub async fn accept(&self) -> Result<(), ApiError> {
        let session = &self.history.id;
        let _lock = message::lock_history(session).await;
        stream::persist_stream_user(
            session,
            &self.ids.user_id,
            &self.query,
            &self.agent,
            stream::split_stream_model_ref(Some(&self.model)),
            self.started,
        )
        .await?;
        let mut snapshot = self.history.clone();
        snapshot.message_ids.resize(snapshot.messages.len(), None);
        snapshot.message_ids.push(Some(self.ids.user_id.clone()));
        snapshot.messages.push(ChatMessage {
            role: ChatRole::User,
            content: self.query.clone(),
            model: None,
            think_timing: vec![],
            processing_timing: None,
        });
        snapshot.updated_ms = self.started;
        let scope = self.scope.clone();
        agent_database::run_isolated(move || {
            let store = runtime_session_store()?;
            let current = store
                .load_session(&scope, &snapshot.id)?
                .ok_or_else(|| anyhow::anyhow!("missing parent"))?;
            anyhow::ensure!(
                current.messages.len() + 1 == snapshot.messages.len()
                    && current.updated_ms <= snapshot.updated_ms,
                "stale parent"
            );
            store.save_session_ui_snapshot(&scope, &snapshot)
        })
        .await
        .map_err(|_| unavailable())?
        .map_err(|_| unavailable())
    }

    pub async fn finish<H: StreamHost>(
        &self,
        text: &str,
        usage: &TokenUsage,
    ) -> Result<(), ApiError> {
        let session = &self.history.id;
        let completed = H::now_ms();
        let (_, _, _lock) = stream::persist_stream_messages(
            completed,
            session,
            &self.query,
            text,
            Some(&self.model),
            usage,
            Some("stop"),
            Some(&self.ids),
            &[],
            &self.agent,
            None,
            None,
        )
        .await?;
        let scope = self.scope.clone();
        let ids = self.ids.clone();
        let (query, answer, model, started, session) = (
            self.query.clone(),
            text.to_owned(),
            self.model.clone(),
            self.started,
            session.clone(),
        );
        agent_database::run_isolated(move || {
            stream::commit_stream_session_trajectory(
                scope.tenant_scope(),
                Some(scope.project_id().as_ref()),
                &session,
                &query,
                &answer,
                Some(&model),
                &ids,
                &stream::StreamTrajectoryRecorder::new(ids.assistant_id.clone()),
                started,
                completed,
                None,
            )
        })
        .await
        .map_err(|_| unavailable())?
        .map_err(|_| unavailable())?;
        Ok(())
    }
}

/// Reconcile only this producer's abandoned registration. A completed transition
/// or a different owner must win even if the stream went away during a write.
pub async fn reconcile(
    request: Request,
    session: String,
    now: u64,
) -> Option<vw_api_session::CollaborationDelta> {
    agent_database::run_isolated(move || {
        let scope = &request.scope;
        let principal = scope.user_id().as_ref();
        let store = runtime_session_store().ok()?;
        let (_, before) = store
            .collaboration_request(
                scope,
                principal,
                &request.request_id,
                (!request.new_parent).then_some(session.as_str()),
            )
            .ok()??;
        if before.run.run_id != request.run_id || !super::history::active(before.run.status) {
            return None;
        }
        let after = store
            .interrupt_collaboration(
                scope,
                principal,
                &before,
                now.max(before.run.updated_at_ms),
                |owner| owner == request.owner,
            )
            .ok()?;
        store.recent_collaboration_events(scope, principal, &after.run).ok()?.pop()
    })
    .await
    .ok()
    .flatten()
}

fn chinese(request: &str) -> bool {
    request.chars().any(|c| ('一'..='鿿').contains(&c))
}

/// A successful implementation report alone cannot establish acceptance.
/// Free-form model prose is not evidence, even when phrased as a verdict.
pub fn planned_answer(request: &str, verified: bool, draft: String) -> String {
    if verified {
        return draft;
    }
    if chinese(request) {
        "已记录实现产物，尚未验收。缺少覆盖本次实现的验证结果，请查看交付物并按验收条件运行验证。"
    } else {
        "Implementation artifacts recorded. Acceptance is pending. Review the artifacts and run verification against the acceptance criteria."
    }.into()
}

pub fn stopped_answer(request: &str, reason: vw_api_session::CollaborationError) -> &'static str {
    use vw_api_session::CollaborationError::*;
    match (chinese(request), reason) {
        (true, Ambiguous | MissingContext | NoCandidates | InvalidInput) => {
            "未派发任务。请提供明确的方案、可用的智能体键及各自负责的步骤后重新发起。"
        }
        (false, Ambiguous | MissingContext | NoCandidates | InvalidInput) => {
            "No tasks dispatched. Specify the proposal, available agent keys and their steps, then retry."
        }
        (true, Denied | ApprovalTimeout | ModelConflict) => {
            "协作已停止，尚未验收。请核对角色权限、模型和审批记录后重新发起。"
        }
        (false, Denied | ApprovalTimeout | ModelConflict) => {
            "Stopped without acceptance. Check role permissions, model selection and approval history before retrying."
        }
        (true, _) => {
            "协作已停止，尚未验收。缺少完整的成功交付证据，请查看运行详情和已有产物，处理阻塞步骤后重新发起。"
        }
        (false, _) => {
            "Stopped without acceptance. Delivery evidence is incomplete. Inspect the run and existing artifacts, then resolve the blocked step before retrying."
        }
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
