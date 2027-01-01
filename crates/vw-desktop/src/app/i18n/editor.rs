pub use desktop_i18n::editor::*;

pub fn refresh(app: &mut crate::app::App) {
    let language = language(app.general_settings.desktop_locale);
    for tab in crate::app::message::preview::tab::all_documents_mut(&mut app.navigation_tabs) {
        tab.editor.set_ui_language(language);
        tab.editor.configure_preview_context_menu(app.general_settings.desktop_locale, true);
    }
    app.git.git_copy_modal_code_editor.set_language(language);
    app.git.git_copy_modal_code_editor.set_custom_context_menu_entries(
        desktop_editor::components::editor::note_context_menu_entries(desktop_i18n::I18n::new(
            app.general_settings.desktop_locale,
        )),
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub fn lsp_status(app: &crate::app::App) -> Option<String> {
    desktop_i18n::editor::lsp_status(
        app.general_settings.desktop_locale,
        app.preview_state.lsp_status.as_deref(),
        app.preview_state.lsp_status_message.as_ref(),
    )
}
