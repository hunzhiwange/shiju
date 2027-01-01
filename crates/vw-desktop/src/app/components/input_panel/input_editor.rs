fn state(
    app: &crate::app::App,
    pane: super::ComposerPane<'_>,
) -> desktop_chat_input::input_panel::input_editor::EditorState {
    let placeholder = "今天想做什么？@ 点名智能体或引用文件，/ 查找技能与工具";
    #[cfg(not(target_arch = "wasm32"))]
    let placeholder =
        match pane.runtime.and_then(crate::app::message::chat::media_jobs::runtime_operation) {
            Some(vw_gateway_client::media::MediaOperation::ImageEdit) => "描述要怎么改这张图",
            Some(vw_gateway_client::media::MediaOperation::ImageGenerate) => {
                "描述想生成的图片，可指定张数"
            }
            _ => placeholder,
        };
    desktop_chat_input::input_panel::input_editor::EditorState {
        show_slash_palette: pane.focused && app.input_suggestions.show_slash_palette,
        show_file_search: pane.focused && app.input_suggestions.show_file_search,
        input_editor_id: if pane.focused {
            app.session_state.input_editor_id.clone()
        } else {
            iced::widget::Id::unique()
        },
        i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        placeholder,
        context_menu_position: app.session_state.input_context_menu.position,
        context_menu_open: pane.focused && app.session_state.input_context_menu.open,
    }
}
pub fn build_input_editor<'a>(
    app: &'a crate::app::App,
    pane: super::ComposerPane<'a>,
    requesting: bool,
    context: Vec<super::ContextTag>,
) -> iced::Element<'a, crate::app::Message> {
    let chrome = crate::app::theme_catalog::resolve_chrome_style_from_skin(
        app.appearance.active_theme_skin.as_ref(),
        &app.appearance.app_theme,
    );
    use crate::app::{Message, message::ChatMessage};
    use desktop_chat_input::input_panel::input_editor::{
        AgentEdit, AgentEditorEvent, build_input_editor_with_context,
    };
    use desktop_session::message::chat::input::popovers::MentionEvent;
    // Keep the same Iced tree (including IME state) before the first edit creates a runtime.
    static EMPTY: std::sync::LazyLock<session_ui_types::CollaborationDraft> =
        std::sync::LazyLock::new(Default::default);
    let draft = pane.runtime.map(|r| &r.collaboration).unwrap_or(&EMPTY);
    build_input_editor_with_context(
        state(app, pane),
        pane.editor(app),
        move |theme, _| super::styles::chat_editor_style(theme, requesting, Some(&chrome)),
        draft,
        context,
        |key| crate::app::message::chat::input::file_search::agent_icon(app, key),
    )
    .map(|event| match event {
        AgentEditorEvent::Chat(msg) => super::slice_message(msg),
        AgentEditorEvent::RemoveContext(item) => {
            Message::Chat(Box::new(ChatMessage::SessionManualContextRemoved(item)))
        }
        AgentEditorEvent::OpenFile(path) => {
            Message::Chat(Box::new(ChatMessage::Mention(MentionEvent::OpenFile(path))))
        }
        AgentEditorEvent::OpenSkill(id) => {
            Message::Chat(Box::new(ChatMessage::Mention(MentionEvent::OpenSkill(id))))
        }
        AgentEditorEvent::Edit(edit) => Message::Chat(Box::new(match edit {
            AgentEdit::Select(range) => ChatMessage::Mention(MentionEvent::Select(range)),
            AgentEdit::InlineCursor { cursor, delete, next, selected } => {
                ChatMessage::Mention(MentionEvent::InlineCursor { cursor, delete, next, selected })
            }
            AgentEdit::Undo => ChatMessage::Mention(MentionEvent::Undo),
            AgentEdit::Redo => ChatMessage::Mention(MentionEvent::Redo),
            AgentEdit::Action(action) => ChatMessage::InputEditorAction(action),
        })),
    })
}
