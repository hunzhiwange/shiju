pub fn file_search_overlay(app: &crate::app::App) -> iced::Element<'_, crate::app::Message> {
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
