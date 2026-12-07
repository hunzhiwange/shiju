use super::{App, Comment, Element, I18n, Message, Task, TextBlock, thread};
use iced::advanced::widget::Tree;
use iced::widget::keyed_column;
use vw_api_transport::common::TimestampMs;

#[test]
fn discussion_keeps_its_widget_tag_when_toggled_in_the_timeline() {
    let (mut app, _) = App::new();
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let task = Task::new(20);
    let comment = Comment {
        id: "comment-1".into(),
        reply_to: None,
        author: "author".into(),
        agent_comment: None,
        body: "讨论内容".into(),
        created_at_ms: TimestampMs(1),
        attachments: Vec::new(),
        file_ids: Vec::new(),
        agent_turn: None,
        resolved_at_ms: None,
        edited_at_ms: None,
        deleted: false,
        can_manage: false,
        reactions: Vec::new(),
    };
    let mut tree = Tree::empty();

    for collapsed in [false, true, false] {
        let state = &mut app.task_board.detail.collapsed_comment_threads;
        if collapsed {
            state.insert(comment.id.clone());
        } else {
            state.remove(&comment.id);
        }

        let entry = thread(&app, i18n, &task, &comment, &[], &TextBlock::default());
        let expected_tag = entry.as_widget().tag();
        let timeline: Element<'_, Message> = keyed_column([(1, entry)]).into();
        tree.diff(timeline.as_widget());
        assert_eq!(tree.children[0].tag, expected_tag, "collapsed={collapsed}");
    }
}

#[test]
fn comment_execution_opens_the_log_panel_and_clears_on_close() {
    use crate::app::message::{ProjectMessage, TaskBoardMessage, task_board};
    use crate::app::state::TaskBoardDetailTab;
    use crate::app::subagents::execution;
    use desktop_task_board::detail::Event;
    use desktop_task_board::execution_sessions::Event as ExecutionEvent;
    use serde_json::json;

    let (mut app, _) = App::new();
    let task = Task::new(20);
    app.navigation_tabs.screen = crate::app::Screen::TaskBoard;
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.detail.project = "/project".into();
    app.task_board.detail.task_id = task.id.clone();
    app.task_board.task_board_viewing_logs = Some(task);
    app.task_board.detail.data = Some(serde_json::from_value(json!({
        "created_at_ms": 1, "updated_at_ms": 1,
        "collaboration": {"comments": [{
            "id": "comment-1", "author": "owner", "body": "Follow up", "created_at_ms": 1,
            "agent_turn": {"agent": "profile:main", "session_id": "reply-1", "status": "running"},
        }]},
    })).unwrap());

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::OpenReplyExecution("comment-1".into())),
    );
    assert_eq!(app.task_board.task_board_detail_tab, TaskBoardDetailTab::Logs);
    assert!(execution::view(&app).is_some());
    assert!(matches!(
        execution::chat_link(&app),
        Some(Message::Project(ProjectMessage::OpenProjectSessionPressed(path, session)))
            if path == "/project" && session == "reply-1"
    ));
    let _ = task_board::update(&mut app, TaskBoardMessage::ExecutionSessions(ExecutionEvent::Back));
    assert_eq!(app.task_board.task_board_detail_tab, TaskBoardDetailTab::Logs);
    assert!(execution::view(&app).is_none());

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::OpenReplyExecution("comment-1".into())),
    );
    let _ =
        task_board::update(&mut app, TaskBoardMessage::SelectDetailTab(TaskBoardDetailTab::Basic));
    assert!(execution::view(&app).is_none());
    assert!(execution::chat_link(&app).is_none());
}

