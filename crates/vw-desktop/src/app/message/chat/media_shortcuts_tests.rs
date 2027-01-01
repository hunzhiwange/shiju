use super::*;
use super::super::media_jobs::{self, Event};
use desktop_session::message::chat::input::popovers::{
    WorkbenchTaskAgent, WorkbenchTaskAgentCatalog, WorkbenchTaskMode,
    WorkbenchTaskSchedulerPage as Page,
};
use iced::widget::text_editor;
use vw_gateway_client::media::MediaOperation;

fn assert_workbench_skill_tag(app: &App) {
    use desktop_chat_tools::state::ManualContextItem;

    let runtime = app.current_session_runtime();
    let id = "shiju-cli-workbench";
    assert!(runtime.tool_selector.is_manual_skill_selected(id));
    assert!(runtime.tool_selector.context_position(&ManualContextItem::Skill(id.into())).is_some());
    assert!(!runtime.input_editor.text().contains(id));
}

#[test]
fn acp_native_23_shortcut_roundtrips_vendor_values_only_after_confirmation() {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use desktop_session::message::chat::{
        input::popovers::WorkbenchNativeEvent as NativeEvent,
        native::{NativeAction, NativeReply, NativeScope},
    };
    use vw_api_acp_model::native_options::*;
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("dispatch".into());
    app.navigation_tabs.project_path = Some("/projects/a".into());
    app.session_state.input_popovers.set_media_shortcuts(true);
    let mut scope = NativeScope::draft(
        &crate::app::config::gateway_client_endpoint(),
        app.main_window_id,
        "dispatch".into(),
        None,
        app.navigation_tabs.project_path.clone(),
        "writer".into(),
        "codex".into(),
    );
    scope.account_generation = app.session_state.gateway_user_generation;
    app.session_state.input_popovers.workbench_task_scheduler = Some(Page::Agents {
        mode: WorkbenchTaskMode::NATIVE_ACP,
        catalog: WorkbenchTaskAgentCatalog::Ready(vec![WorkbenchTaskAgent {
            key: scope.agent.clone(),
            label: "Writer".into(),
            native_scope: Some(scope.clone()),
        }]),
    });
    let emit = |event| Message::Chat(Box::new(ChatMessage::WorkbenchTaskNative(event)));
    let _ = app.update(emit(NativeEvent::Open("writer".into())));
    let value = "组织/模型 '$(echo unsafe)'";
    let respond = |app: &mut App| {
        let Some(Page::Native { state, .. }) =
            &app.session_state.input_popovers.workbench_task_scheduler
        else {
            panic!()
        };
        let reply = NativeReply {
            scope: scope.clone(),
            generation: state.generation(),
            response: AcpNativeResponse::Catalog(AcpNativeCatalog {
                backend: "codex".into(),
                options: vec![AcpNativeOption {
                    address: AcpNativeAddress::Model,
                    category: Some("model".into()),
                    name: "Model".into(),
                    description: None,
                    read_only: None,
                    current: Some(AcpNativeValue::Select(value.into())),
                    state: AcpNativeState::Confirmed,
                    kind: AcpNativeKind::Select(vec![AcpNativeChoice {
                        id: value.into(),
                        name: value.into(),
                        group: None,
                        unavailable: false,
                        description: None,
                    }]),
                }],
            }),
        };
        let _ = app.update(emit(NativeEvent::Loaded(reply)));
    };
    respond(&mut app);
    let entry = AcpNativeEntry {
        address: AcpNativeAddress::Model,
        value: AcpNativeValue::Select(value.into()),
    };
    let _ = app.update(emit(NativeEvent::Change(NativeAction::Select(
        entry.clone(),
    ))));
    let _ = app.update(emit(NativeEvent::Confirm));
    assert!(app.session_state.input_text.is_empty());
    respond(&mut app);
    let _ = app.update(emit(NativeEvent::Confirm));
    let draft = &app.session_state.input_text;
    assert_workbench_skill_tag(&app);
    assert!(!draft.contains("unsafe"));
    let encoded = draft
        .split_whitespace()
        .find_map(|part| part.strip_prefix("--acp-native-selection="))
        .unwrap();
    let selection: AcpNativeSelection =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(encoded).unwrap()).unwrap();
    assert_eq!(selection.values, vec![entry]);
    assert_eq!(selection.backend, "codex");
    assert!(
        !app.current_session_runtime()
            .request_lifecycle
            .is_requesting
    );
}

