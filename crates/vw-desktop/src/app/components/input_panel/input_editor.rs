fn state(app: &crate::app::App) -> desktop_chat_input::input_panel::input_editor::EditorState {
    let placeholder = "今天想做什么？@ 引用文件，/ 查找技能与工具";
    #[cfg(not(target_arch = "wasm32"))]
    let placeholder = match crate::app::message::chat::media_jobs::draft_operation(app) {
        Some(vw_gateway_client::media::MediaOperation::ImageEdit) => "描述要怎么改这张图",
        Some(vw_gateway_client::media::MediaOperation::ImageGenerate) => "描述想生成的图片，可指定张数",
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
    task_mode: bool,
) -> iced::Element<'a, crate::app::Message> {
    let chrome = crate::app::theme_catalog::resolve_chrome_style_from_skin(
        app.appearance.active_theme_skin.as_ref(),
        &app.appearance.app_theme,
    );
    let editor = desktop_chat_input::input_panel::input_editor::build_input_editor(
        state(app),
        content,
        move |theme, _| super::styles::chat_editor_style(theme, requesting, Some(&chrome)),
        task_mode,
    );
    editor.map(super::slice_message)
}
