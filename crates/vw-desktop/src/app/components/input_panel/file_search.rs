pub fn file_search_overlay(app: &crate::app::App) -> iced::Element<'_, crate::app::Message> {
    use crate::app::message::chat::input::file_search::{current_menu, rows};
    use desktop_session::message::chat::input::popovers::MentionEvent;
    if let Some((request, catalog)) = current_menu(app) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(picker) = &app.input_suggestions.mention_picker {
            use desktop_chat_input::input_panel::workbench_task_shortcut as shortcut;
            let current = app
                .current_session_runtime_ref()
                .and_then(|runtime| app.chat_model_for_send(runtime))
                .and_then(|model| shortcut::model_reference(&model, &app.model_settings.providers));
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            return shortcut::mention_models(i18n, picker, &app.model_settings, current).map(
                move |event| {
                    crate::app::Message::Chat(Box::new(crate::app::message::ChatMessage::Mention(
                        MentionEvent::Model(request.clone(), picker.generation, event),
                    )))
                },
            );
        }
        return desktop_chat_input::input_panel::file_search::mention_overlay(
            rows(app, catalog),
            &app.input_suggestions.file_search_query,
            app.input_suggestions.file_search_selected_index,
            app.file_search_scroll_id.clone(),
            |choice| {
                crate::app::Message::Chat(Box::new(crate::app::message::ChatMessage::Mention(
                    MentionEvent::Choose(request.clone(), choice),
                )))
            },
        );
    }
    let entries = (!app.input_suggestions.file_search_waiting()).then(|| {
        app.cached_file_search_entries()
            .iter()
            .map(|e| desktop_chat_input::input_panel::file_search::FileSearchEntry {
                path: &e.path,
                is_dir: e.is_dir,
            })
            .collect::<Vec<_>>()
    });
    desktop_chat_input::input_panel::file_search::file_search_overlay(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        entries.as_deref(),
        &app.input_suggestions.file_search_query,
        app.navigation_tabs.project_path.as_deref(),
        app.input_suggestions.file_search_selected_index,
        app.file_search_scroll_id.clone(),
    )
    .map(super::slice_message)
}