#[test]
fn workbench_task_shortcut_uses_the_current_session_model_in_the_draft() {
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("workbench-dispatch".into());
    app.session_state.model = "another-provider/another-model".into();
    let runtime = app.current_session_runtime_mut();
    runtime.model = "project-provider/project-model".into();
    runtime.input_editor = text_editor::Content::with_text("已有任务");
    app.session_state.input_popovers.set_media_shortcuts(true);
    let _ = app.update(Message::Chat(Box::new(ChatMessage::WorkbenchTaskSchedulerPageChanged(Some(
        Page::Managed(WorkbenchTaskAgent { native_scope: None, key: "acp-claude".into(), label: "Claude Code".into() }),
    )))));

    let _ = app.update(Message::Chat(Box::new(ChatMessage::WorkbenchTaskModelSelected(None))));

    let draft = app.session_state.input_text.as_str();
    assert!(draft.starts_with("已有任务"));
    assert_workbench_skill_tag(&app);
    assert!(draft.contains("start acp 'acp-claude' --model-source session-model --model='project-provider/project-model' --yes"));
    assert!(!app.session_state.input_popovers.media_shortcuts);
    assert!(app.session_state.input_popovers.workbench_task_scheduler.is_none());
    assert!(!app.current_session_runtime().request_lifecycle.is_requesting);
}

#[test]
fn workbench_task_shortcut_opens_model_search_without_a_default_and_does_not_change_the_chat_model() {
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("workbench-dispatch-auto".into());
    let runtime = app.current_session_runtime_mut();
    runtime.model.clear();
    app.session_state.input_popovers.set_media_shortcuts(true);
    let agent = WorkbenchTaskAgent { native_scope: None, key: "acp-gemini".into(), label: "Gemini".into() };
    let _ = app.update(Message::Chat(Box::new(ChatMessage::WorkbenchTaskSchedulerPageChanged(Some(
        Page::Managed(agent.clone()),
    )))));
    let _ = app.update(Message::Chat(Box::new(ChatMessage::WorkbenchTaskModelSelected(None))));

    assert!(matches!(
        app.session_state.input_popovers.workbench_task_scheduler,
        Some(Page::Models { .. })
    ));
    assert!(app.session_state.input_text.is_empty());
    let _ = app.update(Message::Chat(Box::new(ChatMessage::WorkbenchTaskSchedulerPageChanged(Some(
        Page::Models { agent, query: "custom-model".into() },
    )))));
    let _ = app.update(Message::Chat(Box::new(ChatMessage::WorkbenchTaskModelSelected(Some(
        "custom-provider/custom-model".into(),
    )))));

    assert!(
        app.session_state
            .input_text
            .contains("start acp 'acp-gemini' --model-source session-model --model='custom-provider/custom-model' --yes")
    );
    let runtime = app.current_session_runtime();

    assert!(runtime.model.is_empty());
}