#[test]
fn task_reply_composer_mode_keeps_nested_and_top_level_drafts() {
    use crate::app::message::{TaskBoardMessage, task_board};
    use desktop_task_board::composer_mode::{ComposerEntry, ComposerMode};
    use desktop_task_board::detail::{CommentTarget, Event};
    use iced::widget::text_editor;
    use serde_json::json;

    let (mut app, _) = App::new();
    let task = Task::new(20);
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.detail.project = "/project".into();
    app.task_board.detail.task_id = task.id.clone();
    app.task_board.task_board_viewing_logs = Some(task);
    app.task_board.detail.data = Some(
        serde_json::from_value(json!({
            "created_at_ms": 1, "updated_at_ms": 1,
            "collaboration": {"comments": [{
                "id": "parent", "author": "owner", "body": "Discussion", "created_at_ms": 1
            }]}
        }))
        .unwrap(),
    );
    let update = |app: &mut App, event| {
        let _ = task_board::update(app, TaskBoardMessage::Detail(event));
    };
    assert_eq!(app.task_board.composer_modes.get(ComposerEntry::Reply), ComposerMode::Simple);
    update(&mut app, Event::SetReplyComposerMode(ComposerMode::Advanced));
    update(&mut app, Event::ExpandComment(CommentTarget::Task));
    update(&mut app, Event::CollapseComment(CommentTarget::Task));
    update(&mut app, Event::ExpandComment(CommentTarget::Task));
    assert_eq!(app.task_board.composer_modes.get(ComposerEntry::Reply), ComposerMode::Advanced);
    assert!(app.task_board.detail.comment_drafts[&CommentTarget::Task].reply.request.is_some());
    let nested = CommentTarget::Reply("parent".into());
    for (target, body) in [(CommentTarget::Task, "Note"), (nested.clone(), "Reply")] {
        update(&mut app, Event::ExpandComment(target.clone()));
        let draft = app.task_board.detail.comment_drafts.get_mut(&target).unwrap();
        draft.body = text_editor::Content::with_text(body);
        draft.file_ids.push("attachment".into());
    }
    for mode in [ComposerMode::Advanced, ComposerMode::Simple] {
        update(&mut app, Event::SetReplyComposerMode(mode));
        assert_eq!(app.task_board.composer_modes.get(ComposerEntry::Reply), mode);
        let draft = &app.task_board.detail.comment_drafts[&nested];
        assert_eq!(draft.body.text().trim(), "Reply");
        assert_eq!(draft.file_ids, ["attachment"]);
        assert_eq!(
            app.task_board.detail.comment_drafts[&CommentTarget::Task].body.text().trim(),
            "Note"
        );
    }
}

