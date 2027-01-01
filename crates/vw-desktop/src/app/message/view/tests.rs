#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("tests"));
}

#[test]
fn task_pet_view_messages_update_interaction_state() {
    use crate::app::message::view::ViewMessage;
    use crate::app::state::TaskPetAvatarKind;

    let mut app = crate::app::App::new().0;
    assert!(app.pet_state.task_pet_collapsed);
    assert_eq!(app.pet_state.task_pet_avatar_kind, TaskPetAvatarKind::Robot);

    let _ = super::update(&mut app, ViewMessage::TaskPetToggleCollapsed);
    let _ = super::update(&mut app, ViewMessage::TaskPetRobotHover(true));
    let _ = super::update(&mut app, ViewMessage::TaskPetAvatarCycle);
    let _ = super::update(&mut app, ViewMessage::TaskPetHover(Some(41)));
    let _ = super::update(&mut app, ViewMessage::TaskPetReplyPressed(41));
    let _ =
        super::update(&mut app, ViewMessage::TaskPetReplyInputChanged(" 继续执行 ".to_string()));
    let _ = super::update(&mut app, ViewMessage::TaskPetContextMenuOpened(12.0, 24.0));

    assert!(!app.pet_state.task_pet_collapsed);
    assert!(app.companion_navigation.task_pet_robot_hovered);
    assert_eq!(app.pet_state.task_pet_avatar_kind, TaskPetAvatarKind::Beauty);
    assert_eq!(app.pet_state.task_pet_hovered_request_id, Some(41));
    assert_eq!(app.pet_state.task_pet_reply_request_id, Some(41));
    assert_eq!(app.pet_state.task_pet_reply_input, " 继续执行 ");
    assert_eq!(app.companion_navigation.task_pet_context_menu_pos, Some((12.0, 24.0)));

    let _ = super::update(&mut app, ViewMessage::TaskPetContextMenuClosed);
    assert_eq!(app.companion_navigation.task_pet_context_menu_pos, None);

    let _ = super::update(&mut app, ViewMessage::TaskPetReplyClose);
    assert!(app.pet_state.task_pet_reply_request_id.is_none());
    assert!(app.pet_state.task_pet_reply_input.is_empty());

    let _ = super::update(&mut app, ViewMessage::TaskPetHover(Some(42)));
    let _ = super::update(&mut app, ViewMessage::TaskPetHoverExited(41));
    assert_eq!(app.pet_state.task_pet_hovered_request_id, Some(42));
    let _ = super::update(&mut app, ViewMessage::TaskPetHoverExited(42));
    assert_eq!(app.pet_state.task_pet_hovered_request_id, None);
}

#[test]
fn update_routes_panel_layout_theme_and_activity_messages() {
    use crate::app::message::view::ViewMessage;

    let mut app = crate::app::App::new().0;
    app.navigation_panels.show_settings = false;

    assert!(!app.navigation_panels.show_settings);
    let _ = super::update(&mut app, ViewMessage::ToggleSettingsPanel);
    assert!(app.navigation_panels.show_settings);

    assert!(!app.layout_drag.dragging_settings);
    let _ = super::update(&mut app, ViewMessage::SettingsDragStarted);
    assert!(app.layout_drag.dragging_settings);
    assert_eq!(app.layout_drag.settings_drag_start_width, app.layout_drag.settings_panel_width);

    let _ = super::update(&mut app, ViewMessage::AppThemeSelected(iced::Theme::Light));
    assert_eq!(app.appearance.app_theme, iced::Theme::Light);

    app.status_animation_frame = 7;
    let _ = super::update(&mut app, ViewMessage::ActivityAnimationTick);
    assert_eq!(app.status_animation_frame, 8);
}