#[test]
fn workbench_tui_shortcut_passes_the_selected_terminal_to_the_chat_agent() {
    let mut app = App::new().0;
    app.general_settings.desktop_locale = config_ui::DesktopLocale::English;
    app.navigation_tabs.project_path = Some("/tmp/team's app".into());
    app.session_state.active_session_id = Some("workbench-dispatch-tui".into());
    app.current_session_runtime_mut().input_editor = text_editor::Content::with_text("Review my plan.");
    app.session_state.input_popovers.set_media_shortcuts(true);
    app.session_state.input_popovers.workbench_task_scheduler = Some(Page::Agents {
        mode: WorkbenchTaskMode::Tui,
        catalog: WorkbenchTaskAgentCatalog::Ready(vec![WorkbenchTaskAgent {
            native_scope: None,
            key: "claude".into(),
            label: "Claude Code".into(),
        }]),
    });

    let _ = app.update(Message::Chat(Box::new(ChatMessage::WorkbenchTaskTuiSelected("codex".into()))));
    assert!(app.session_state.input_popovers.media_shortcuts);
    assert_eq!(app.current_session_runtime().input_editor.text().trim(), "Review my plan.");

    let _ = app.update(Message::Chat(Box::new(ChatMessage::WorkbenchTaskTuiSelected("claude".into()))));
    let draft = &app.session_state.input_text;
    assert_workbench_skill_tag(&app);
    assert!(draft.starts_with("Review my plan."));
    assert!(draft.contains("Use this turn's request and the conversation context"));
    assert!(draft.contains("\n```sh\nshiju workbench start native-cli 'claude' --directory='/tmp/team'\"'\"'s app' --prompt-stdin --yes\n```"));
    assert!(!app.session_state.input_popovers.media_shortcuts);
    assert!(!app.current_session_runtime().request_lifecycle.is_requesting);
}

#[test]
fn default_media_shortcut_appends_to_draft_without_loading_a_picker_or_sending() {
    use desktop_session::message::chat::{
        request::{ChatSendBehavior, MediaModelChoice},
        send_input::{SendInputEffect, prepare_send_input},
    };

    let mut app = App::new().0;
    app.general_settings.desktop_locale = config_ui::DesktopLocale::SimplifiedChinese;
    app.session_state.session_runtime_states.clear();
    app.session_state.input_editor = text_editor::Content::with_text("原有草稿");
    app.session_state.files = vec!["/tmp/reference.png".into()];
    app.session_state.input_popovers.set_media_shortcuts(true);

    let _ = app.update(media_jobs::message(Event::ModelPicked {
        operation: MediaOperation::ImageGenerate,
        selection: None,
    }));

    assert!(!app.session_state.input_popovers.media_shortcuts);
    assert!(media_jobs::model_picker(&app).is_none());
    assert!(matches!(
        app.current_session_runtime().pending_media_model.unwrap().selection,
        MediaModelChoice::AutomaticImageGeneration
    ));
    assert_eq!(media_jobs::draft_operation(&app), Some(MediaOperation::ImageGenerate));
    assert!(!app.current_session_runtime().request_lifecycle.is_requesting);
    assert_eq!(app.session_state.input_editor.text().trim_end(), "原有草稿\n帮我生成一张图片：",);
    assert_eq!(app.session_state.files, ["/tmp/reference.png"]);

    let mut draft = app.current_session_runtime();
    draft.input_editor = text_editor::Content::with_text("帮我生成一张图片： 一只狗");
    let effect = prepare_send_input(&mut draft, &mut vec![], None, None, false, ChatSendBehavior::Guide, 1);
    let SendInputEffect::Send(item) = effect else { panic!("expected an image generation turn") };
    assert_eq!(item.query, "一只狗");
    assert_eq!(item.send_behavior, ChatSendBehavior::Queue);
    assert_eq!(item.media_model.unwrap().selection, MediaModelChoice::AutomaticImageGeneration);

    app.session_state.input_popovers.set_media_shortcuts(true);
    let _ = app.update(media_jobs::message(Event::ModelPicked {
        operation: MediaOperation::VideoGenerate,
        selection: None,
    }));
    assert_eq!(media_jobs::draft_operation(&app), Some(MediaOperation::VideoGenerate));
    assert_eq!(app.session_state.input_editor.text().trim_end(), "原有草稿\n帮我生成一段视频：");
}

