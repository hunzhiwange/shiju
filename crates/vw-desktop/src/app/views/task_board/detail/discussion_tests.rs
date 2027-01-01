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
        Some(Message::Project(project))
            if matches!(
                project.as_ref(),
                ProjectMessage::OpenProjectSessionPressed(path, session)
                    if path == "/project" && session == "reply-1"
            )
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
fn task_reply_composer_loads_options_for_nested_and_top_level_drafts() {
    use crate::app::message::{TaskBoardMessage, task_board};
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
    let nested = CommentTarget::Reply("parent".into());
    for (target, body) in [(CommentTarget::Task, "Note"), (nested.clone(), "Reply")] {
        update(&mut app, Event::ExpandComment(target.clone()));
        let draft = app.task_board.detail.comment_drafts.get_mut(&target).unwrap();
        assert!(draft.reply.request.is_some());
        draft.body = text_editor::Content::with_text(body);
        draft.file_ids.push("attachment".into());
    }

    for (target, body) in [(CommentTarget::Task, "Note"), (nested, "Reply")] {
        update(&mut app, Event::CollapseComment(target.clone()));
        let draft = &app.task_board.detail.comment_drafts[&target];
        assert_eq!(draft.body.text().trim(), body);
        assert_eq!(draft.file_ids, ["attachment"]);
    }
}

