use super::super::{assistants, chat, shared, shared_api};
use super::*;
use crate::app::{
    Screen,
    config::desktop_test_gateway::TestServer,
    message::{
        ChatMessage,
        project::{PreparedSessionOpenSource, ProjectMessage},
    },
};
use iced::futures::StreamExt;
use iced_runtime::{Action, task::into_stream};
use serde_json::{Value, json};
use std::sync::Arc;

const ACCOUNT: &str = r#"{"user_id":"103","company_id":"42","account_id":"fixture","account_name":"fixture","name":"测试账号","source_type":"local","external_user_id":"","allow_console_login":true,"status":"enabled"}"#;

fn signed_in_app(port: u16) -> App {
    let server = config_ui::GatewayClientServerConfig {
        port,
        ..Default::default()
    };
    let id = server.id.clone();
    crate::app::update_gateway_client_config(move |config| config.set_servers(vec![server], id))
        .unwrap();

    use crate::app::account::{
        AccountIdentity, AccountOrigin, AccountRepository, SecretSkey, VerifiedAccount,
    };
    let mut repository = AccountRepository::default();
    repository.upsert_verified(
        VerifiedAccount::from_parts(
            AccountIdentity::new("42", "测试公司", "103", "enabled").unwrap(),
            SecretSkey::new("fixture-login").unwrap(),
        ),
        AccountOrigin::ManualSkey,
    );
    let (mut app, _) = App::new();
    app.account.replace_repository(repository);
    app.navigation_tabs.screen = Screen::DigitalEmployees;
    app
}

async fn output(task: Task<Message>) -> Message {
    let mut stream = into_stream(task).expect("message task");
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            if let Action::Output(message) = stream.next().await.expect("task output") {
                return message;
            }
        }
    })
    .await
    .expect("gateway fixture response")
}