#[test]
fn automatic_video_understanding_sends_the_mentioned_file_as_an_attachment() {
    use desktop_session::message::chat::{
        request::{ChatSendBehavior, MediaModelChoice},
        send_input::{SendInputEffect, prepare_send_input},
        session::compose_query_with_attachments,
    };

    let mut app = App::new().0;
    app.session_state.input_popovers.set_media_shortcuts(true);
    let _ = app.update(media_jobs::message(Event::ModelPicked {
        operation: MediaOperation::VideoUnderstand,
        selection: None,
    }));
    let mut draft = app.current_session_runtime();
    draft.input_editor = text_editor::Content::with_text("请分析我提供的视频： @原始视频.mov");
    let effect =
        prepare_send_input(&mut draft, &mut vec![], None, None, false, ChatSendBehavior::Queue, 1);
    let SendInputEffect::Send(item) = effect else { panic!("expected a video understanding turn") };
    assert_eq!(item.media_model.unwrap().selection, MediaModelChoice::AutomaticVideoUnderstanding);
    assert_eq!(
        compose_query_with_attachments(&item.query, &item.attachments),
        "请分析我提供的视频：\n\n[DOCUMENT:原始视频.mov]",
    );
}

#[test]
fn edit_shortcut_uses_the_uploaded_image_without_changing_the_chat_model() {
    use desktop_session::message::chat::{
        request::{ChatSendBehavior, MediaModelChoice},
        send_input::{SendInputEffect, prepare_send_input},
    };
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("edit-upload".into());
    let runtime = app.current_session_runtime_mut();
    runtime.model = "chat-provider/chat-model".into();
    runtime.input_editor = text_editor::Content::with_text("把背景换成海边");
    app.session_state.files = vec!["/tmp/reference.png".into()];
    app.session_state.input_popovers.set_media_shortcuts(true);
    let _ = app.update(media_jobs::message(Event::ModelPicked {
        operation: MediaOperation::ImageEdit,
        selection: None,
    }));
    let mut draft = app.current_session_runtime();
    let effect = prepare_send_input(
        &mut draft, &mut app.session_state.files, None, None, false, ChatSendBehavior::Queue, 1,
    );
    let SendInputEffect::Send(item) = effect else { panic!("expected an edit workflow") };
    assert_eq!(item.query, "把背景换成海边");
    assert_eq!(item.attachments, ["/tmp/reference.png"]);
    assert_eq!(item.model.as_deref(), Some("chat-provider/chat-model"));
    assert_eq!(
        item.media_model.unwrap().selection,
        MediaModelChoice::AutomaticWorkflow(MediaOperation::ImageEdit),
    );
}

#[test]
fn media_shortcuts_select_their_installed_skills_without_toggling_them_off() {
    use crate::app::skill_hub::LoadState;

    for (message, slug, name) in [
        (ChatMessage::SelectVideoEditorSkill, "cutvideo", "识矩剪辑"),
        (ChatMessage::SelectKnowledgeBaseSkill, "shiju-knowledge-base", "识矩知识库"),
        (ChatMessage::SelectAppDevelopmentSkill, "shiju-app", "识矩应用"),
        (ChatMessage::SelectAppManagementSkill, "shiju-app-admin", "识矩应用管理"),
    ] {
        let mut app = App::new().0;
        app.session_state.active_session_id = Some("chat-a".into());
        app.current_session_runtime_mut().input_editor = text_editor::Content::with_text("保留草稿");
        app.expert_hub.installed = LoadState::Loaded(
            serde_json::from_value(serde_json::json!([{
                "skill_id": 712,
                "slug": slug,
                "name": name,
                "description": "",
                "installed_version": "2.1",
                "current_version": "2.1",
                "format": "markdown",
                "upgrade_available": false
            }]))
            .unwrap(),
        );
        let screen = app.navigation_tabs.screen;

        for _ in 0..2 {
            app.session_state.input_popovers.set_media_shortcuts(true);
            let _ = app.update(Message::Chat(Box::new(message.clone())));

            assert!(!app.session_state.input_popovers.media_shortcuts);
            assert_eq!(app.navigation_tabs.screen, screen);
            let runtime = app.current_session_runtime();
            assert!(runtime.tool_selector.is_shiju_skill_selected(712), "{slug}");
            assert_eq!(runtime.input_editor.text().trim_end(), "保留草稿");
        }
    }
}