#[test]
fn task_comment_delivery_restores_the_last_regular_selection() {
    use crate::app::message::{TaskBoardMessage, task_board};
    use desktop_task_board::detail::{CommentDelivery, CommentTarget, Event};
    use gateway_desktop_settings::{
        TASK_DETAIL_COMMENT_ONLY_PREF_KEY as KEY, TASK_DETAIL_REPLY_AGENT_PREF_KEY as AGENT,
        TASK_DETAIL_REPLY_MODEL_PREF_KEY as MODEL,
    };
    use serde_json::json;
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskReplyMode as Mode, AgentSchedulerTaskReplySession as Session,
    };

    let (mut app, _) = App::new();
    let task = Task::new(20);
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.detail.project = "/project".into();
    app.task_board.detail.task_id = task.id.clone();
    app.task_board.task_board_viewing_logs = Some(task);
    app.task_board.detail.data = Some(
        serde_json::from_value(json!({
            "created_at_ms": 1, "updated_at_ms": 1, "reply_agent": "profile:main",
            "reply_session": "busy", "reply_active_turn_id": "turn-1", "collaboration": {},
        }))
        .unwrap(),
    );
    let target = CommentTarget::Task;
    let dispatch = |app: &mut App, event| {
        let _ = task_board::update(app, TaskBoardMessage::Detail(event));
    };
    let select = |app: &mut App, mode| {
        dispatch(app, Event::ToggleReplyMenu(target.clone()));
        dispatch(app, Event::SelectReplyMode(target.clone(), mode));
    };
    let reopen = |app: &mut App| {
        dispatch(app, Event::CollapseComment(target.clone()));
        dispatch(app, Event::ExpandComment(target.clone()));
    };
    let mode = |app: &App| {
        let detail = &app.task_board.detail;
        detail.reply_mode(&detail.comment_drafts[&target])
    };

    app.apply_bootstrap_app_config(json!({(KEY): true}));
    reopen(&mut app);
    assert_eq!(mode(&app), None);

    select(&mut app, Some(Mode::Restart));
    assert_eq!(mode(&app), Some(Mode::Restart));
    reopen(&mut app);
    assert_eq!(mode(&app), Some(Mode::Queue));

    select(&mut app, Some(Mode::Queue));
    app.apply_bootstrap_app_config(json!({(KEY): true}));
    app.task_board.detail.data.as_mut().unwrap().reply_session = Session::Missing;
    reopen(&mut app);
    assert_eq!(mode(&app), Some(Mode::Start));

    select(&mut app, None);
    reopen(&mut app);
    assert_eq!(mode(&app), None);

    app.apply_bootstrap_app_config(json!({
        (KEY): false,
        (AGENT): "profile:worker",
        (MODEL): {"agent": "profile:worker", "selection": {"model": "fixture/model"}},
    }));
    reopen(&mut app);
    let draft = &app.task_board.detail.comment_drafts[&target];
    assert_eq!(draft.reply.agent.as_deref(), Some("profile:worker"));
    assert_eq!(draft.reply.options().model.as_deref(), Some("fixture/model"));
    assert!(draft.delivery == CommentDelivery::CommentOnly);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn note_and_reply_expose_attachment_actions_when_collapsed_and_with_references() {
    use super::super::super::modals::modals_tests::help_rollout::{
        click, geometry, isolated_fixture, locate, renderer, scene,
    };
    use crate::app::message::TaskBoardMessage;
    use desktop_task_board::{
        creation::{AiAgent, AiDirectory},
        detail::{
            CommentDraft, CommentTarget, Event,
            reply::{Directory, picker_id},
        },
    };
    use iced::advanced::widget::{Id, Operation, operation::Focusable};
    use iced::{Rectangle, Size};
    use serde_json::json;

    struct Controls(Vec<(Id, Rectangle)>);
    impl Operation for Controls {
        fn traverse(&mut self, children: &mut dyn FnMut(&mut dyn Operation)) {
            children(self);
        }

        fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, _: &mut dyn Focusable) {
            if let Some(id) = id {
                self.0.push((id.clone(), bounds));
            }
        }
    }

    let Some(mut app) = isolated_fixture(
        module_path!(),
        "note_and_reply_expose_attachment_actions_when_collapsed_and_with_references",
    ) else {
        return;
    };
    app.task_board.detail.data = Some(
        serde_json::from_value(json!({
            "created_at_ms": 1, "updated_at_ms": 1, "reply_agent": "profile:main",
            "collaboration": {"comments": [
                {"id": "parent", "author": "owner", "body": "Discussion", "created_at_ms": 1}
            ]}
        }))
        .unwrap(),
    );
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let mut renderer = renderer().await;
    for target in [CommentTarget::Task, CommentTarget::Reply("parent".into())] {
        let id = picker_id(&target);
        let attachment = Id::from(format!("{id}-attachment"));
        let reference = Id::from(format!("{id}-add-reference"));
        let skills_id = Id::from(format!("{id}-Skills"));
        for expanded in [false, true] {
            if expanded {
                let mut draft = CommentDraft::default();
                draft.reply.loaded_agent = Some("profile:main".into());
                draft.reply.directory = Some(Box::new(Directory {
                    agents: vec![],
                    execution: Some(AiDirectory {
                        agents: vec![],
                        selected: AiAgent { id: "main".into(), label: "Main".into() },
                        default_model: None,
                        acp_backend: None,
                        acp_sources: None,
                        models: None,
                    }),
                    references: vec![],
                    unavailable: vec![],
                    session: None,
                }));
                app.task_board.detail.comment_drafts.insert(target.clone(), draft);
            }
            let view = super::composer_body(&app, i18n, target.clone());
            let mut ui = scene(view, &mut renderer, Size::new(420, 480));
            let mut controls = Controls(vec![]);
            ui.operate(&renderer, &mut controls);
            assert_eq!(controls.0.iter().any(|(id, _)| id == &reference), expanded);
            let (_, bounds) = controls.0.iter().find(|(id, _)| id == &attachment).unwrap();
            if expanded {
                let (_, skill_bounds) = controls.0.iter().find(|(id, _)| id == &skills_id).unwrap();
                assert!(skill_bounds.x + skill_bounds.width <= bounds.x);
                assert!((skill_bounds.center().y - bounds.center().y).abs() <= 1.0);
            } else {
                let label = i18n.__(if target == CommentTarget::Task {
                    "添加备注…"
                } else {
                    "回复…"
                });
                let labels = geometry(&mut ui, &renderer).labels;
                let placeholder = locate(&labels, label);
                assert!(placeholder.x + placeholder.width + 8.0 <= bounds.x);
                assert!((placeholder.center().y - bounds.center().y).abs() <= 1.0);
            }
            assert!(matches!(
                click(&mut ui, &mut renderer, bounds.center()).as_slice(),
                [Message::TaskBoard(__inner)]
                    if matches!(__inner.as_ref(), TaskBoardMessage::Detail(Event::PickAttachment(Some(actual))) if actual == &target)));
        }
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
            references: vec![
                Reference {
                    id: "review".into(),
                    label: "Review".into(),
                    description: "Inspect results".into(),
                    kind: ReferenceKind::Skill,
                },
                Reference {
                    id: "read".into(),
                    label: "Read".into(),
                    description: String::new(),
                    kind: ReferenceKind::Tool,
                },
                Reference {
                    id: "mcp-search".into(),
                    label: "Search".into(),
                    description: String::new(),
                    kind: ReferenceKind::Mcp,
                },
            ],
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
    assert!(delivery(&app).is_none());
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let comment_only_controls = super::reply_options::controls(
        &app,
        i18n,
        &target,
        &app.task_board.detail.comment_drafts[&target],
        Some("profile:worker"),
        false,
        None,
    );
    assert!(comment_only_controls.tools.is_empty());
    assert!(comment_only_controls.add.is_none());
    assert!(comment_only_controls.skills.is_none());
    assert!(comment_only_controls.model.is_none());
    drop(comment_only_controls);
    dispatch(&mut app, action(Action::Model(models::Action::Open)));
    assert!(!app.task_board.detail.comment_drafts[&target].reply.model.open);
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
    dispatch(&mut app, Event::SelectReplyMode(target.clone(), Some(Mode::Queue)));
    let draft = &app.task_board.detail.comment_drafts[&target];
    let controls = super::reply_options::controls(
        &app,
        i18n,
        &target,
        draft,
        Some("profile:worker"),
        false,
        None,
    );
    assert_eq!(controls.tools.len(), 2);
    assert!(controls.add.is_some());
    assert!(controls.skills.is_some());
    assert!(controls.model.is_some());
    drop(controls);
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
    dispatch(&mut app, action(Action::OpenReferencePicker(ReferenceKind::Tool)));
    dispatch(&mut app, action(Action::ToggleReference("read".into())));
    dispatch(&mut app, action(Action::CloseReferences));
    dispatch(&mut app, action(Action::OpenReferences));
    dispatch(&mut app, action(Action::ReferenceKind(ReferenceKind::Mcp)));
    dispatch(&mut app, action(Action::ToggleReference("mcp-search".into())));
    dispatch(&mut app, action(Action::CloseReferences));
    let queued = delivery(&app).unwrap();
    assert_eq!(queued.mode, Mode::Queue);
    assert_eq!(queued.agent, "profile:worker");
    let options = queued.execution.unwrap();
    assert_eq!(options.model.as_deref(), Some("fixture/model"));
    assert_eq!(options.reasoning_effort, Some(ReasoningEffortDto::High));
    assert_eq!(options.skill_ids.unwrap(), ["review"]);
    assert_eq!(options.tool_ids.unwrap(), ["read"]);
    assert_eq!(options.mcp_tool_ids.unwrap(), ["mcp-search"]);
    let card = |app: &App| {
        super::reply_options::context_card(
            i18n,
            &target,
            &app.task_board.detail.comment_drafts[&target],
            Some("profile:worker"),
            &Default::default(),
        )
    };
    assert!(card(&app).is_some());
    dispatch(&mut app, action(Action::OpenReferencePicker(ReferenceKind::Skill)));
    dispatch(&mut app, action(Action::ToggleReference("review".into())));
    dispatch(&mut app, action(Action::CloseReferences));
    let options = delivery(&app).unwrap().execution.unwrap();
    assert_eq!(options.skill_ids, Some(Vec::new()));
    assert!(card(&app).is_some());
    dispatch(&mut app, action(Action::ClearReferences));
    assert!(card(&app).is_none());
    let options = delivery(&app).unwrap().execution.unwrap();
    assert_eq!(options.model.as_deref(), Some("fixture/model"));
    assert!(ReferenceKind::ALL.into_iter().all(|kind| kind.ids(&options).is_none()));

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
    assert!(
        super::reply_options::controls(
            &app,
            i18n,
            &target,
            &app.task_board.detail.comment_drafts[&target],
            Some("profile:worker"),
            false,
            None,
        )
        .model
        .is_none()
    );
    dispatch(&mut app, Event::PostComment(target.clone()));
    assert_eq!(app.task_board.detail.posting_comment.as_ref(), Some(&target));

    let detail = &mut app.task_board.detail;
    detail.posting_comment = None;
    detail.request = None;
    detail.comment_drafts.remove(&target);
    dispatch(&mut app, Event::ExpandComment(target.clone()));
    assert!(delivery(&app).is_none());
    let draft = &app.task_board.detail.comment_drafts[&target];
    assert_eq!(draft.reply.agent.as_deref(), Some("profile:worker"));
    assert_eq!(draft.reply.options().model.as_deref(), Some("fixture/model"));
    assert_eq!(draft.reply.options().reasoning_effort, None);
}