#[test]
fn update_handles_task_pet_drag_remove_and_empty_reply_submit() {
    use crate::app::message::view::ViewMessage;

    let mut app = crate::app::App::new().0;

    let _ = super::update(&mut app, ViewMessage::TaskPetDragStarted);
    assert!(app.pet_state.task_pet_dragging);

    app.pet_state.task_pet_items.push(crate::app::state::TaskPetItem {
        request_id: 77,
        session_id: "session".into(),
        title: "任务".into(),
        detail: "已完成".into(),
        detail_feedback: None,
        project: None,
        status: crate::app::state::TaskPetStatus::Completed,
        last_click_at: None,
    });
    let _ = super::update(&mut app, ViewMessage::TaskPetRemove(77));
    assert!(app.pet_state.task_pet_dismissed_request_ids.contains(&77));
    assert!(app.pet_state.task_pet_items.is_empty());

    let _ = super::update(&mut app, ViewMessage::TaskPetReplySubmit);
    assert!(app.pet_state.task_pet_reply_request_id.is_none());

    let _ = super::update(&mut app, ViewMessage::TaskPetRestoreReminder);
    let _ = super::update(&mut app, ViewMessage::TaskPetRestoreReminder);
    assert!(!app.pet_state.task_pet_dismissed_request_ids.contains(&77));
    assert_eq!(app.pet_state.task_pet_items.len(), 1);
    assert_eq!(app.pet_state.task_pet_items[0].request_id, 77);
    assert!(app.pet_state.controls.reminders_open);
    assert!(!app.pet_state.task_pet_collapsed);
}

