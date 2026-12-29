use super::{App, Event, Operation, update_event};
use desktop_editor::components::markdown_editor::TaskToggle;
use desktop_task_model::Task;

#[test]
fn prompt_history_survives_preview_but_not_reopening_a_cancelled_draft() {
    use desktop_task_board::detail::PromptContextMenuEvent::{Redo, Undo};

    let (mut app, _) = App::new();
    let mut task = Task::new(42);
    task.prompt = "- [ ] 需求".into();
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.detail.project = "/project".into();
    app.task_board.detail.task_id = task.id.clone();
    app.task_board.task_board_viewing_logs = Some(task);
    let body = |app: &App| app.task_board.detail.prompt_draft.as_ref().unwrap().body.text();

    let _ = update_event(&mut app, Event::StartPromptEdit);
    let _ = update_event(&mut app, Event::PreviewPrompt(true));
    let toggle = TaskToggle { index: 0, checked: true };
    let _ = update_event(&mut app, Event::ToggleDraftTask(toggle));
    let _ = update_event(&mut app, Event::PromptContextMenu(Undo));
    assert_eq!(body(&app), "- [x] 需求");
    let _ = update_event(&mut app, Event::PreviewPrompt(false));
    let _ = update_event(&mut app, Event::PromptContextMenu(Undo));
    assert_eq!(body(&app), "- [ ] 需求");
    let _ = update_event(&mut app, Event::PromptContextMenu(Redo));
    assert_eq!(body(&app), "- [x] 需求");
    let _ = update_event(&mut app, Event::PromptContextMenu(Undo));
    let _ = update_event(&mut app, Event::CancelPromptEdit);
    let _ = update_event(&mut app, Event::StartPromptEdit);
    let _ = update_event(&mut app, Event::PromptContextMenu(Redo));
    assert_eq!(body(&app), "- [ ] 需求");
}

#[test]
fn toggling_a_draft_can_be_cancelled_while_the_detail_body_saves_directly() {
    let (mut app, _) = App::new();
    let mut task = Task::new(42);
    task.prompt = "- [ ] 需求".into();
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.detail.project = "/project".into();
    app.task_board.detail.task_id = task.id.clone();
    app.task_board.task_board_viewing_logs = Some(task);
    let toggle = TaskToggle { index: 0, checked: true };

    let _ = update_event(&mut app, Event::StartPromptEdit);
    let _ = update_event(&mut app, Event::PreviewPrompt(true));
    let _ = update_event(&mut app, Event::ToggleDraftTask(toggle));
    let draft = app.task_board.detail.prompt_draft.as_ref().unwrap();
    assert_eq!(draft.body.text(), "- [x] 需求");
    assert!(draft.preview.is_some());
    assert!(app.task_board.detail.request.is_none());
    let _ = update_event(&mut app, Event::CancelPromptEdit);
    assert_eq!(app.task_board.task_board_viewing_logs.as_ref().unwrap().prompt, "- [ ] 需求");

    let _ = update_event(&mut app, Event::TogglePromptTask(toggle));
    let (request, operation) = app.task_board.detail.request.unwrap();
    assert_eq!(operation, Operation::SavePrompt);
    let _ = update_event(&mut app, Event::PromptSaved { request, result: Ok("- [x] 需求".into()) });
    assert_eq!(app.task_board.task_board_viewing_logs.as_ref().unwrap().prompt, "- [x] 需求");
}

use desktop_chat_input::input_panel::execution_model_picker as models;
use desktop_task_board::creation::{AiAgent, AiDirectory};
use desktop_task_board::detail::{
    CommentDraft, CommentTarget,
    reply::{Action, Directory},
};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpSessionModelSelection,
};
use vw_api_acp_model::native_options::AcpNativeResponse;

fn reply_app() -> (App, CommentTarget) {
    let (mut app, _) = App::new();
    let target = CommentTarget::Reply("root".into());
    app.task_board.detail_reply_preferences.clear();
    let state = &mut app.task_board.detail;
    state.project = "/project".into();
    state.task_id = "first".into();
    state.data = Some(serde_json::from_value(serde_json::json!({
        "created_at_ms": 1, "updated_at_ms": 2, "reply_agent": "profile:main", "reply_session": "missing",
        "collaboration": {"comments": [{
            "id": "root", "author":"owner", "can_manage":true, "body":"question", "created_at_ms":1,
            "agent_turn":{"agent":"profile:main","session_id":"reply-1","status":"completed",
                "execution":{"resume_backend":"backend","duration_ms":1,"steps":[]}}
        }]}
    })).unwrap());
    let mut draft = CommentDraft::default();
    draft.reply.loaded_agent = Some("profile:main".into());
    draft.reply.scope = Some(desktop_config::config_desktop::preferences_scope(
        &crate::app::config::gateway_client_endpoint(),
    ));
    draft.reply.directory = Some(Box::new(Directory {
        agents: vec![],
        references: vec![],
        unavailable: vec![],
        session: None,
        execution: Some(AiDirectory {
            agents: vec![],
            selected: AiAgent { id: "main".into(), label: "Main".into() },
            acp_backend: Some("backend".into()),
            acp_sources: Some(vec![AcpModelSourceCapability::Supported {
                source: AcpModelSource::CliLocal,
            }]),
            models: None,
            default_model: None,
        }),
    }));
    state.comment_drafts.insert(target.clone(), draft);
    (app, target)
}