async fn check_entry(kind: &str) {
    let (_lock, home, _guard) = crate::app::config::desktop_test_gateway::temp_home();
    let server = TestServer::start_matching(
        3,
        |request| request.path.starts_with("/v1/chat/") || request.path == "/v1/shiju/account/me",
        |request| {
            if request.path == "/v1/shiju/account/me" {
                return (200, ACCOUNT);
            }
            if request.path.ends_with("/stop") {
                return (200, r#"{"cancelled":true}"#);
            }
            (
                200,
                concat!(
                    "id: 1\ndata: {\"type\":\"chat.delta\",\"delta\":\"员工回复\"}\n\n",
                    "id: 2\ndata: {\"type\":\"chat.done\",\"message_id\":\"assistant-1\",\"parent_message_id\":\"user-1\"}\n\n",
                ),
            )
        },
    );
    let mut app = signed_in_app(server.port);
    let project_path = home.path().to_string_lossy().into_owned();
    app.navigation_tabs.project_path = Some(project_path.clone());
    app.workspace_state.project_id = Some("fixture-project".into());
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("普通会话未发送");
    app.session_state.files = vec!["/tmp/ordinary-draft.txt".into()];

    let event = if kind == "private" {
        app.digital_employees.page = Page::Assistants;
        app.digital_employees.assistants.data = Some(Arc::new(assistants::Snapshot {
            mine: vec![
                serde_json::from_value(json!({
                    "employee_id":"worker-1","name":"测试员工","department_path":"",
                    "owner_user_id":"103","created_by":"103","owned_by_caller":true,
                    "publish_status":"PUBLISHED","status":"ACTIVE","runtime_status":"on_duty",
                    "capability_summary":{"skill_count":0,"mcp_count":0},"usage_count":0,
                }))
                .unwrap(),
            ],
            governance: Ok(None),
            members: Default::default(),
        }));
        Event::Assistants(assistants::ListEvent::Chat("worker-1".into()))
    } else {
        app.digital_employees.page = Page::Shared;
        app.digital_employees.shared.directory =
            Some(Arc::new(shared_api::Directory {
                employees: vec![serde_json::from_value(json!({
                "employee_id":"worker-1","name":"测试员工","visibility":"org","status":"ACTIVE",
                "publish_status":"PUBLISHED","active_version_id":"version-1",
            })).unwrap()],
                access: Default::default(),
                templates: None,
                counts: None,
            }));
        Event::Shared(shared::ListEvent::Chat("worker-1".into()))
    };
    let response = output(app.update(Message::DigitalEmployees(Box::new(event)))).await;
    let _ = app.update(response);
    assert_eq!(app.current_session_runtime().agent_label.as_deref(), Some("测试员工"));
    assert_eq!(app.current_session_runtime().employee_chat_label().as_deref(), Some("数字员工 · 测试员工"));
    assert!(app.current_session_runtime().employee_portrait.is_some());
    assert!(app.session_state.files.is_empty());
    assert!(app.current_session_runtime().input_editor.text().trim().is_empty());
    let blank = app.get_session_runtime(crate::app::session::EMPTY_SESSION_ID);
    assert_eq!(blank.input_editor.text().trim(), "普通会话未发送");
    assert_eq!(blank.parked_input_files.unwrap(), ["/tmp/ordinary-draft.txt"]);

    app.chat_view.active_session_view_state.base_ready = true;
    app.workspace_state.project_id = Some("fixture-project".into());
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("你好");
    let expected_message = if kind == "shared" {
        let _ = app.update(Message::Chat(Box::new(ChatMessage::EmployeeCommandSelected {
            input: "/new",
            needs_argument: false,
        })));
        assert_eq!(app.current_session_runtime().input_editor.text(), "你好");
        "/new"
    } else {
        let _ = app.update(Message::Chat(Box::new(ChatMessage::SendPressed)));
        "你好"
    };
    let runtime = app.current_session_runtime();
    let request = runtime.request_lifecycle.active_agent_request.expect("employee chat request");
    let selection = chat::Selection {
        target: runtime.employee_target.clone().expect("employee target"),
        name: "测试员工".into(),
        portrait: runtime.employee_portrait.clone(),
    };
    let _ = super::open_draft(&mut app, selection);
    let second_session = app.session_state.active_session_id.clone().expect("second employee draft");
    assert_ne!(second_session, request.session);
    assert!(app.get_session_runtime(&request.session).request_lifecycle.is_requesting);
    let _ = app.update(Message::Project(Box::new(ProjectMessage::OpenProjectSessionPressed(
        project_path.clone(),
        request.session.clone(),
    ))));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some(request.session.as_str()));
    let endpoint = crate::app::config::gateway_client_endpoint();
    let credential = chat::credential(&app, &endpoint).expect("verified SHIJU account on a default local gateway");
    let mut stream = desktop_session::agent_stream::employee_agent_stream(
        &request,
        crate::app::config::config_access(),
        endpoint,
        credential,
        runtime.employee_target,
    );
    let mut done = None;
    let mut delta = false;
    while let Some(event) = stream.next().await {
        let message = ChatMessage::from(event);
        match message {
            ChatMessage::AgentStreamDone(_, usage, assistant, parent) => {
                done = Some((usage, assistant, parent));
                break;
            }
            ChatMessage::AgentStreamDelta(_, ref text) => {
                delta |= text == "员工回复";
                let _ = app.update(Message::Chat(Box::new(message)));
            }
            ChatMessage::AgentStreamError(_, ref error) => panic!("{error}"),
            _ => {}
        }
    }
    assert!(delta);
    let (usage, assistant, parent) = done.expect("completed employee stream");
    let stopped = output(app.update(Message::Chat(Box::new(ChatMessage::CancelPressed)))).await;
    assert!(matches!(stopped, Message::Chat(__inner) if matches!(__inner.as_ref(), ChatMessage::AgentStreamStopFinished(_, Ok(true)))));
    let recorded = server.take_requests();
    let body: Value = serde_json::from_str(&recorded[1].body).unwrap();
    assert_eq!(body["agent"], "acp-employee-acp");
    assert_eq!(body["session_id"], request.session);
    assert_eq!(body["options"]["employee_target"], json!({"employee_id":"worker-1","kind":kind}));
    assert_eq!(body["messages"], json!([{"role":"user","content":expected_message}]));
    assert!(recorded[2].path.ends_with("/stop"));

    let info = session_info::Info {
        id: request.session.clone(),
        slug: "fixture".into(),
        project_id: "fixture-project".into(),
        directory: project_path.clone(),
        parent_id: None,
        summary: None,
        share: None,
        title: "员工会话".into(),
        version: "0.0.0".into(),
        time: session_info::TimeInfo { created: 1, updated: 2, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    };
    let _ = app.update(Message::Chat(Box::new(ChatMessage::DraftResponseReloaded {
        id: request.id,
        usage,
        assistant_message_id: assistant,
        parent_message_id: parent,
        publication: Some(Box::new(
            desktop_session::message::chat::stream::draft::DraftPublication { info, preview: None },
        )),
    })));
    assert!(app.session_state.sessions.iter().any(|info| info.id == request.session));

    let messages = app.chat_view.chat.clone();
    let ids = app.chat_view.chat_message_ids.clone();
    assert_eq!(messages.len(), 2);
    assert_eq!(ids, [Some("user-1".into()), Some("assistant-1".into())]);
    let _ = crate::app::message::project::open_session_draft(
        &mut app,
        project_path.clone(),
        project_path.clone(),
    );
    assert_eq!(app.current_session_runtime().input_editor.text().trim(), "普通会话未发送");
    assert_eq!(app.session_state.files, ["/tmp/ordinary-draft.txt"]);
    app.session_state.files.clear();
    app.session_state.session_runtime_states.remove(&request.session);
    app.session_state.session_chat_cache.remove(&request.session);
    app.session_state.session_chat_message_id_cache.remove(&request.session);
    app.session_state.session_view_cache.remove(&request.session);
    let _ = app.update(Message::Project(Box::new(ProjectMessage::OpenProjectSessionPressed(
        project_path.clone(),
        request.session.clone(),
    ))));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some(request.session.as_str()));
    let mut prepared = crate::app::session::prepare_session_open(
        request.session.clone(),
        messages,
        ids.clone(),
        Default::default(),
        Vec::new(),
        Vec::new(),
        2,
        None,
        false,
    );
    prepared.agent_binding = Some(vw_api_chat_identity::SessionAgentIdentity {
        agent: EMPLOYEE_CHAT_PROFILE.into(),
        label: Some("数字员工 · worker-1".into()),
        acp_agent: Some("employee-acp".into()),
    });
    let open_generation = app.session_state.session_view_cache.begin_open(&request.session);
    for _ in 0..2 {
        let _ = app.update(Message::Project(Box::new(ProjectMessage::SessionOpenPrepared {
            target_session_id: request.session.clone(),
            project_path: project_path.clone(),
            open_generation,
            source: PreparedSessionOpenSource::RemoteHistory,
            result: Ok(prepared.clone()),
        })));
    }
    assert_eq!(app.chat_view.chat_message_ids, ids);
    assert!(app.current_session_runtime().is_employee_chat());
    assert!(app.current_session_runtime().employee_target.is_none());
    assert_eq!(app.current_session_runtime().employee_chat_label().as_deref(), Some("数字员工"));
    let label_request = app.digital_employees.history_label_request.clone().expect("history name lookup");
    let _ = app.update(Message::DigitalEmployees(Box::new(Event::HistoryLabelLoaded(
        label_request,
        Some(chat::EmployeeAppearance {
            name: "测试员工".into(),
            portrait: super::super::portraits::avatar("测试员工", false),
        }),
    ))));
    assert_eq!(app.current_session_runtime().employee_chat_label().as_deref(), Some("数字员工 · 测试员工"));
    assert!(app.current_session_runtime().employee_portrait.is_some());
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("你好");
    let _ = app.update(Message::Chat(Box::new(ChatMessage::SendPressed)));
    let continuation = app
        .current_session_runtime()
        .request_lifecycle
        .active_agent_request
        .expect("continued employee chat");
    assert_eq!(continuation.session, request.session);
    assert_ne!(continuation.id, request.id);
    assert_eq!(
        app.chat_view
            .chat
            .iter()
            .filter(|message| {
                message.role == crate::app::models::ChatRole::User && message.content == "你好"
            })
            .count(),
        2
    );

    let _ = app.update(Message::Account(Box::new(crate::app::message::AccountMessage::RepositoryLoaded(
        Ok(Default::default()),
    ))));
    let _ =
        app.update(Message::Chat(Box::new(ChatMessage::AgentStreamDelta(continuation.id, "旧回复".into()))));
    let _ = app
        .update(Message::Chat(Box::new(ChatMessage::AgentStreamError(continuation.id, "旧会话错误".into()))));
    assert!(
        app.toast_state
            .active_toast
            .as_ref()
            .is_none_or(|toast| !toast.message.contains("旧会话错误"))
    );
    assert!(app.session_state.active_session_id.is_none());
    assert!(app.chat_view.chat.is_empty());
}

