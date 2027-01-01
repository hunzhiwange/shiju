use super::*;

#[test]
fn scroll_and_animation_preserve_projection_but_data_events_invalidate() {
    let mut app = App::new().0;
    let snapshot = Arc::new(Vec::new());
    for message in [
        #[cfg(any(unix, windows))]
        Message::Settings(Box::new(crate::app::message::SettingsMessage::General(
            crate::app::message::GeneralSettingsMessage::InstanceTick,
        ))),
        Message::Settings(Box::new(crate::app::message::SettingsMessage::General(
            crate::app::message::GeneralSettingsMessage::TrayTick,
        ))),
        #[cfg(not(target_arch = "wasm32"))]
        Message::Voice(Box::new(crate::app::message::voice::Event::HotkeyTick)),
        Message::View(Box::new(ViewMessage::PointerMoved(10.0, 20.0))),
        Message::View(Box::new(ViewMessage::ActivityAnimationTick)),
        Message::Chat(Box::new(ChatMessage::ThinkHover(1, 0))),
        Message::Chat(Box::new(ChatMessage::ThinkHoverLeave)),
        Message::Chat(Box::new(ChatMessage::ToolHover(1, 0))),
        Message::Chat(Box::new(ChatMessage::ToolHoverLeave)),
        Message::Chat(Box::new(ChatMessage::FullscreenOverlayEntered)),
        Message::Chat(Box::new(ChatMessage::FullscreenOverlayExited)),
        Message::Chat(Box::new(ChatMessage::MarkdownBlockEditorAction(
            1,
            0,
            0,
            iced::widget::text_editor::Action::SelectAll,
        ))),
        Message::Chat(Box::new(ChatMessage::ScrollChanged {
            offset_y: 0.5,
            absolute_offset_y: 200.0,
            viewport_h: 600.0,
        })),
        Message::Chat(Box::new(ChatMessage::VisibleMessageMeasurements(Vec::new()))),
    ] {
        *app.session_ui_projection.agent_sessions.borrow_mut() = Some(snapshot.clone());
        let _ = app.prepare_session_ui_projection(&message);
        assert!(Arc::ptr_eq(
            app.session_ui_projection.agent_sessions.borrow().as_ref().unwrap(),
            &snapshot
        ));
    }
    let changed = Message::Project(Box::new(ProjectMessage::SessionsLoaded(Ok(Vec::new()))));
    app.prepare_session_ui_projection(&changed);
    assert!(app.session_ui_projection.agent_sessions.borrow().is_none());
}
