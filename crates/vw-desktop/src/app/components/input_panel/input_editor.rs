fn state(app: &crate::app::App) -> desktop_chat_input::input_panel::input_editor::EditorState {
    let placeholder = "今天想做什么？@ 引用文件，/ 查找技能与工具";
    #[cfg(not(target_arch = "wasm32"))]
    let placeholder = match crate::app::message::chat::media_jobs::draft_operation(app) {
        Some(vw_gateway_client::media::MediaOperation::ImageEdit) => "描述要怎么改这张图",
        Some(vw_gateway_client::media::MediaOperation::ImageGenerate) => {
            "描述想生成的图片，可指定张数"
        }
        _ => placeholder,
    };
    desktop_chat_input::input_panel::input_editor::EditorState {
        show_slash_palette: app.input_suggestions.show_slash_palette,
        show_file_search: app.input_suggestions.show_file_search,
        input_editor_id: app.session_state.input_editor_id.clone(),
        i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        placeholder,
        context_menu_position: app.session_state.input_context_menu.position,
        context_menu_open: app.session_state.input_context_menu.open,
    }
}
pub fn build_input_editor<'a>(
    app: &'a crate::app::App,
    content: &'a iced::widget::text_editor::Content,
    requesting: bool,
    _task_mode: bool,
) -> iced::Element<'a, crate::app::Message> {
    let chrome = crate::app::theme_catalog::resolve_chrome_style_from_skin(
        app.appearance.active_theme_skin.as_ref(),
        &app.appearance.app_theme,
    );
    use crate::app::{Message, message::ChatMessage};
    use desktop_chat_input::input_panel::input_editor::{
        AgentEdit, AgentEditorEvent, build_input_editor_with_agents,
    };
    use desktop_session::message::chat::input::popovers::MentionEvent;
    // Keep the same Iced tree (including IME state) before the first edit creates a runtime.
    static EMPTY: std::sync::LazyLock<session_ui_types::CollaborationDraft> =
        std::sync::LazyLock::new(Default::default);
    let draft = app.current_session_runtime_ref().map(|r| &r.collaboration).unwrap_or(&EMPTY);
    build_input_editor_with_agents(
        state(app),
        content,
        move |theme, _| super::styles::chat_editor_style(theme, requesting, Some(&chrome)),
        draft,
    )
    .map(|event| match event {
        AgentEditorEvent::Chat(msg) => super::slice_message(msg),
        AgentEditorEvent::Edit(edit) => Message::Chat(match edit {
            AgentEdit::Select(range) => ChatMessage::Mention(MentionEvent::Select(range)),
            AgentEdit::Undo => ChatMessage::Mention(MentionEvent::Undo),
            AgentEdit::Redo => ChatMessage::Mention(MentionEvent::Redo),
            AgentEdit::Action(action) => ChatMessage::InputEditorAction(action),
        }),
    })
}