#[tokio::test]
async fn employee_acp_desktop_private_chat_request_and_stop() {
    check_entry("private").await;
}

#[tokio::test]
async fn employee_acp_desktop_shared_chat_request_and_stop() {
    check_entry("shared").await;
}

fn populate_picker(app: &mut App) {
    app.digital_employees.assistants.data = Some(Arc::new(assistants::Snapshot {
        mine: vec![serde_json::from_value(json!({
            "employee_id":"private-1","name":"私有员工","department_path":"",
            "owner_user_id":"103","created_by":"103","owned_by_caller":true,
            "publish_status":"PUBLISHED","status":"ACTIVE","runtime_status":"on_duty",
            "capability_summary":{"skill_count":0,"mcp_count":0},"usage_count":0,
        })).unwrap()],
        governance: Ok(None),
        members: Default::default(),
    }));
    app.digital_employees.shared.directory = Some(Arc::new(shared_api::Directory {
        employees: vec![serde_json::from_value(json!({
            "employee_id":"shared-1","name":"共享员工","visibility":"org","status":"ACTIVE",
            "publish_status":"PUBLISHED","active_version_id":"version-1",
        })).unwrap()],
        access: Default::default(),
        templates: None,
        counts: None,
    }));
}

#[tokio::test]
async fn cli_workbench_employee_picker_preserves_chat_and_sends_only_the_selected_target() {
    use super::super::chat_picker;
    use crate::app::cli_workbench::{Action as WorkbenchAction, Event as WorkbenchEvent, tests::open_employee_launch};

    let (_lock, _home, _guard) = crate::app::config::desktop_test_gateway::temp_home();
    for (surface, kind, id, scope) in [
        (Surface::Workbench, EmployeeKind::Private, "private-1", "private"),
        (Surface::Workbench, EmployeeKind::Shared, "shared-1", "shared"),
        (Surface::Terminal, EmployeeKind::Private, "private-1", "private"),
        (Surface::Terminal, EmployeeKind::Shared, "shared-1", "shared"),
    ] {
        let server = TestServer::start_matching(
            2,
            |request| matches!(request.path.as_str(), "/v1/shiju/account/me" | "/v1/projects/a/cli-workbench/sessions"),
            |request| {
                if request.path == "/v1/shiju/account/me" {
                    return (200, ACCOUNT);
                }
                (201, r#"{"id":"employee-session","project_id":"a","directory":"/projects/a",
                    "target":{"kind":"acp","agent":"acp-employee-acp"},"state":"ready",
                    "acp_model_source":"cli_local","capabilities":{"available":true,
                    "terminal":false,"delivery":"structured"}}"#)
            },
        );
        let mut app = signed_in_app(server.port);
        populate_picker(&mut app);
        let runtime = app.current_session_runtime_mut();
        runtime.request_lifecycle.request_started_ms = 1;
        runtime.input_editor = iced::widget::text_editor::Content::with_text("保留草稿");
        let main = open_employee_launch(&mut app, surface);
        let event = |action| surface.message(WorkbenchEvent::Window(main, action));
        let picker = |event| Message::DigitalEmployees(Box::new(Event::ChatPicker(event)));
        assert!(chat_picker::is_open(&app));
        if kind == EmployeeKind::Shared {
            let _ = app.update(picker(chat_picker::Event::Scope(kind)));
        }
        let target = EmployeeTarget { employee_id: id.into(), kind };
        let checked = output(app.update(picker(chat_picker::Event::Select(target.clone())))).await;
        let _ = app.update(checked);
        assert!(!chat_picker::is_open(&app));
        assert_eq!(surface.state(&app).employee_launch().unwrap().1, Some(&target));
        assert!(app.current_session_runtime().employee_target.is_none());
        assert_eq!(app.current_session_runtime().input_editor.text(), "保留草稿");
        let started = output(app.update(event(WorkbenchAction::Confirm))).await;
        let _ = app.update(started);
        let requests = server.take_requests();
        let start: Value = serde_json::from_str(&requests[1].body).unwrap();
        assert_eq!(start["acp"], json!({
            "model_source":"cli_local", "employee_target":{"employee_id":id,"kind":scope}
        }));
        assert!(!start["auto_resume"].as_bool().unwrap_or(false));
        assert!(!requests[1].body.contains("fixture-login"));
        if surface == Surface::Terminal {
            let group = app.terminal.active_group();
            assert!(app.terminal_ssh.terminal_ssh_visible(Some("/projects/a"), group));
            let _ = invalidate_chats(&mut app, None);
            assert!(!app.terminal_ssh.terminal_ssh_visible(Some("/projects/a"), group));
        }
    }
}

