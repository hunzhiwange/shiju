use super::*;
use super::super::media_jobs::{self, Event};
use desktop_session::message::chat::input::popovers::{WorkbenchTaskAgent, WorkbenchTaskSchedulerPage as Page};
use iced::widget::text_editor;
use vw_gateway_client::media::MediaOperation;

#[test]
fn workbench_task_shortcut_uses_the_current_session_model_in_the_draft() {
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("workbench-dispatch".into());
    app.session_state.model = "another-provider/another-model".into();
    let runtime = app.current_session_runtime_mut();
    runtime.model = "project-provider/project-model".into();
    runtime.auto_model = false;
    runtime.input_editor = text_editor::Content::with_text("已有任务");
    app.session_state.input_popovers.set_media_shortcuts(true);
    let _ = app.update(Message::Chat(ChatMessage::WorkbenchTaskSchedulerPageChanged(Some(
        Page::Managed(WorkbenchTaskAgent { key: "acp-claude".into(), label: "Claude Code".into() }),
    ))));

    let _ = app.update(Message::Chat(ChatMessage::WorkbenchTaskModelSelected(None)));

    let draft = app.session_state.input_text.as_str();
    assert!(draft.starts_with("已有任务"));
    assert!(draft.contains("start acp 'acp-claude' --model-source session-model --model='project-provider/project-model' --yes"));
    assert!(!app.session_state.input_popovers.media_shortcuts);
    assert!(app.session_state.input_popovers.workbench_task_scheduler.is_none());
    assert!(!app.current_session_runtime().request_lifecycle.is_requesting);
}

#[test]
fn workbench_task_shortcut_opens_model_search_for_auto_and_does_not_change_the_chat_model() {
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("workbench-dispatch-auto".into());
    let runtime = app.current_session_runtime_mut();
    runtime.model = "previous-provider/previous-model".into();
    runtime.auto_model = true;
    app.session_state.input_popovers.set_media_shortcuts(true);
    let agent = WorkbenchTaskAgent { key: "acp-gemini".into(), label: "Gemini".into() };
    let _ = app.update(Message::Chat(ChatMessage::WorkbenchTaskSchedulerPageChanged(Some(
        Page::Managed(agent.clone()),
    ))));
    let _ = app.update(Message::Chat(ChatMessage::WorkbenchTaskModelSelected(None)));

    assert!(matches!(
        app.session_state.input_popovers.workbench_task_scheduler,
        Some(Page::Models { .. })
    ));
    assert!(app.session_state.input_text.is_empty());
    let _ = app.update(Message::Chat(ChatMessage::WorkbenchTaskSchedulerPageChanged(Some(
        Page::Models { agent, query: "custom-model".into() },
    ))));
    let _ = app.update(Message::Chat(ChatMessage::WorkbenchTaskModelSelected(Some(
        "custom-provider/custom-model".into(),
    ))));

    assert!(
        app.session_state
            .input_text
            .contains("start acp 'acp-gemini' --model-source session-model --model='custom-provider/custom-model' --yes")
    );
    let runtime = app.current_session_runtime();
    assert!(runtime.auto_model);
    assert_eq!(runtime.model, "previous-provider/previous-model");
}

#[test]
fn default_media_shortcut_appends_to_draft_without_loading_a_picker_or_sending() {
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
    assert!(media_jobs::model_picker(&app, media_jobs::PickerLocation::Shortcuts).is_none());
    assert!(app.current_session_runtime().pending_media_model.is_none());
    assert_eq!(media_jobs::draft_operation(&app), Some(MediaOperation::ImageGenerate));
    assert!(!app.current_session_runtime().request_lifecycle.is_requesting);
    assert_eq!(app.session_state.input_editor.text().trim_end(), "原有草稿\n帮我生成一张图片：",);
    assert_eq!(app.session_state.files, ["/tmp/reference.png"]);

    app.session_state.input_popovers.set_media_shortcuts(true);
    let _ = app.update(media_jobs::message(Event::ModelPicked {
        operation: MediaOperation::VideoGenerate,
        selection: None,
    }));
    assert_eq!(media_jobs::draft_operation(&app), Some(MediaOperation::VideoGenerate));
    assert_eq!(app.session_state.input_editor.text().trim_end(), "原有草稿\n帮我生成一段视频：");
}

#[test]
fn media_shortcuts_select_their_installed_skills_without_toggling_them_off() {
    use crate::app::skill_hub::LoadState;

    for (message, slug, name) in [
        (ChatMessage::SelectVideoEditorSkill, "cutvideo", "识矩剪辑"),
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
            let _ = app.update(Message::Chat(message.clone()));

            assert!(!app.session_state.input_popovers.media_shortcuts);
            assert_eq!(app.navigation_tabs.screen, screen);
            let runtime = app.current_session_runtime();
            assert!(runtime.tool_selector.is_shiju_skill_selected(712), "{slug}");
            assert_eq!(runtime.input_editor.text().trim_end(), "保留草稿");
        }
    }
}
