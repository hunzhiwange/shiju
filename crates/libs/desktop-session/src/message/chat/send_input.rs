use super::request::{ChatSendBehavior, QueueItem};
use super::session::{
    InlineModeCommand, compose_query_with_attachments, compose_query_with_context,
    parse_inline_mode_command, request_delegate_agent,
};
use crate::session::agent::SessionRuntimeState;
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_media::MediaOperation;

pub enum SendInputEffect {
    None,
    InlineMode,
    Rejected(&'static str),
    AddTask {
        content: String,
        priority: String,
        model: String,
        reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    },
    Send(QueueItem),
}

pub fn apply_inline_mode_command<R>(
    runtime: &mut SessionRuntimeState<R>,
    command: InlineModeCommand,
) {
    runtime.task_mode_enabled = command == InlineModeCommand::TaskMode;
    runtime.clear_input();
    runtime.draft_media_prompt = None;
    runtime.pending_media_model = None;
    let _ = runtime.tool_selector.knowledge.take_draft();
}

pub fn collaboration_mode<R>(
    runtime: &SessionRuntimeState<R>,
    plan_run_child: bool,
) -> Result<Option<vw_api_session::CollaborationMode>, &'static str> {
    use vw_api_session::CollaborationMode;
    let draft = &runtime.collaboration;
    if !draft.unresolved().is_empty() {
        return Err("identity_conflict");
    }
    let explicit = super::input::slash_palette::collaboration_command(draft.body());
    if !explicit && draft.mentions().is_empty() {
        return Ok(None);
    }
    if !draft.workbench().is_empty()
        && (explicit
            || cfg!(target_arch = "wasm32")
            || super::session::normalize_delegate_agent(runtime.agent.clone()).is_some())
    {
        return Err("mode_conflict");
    }
    if runtime.is_employee_chat()
        || runtime.acp_agent.is_some()
        || runtime.task_mode_enabled
        || runtime.workflow_mode_enabled
        || runtime.pending_media_model.is_some()
        || plan_run_child
        || draft.body().split_whitespace().next() == Some("/goal")
    {
        return Err("mode_conflict");
    }
    if draft.body().len() > vw_api_chat::MAX_COLLABORATION_BODY_BYTES
        || draft.mentions().len() > vw_api_chat::MAX_COLLABORATION_REFERENCES
    {
        return Err("invalid_input");
    }
    let mut tokens = draft.body().split_whitespace().skip(1);
    let direct = explicit && tokens.next() == Some("--direct");
    if (explicit && draft.body().trim() == "/collab") || (direct && draft.mentions().is_empty()) {
        return Err("invalid_input");
    }
    Ok(Some(if direct { CollaborationMode::Direct } else { CollaborationMode::Plan }))
}