#[tokio::test]
async fn employee_acp_picker_allows_agent_changes_only_before_first_send() {
    use super::super::chat_picker;

    let (_lock, _home, _guard) = crate::app::config::desktop_test_gateway::temp_home();
    let server = TestServer::start_matching(
        2,
        |request| request.path == "/v1/shiju/account/me",
        |_| (200, ACCOUNT),
    );
    let mut app = signed_in_app(server.port);
    app.navigation_tabs.screen = Screen::Project;
    let mut entry = crate::app::state::DelegateAgentSettingsEntry::from_config(EMPLOYEE_CHAT_PROFILE, None);
    entry.enabled = true;
    app.agents_settings.entries.push(entry);
    app.agents_settings.entries.push(crate::app::state::DelegateAgentSettingsEntry::from_config(
        "acp-codex",
        Some(config_agent::AgentDefinitionConfig {
            runtime: config_agent_profile::AgentRuntime::Acp { backend: "codex".into() },
            ..Default::default()
        }),
    ));
    populate_picker(&mut app);
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("保留草稿");

    let open = || Message::Chat(Box::new(ChatMessage::SessionAgentSelected(Some(EMPLOYEE_CHAT_PROFILE.into()))));
    let select_codex = || Message::Chat(Box::new(ChatMessage::SessionAgentSelected(Some("acp-codex".into()))));
    let picker_event = |event| Message::DigitalEmployees(Box::new(Event::ChatPicker(event)));
    let private = EmployeeTarget { employee_id: "private-1".into(), kind: EmployeeKind::Private };
    let shared = EmployeeTarget { employee_id: "shared-1".into(), kind: EmployeeKind::Shared };
    let _ = app.update(open());
    assert!(chat_picker::is_open(&app));
    let _ = app.update(Message::Chat(Box::new(ChatMessage::SendPressed)));
    assert!(app.session_state.active_session_id.is_none());
    let checked = output(app.update(picker_event(chat_picker::Event::Select(private.clone())))).await;
    let _ = app.update(checked);
    assert_eq!(app.current_session_runtime().employee_target, Some(private.clone()));

    let _ = app.update(select_codex());
    let runtime = app.current_session_runtime();
    assert_eq!(runtime.agent.as_deref(), Some("acp-codex"));
    assert_eq!(runtime.acp_agent.as_deref(), Some("codex"));
    assert!(!runtime.is_employee_chat());
    assert_eq!(runtime.input_editor.text(), "保留草稿");

    let _ = app.update(open());
    let _ = app.update(picker_event(chat_picker::Event::Scope(EmployeeKind::Shared)));
    let checked = output(app.update(picker_event(chat_picker::Event::Select(shared.clone())))).await;
    let _ = app.update(checked);
    let runtime = app.current_session_runtime();
    assert_eq!(runtime.employee_target, Some(shared.clone()));
    assert_eq!(runtime.input_editor.text(), "保留草稿");
    assert_eq!(runtime.acp_model_source, vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal);
    app.current_session_runtime_mut().request_lifecycle.request_started_ms = 1;
    let _ = app.update(select_codex());
    let _ = app.update(open());
    let _ = app.update(picker_event(chat_picker::Event::Select(private)));
    assert!(!chat_picker::is_open(&app));
    assert_eq!(app.current_session_runtime().employee_target, Some(shared));
}