#[test]
fn plan_shortcuts_select_the_bundled_skill_and_prefill_without_sending() {
    for (action, skill, prompt) in [
        (ChatMessage::CreateTaskPlan, "create-task-plans", "请输入你的计划：\n"),
        (ChatMessage::RunTaskPlan, "run-task-plan-sessions", "请贴出你的计划任务路径或者计划列表："),
    ] {
        let mut app = App::new().0;
        app.general_settings.desktop_locale = config_ui::DesktopLocale::SimplifiedChinese;
        app.session_state.active_session_id = Some("plan-shortcut".into());
        app.session_state.input_popovers.set_media_shortcuts(true);

        let _ = app.update(Message::Chat(Box::new(action)));

        let runtime = app.current_session_runtime();
        assert_eq!(runtime.tool_selector.selected_manual_skills(), vec![skill.to_owned()]);
        assert_eq!(runtime.input_editor.text(), prompt);
        assert_eq!(app.session_state.input_text, prompt);
        assert!(!app.session_state.input_popovers.media_shortcuts);
        assert!(!runtime.request_lifecycle.is_requesting);
    }
}

#[test]
fn git_commit_shortcuts_switch_language_without_sending_or_deselecting_the_skill() {
    let mut app = App::new().0;
    app.general_settings.desktop_locale = config_ui::DesktopLocale::SimplifiedChinese;
    app.session_state.active_session_id = Some("git-commit-shortcut".into());

    for (action, prompt) in [
        (ChatMessage::GitCommitChinese, "请使用中文提交，按照功能合理拆分。"),
        (ChatMessage::GitCommitEnglish, "请使用英文提交，按照功能合理拆分。"),
    ] {
        app.session_state.input_popovers.set_media_shortcuts(true);
        let _ = app.update(Message::Chat(Box::new(action)));

        let runtime = app.current_session_runtime();
        assert_eq!(runtime.tool_selector.selected_manual_skills(), vec!["git-commit".to_owned()]);
        assert_eq!(runtime.input_editor.text(), prompt);
        assert_eq!(app.session_state.input_text, prompt);
        assert!(!app.session_state.input_popovers.media_shortcuts);
        assert!(!runtime.request_lifecycle.is_requesting);
    }
}

#[test]
fn note_shortcuts_select_non_default_tools_without_toggling_off() {
    for (action, tool_id) in [
        (ChatMessage::SelectMemoCreate, config_tools::MEMO_CREATE_TOOL_ID),
        (ChatMessage::SelectStickyCreate, config_tools::STICKY_CREATE_TOOL_ID),
    ] {
        let mut app = App::new().0;
        app.session_state.active_session_id = Some("note-shortcut".into());
        app.agents_settings.registered_tools = Some(vec!["file_read".into(), tool_id.into()]);
        app.agents_settings.entries.iter_mut().find(|e| e.key == "main").unwrap()
            .allowed_tools = vec!["file_read".into()];
        let runtime = app.current_session_runtime();
        assert!(app.session_selectable_tools(&runtime).iter().any(|id| id == tool_id));
        assert!(!app.session_allowed_tools_for_request(&runtime).unwrap().iter().any(|id| id == tool_id));
        app.current_session_runtime_mut().input_editor = text_editor::Content::with_text("保存结论");

        for _ in 0..2 {
            app.session_state.input_popovers.set_media_shortcuts(true);
            let _ = app.update(Message::Chat(Box::new(action.clone())));

            assert!(!app.session_state.input_popovers.media_shortcuts);
            let runtime = app.current_session_runtime();
            assert!(app.toast_state.active_toast.is_none());
            assert_eq!(runtime.tool_selector.selected_manual_tools(), vec![tool_id.to_owned()]);
            let tools = app.session_allowed_tools_for_request(&runtime).unwrap();
            assert_eq!(tools.iter().filter(|id| id.as_str() == tool_id).count(), 1);
            assert_eq!(runtime.input_editor.text().trim_end(), "保存结论");
            assert!(!runtime.request_lifecycle.is_requesting);
        }
    }
}
