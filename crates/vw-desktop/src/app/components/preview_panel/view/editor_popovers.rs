use crate::app::{App, Message};
pub(super) fn tools(app: &App) -> iced::Element<'_, Message> {
    let tab = app.navigation_tabs.preview_tabs.iter().find(|tab| Some(&tab.path) == app.navigation_tabs.active_preview_path.as_ref());
    let popover = desktop_editor::components::preview_panel::view::editor_popovers::visible_popover(app.preview_state.editor_popover, app.preview_state.show_preview_context_menu, app.preview_state.show_preview_settings, app.preview_state.preview_nav_popup.is_some());
    let markdown_preview = tab
        .filter(|tab| {
            tab.editor.supports_markdown_preview()
                && !app.preview_state.preview_messages.contains_key(&tab.path)
        })
        .map(|tab| tab.editor.markdown_preview().is_some());
    desktop_editor::components::preview_panel::view::editor_popovers::tools(
        tab.map(|tab| &tab.editor.inner), tab.is_none_or(|tab| tab.read_only),
        desktop_i18n::I18n::new(app.general_settings.desktop_locale), popover,
        markdown_preview,
        app.navigation_tabs.screen == crate::app::Screen::Project
            && tab.is_some_and(|tab| !tab.read_only),
    ).map(super::map_editor_view_message)
}