#[test]
fn global_key_update_routes_to_global_command_outside_workflow_screen() {
    use crate::app::message::view::ViewMessage;
    use iced::keyboard::{Key, Modifiers};

    let mut app = crate::app::App::new().0;

    let _ = super::update(
        &mut app,
        ViewMessage::GlobalKeyPressed(Key::Character("p".into()), Modifiers::COMMAND),
    );
    let _ = super::update(
        &mut app,
        ViewMessage::GlobalKeyPressed(Key::Character("x".into()), Modifiers::COMMAND),
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct WorkBrowserProtocolProbe {
    protocol: Vec<u8>,
    running: bool,
    terminations: usize,
}

#[cfg(not(target_arch = "wasm32"))]
struct WorkBrowserMemoryProcess {
    probe: std::sync::Arc<std::sync::Mutex<WorkBrowserProtocolProbe>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl crate::app::webview_runtime::BrowserProcess for WorkBrowserMemoryProcess {
    fn write_protocol(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.probe.lock().expect("work browser probe lock").protocol.extend_from_slice(bytes);
        Ok(())
    }

    fn take_events(&mut self) -> Vec<crate::app::webview_runtime::WorkBrowserEvent> {
        Vec::new()
    }

    fn is_running(&mut self) -> std::io::Result<bool> {
        Ok(self.probe.lock().expect("work browser probe lock").running)
    }

    fn terminate(&mut self) -> std::io::Result<()> {
        let mut probe = self.probe.lock().expect("work browser probe lock");
        probe.running = false;
        probe.terminations += 1;
        Ok(())
    }

    fn terminate_now(&mut self) -> std::io::Result<()> {
        self.terminate()
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn system_settings_messages_hide_and_restore_running_work_browser() {
    use crate::app::components::system_settings::SystemTab;
    use crate::app::message::SearchMessage;
    use crate::app::message::view::ViewMessage;
    use crate::app::state::{WorkResourceMode, WorkspaceMode};
    use crate::app::webview_runtime::WebviewBounds;
    use crate::app::{Message, Screen};

    let mut app = crate::app::App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.navigation_workspace.work_resource_mode = WorkResourceMode::Browser;
    app.navigation_workspace.work_resources_visible = true;
    app.work_browser.closed = false;
    app.work_browser.address = "https://example.com/".to_owned();
    app.window_size = (1_400.0, 900.0);
    let probe = std::sync::Arc::new(std::sync::Mutex::new(WorkBrowserProtocolProbe {
        running: true,
        ..WorkBrowserProtocolProbe::default()
    }));
    let mut spawn_count = 0;
    app.work_browser_controller
        .ensure_started_with(
            "https://example.com/",
            WebviewBounds { x: 0, y: 0, width: 800, height: 600 },
            |_| {
                spawn_count += 1;
                Ok(Box::new(WorkBrowserMemoryProcess { probe: std::sync::Arc::clone(&probe) }))
            },
        )
        .expect("controlled work browser should start");
    app.work_browser_controller.set_visible(true).expect("work browser should be visible");

    for open_message in [
        ViewMessage::ToggleSystemSettings,
        ViewMessage::OpenSystemSettingsTab(SystemTab::Browser),
        ViewMessage::OpenSystemSettingsModelDetail("provider".into(), "model".into()),
    ] {
        probe.lock().expect("work browser probe lock").protocol.clear();

        let _ = super::update(&mut app, open_message);
        assert!(app.navigation_panels.show_system_settings);
        assert_eq!(
            String::from_utf8_lossy(&probe.lock().expect("work browser probe lock").protocol),
            "hide\n"
        );

        let _ = super::update(&mut app, ViewMessage::ToggleSystemSettings);
        assert!(!app.navigation_panels.show_system_settings);
        assert!(
            String::from_utf8_lossy(&probe.lock().expect("work browser probe lock").protocol)
                .ends_with("show\n")
        );
    }

    probe.lock().expect("work browser probe lock").protocol.clear();
    let _ = app.update(Message::Search(SearchMessage::Toggle(true)));
    assert!(!app.work_browser_controller.is_visible());
    let _ = app.update(Message::Search(SearchMessage::Toggle(false)));
    assert!(app.work_browser_controller.is_visible());

    let probe = probe.lock().expect("work browser probe lock");
    assert_eq!(probe.protocol.as_slice(), b"hide\nshow\n");
    assert_eq!(spawn_count, 1);
    assert_eq!(probe.terminations, 0);
    assert!(!String::from_utf8_lossy(&probe.protocol).contains("close\n"));
}

#[test]
fn mini_companion_hidden_and_avatar_are_independent() {
    use crate::app::{App, message::ViewMessage, state::TaskPetAvatarKind};
    let mut app = App::new().0;
    assert!(!app.companion_navigation.task_pet_visible);
    let _ = super::update(&mut app, ViewMessage::TaskPetAvatarSelected(TaskPetAvatarKind::None));
    assert!(!app.companion_navigation.task_pet_visible);
    assert!(app.task_pet_window_id.is_none());
    let _ = super::update(&mut app, ViewMessage::TaskPetToggleWindow);
    let window = app.task_pet_window_id.unwrap();
    assert!(app.companion_navigation.task_pet_visible);
    let _ = super::update(&mut app, ViewMessage::TaskPetScaleChanged(1.25));
    assert_eq!(app.task_pet_window_id, Some(window));
    let _ = super::update(&mut app, ViewMessage::TaskPetToggleWindow);
    assert!(!app.companion_navigation.task_pet_visible);
    assert_eq!(app.task_pet_window_id, Some(window));
    let _ = super::update(&mut app, ViewMessage::WindowClosed(window));
    assert!(app.task_pet_window_id.is_none());
    assert_eq!(app.pet_state.task_pet_avatar_kind, TaskPetAvatarKind::None);
    assert_eq!(app.pet_state.task_pet_scale, 1.25);
}

#[test]
fn mini_companion_close_request_keeps_window_until_closed() {
    use crate::app::{App, message::ViewMessage, state::TaskPetAvatarKind};
    let mut app = App::new().0;
    let main = iced::window::Id::unique();
    let pet = iced::window::Id::unique();
    app.register_window_ids(main, Some(pet));
    app.companion_navigation.task_pet_visible = true;
    app.pet_state.task_pet_avatar_kind = TaskPetAvatarKind::Handsome;
    let _ = super::update(&mut app, ViewMessage::CloseRequested(pet));
    assert!(!app.companion_navigation.task_pet_visible);
    assert_eq!(app.task_pet_window_id, Some(pet));
    let _ = super::update(&mut app, ViewMessage::WindowClosed(pet));
    assert_eq!(app.main_window_id, Some(main));
    assert!(app.task_pet_window_id.is_none());
    assert_eq!(app.pet_state.task_pet_avatar_kind, TaskPetAvatarKind::Handsome);
}

#[test]
fn mini_companion_invalid_scale_does_not_enqueue_a_save() {
    use crate::app::{App, message::ViewMessage};
    let mut app = App::new().0;
    let _ = super::update(&mut app, ViewMessage::TaskPetScaleChanged(f32::NAN));
    assert_eq!(app.pet_state.task_pet_scale, 1.0);
    assert!(app.toast_state.active_toast.as_ref().unwrap().message.contains("有限数值"));
    let mut late = serde_json::json!({"mini_companion":{"scale":1.5}});
    app.retain_unedited_desktop_preferences(&mut late);
    assert!(late.get("mini_companion").is_some());
}

#[test]
fn mini_companion_show_is_idempotent() {
    use super::ViewMessage;
    let mut app = crate::app::App::new().0;
    let _ = super::update(&mut app, ViewMessage::TaskPetShowWindow);
    let id = app.task_pet_window_id.expect("native Mini opens");
    let _ = super::update(&mut app, ViewMessage::TaskPetShowWindow);
    assert!(app.companion_navigation.task_pet_visible);
    assert_eq!(app.task_pet_window_id, Some(id));
}

#[test]
fn mini_companion_hide_preserves_avatar_and_tasks() {
    use super::ViewMessage;
    let mut app = crate::app::App::new().0;
    app.main_window_id = Some(iced::window::Id::unique());
    app.pet_state.task_pet_avatar_kind = crate::app::state::TaskPetAvatarKind::None;
    app.pet_state.task_pet_scale = 1.25;
    app.pet_state.task_pet_dismissed_request_ids.insert(42);
    app.pet_state.task_pet_items.push(crate::app::state::TaskPetItem {
        request_id: 7,
        session_id: "current".into(),
        title: "任务".into(),
        detail: "执行中".into(),
        detail_feedback: None,
        project: None,
        status: crate::app::state::TaskPetStatus::Running,
        last_click_at: None,
    });
    let _ = super::update(&mut app, ViewMessage::TaskPetShowWindow);
    let id = app.task_pet_window_id.unwrap();
    let _ = super::update(&mut app, ViewMessage::TaskPetHideWindow);
    assert!(!app.companion_navigation.task_pet_visible);
    let _ = super::update(&mut app, ViewMessage::WindowClosed(id));
    let _ = super::update(&mut app, ViewMessage::TaskPetShowWindow);
    assert_ne!(app.task_pet_window_id, Some(id));
    assert_eq!(app.pet_state.task_pet_avatar_kind, crate::app::state::TaskPetAvatarKind::None);
    assert_eq!(app.pet_state.task_pet_scale, 1.25);
    assert!(app.pet_state.task_pet_dismissed_request_ids.contains(&42));
    assert_eq!(app.pet_state.task_pet_items.len(), 1);
    assert_eq!(app.pet_state.task_pet_items[0].request_id, 7);
}

#[test]
fn mini_companion_show_while_closing_reopens_after_callback() {
    use super::ViewMessage;
    let mut app = crate::app::App::new().0;
    let main = iced::window::Id::unique();
    app.main_window_id = Some(main);
    let _ = super::update(&mut app, ViewMessage::TaskPetShowWindow);
    let old = app.task_pet_window_id.unwrap();
    let _ = super::update(&mut app, ViewMessage::TaskPetHideWindow);
    let _ = super::update(&mut app, ViewMessage::TaskPetShowWindow);
    assert_eq!(app.task_pet_window_id, Some(old));
    let _ = super::update(&mut app, ViewMessage::WindowClosed(old));
    assert!(app.companion_navigation.task_pet_visible);
    assert_ne!(app.task_pet_window_id, Some(old));
    assert!(app.task_pet_window_id.is_some());
    assert_eq!(app.main_window_id, Some(main));
}

#[test]
fn mini_companion_write_keeps_current_session_and_draft() {
    use super::ViewMessage;
    let mut app = crate::app::App::new().0;
    app.session_state.active_session_id = Some("current".into());
    app.pet_state.task_pet_reply_input = "draft".into();
    let _ = super::update(&mut app, ViewMessage::TaskPetWriteMessage);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("current"));
    assert_eq!(app.pet_state.task_pet_reply_input, "draft");
    assert!(!app.pet_state.task_pet_dragging);
}

#[tokio::test]
async fn mini_companion_reply_route_preserves_target_session() {
    use crate::app::{
        App, Message,
        message::{ChatMessage, ViewMessage},
        state::{TaskPetItem, TaskPetStatus},
    };
    use iced_runtime::futures::futures::StreamExt;
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("unrelated".into());
    app.pet_state.task_pet_items.push(TaskPetItem {
        request_id: 7,
        session_id: "target".into(),
        title: "中文任务".into(),
        detail: "已完成".into(),
        detail_feedback: None,
        project: None,
        status: TaskPetStatus::Completed,
        last_click_at: None,
    });
    let _ = super::update(&mut app, ViewMessage::TaskPetReplyPressed(7));
    let _ = super::update(&mut app, ViewMessage::TaskPetReplyInputChanged(" 继续处理 ".into()));
    let task = super::update(&mut app, ViewMessage::TaskPetReplySubmit);
    let mut stream = iced_runtime::task::into_stream(task).unwrap();
    assert!(matches!(
        stream.next().await,
        Some(iced_runtime::Action::Output(Message::Chat(chat)))
            if matches!(
                chat.as_ref(),
                ChatMessage::SendToSession { session_id, input }
                    if session_id == "target" && input == "继续处理"
            )
    ));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("unrelated"));
    assert!(app.pet_state.task_pet_reply_input.is_empty());
}

#[test]
fn mini_companion_single_completed_card_click_opens_session_directly() {
    use crate::app::{
        App,
        message::ViewMessage,
        state::{TaskPetItem, TaskPetStatus},
    };
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("target".into());
    app.navigation_tabs.screen = crate::app::Screen::Home;
    app.pet_state.task_pet_items.push(TaskPetItem {
        request_id: 7,
        session_id: "target".into(),
        title: "你是谁".into(),
        detail: "已完成".into(),
        detail_feedback: None,
        project: None,
        status: TaskPetStatus::Completed,
        last_click_at: None,
    });
    let _ = super::update(&mut app, ViewMessage::TaskPetToggleReminders);
    assert!(app.pet_state.controls.reminders_open);
    assert!(app.pet_state.task_pet_collapsed);

    let _ = super::update(&mut app, ViewMessage::TaskPetExpandReminders);
    assert!(!app.pet_state.controls.reminders_open);
    assert_eq!(app.navigation_tabs.screen, crate::app::Screen::Project);
}

#[test]
fn mini_companion_composer_retains_draft_and_project_after_focus_loss() {
    use super::{ViewMessage, update};
    let mut app = crate::app::App::new().0;
    let window = iced::window::Id::unique();
    app.task_pet_window_id = Some(window);
    let current = "/workspace/current";
    let other = "/workspace/other";
    app.navigation_tabs.project_path = Some(current.into());
    app.workspace_state.recent_projects = vec![current.into(), other.into()];

    let _ = update(&mut app, ViewMessage::TaskPetWriteMessage);
    assert_eq!(app.pet_state.controls.project_path.as_deref(), Some(current));
    let _ = update(&mut app, ViewMessage::TaskPetComposerChanged("继续执行".into()));
    let _ = update(&mut app, ViewMessage::TaskPetProjectMenuToggle);
    let _ = update(&mut app, ViewMessage::TaskPetProjectQueryChanged("other".into()));
    assert_eq!(app.pet_state.controls.project_query.as_deref(), Some("other"));
    let _ = update(&mut app, ViewMessage::TaskPetProjectSelected(other.into()));
    assert!(app.pet_state.controls.project_query.is_none());
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(current));

    let _ = update(&mut app, ViewMessage::TaskPetProjectMenuToggle);
    let _ = update(&mut app, ViewMessage::WindowUnfocused(window));
    assert!(!app.pet_state.controls.composer);
    assert!(!app.pet_state.controls.hovered);
    assert!(app.pet_state.controls.project_query.is_none());

    let _ = update(&mut app, ViewMessage::TaskPetWriteMessage);
    assert!(app.pet_state.controls.composer);
    assert_eq!(app.pet_state.controls.draft, "继续执行");
    assert_eq!(app.pet_state.controls.project_path.as_deref(), Some(other));
}

#[test]
fn mini_companion_size_cancel_restores_committed_value() {
    use super::{ViewMessage, update};
    let mut app = crate::app::App::new().0;
    app.pet_state.task_pet_scale = 1.25;
    let _ = update(&mut app, ViewMessage::TaskPetSizeOpen);
    let _ = update(&mut app, ViewMessage::TaskPetSizePreview(2.0));
    assert_eq!(app.task_pet_preview_scale(), 2.0);
    assert_eq!(app.pet_state.task_pet_scale, 1.25);
    let _ = update(&mut app, ViewMessage::TaskPetSizeCancel);
    assert_eq!(app.task_pet_preview_scale(), 1.25);
    assert!(app.pet_state.task_pet_size_draft.is_none());
}

#[test]
fn mini_companion_size_save_persists_once() {
    use super::{ViewMessage, update};
    let mut app = crate::app::App::new().0;
    let _ = update(&mut app, ViewMessage::TaskPetSizeOpen);
    let preview = update(&mut app, ViewMessage::TaskPetSizePreview(1.5));
    assert!(iced_runtime::task::into_stream(preview).is_none());
    let save = update(&mut app, ViewMessage::TaskPetSizeSave);
    assert!(iced_runtime::task::into_stream(save).is_some());
    let again = update(&mut app, ViewMessage::TaskPetSizeSave);
    assert!(iced_runtime::task::into_stream(again).is_none());
    assert_eq!(app.pet_state.task_pet_scale, 1.0);
    assert!(app.task_pet_size_pending.is_some());
}

#[test]
fn mini_companion_size_escape_rolls_back_and_modal_blocks_actions() {
    use super::{ViewMessage, update};
    use crate::app::state::TaskPetAvatarKind;
    let mut app = crate::app::App::new().0;
    let _ = update(&mut app, ViewMessage::TaskPetSizeOpen);
    let _ = update(&mut app, ViewMessage::TaskPetSizePreview(0.5));
    let _ = update(&mut app, ViewMessage::TaskPetAvatarSelected(TaskPetAvatarKind::None));
    let _ = update(&mut app, ViewMessage::TaskPetDragStarted);
    assert_eq!(app.pet_state.task_pet_avatar_kind, TaskPetAvatarKind::Robot);
    assert!(!app.pet_state.task_pet_dragging);
    let _ = update(
        &mut app,
        ViewMessage::GlobalKeyPressed(
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            iced::keyboard::Modifiers::default(),
        ),
    );
    assert!(app.pet_state.task_pet_size_draft.is_none());
    assert_eq!(app.task_pet_preview_scale(), 1.0);
}

#[test]
fn mini_companion_size_none_ignores_slider() {
    use super::{ViewMessage, update};
    let mut app = crate::app::App::new().0;
    app.pet_state.task_pet_avatar_kind = crate::app::state::TaskPetAvatarKind::None;
    let _ = update(&mut app, ViewMessage::TaskPetSizeOpen);
    let _ = update(&mut app, ViewMessage::TaskPetSizePreview(2.0));
    assert_eq!(app.task_pet_preview_scale(), 1.0);
}

#[test]
fn mobile_mine_routes_to_account_navigation_and_back() {
    use super::ViewMessage;

    let mut app = crate::app::App::new().0;
    app.mobile_layout.drawer_open = true;
    app.navigation_panels.show_system_settings = true;

    let _ = super::update(&mut app, ViewMessage::MobileMine);
    assert!(app.mobile_layout.mine_open);
    assert!(!app.mobile_layout.drawer_open);
    assert!(!app.navigation_panels.show_system_settings);

    let _ = super::update(&mut app, ViewMessage::MobileBack);
    assert!(!app.mobile_layout.mine_open);
    assert!(!app.mobile_layout.drawer_open);
}