#[test]
fn acp_native_24_resume_locks_agent_and_inherits_until_edited() {
    let (mut app, target) = reply_app();
    let _ = super::reply::update(&mut app, target.clone(), Action::Resume("reply-1".into()));
    let _ = super::reply::update(&mut app, target.clone(), Action::PickAgent(Some("other".into())));
    let state = &app.task_board.detail;
    let draft = &state.comment_drafts[&target];
    assert!(draft.reply.model.native_pending());
    assert!(!state.reply_settings_valid(draft));
    let delivery = state.comment_delivery(draft).unwrap();
    assert_eq!(delivery.agent, "profile:main");
    assert_eq!(delivery.session_id.as_deref(), Some("reply-1"));
    assert!(delivery.execution.is_none());
    assert!(app.task_board.detail_reply_preferences.is_empty());
}

#[test]
fn acp_native_24_read_only_and_busy_threads_cannot_resume() {
    let (mut app, target) = reply_app();
    for owned in [false, true] {
        let data = app.task_board.detail.data.as_mut().unwrap();
        data.collaboration.comments[0].can_manage = owned;
        if owned {
            data.reply_session = vw_api_agent_scheduler::AgentSchedulerTaskReplySession::Busy;
        }
        let _ = super::reply::update(&mut app, target.clone(), Action::Resume("reply-1".into()));
        assert!(app.task_board.detail.comment_drafts[&target].reply.session_id.is_none());
    }
}

#[test]
fn acp_native_24_preview_rejects_prior_task_response() {
    let (mut app, target) = reply_app();
    let scope = super::reply::native_scope(&app, &target).unwrap();
    assert!(scope.session.is_none());
    let draft = app.task_board.detail.comment_drafts.get_mut(&target).unwrap();
    draft.reply.native_scope = Some(scope.clone());
    draft.reply.model.model =
        Some(AcpSessionModelSelection { source: AcpModelSource::CliLocal, ..Default::default() });
    let context =
        draft.reply.directory.as_ref().unwrap().execution.as_ref().unwrap().model_context();
    let _ = draft.reply.model.update::<()>(context, "preview", models::Action::Open);
    let request = draft.reply.model.take_native_request().unwrap();
    app.task_board.detail.task_id = "second".into();
    let _ = super::reply::update(
        &mut app,
        target.clone(),
        Action::NativeLoaded(Box::new(models::NativeReply {
            scope,
            generation: request.generation,
            response: AcpNativeResponse::NoCapability,
        })),
    );
    let reply = &app.task_board.detail.comment_drafts[&target].reply;
    assert!(reply.model.native_catalog().is_none());
    assert!(!reply.model.native_pending());
}

#[test]
fn acp_native_24_failed_post_preserves_confirmed_preview_and_retry_id() {
    use vw_api_acp_model::native_options::*;
    let (mut app, target) = reply_app();
    let task = Task::new(42);
    app.task_board.detail.task_id = task.id.clone();
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.task_board_viewing_logs = Some(task);
    let scope = super::reply::native_scope(&app, &target).unwrap();
    let state = &mut app.task_board.detail;
    let draft = state.comment_drafts.get_mut(&target).unwrap();
    draft.comment_id = Some("retry".into());
    draft.reply.native_scope = Some(scope);
    let picker = &mut draft.reply.model;
    picker.model =
        Some(AcpSessionModelSelection { source: AcpModelSource::CliLocal, ..Default::default() });
    let address = AcpNativeAddress::Config("thinking".into());
    picker.restore_native(Some(AcpNativeSelection {
        backend: "backend".into(),
        values: vec![AcpNativeEntry {
            address: address.clone(),
            value: AcpNativeValue::Boolean(true),
        }],
    }));
    let context =
        draft.reply.directory.as_ref().unwrap().execution.as_ref().unwrap().model_context();
    let _ = picker.update::<()>(context, "preview", models::Action::Open);
    let request = picker.take_native_request().unwrap();
    assert!(picker.apply_native_response(
        request.generation,
        AcpNativeResponse::Catalog(AcpNativeCatalog {
            backend: "backend".into(),
            options: vec![AcpNativeOption {
                address,
                category: Some("thought_level".into()),
                name: "Thinking".into(),
                description: None,
                kind: AcpNativeKind::Boolean,
                current: Some(AcpNativeValue::Boolean(true)),
                state: AcpNativeState::Confirmed,
                read_only: None,
            }],
        })
    ));
    let before = state.comment_delivery(&state.comment_drafts[&target]).unwrap();
    assert_eq!(
        before.execution.as_ref().unwrap().acp_native_selection,
        request.acp_native_selection
    );
    state.posting_comment = Some(target.clone());
    state.request = Some((42, Operation::PostComment));
    let _ = update_event(&mut app, Event::Loaded { request: 42, result: Err("offline".into()) });
    let state = &app.task_board.detail;
    let draft = &state.comment_drafts[&target];
    assert!(state.posting_comment.is_none());
    assert_eq!(draft.comment_id.as_deref(), Some("retry"));
    assert_eq!(state.comment_delivery(draft), Some(before));
    assert!(state.reply_settings_valid(draft));
}