#[test]
fn task_reply_composer_projects_selected_agent_and_references_and_rejects_stale_restart() {
    use crate::app::message::{TaskBoardMessage, task_board};
    use desktop_chat_input::input_panel::execution_model_picker as models;
    use desktop_config::config_desktop::preferences_scope;
    use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
    use desktop_task_board::creation::{AiAgent, AiDirectory};
    use desktop_task_board::detail::reply::{Action, Directory, Reference, ReferenceKind};
    use desktop_task_board::detail::{CommentTarget, Event};
    use iced::widget::text_editor;
    use serde_json::json;
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskReplyMode as Mode, AgentSchedulerTaskReplySession as Session,
        AgentSchedulerTaskReplyTarget as SessionTarget,
    };
    use vw_api_chat_identity::ReasoningEffortDto;

    let (mut app, _) = App::new();
    let task = Task::new(20);
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.detail.project = "/project".into();
    app.task_board.detail.task_id = task.id.clone();
    app.task_board.task_board_viewing_logs = Some(task);
    app.task_board.detail.data = Some(
        serde_json::from_value(json!({
            "created_at_ms": 1, "updated_at_ms": 1, "reply_agent": "profile:main",
            "reply_session": "missing", "collaboration": {}
        }))
        .unwrap(),
    );
    let dispatch = |app: &mut App, event| {
        let _ = task_board::update(app, TaskBoardMessage::Detail(event));
    };
    let target = CommentTarget::Task;
    let action = |action| Event::ReplyOptions(target.clone(), action);
    dispatch(&mut app, Event::ExpandComment(target.clone()));
    app.task_board.detail.comment_drafts.get_mut(&target).unwrap().body =
        text_editor::Content::with_text("Review the results");
    let delivery = |app: &App| {
        let detail = &app.task_board.detail;
        detail.comment_delivery(&detail.comment_drafts[&target])
    };
    assert_eq!(delivery(&app).unwrap().mode, Mode::Start);
    dispatch(&mut app, Event::ToggleReplyMenu(target.clone()));
    dispatch(&mut app, Event::SelectReplyMode(target.clone(), None));
    assert!(delivery(&app).is_none());

    let worker = AiAgent { id: "worker".into(), label: "Worker".into() };
    let directory = |session| {
        Box::new(Directory {
            agents: vec![worker.clone()],
            execution: Some(AiDirectory {
                agents: vec![],
                selected: worker.clone(),
                default_model: Some("fixture/model".into()),
                acp_backend: None,
                acp_sources: None,
                models: Some(vec![ProviderModelsSummary {
                    id: "fixture".into(),
                    name: "Fixture".into(),
                    models: vec![ModelSummary {
                        id: "model".into(),
                        name: "Fixture".into(),
                        enabled: true,
                        toolcall: true,
                        attachment: false,
                        context_limit: 1024,
                        detail: json!({
                            "api": { "id": "o3", "adapter": "openai-compatible" },
                            "capabilities": {
                                "reasoning": true,
                                "reasoning_options": [{"type": "effort", "values": ["low", "high"]}],
                            },
                        }),
                    }],
                }]),
            }),
            references: vec![Reference {
                id: "review".into(),
                label: "Review".into(),
                description: "Inspect results".into(),
                kind: ReferenceKind::Skill,
            }],
            unavailable: vec![],
            session,
        })
    };
    let next = |app: &App| app.task_board.detail.comment_drafts[&target].reply.request.unwrap();
    let scope = preferences_scope(&crate::app::config::gateway_client_endpoint());
    let loaded =
        |generation, result| action(Action::Loaded { generation, scope: scope.clone(), result });
    dispatch(&mut app, action(Action::Load));
    let first = next(&app);
    dispatch(&mut app, loaded(first, Ok(directory(None))));
    dispatch(&mut app, action(Action::PickAgent(Some(worker.id.clone()))));
    let pending = next(&app);
    dispatch(&mut app, loaded(first, Err("late".into())));
    assert_eq!(next(&app), pending);
    let session = |turn: &str| SessionTarget {
        agent: Some("profile:worker".into()),
        session: Session::Busy,
        active_turn_id: Some(turn.into()),
    };
    dispatch(&mut app, loaded(pending, Ok(directory(Some(session("turn-1"))))));
    dispatch(&mut app, action(Action::Model(models::Action::Open)));
    assert!(app.task_board.detail.comment_drafts[&target].reply.model.open);
    dispatch(
        &mut app,
        action(Action::Model(models::Action::Model {
            provider_id: "fixture".into(),
            model: "model".into(),
        })),
    );
    dispatch(
        &mut app,
        action(Action::Model(models::Action::Reasoning(Some(ReasoningEffortDto::High)))),
    );
    dispatch(&mut app, action(Action::Model(models::Action::Close)));
    dispatch(&mut app, action(Action::OpenReferences));
    dispatch(&mut app, action(Action::ReferenceKind(ReferenceKind::Skill)));
    dispatch(&mut app, action(Action::Search("results".into())));
    dispatch(&mut app, action(Action::SelectCurrent));
    dispatch(&mut app, action(Action::CloseReferences));
    let queued = delivery(&app).unwrap();
    assert_eq!(queued.mode, Mode::Queue);
    assert_eq!(queued.agent, "profile:worker");
    let options = queued.execution.unwrap();
    assert_eq!(options.model.as_deref(), Some("fixture/model"));
    assert_eq!(options.reasoning_effort, Some(ReasoningEffortDto::High));
    assert_eq!(options.skill_ids.unwrap(), ["review"]);

    dispatch(&mut app, Event::ToggleReplyMenu(target.clone()));
    let generation = app.task_board.detail.comment_drafts[&target].reply.session_request.unwrap();
    dispatch(
        &mut app,
        action(Action::SessionLoaded {
            generation,
            scope: scope.clone(),
            result: Ok(session("turn-1")),
        }),
    );
    dispatch(&mut app, Event::SelectReplyMode(target.clone(), Some(Mode::Restart)));
    assert_eq!(delivery(&app).unwrap().active_turn_id.as_deref(), Some("turn-1"));
    dispatch(&mut app, action(Action::Load));
    let pending = next(&app);
    dispatch(&mut app, loaded(pending, Ok(directory(Some(session("turn-2"))))));
    dispatch(&mut app, Event::PostComment(target.clone()));
    assert!(app.task_board.detail.posting_comment.is_none());
    assert_eq!(
        app.task_board.detail.comment_drafts[&target].body.text().trim(),
        "Review the results"
    );
    dispatch(&mut app, Event::ToggleReplyMenu(target.clone()));
    dispatch(&mut app, Event::SelectReplyMode(target.clone(), None));
    dispatch(&mut app, Event::PostComment(target.clone()));
    assert_eq!(app.task_board.detail.posting_comment.as_ref(), Some(&target));
}