pub fn prepare_send_input<R>(
    runtime: &mut SessionRuntimeState<R>,
    files: &mut Vec<String>,
    root: Option<String>,
    allowed_tools: Option<Vec<String>>,
    plan_run_child: bool,
    send_behavior: ChatSendBehavior,
    created_ms: u64,
) -> SendInputEffect {
    if runtime.native_blocked() {
        return SendInputEffect::None;
    }
    runtime.sync_collaboration();
    if runtime.collaboration.body() != runtime.input_editor.text() {
        return SendInputEffect::Rejected("identity_conflict");
    }
    let mode = match collaboration_mode(runtime, plan_run_child) {
        Ok(mode) => mode,
        Err(code) => return SendInputEffect::Rejected(code),
    };
    if !runtime.collaboration.workbench().is_empty() && runtime.collaboration.body().contains('\0') {
        return SendInputEffect::Rejected("invalid_input");
    }
    let mut query = runtime.input_editor.text().to_string();
    if runtime.is_employee_chat() {
        if query.trim().is_empty() {
            return SendInputEffect::None;
        }
        let _ = runtime.tool_selector.knowledge.take_draft();
        let stop_current_turn = query.trim() == "/stop" && runtime.request_lifecycle.is_requesting;
        return SendInputEffect::Send(QueueItem {
            collaboration: None,
            knowledge: None,
            media_model: None,
            created_ms,
            query,
            attachments: Vec::new(),
            root,
            model: None,
            reasoning_effort: None,
            acp_test: false,
            acp_model_source: AcpModelSource::CliLocal,
            acp_native_selection: None,
            acp_agent: Some("employee-acp".into()),
            acp_allowed_tools: None,
            agent: Some(crate::session::agent::EMPLOYEE_CHAT_PROFILE.into()),
            allowed_tools: None,
            require_agent_tool: false,
            acp_force_new_session: false,
            acp_history_mode: super::request::AcpHistoryReplayMode::Discard,
            acp_recent_count: 3,
            full_access_enabled: false,
            send_behavior: match (stop_current_turn, send_behavior) {
                (true, _) => ChatSendBehavior::StopAndSend,
                (false, ChatSendBehavior::Guide) => ChatSendBehavior::Queue,
                (false, behavior) => behavior,
            },
            request_history_override: None,
            resume_history_only: false,
            workflow_mode_enabled: false,
            goal_mode_enabled: false,
        });
    }
    let selected_tools = runtime.tool_selector.selected_manual_tools();
    let selected_skills = runtime.tool_selector.selected_manual_skills();
    let selected_shiju_skills = runtime.tool_selector.selected_shiju_skills();
    if query.trim().is_empty()
        && files.is_empty()
        && selected_tools.is_empty()
        && selected_skills.is_empty()
        && selected_shiju_skills.is_empty()
    {
        return SendInputEffect::None;
    }
    // Ordinary chat implicitly enables lightweight goals. A collaboration owns its turn.
    let goal_mode_enabled = !plan_run_child && mode.is_none();
    if let Some(command) = parse_inline_mode_command(&query) {
        apply_inline_mode_command(runtime, command);
        return SendInputEffect::InlineMode;
    }
    runtime.draft_media_prompt = None;
    let knowledge = runtime.tool_selector.knowledge.take_draft();
    let media_model = runtime.pending_media_model.take()
        .filter(|_| runtime.acp_agent.is_none());
    let workflow_mode_enabled = runtime.supports_workflow_mode()
        && runtime.workflow_mode_enabled
        && !plan_run_child
        && media_model.is_none();
    let send_behavior = if (media_model.is_some()
        || mode.is_some()
        || runtime
            .request_lifecycle
            .active_agent_request
            .as_ref()
            .is_some_and(|r| r.collaboration.is_some()))
        && send_behavior == ChatSendBehavior::Guide
    {
        ChatSendBehavior::Queue
    } else {
        send_behavior
    };
    let mut attachments = std::mem::take(files);
    if attachments.is_empty()
        && media_model.as_ref().is_some_and(|pending| {
            pending.selection.operation() == MediaOperation::VideoUnderstand
        })
    {
        use desktop_editor::components::input_mention_highlighter::mention_ranges;

        if let [range] = mention_ranges(&query).as_slice() {
            let mention = &query[range.start + 1..range.end];
            let path = if mention.starts_with('"') {
                serde_json::from_str::<String>(mention).ok()
            } else {
                Some(mention.to_owned())
            };
            if let Some(path) = path.filter(|path| !path.is_empty()) {
                attachments.push(path);
                query.replace_range(range.clone(), "");
            }
        }
    }
    let transcription = media_model.as_ref().filter(|pending| {
        pending.selection.operation() == MediaOperation::AudioTranscribe
    });
    let collaboration = mode.map(|mode| super::request::CollaborationSend {
        draft: runtime.collaboration.snapshot(),
        mode,
        attachments: attachments.clone(),
        layout: runtime.tool_selector.context_layout(&query),
        tools: selected_tools.clone(),
        skills: selected_skills.clone(),
        shiju_skills: selected_shiju_skills.clone(),
        nonce: rand::random(),
        new_parent: false,
    });
    let query = if collaboration.is_some() {
        query
    } else if let Some(prompt) = media_model
        .as_ref()
        .and_then(|pending| pending.generation_prompt(&query, !attachments.is_empty()))
    {
        prompt
    } else if let Some(pending) = transcription {
        if attachments.is_empty() {
            let query = query.trim();
            let path = query.strip_prefix(&pending.prompt).unwrap_or(query).trim();
            if !path.is_empty() {
                attachments.push(path.to_owned());
            }
        }
        pending.prompt.clone()
    } else if media_model.as_ref().is_some_and(|pending| {
        matches!(
            pending.selection.operation(),
            MediaOperation::ImageUnderstand
                | MediaOperation::VideoUnderstand
                | MediaOperation::SpeechSynthesize
        )
    }) {
        query
    } else {
        compose_query_with_context(
            &query,
            &selected_tools,
            &selected_skills,
            &selected_shiju_skills,
            runtime.tool_selector.context_layout(&query),
        )
    };
    runtime.tool_selector.clear_manual_context_selection();
    if runtime.task_mode_enabled && media_model.is_none() {
        return SendInputEffect::AddTask {
            content: compose_query_with_attachments(&query, &attachments),
            priority: runtime.task_mode_priority.clone(),
            model: runtime.task_mode_model.clone(),
            reasoning_effort: runtime.task_mode_reasoning_effort,
        };
    }
    let acp_model_source = runtime.acp_model_source;
    let model = if runtime.model.is_empty()
        || (runtime.acp_agent.is_some() && acp_model_source == AcpModelSource::CliLocal)
    {
        None
    } else {
        Some(runtime.model.clone())
    };
    let native = runtime.acp_agent.is_some() && acp_model_source == AcpModelSource::CliLocal;
    let reasoning_effort = if native { None } else { runtime.reasoning_effort };
    let acp_native_selection = if native && !runtime.request_lifecycle.is_requesting
        && runtime.acp_options_state.native_scope.as_ref().is_some_and(|scope| scope.session.is_none())
    {
        runtime.acp_options_state.native.acp_native_selection().cloned()
    } else {
        None
    };
    let acp_agent = runtime.acp_agent.clone();
    let agent = request_delegate_agent(runtime.agent.clone());
    let acp_test = acp_agent.is_some();
    let acp_allowed_tools = acp_test.then(|| allowed_tools.clone()).flatten();
    let acp_history_mode = runtime.acp_history_mode;
    let acp_recent_count = runtime.acp_recent_count.clamp(1, 20);
    let full_access_enabled = runtime.full_access_enabled;
    let acp_force_new_session = acp_agent.is_some()
        && (runtime.acp_rebuild_required
            || runtime.last_effective_acp_agent.as_ref() != acp_agent.as_ref());
    tracing::debug!(
        target: "vw_desktop",
        acp_test,
        acp_agent = ?acp_agent,
        acp_force_new_session,
        acp_history_mode = %acp_history_mode.as_str(),
        acp_recent_count,
        model = ?model,
        agent = ?agent,
        allowed_tools = ?allowed_tools,
        has_root = root.is_some(),
        query_len = query.len(),
        "desktop chat request prepared"
    );
    SendInputEffect::Send(QueueItem {
        collaboration,
        knowledge: if plan_run_child || media_model.is_some()
            || super::selection::knowledge_unavailable(runtime).is_some()
        {
            None
        } else {
            knowledge
        },
        media_model,
        created_ms,
        query,
        attachments,
        root,
        model,
        reasoning_effort,
        acp_test,
        acp_model_source,
        acp_native_selection,
        acp_agent,
        acp_allowed_tools,
        agent,
        allowed_tools,
        require_agent_tool: false,
        acp_force_new_session,
        acp_history_mode,
        acp_recent_count,
        full_access_enabled,
        send_behavior,
        request_history_override: None,
        resume_history_only: false,
        workflow_mode_enabled,
        goal_mode_enabled,
    })
}