#[tokio::test]
async fn employee_acp_desktop_chat_action_has_readable_text_in_both_themes() {
    use desktop_ui_controls::system_settings_common::rounded_action_btn_style;
    use iced::advanced::{
        clipboard,
        renderer::{Headless, Style},
    };
    use iced::{Background, Font, Point, Renderer, Size, Theme, mouse, widget::button::Status};
    use iced_runtime::user_interface::{Cache, UserInterface};

    {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        for font in crate::fonts::load_all() {
            fonts.load_font(font);
        }
    }
    let mut renderer =
        Renderer::new(Font::with_name("Noto Sans CJK SC"), 14.0.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let size = Size::new(80.0, 50.0);
    for theme in [Theme::Light, Theme::Dark] {
        let style = rounded_action_btn_style(&theme, Status::Active);
        let Some(Background::Color(background)) = style.background else {
            panic!("chat action needs a visible background");
        };
        assert!(style.text_color.is_readable_on(background));

        let button =
            super::super::view::chat_action(desktop_i18n::I18n::new(Default::default()), Some(Message::DigitalEmployees(Box::new(Event::Refresh))));
        let mut ui = UserInterface::build(button, size, Cache::new(), &mut renderer);
        let mut messages = Vec::new();
        let _ = ui.update(
            &[iced::Event::Window(
                iced::window::Event::RedrawRequested(iced::time::Instant::now()),
            )],
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        assert!(messages.is_empty());
        ui.draw(
            &mut renderer,
            &theme,
            &Style { text_color: theme.palette().text },
            mouse::Cursor::Unavailable,
        );
        let pixels = renderer.screenshot(Size::new(160, 100), 2.0, theme.palette().background);
        let [red, green, blue, _] = style.text_color.into_rgba8();
        let glyph_pixels = pixels
            .chunks_exact(160 * 4)
            .skip(16)
            .take(42)
            .flat_map(|row| row.chunks_exact(4).skip(24).take(56))
            .filter(|pixel| {
                pixel[0].abs_diff(red) <= 24
                    && pixel[1].abs_diff(green) <= 24
                    && pixel[2].abs_diff(blue) <= 24
            })
            .count();
        assert!(glyph_pixels > 20, "{theme:?}: found {glyph_pixels} legible text pixels");
        let _ = ui.update(
            &[
                iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            mouse::Cursor::Available(Point::new(25.0, 15.0)),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        assert!(matches!(messages.as_slice(), [Message::DigitalEmployees(__inner)] if matches!(__inner.as_ref(), Event::Refresh)));
    }
}
